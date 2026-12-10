//! What the crosshair is on, and whether the engineer can reach it (G1.4d, ADR-0027 decision
//! 4). The camera's ray says what is meant; a second ray, from the engineer's eye to it, finds
//! anything in the way, which is then what is reached for (the camera behind him sees over what
//! he cannot: third-person games trace from the camera and then from the character). In reach
//! within 2.5 m of his hands (`creeer_sim::reach`), as the server will judge it.

use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_net::entity::{Kind, Shape};
use creeer_render::Camera;
use creeer_server::client::Aimed;
use creeer_sim::reach;

/// How much farther than reach the crosshair names what it is on (m): a little, to show what
/// is just out of reach.
const NAMED: f64 = 2.0;
/// How near the eye's ray must come to what the camera's met to be the same (m).
const SAME: f64 = 0.05;

/// What the crosshair is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub aimed: Aimed,
    /// What it is, in a word or a name.
    pub what: String,
    /// How far from the hands (m), and whether within reach.
    pub from_hands: f64,
    pub in_reach: bool,
    /// The loose thing it is on, if any (G1.6c: a stone or a branch, by its id).
    pub loose: Option<u64>,
    /// The standing tree it is on, if any (G1.7: its id, and the height up its stem).
    pub tree: Option<(u64, f64)>,
    /// Its mass if it is a thing one may lift (kg, G1.9).
    pub mass: Option<f64>,
}

/// What the crosshair of `camera` is on, while the engineer walks: a thing within reach, or just
/// out of it.
pub fn target(view: &PlanetView, camera: &Camera) -> Option<Target> {
    let connection = &view.session.connection;
    let avatar = connection.avatar().filter(|_| view.walking)?;
    let centre = avatar.position;
    let up = centre.normalize();
    let hands = reach::hands(centre, up);
    let length = (camera.position - hands).length() + reach::REACH + NAMED;
    // While carrying unbraced, aim past the held part so you see what is ahead; once braced
    // (`H` or after `J`), aim directly onto it so you can inspect and nail crossings accurately.
    let load = connection.own_load().filter(|_| !view.holding.braced());
    let meant = connection.aim_skipping(camera.position, camera.forward(), length, load)?;
    // A stone or branch on the ground, if the ray meets one first (G1.6c).
    let rocks = &view.terrain.planet().geology.rocks;
    let things = (view.loose.as_ref())
        .map(|l| l.things(&connection.taken, &connection.laid, rocks))
        .unwrap_or_default();
    let loose = crate::loose_view::aim(&things, camera.position, camera.forward(), length)
        .filter(|(_, t)| *t < meant.distance);
    if let Some((l, t)) = loose {
        let point = camera.position + camera.forward() * t;
        let from_hands = (point - hands).length();
        return (from_hands <= reach::REACH + NAMED).then(|| Target {
            aimed: Aimed {
                body: None,
                point,
                distance: t,
                seen: meant.seen,
            },
            what: l.name(),
            from_hands,
            in_reach: from_hands <= reach::REACH,
            loose: Some(l.id),
            tree: None,
            mass: Some(l.mass),
        });
    }
    // A standing tree's stem (G1.7), if the ray meets one first.
    let tree = (view.trees.as_ref())
        .and_then(|v| {
            v.aim(connection, camera.position, camera.forward(), length)
                .map(|a| (v, a))
        })
        .filter(|(_, (_, _, t))| *t < meant.distance);
    if let Some((v, (t, z, s))) = tree {
        let point = camera.position + camera.forward() * s;
        let from_hands = (point - hands).length();
        return (from_hands <= reach::REACH + NAMED).then(|| Target {
            aimed: Aimed {
                body: None,
                point,
                distance: s,
                seen: meant.seen,
            },
            what: v.name(&t),
            from_hands,
            in_reach: from_hands <= reach::REACH,
            loose: None,
            tree: Some((t.id, z)),
            mass: None,
        });
    }
    // From his eye: what is in the way, if anything.
    let eye = reach::eye(centre, up);
    let to = meant.point - eye;
    let aimed = match connection.aim_skipping(eye, to.normalize(), to.length() + SAME, load) {
        Some(first) if first.distance < to.length() - SAME => first,
        _ => meant,
    };
    let from_hands = (aimed.point - hands).length();
    (from_hands <= reach::REACH + NAMED).then(|| Target {
        aimed,
        what: name(aimed, connection),
        from_hands,
        in_reach: from_hands <= reach::REACH,
        loose: None,
        tree: None,
        mass: (aimed.body)
            .and_then(|id| connection.items.get(&id))
            .map(|i| i.mass),
    })
}

/// The member `point` (m, world) is on, loose or standing: what a blow there sounds on
/// (its matter, the part about the point, its radius). Loose and tree both resolved; the
/// nearer segment to the point wins.
pub fn struck_member(
    view: &PlanetView,
    point: DVec3,
) -> Option<creeer_net::message::StruckMember> {
    let c = &view.session.connection;
    let loose = view.loose.as_ref().and_then(|l| {
        l.member_at(
            point,
            &c.taken,
            &c.laid,
            &view.terrain.planet().geology.rocks,
        )
    });
    let tree = view.trees.as_ref().and_then(|t| t.member_at(point));
    let gap = |m: &creeer_net::message::StruckMember| {
        let ab = m.b - m.a;
        let t = ((point - m.a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
        (m.a + ab * t - point).length() - m.radius
    };
    match (loose, tree) {
        (Some(l), Some(t)) => Some(if gap(&l) <= gap(&t) { l } else { t }),
        (l, t) => l.or(t),
    }
}

/// A word for what was aimed at: an item by what the server says it is (G1.6), else by its kind.
fn name(aimed: Aimed, connection: &creeer_server::Connection) -> String {
    let Some(id) = aimed.body else {
        return "ground".into();
    };
    if let Some(creeer_net::message::ItemLook { word, .. }) = connection.items.get(&id) {
        return word.clone();
    }
    match connection.kinds.get(&id) {
        Some(Kind::Character { player, .. }) => player.clone(),
        Some(Kind::Segment { .. }) => "someone fallen".into(),
        Some(Kind::Body(Shape::Box(_), _)) => "box".into(),
        Some(Kind::Body(Shape::Sphere(_), _)) => "ball".into(),
        Some(Kind::Body(Shape::Hull(_), _)) => "rock".into(),
        Some(Kind::Structure(_)) => "frame".into(),
        Some(Kind::Tree(t)) => format!("log, {:.0} m", t.to - t.from),
        Some(Kind::Solid(_)) => "worked timber".into(),
        None => "something".into(),
    }
}

impl PlanetView {
    /// Whether the player's character carries something (G1.4f), as predicted from the
    /// last grab/drop asked for until the server confirms it (`holding.rs`'s intent,
    /// `held_load.rs`): a second Take inside the round trip is the drop it means, and a
    /// swing click right after picking up is armed at once (audit F6).
    pub fn carrying(&self) -> bool {
        let c = &self.session.connection;
        let server = matches!(
            c.welcome.as_ref().and_then(|w| c.kinds.get(&w.avatar)),
            Some(Kind::Character {
                carries: Some(_),
                ..
            })
        );
        let refused = c.refused.as_ref().map(|(_, t)| *t);
        self.holding.predicted_carrying(server, refused)
    }

    /// Picks up what the crosshair is on, or puts down what is held. Every body is taken
    /// the one way (LAWS 1, 7, 12): into the hands' grip, whatever its size or mass — a
    /// stick, a plank, a log or a stone differ only in the grip and plan the physics
    /// derives from their shape and weight, never in a second, kinematic carry. (The
    /// placement-preview carry this replaced drew a translucent ghost with no hands on
    /// it, snapped flush to surfaces and spawned the real part on placing: what-you-see
    /// was not what was simulated, LAWS 4. It is deleted outright: protocol, server and
    /// preview alike, 2026-12-10.)
    pub fn grab_or_drop(&mut self, camera: &Camera) {
        use creeer_net::message::{Command, Target};
        if self.carrying() {
            self.holding.predict_drop();
            self.send(Command::Drop);
            return;
        }
        let Some(target) = target(self, camera).filter(|t| t.in_reach) else {
            return;
        };
        if let Some(loose) = target.loose {
            self.wielding = None;
            self.holding.predict_grab(None, Some(loose));
            self.send(Command::Pick {
                loose,
                pocket: false,
            });
            return;
        }
        let Some(id) = target.aimed.body else {
            return;
        };
        self.wielding = None;
        let a = target.aimed;
        self.holding.predict_grab(Some(id), None);
        let tgt = Target {
            body: a.body,
            at: a.point,
            seen: a.seen,
        };
        self.send(Command::Grab(tgt));
    }
}

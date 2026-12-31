//! What the crosshair is on, and whether the engineer can reach it (G1.4d, ADR-0027 decision
//! 4). The camera's ray says what is meant; a second ray, from the engineer's eye to it, finds
//! anything in the way, which is then what is reached for (the camera behind him sees over what
//! he cannot: third-person games trace from the camera and then from the character). In reach
//! within 2.5 m of his hands (`creeer_sim::reach`), as the server will judge it.

use crate::holding::taking::Of;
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

/// The one computed crosshair target, keyed by camera pose and drawn tick.
pub(crate) type AimCache = std::cell::RefCell<Option<(DVec3, DVec3, u64, Option<Target>)>>;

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
/// out of it. One pass along the crosshair ray over everything drawn there — bodies and
/// terrain, loose things, standing trees — and the nearest hit wins, whether or not
/// anything stands behind it within reach (a trunk against sky is still named). From his
/// eye, whatever is in the way of the winner is what is reached for instead.
pub fn target(view: &PlanetView, camera: &Camera) -> Option<Target> {
    target_inner(view, camera, true)
}

/// As [`target`], for the bench camera (ADR 00XX): the same one aim path — the
/// same pass along the camera ray, the same reach naming — but without the
/// eye-remap: the bench camera already stands where the leaning player's eyes
/// are, a hand's breadth over the work, so the standing eye's ray (which meets
/// the bench's near edge first) would rename the workpiece as the bench. Skip
/// that one check and everything else is shared verbatim.
pub(crate) fn target_bench(view: &PlanetView, camera: &Camera) -> Option<Target> {
    target_inner(view, camera, false)
}

fn target_inner(view: &PlanetView, camera: &Camera, from_eye: bool) -> Option<Target> {
    let connection = &view.session.connection;
    let avatar = connection.avatar().filter(|_| view.walking)?;
    let centre = avatar.position;
    let up = centre.normalize();
    let hands = reach::hands(centre, up);
    let length = (camera.position - hands).length() + reach::REACH + NAMED;
    // While carrying unbraced, aim past the held part so you see what is ahead; once braced
    // (`H` or after `J`), aim directly onto it so you can inspect and nail crossings accurately.
    let load = connection.own_load().filter(|_| !view.holding.braced());
    let dir = camera.forward();
    // The one pass: each candidate absent is simply no hit, never a gate on the others.
    let meant = connection.aim_skipping(camera.position, dir, length, load);
    let seen = meant
        .as_ref()
        .map_or_else(|| connection.drawn_at(), |m| m.seen);
    let rocks = &view.terrain.planet().geology.rocks;
    let things = (view.loose.as_ref())
        .map(|l| l.things(&connection.taken, &connection.laid, rocks))
        .unwrap_or_default();
    let loose_hit = crate::loose_view::aim(&things, camera.position, dir, length);
    let tree_hit = view.trees.as_ref().and_then(|v| {
        v.aim(connection, camera.position, dir, length)
            .map(|a| (v, a))
    });
    enum Won {
        Aimed(Aimed),
        Loose(crate::loose_view::Thing),
        Tree(String, u64, f64),
    }
    let mut won: Option<(Won, DVec3, f64)> = None;
    let mut nearer = |cand: (Won, DVec3, f64)| {
        if won.as_ref().is_none_or(|(_, _, d)| cand.2 < *d) {
            won = Some(cand);
        }
    };
    if let Some(m) = meant {
        nearer((Won::Aimed(m), m.point, m.distance));
    }
    if let Some((l, t)) = loose_hit {
        nearer((Won::Loose(l), camera.position + dir * t, t));
    }
    if let Some((v, (standing, z, s))) = tree_hit {
        nearer((
            Won::Tree(v.name(&standing), standing.id, z),
            camera.position + dir * s,
            s,
        ));
    }
    let (won, point, _) = won?;
    // From his eye: what is in the way of the winner, if anything, is reached for.
    let body_target = |aimed: Aimed| -> Option<Target> {
        let from_hands = (aimed.point - hands).length();
        (from_hands <= reach::REACH + NAMED).then(|| Target {
            what: name(aimed, connection),
            from_hands,
            in_reach: reach::within(centre, up, aimed.point),
            loose: None,
            tree: None,
            mass: (aimed.body)
                .and_then(|id| connection.items.get(&id))
                .map(|i| i.mass),
            aimed,
        })
    };
    let eye = reach::eye(centre, up);
    let to = point - eye;
    if from_eye
        && to.length_squared() > 1e-12
        && let Some(first) = connection.aim_skipping(eye, to.normalize(), to.length() + SAME, load)
        && first.distance < to.length() - SAME
    {
        return body_target(first);
    }
    let from_hands = (point - hands).length();
    (from_hands <= reach::REACH + NAMED).then(|| match won {
        Won::Aimed(aimed) => Target {
            what: name(aimed, connection),
            from_hands,
            in_reach: reach::within(centre, up, aimed.point),
            loose: None,
            tree: None,
            mass: (aimed.body)
                .and_then(|id| connection.items.get(&id))
                .map(|i| i.mass),
            aimed,
        },
        Won::Loose(l) => Target {
            aimed: Aimed {
                body: None,
                point,
                distance: (point - camera.position).length(),
                seen,
            },
            what: l.name(),
            from_hands,
            in_reach: reach::within(centre, up, point),
            loose: Some(l.id),
            tree: None,
            mass: Some(l.mass),
        },
        Won::Tree(what, id, z) => Target {
            aimed: Aimed {
                body: None,
                point,
                distance: (point - camera.position).length(),
                seen,
            },
            what,
            from_hands,
            in_reach: reach::within(centre, up, point),
            loose: None,
            tree: Some((id, z)),
            mass: None,
        },
    })
}

/// The member `point` (m, world) is on, loose or standing: what a blow there sounds on
/// (its matter, the part about the point, its radius). Loose and tree both resolved; the
/// nearer segment to the point wins.
pub fn struck_member(view: &PlanetView, point: DVec3) -> Option<creeer_net::message::StruckMember> {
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

/// A word for worked matter by what shows on it: a sheet, a drawing if there are lines on it;
/// timber by its grain, else a block.
pub(crate) fn solid_word(
    connection: &creeer_server::Connection,
    id: creeer_net::entity::EntityId,
) -> &'static str {
    let grained = |s: &creeer_sim::solid::SolidBody| {
        s.grain.is_some() && !crate::solid_paint::own_look(&s.material)
    };
    let solid = connection.solids.get(&id);
    if let Some(sheet) = solid.filter(|s| s.is_sheet()) {
        ["drawing", "sheet"][usize::from(sheet.marks.is_empty())]
    } else if solid.is_some_and(|s| !grained(s)) {
        "block"
    } else {
        "worked timber"
    }
}

/// What the solid `id` is called (ADR-0169): a sheet or timber by its word, else by what it is
/// made of and its shape.
pub(crate) fn solid_name(
    connection: &creeer_server::Connection,
    id: creeer_net::entity::EntityId,
) -> String {
    let word = solid_word(connection, id);
    let solid = connection.solids.get(&id);
    let paper = solid.is_some_and(|s| s.material == "paper");
    let (Some(solid), false) = (solid, word == "worked timber" || paper || word == "drawing")
    else {
        return word.to_owned();
    };
    let Some((lo, hi)) = solid.bounds() else {
        return word.to_owned();
    };
    let d = crate::solid_face::densities();
    creeer_sim::items::called::solid(d, &solid.material, (hi - lo).to_array())
}

/// A word for what was aimed at: an item by what the server says it is (G1.6), else by its kind.
pub(crate) fn name(aimed: Aimed, connection: &creeer_server::Connection) -> String {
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
        Some(Kind::Solid(_)) => solid_word(connection, id).into(),
        None => "something".into(),
    }
}

impl PlanetView {
    /// What the crosshair is on at this camera pose and drawn tick: computed once
    /// (`target`) and reused by everyone who asks this frame — the HUD, the sounds, the
    /// swing, the click — instead of re-cast 3+ times a frame. The cache key is the
    /// camera's position and forward with the tick the world was drawn at: either
    /// moving re-aims, and a still frame reuses.
    pub fn aimed_now(&self, camera: &Camera) -> Option<Target> {
        let key = (
            camera.position,
            camera.forward(),
            self.session.connection.drawn_at().to_bits(),
        );
        if let Some((pos, fwd, tick, hit)) = self.aim_cache.borrow().as_ref()
            && (*pos, *fwd, *tick) == key
        {
            return hit.clone();
        }
        // One aim path: the bench camera (when up) aims through the same pass
        // as the walking camera, from its own pose (ADR 00XX).
        let hit = if self.bench.is_active() {
            target_bench(self, camera)
        } else {
            target(self, camera).map(|t| self.within_outline(camera, &t).unwrap_or(t))
        };
        *self.aim_cache.borrow_mut() = Some((key.0, key.1, key.2, hit.clone()));
        hit
    }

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
        if self.holding.takes_g() {
            return;
        }
        if self.carrying() {
            // (Seated in a staked outline, it is let go there.)
            if self.draft.engaged.is_none()
                && (self.holding).begin_placing_load(camera, &self.session.connection)
            {
                return;
            }
            if self.tool_in_hand()
                && (self.holding).begin_placing_tool(camera, &self.session.connection)
            {
                return;
            }
            self.holding.predict_drop();
            self.send(Command::Drop);
            return;
        }
        let Some(target) = self.aimed_now(camera).filter(|t| t.in_reach) else {
            return;
        };
        if let Some(loose) = target.loose {
            let c = &self.session.connection;
            if (self.holding).begin_taking(Of::Lying(loose), target.aimed.point, c) {
                return;
            }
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
        let a = target.aimed;
        // (A tool is taken by its handle: the hand goes there first.)
        if (self.holding).begin_taking(Of::Body(id), a.point, &self.session.connection) {
            return;
        }
        self.holding.predict_grab(Some(id), None);
        let tgt = Target {
            body: a.body,
            at: a.point,
            seen: a.seen,
        };
        self.send(Command::Grab(tgt));
    }
}

#[cfg(test)]
#[path = "planet_aim_tests.rs"]
mod tests;

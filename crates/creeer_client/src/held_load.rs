//! What a character's hands hold, as the animation reaches for it (G2.10, ADR-0036): the
//! thing as drawn (its pose, the box about its shape) and where the server says the hands hold
//! it, in one hand or two (`creeer_net::entity::Carried`).

use crate::animate::grasp::Load;
use crate::holding::{Holding, Intent};
use crate::physics_sandbox::PhysicsSnapshot;
use crate::planet_view::PlanetView;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_net::entity::{Carried, EntityId, Kind, Shape};
use creeer_net::interp::Pose;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The load `carried` drawn at its pose in `poses`, its shape from `kinds` (none if it is not
/// in view, or is no thing to hold).
pub fn load(
    carried: &Carried,
    kinds: &BTreeMap<EntityId, Kind>,
    poses: &BTreeMap<EntityId, Pose>,
) -> Option<Load> {
    let pose = poses.get(&carried.load)?;
    let (centre, half, points, ball) = bounds(kinds.get(&carried.load)?)?;
    Some(Load {
        id: carried.load.0,
        frame: Frame64::new(pose.position, pose.orientation),
        centre,
        half,
        grip: carried.grip,
        one_hand: carried.one_hand,
        points,
        ball,
    })
}

/// The box about a thing's shape in its own frame, its centre and half extents (m), with
/// its hull corners (empty where the box is the shape) and its radius if it is a sphere:
/// the hands go to the real surface (`grasp.rs`), not the box's corners.
fn bounds(kind: &Kind) -> Option<(DVec3, DVec3, Vec<DVec3>, Option<f64>)> {
    let about = |points: &mut dyn Iterator<Item = DVec3>, pad: f64| {
        let (lo, hi) = points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        (lo.cmple(hi).all()).then(|| (0.5 * (lo + hi), 0.5 * (hi - lo) + DVec3::splat(pad)))
    };
    match kind {
        Kind::Body(Shape::Box(half), _) => Some((DVec3::ZERO, *half, Vec::new(), None)),
        Kind::Body(Shape::Sphere(radius), _) => {
            Some((DVec3::ZERO, DVec3::splat(*radius), Vec::new(), Some(*radius)))
        }
        Kind::Body(Shape::Hull(corners), _) => {
            about(&mut corners.iter().copied(), 0.0).map(|(c, h)| (c, h, corners.clone(), None))
        }
        Kind::Tree(part) => {
            about(&mut part.hull.iter().copied(), 0.0).map(|(c, h)| (c, h, part.hull.clone(), None))
        }
        Kind::Solid(sol) => {
            let spec: creeer_sim::solid::codec::SolidSpec =
                creeer_math::codec::Reader::new(&sol.spec).get().ok()?;
            let body = creeer_sim::solid::SolidBody::from_spec(spec);
            let (lo, hi) = body.bounds()?;
            Some((0.5 * (lo + hi), 0.5 * (hi - lo), Vec::new(), None))
        }
        Kind::Structure(frame) => {
            let radius = frame.radii.iter().copied().fold(frame.radius, f64::max);
            about(&mut frame.nodes.iter().copied(), radius)
                .map(|(c, h)| (c, h, Vec::new(), None))
        }
        Kind::Character { .. } | Kind::Segment { .. } => None,
    }
}

impl Holding {
    /// A grab asked for just now: the hands state is predicted from it until the server
    /// confirms (audit F6: pickup was a round trip away, dead clicks and a double-Take
    /// race — the second press re-sent a grab instead of the intended drop).
    pub(crate) fn predict_grab(&self, body: Option<EntityId>, loose: Option<u64>) {
        self.intent.set(Some(Intent::Grab {
            body,
            loose,
            at: Instant::now(),
        }));
    }

    /// A drop asked for just now: predicted until the server confirms the let-go. (The
    /// arms themselves retract on the server's word: the hands are still on the load
    /// until it lets go, and the reach-out blend covers the round trip.)
    pub(crate) fn predict_drop(&self) {
        self.intent.set(Some(Intent::Drop {
            at: Instant::now(),
        }));
    }

    /// The pending intent, if any (read by the drawing patch below).
    pub(crate) fn intent(&self) -> Option<Intent> {
        self.intent.get()
    }

    /// Whether the hands carry, predicted: the intent's until the server's word matches
    /// it, a refusal since it came clears it (the server's word then stands: a refused
    /// grab leaves the thing on the ground, seen at once), and after two seconds in any
    /// case. `server_carrying` is what the server last told (a load in the hands or in
    /// placement carry); `refused_at` is when its last refusal was told.
    pub(crate) fn predicted_carrying(
        &self,
        server_carrying: bool,
        refused_at: Option<Instant>,
    ) -> bool {
        let Some(intent) = self.intent.get() else {
            return server_carrying;
        };
        let (at, grabbed) = match intent {
            Intent::Grab { at, .. } => (at, true),
            Intent::Drop { at } => (at, false),
        };
        let confirmed = grabbed == server_carrying;
        let refused = refused_at.is_some_and(|t| t >= at);
        if confirmed || refused || at.elapsed() > Duration::from_secs(2) {
            self.intent.set(None);
            return server_carrying;
        }
        grabbed
    }
}

/// One hand or two for a thing predicted taken, as the server decides it once steered
/// (`hands.rs`: long (radius ≥ 0.75 m) or heavy (≥ 3 kg) takes both hands).
fn predicted_one_hand(kind: Option<&Kind>) -> bool {
    match kind {
        Some(Kind::Body(shape, matter)) => {
            let radius = match shape {
                Shape::Box(half) => half.length(),
                Shape::Sphere(r) => *r,
                Shape::Hull(pts) => pts.iter().map(|p| p.length()).fold(0.0, f64::max),
            };
            radius < 0.75 && matter.mass < 3.0
        }
        Some(Kind::Solid(sol)) => sol.matter.mass < 3.0,
        _ => false,
    }
}

/// The loose thing `id` as a load its predicted hands reach for, where it lies.
fn loose_load(view: &PlanetView, id: u64) -> Option<Load> {
    let loose = view.loose.as_ref()?;
    let rocks = &view.terrain.planet().geology.rocks;
    let thing = loose
        .things(
            &view.session.connection.taken,
            &view.session.connection.laid,
            rocks,
        )
        .into_iter()
        .find(|t| t.id == id)?;
    Some(Load {
        id: u32::try_from(thing.id).unwrap_or(u32::MAX),
        frame: Frame64::new(thing.centre, thing.turn),
        centre: DVec3::ZERO,
        half: thing.half,
        grip: DVec3::ZERO,
        one_hand: thing.half.length() < 0.75 && thing.mass < 3.0,
        points: Vec::new(),
        ball: None,
    })
}

/// The player's own hands reaching for a thing just grabbed, before the server has told
/// them: at its balance point (where the server's steered grip will hold it), the thing
/// still where it lies — the reach starts at the click and the hands close on the real
/// surface, and when the server's grip arrives the drawn hands slide to it in the load's
/// frame (`animate/holding.rs`), with no pop. A grab the server refuses is cleared by
/// `predicted_carrying` and the hands go back.
pub fn predict_own(view: &PlanetView, out: &mut PhysicsSnapshot) {
    let Some(Intent::Grab { body, loose, .. }) = view.holding.intent() else {
        return;
    };
    let c = &view.session.connection;
    let Some(avatar) = c.welcome.as_ref().map(|w| w.avatar) else {
        return;
    };
    if c.own_carried().is_some() {
        return;
    }
    let load = match (body, loose) {
        (Some(id), _) => {
            let carried = Carried::new(
                id,
                DVec3::ZERO,
                predicted_one_hand(c.kinds.get(&id)),
            );
            load(&carried, &c.kinds, &c.poses())
        }
        (_, Some(id)) => loose_load(view, id),
        _ => None,
    };
    if let Some(load) = load
        && let Some(person) = out.people.iter_mut().find(|p| p.key == avatar.0)
    {
        person.holding = Some(load);
        person.made = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_math::glam::DQuat;
    use creeer_net::entity::Matter;

    #[test]
    fn a_held_box_and_a_pole_are_bounded_by_their_shapes() {
        let matter = Matter {
            mass: 20.0,
            friction: 0.6,
            restitution: 0.1,
            surface: [1e9, 0.3, 0.002],
            predicted: false,
            colour: None,
        };
        let (id, pose) = (
            EntityId(4),
            Pose {
                position: DVec3::new(1.0, 2.0, 3.0),
                orientation: DQuat::from_rotation_y(0.3),
            },
        );
        let poses = BTreeMap::from([(id, pose)]);
        let held = Carried::new(id, DVec3::new(0.0, 0.2, 0.0), false);
        let kinds = BTreeMap::from([(id, Kind::Body(Shape::Box(DVec3::splat(0.2)), matter))]);
        let got = super::load(&held, &kinds, &poses).expect("in view");
        assert_eq!((got.centre, got.half), (DVec3::ZERO, DVec3::splat(0.2)));
        assert_eq!(got.frame.position, pose.position);
        // A pole's hull: off its node, 3 m along x and 12 cm round.
        let corners = vec![DVec3::new(-1.4, -0.06, -0.06), DVec3::new(1.6, 0.06, 0.06)];
        let kinds = BTreeMap::from([(id, Kind::Body(Shape::Hull(corners), matter))]);
        let got = super::load(&held, &kinds, &poses).expect("in view");
        assert!((got.centre - DVec3::new(0.1, 0.0, 0.0)).length() < 1e-12);
        assert!((got.half - DVec3::new(1.5, 0.06, 0.06)).length() < 1e-12);
        // Out of view: nothing to reach for.
        assert!(super::load(&held, &kinds, &BTreeMap::new()).is_none());
    }

    #[test]
    fn a_pickup_is_predicted_until_the_server_confirms_or_refuses_it() {
        let holding = crate::holding::Holding::default();
        assert!(!holding.predicted_carrying(false, None));
        // Grabbed: carrying at once (the reach and the swing click work before the
        // round trip), until the server confirms; a second press in between is a drop.
        holding.predict_grab(Some(EntityId(4)), None);
        assert!(holding.predicted_carrying(false, None));
        holding.predict_drop();
        assert!(!holding.predicted_carrying(true, None));
        // The server's let-go confirms the drop and clears the intent.
        assert!(!holding.predicted_carrying(false, None));
        assert!(holding.intent().is_none());
        // A refusal since the grab clears it: the server's word (not carrying) stands.
        holding.predict_grab(Some(EntityId(4)), None);
        let Intent::Grab { at, .. } = holding.intent().expect("grab") else {
            panic!("a grab");
        };
        assert!(!holding.predicted_carrying(false, Some(at)));
        assert!(holding.intent().is_none());
        // Confirmed by the server carrying: cleared, carrying true on the server's word.
        holding.predict_grab(Some(EntityId(4)), None);
        assert!(holding.predicted_carrying(true, None));
        assert!(holding.intent().is_none());
    }
}

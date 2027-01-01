//! What a character's hands hold, as the animation reaches for it (G2.10, ADR-0036): the
//! thing as drawn (its pose, the box about its shape) and where the server says the hands hold
//! it, in one hand or two (`creeer_net::entity::Carried`).

use crate::animate::grasp::Load;
use crate::holding::{Holding, Intent};
use crate::physics_sandbox::PhysicsSnapshot;
use crate::planet_view::PlanetView;
use creeer_math::Frame64;
use creeer_math::glam::DVec3;
use creeer_net::entity::{Carried, EntityId, Kind, Shape, Steadied};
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
    let (centre, half, points, ball) = bounds(Some(carried.load), kinds.get(&carried.load)?)?;
    Some(Load {
        id: carried.load.0,
        frame: Frame64::new(pose.position, pose.orientation),
        centre,
        half,
        grip: carried.grip,
        one_hand: carried.one_hand,
        points,
        ball,
        sunk: None,
    })
}

/// The body a free hand steadies, held about its middle (as [`load`]), and whether it is held up.
pub fn steadied(
    thing: Steadied,
    kinds: &BTreeMap<EntityId, Kind>,
    poses: &BTreeMap<EntityId, Pose>,
) -> Option<(Load, bool)> {
    let (id, up) = match thing {
        Steadied::Body(id) => (id, false),
        Steadied::Held(id) => (id, true),
        Steadied::Lying(_) => return None, // What lies there: `steady_lying`.
    };
    let load = load(&Carried::new(id, DVec3::ZERO, true), kinds, poses)?;
    let grip = load.centre;
    Some((Load { grip, ..load }, up))
}

/// Shared hull corners (see `shared_points`).
type Points = std::sync::Arc<[DVec3]>;
/// `shared_points`' cache: entity → (corners fingerprint, corners).
type PointsCache = BTreeMap<EntityId, (u64, Points)>;
/// A shape's bounds: centre, half extents (m), shared corners, sphere radius if a ball.
type Bounds = (DVec3, DVec3, Points, Option<f64>);

/// A solid spec's fingerprint (FNV over its bytes, deterministic) and length: its cache key.
fn spec_key(spec: &[u8]) -> (u64, usize) {
    (
        spec.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        }),
        spec.len(),
    )
}

/// Decodes per spec key (tests, per key — a process-wide counter made the decode-once
/// assertion flaky against parallel tests, review finding 6).
static SOLID_DECODERS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<(u64, usize), u64>>> =
    std::sync::OnceLock::new();

/// How often `key`'s spec was actually decoded for bounds (tests).
#[cfg(test)]
fn solid_bounds_decodes(key: (u64, usize)) -> u64 {
    SOLID_DECODERS
        .get_or_init(|| std::sync::Mutex::new(BTreeMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .copied()
        .unwrap_or(0)
}

/// A solid's bounds by spec fingerprint: decoding a spec replays every cut that made the
/// shape, and the bounds are asked per frame for a carried solid — so each distinct spec
/// is decoded once and kept (bounded, like `shared_points`' cache).
fn solid_bounds(spec: &[u8]) -> Option<(DVec3, DVec3)> {
    use std::sync::{Mutex, OnceLock};
    type SolidCache = BTreeMap<(u64, usize), Option<(DVec3, DVec3)>>;
    static CACHE: OnceLock<Mutex<SolidCache>> = OnceLock::new();
    let key = spec_key(spec);
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    {
        let cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(bounds) = cache.get(&key) {
            return *bounds;
        }
    }
    {
        let mut decoders = SOLID_DECODERS
            .get_or_init(|| Mutex::new(BTreeMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if decoders.len() > 512 {
            decoders.clear();
        }
        *decoders.entry(key).or_insert(0) += 1;
    }
    let decoded = (|| {
        let spec: creeer_sim::solid::codec::SolidSpec =
            creeer_math::codec::Reader::new(spec).get().ok()?;
        let body = creeer_sim::solid::SolidBody::from_spec(spec);
        let (lo, hi) = body.bounds()?;
        Some((0.5 * (lo + hi), 0.5 * (hi - lo)))
    })();
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() > 512 {
        cache.clear();
    }
    cache.insert(key, decoded);
    decoded
}

/// A hull's corners shared, built once per entity/shape: the snapshot path runs every
/// frame, and copying a hull's corners into each frame's load allocated per frame
/// (review minor 8). Keyed by entity and a fingerprint of the corners (FNV over their
/// bits, deterministic): a changed hull (a new cut) fingerprints differently and rebuilds.
fn shared_points(id: EntityId, corners: &[DVec3]) -> Points {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<PointsCache>> = OnceLock::new();
    let mut fp: u64 = 0xcbf2_9ce4_8422_2325;
    for p in corners {
        for v in [p.x, p.y, p.z] {
            fp = (fp ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fp ^= corners.len() as u64;
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((seen, arc)) = cache.get(&id)
        && *seen == fp
    {
        return arc.clone();
    }
    if cache.len() > 512 {
        cache.clear();
    }
    let arc: Points = corners.into();
    cache.insert(id, (fp, arc.clone()));
    arc
}

/// The box about a thing's shape in its own frame, its centre and half extents (m), with
/// its hull corners (empty where the box is the shape) and its radius if it is a sphere:
/// the hands go to the real surface (`grasp.rs`), not the box's corners.
pub(crate) fn bounds(id: Option<EntityId>, kind: &Kind) -> Option<Bounds> {
    let empty = std::sync::Arc::default();
    let about = |points: &mut dyn Iterator<Item = DVec3>, pad: f64| {
        let (lo, hi) = points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        (lo.cmple(hi).all()).then(|| (0.5 * (lo + hi), 0.5 * (hi - lo) + DVec3::splat(pad)))
    };
    match kind {
        Kind::Body(Shape::Box(half), _) => Some((DVec3::ZERO, *half, empty, None)),
        Kind::Body(Shape::Sphere(radius), _) => {
            Some((DVec3::ZERO, DVec3::splat(*radius), empty, Some(*radius)))
        }
        Kind::Body(Shape::Hull(corners), _) => {
            about(&mut corners.iter().copied(), 0.0).map(|(c, h)| {
                let points =
                    id.map_or_else(std::sync::Arc::default, |id| shared_points(id, corners));
                (c, h, points, None)
            })
        }
        Kind::Solid(sol) => {
            let (centre, half) = solid_bounds(&sol.spec)?;
            Some((centre, half, empty, None))
        }
        Kind::Structure(frame) => {
            let radius = frame.radii.iter().copied().fold(frame.radius, f64::max);
            about(&mut frame.nodes.iter().copied(), radius)
                .map(|(c, h)| (c, h, empty.clone(), None))
        }
        Kind::Character { .. } | Kind::Segment { .. } => None,
    }
}

/// A thing's guide shape for the staked-outline jig (`draft_snap::snap_hold`): its box
/// centre in its own frame, its full half extents (m), its long axis (unit, in its frame)
/// and its length along it (m), from the box about its shape (a body's or a solid's). The
/// cross-section halves ride along: a jig seat for one section must refuse a part whose
/// section cannot seat in it, however well aligned its length is.
pub fn guide_shape(kind: &Kind) -> Option<(DVec3, DVec3, DVec3, f64)> {
    let (centre, half, _, _) = bounds(None, kind)?;
    let axis = [0, 1, 2]
        .into_iter()
        .max_by(|&a, &b| half.to_array()[a].total_cmp(&half.to_array()[b]))?;
    Some((centre, half, DVec3::AXES[axis], 2.0 * half.to_array()[axis]))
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
        self.intent.set(Some(Intent::Drop { at: Instant::now() }));
    }

    /// The pending intent if it is still live: cleared (and gone) once the server's word
    /// matches it, a refusal since it came arrived (the server's word then stands), or
    /// two seconds passed unconfirmed in any case.
    pub(crate) fn live_intent(
        &self,
        server_carrying: bool,
        refused_at: Option<Instant>,
    ) -> Option<Intent> {
        let intent = self.intent.get()?;
        let (at, grabbed) = match intent {
            Intent::Grab { at, .. } => (at, true),
            Intent::Drop { at } => (at, false),
        };
        let confirmed = grabbed == server_carrying;
        let refused = refused_at.is_some_and(|t| t >= at);
        if confirmed || refused || at.elapsed() > Duration::from_secs(2) {
            self.intent.set(None);
            return None;
        }
        Some(intent)
    }

    /// Whether the hands carry, predicted: the intent's until the server's word matches
    /// it, a refusal since it came clears it (the server's word then stands: a refused
    /// grab leaves the thing on the ground, seen at once), and after two seconds in any
    /// case. `server_carrying` is what the server last told (a load in the hands);
    /// `refused_at` is when its last refusal was told.
    pub(crate) fn predicted_carrying(
        &self,
        server_carrying: bool,
        refused_at: Option<Instant>,
    ) -> bool {
        match self.live_intent(server_carrying, refused_at) {
            Some(Intent::Grab { .. }) => true,
            Some(Intent::Drop { .. }) => false,
            None => server_carrying,
        }
    }
}

/// One hand or two for a thing predicted taken: the shared rule
/// (`creeer_sim::carry::two_hands`, the server's own in `hands.rs`), with this side's
/// faithful bounding radius. A replicated hull's corners are already about its
/// centroid (physics hulls are centred on their centroid, `hull.rs`, and the body
/// node sits there), so the radius is the farthest corner from the frame origin —
/// the server's own `bounding_radius`, not the box centre (review minor 5).
fn predicted_one_hand(kind: Option<&Kind>) -> bool {
    let (radius, mass) = match kind {
        Some(Kind::Body(shape, matter)) => {
            let radius = match shape {
                Shape::Box(half) => half.length(),
                Shape::Sphere(r) => *r,
                Shape::Hull(pts) => pts.iter().map(|p| p.length()).fold(0.0, f64::max),
            };
            (radius, matter.mass)
        }
        Some(Kind::Solid(sol)) => {
            // Its box about its centre: the bounding sphere of its bounds.
            match bounds(None, kind.expect("a solid")) {
                Some((_, half, _, _)) => (half.length(), sol.matter.mass),
                None => return false,
            }
        }
        _ => return false,
    };
    !creeer_sim::carry::two_hands(radius, mass)
}

/// The loose thing `id` as a load its predicted hands reach for, where it lies.
pub(crate) fn loose_load(view: &PlanetView, id: u64) -> Option<Load> {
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
        one_hand: !creeer_sim::carry::two_hands(thing.half.length(), thing.mass),
        points: std::sync::Arc::default(),
        ball: None,
        sunk: None,
    })
}

/// The people's free hands on their way to what lies there and is about to be struck: the
/// ellipsoid it is drawn as.
pub fn steady_lying(view: &PlanetView, out: &mut PhysicsSnapshot) {
    for person in &mut out.people {
        let told = view.session.connection.kinds.get(&EntityId(person.key));
        let Some(Kind::Character {
            carries: Some(carried),
            ..
        }) = told
        else {
            continue;
        };
        let Some(Steadied::Lying(id)) = carried.steadies else {
            continue;
        };
        let lies = loose_load(view, id).map(|load| Load {
            points: (0..48)
                .map(|k| {
                    let y = 1.0 - 2.0 * (f64::from(k) + 0.5) / 48.0;
                    let (s, c) = creeer_math::det::sin_cos(2.399_963 * f64::from(k));
                    let flat = (1.0 - y * y).sqrt();
                    load.half * DVec3::new(c * flat, y, s * flat)
                })
                .collect(),
            one_hand: true,
            ..load
        });
        person.steadying = lies.map(|load| (load, false));
    }
}

/// The player's own hands reaching for a thing just grabbed, before the server has told
/// them: at its balance point (where the server's steered grip will hold it), the thing
/// still where it lies — the reach starts at the click and the hands close on the real
/// surface, and when the server's grip arrives the drawn hands slide to it in the load's
/// frame (`animate/holding.rs`), with no pop. A grab the server refuses is cleared by
/// `live_intent` and the hands go back.
pub fn predict_own(view: &PlanetView, out: &mut PhysicsSnapshot) {
    let c = &view.session.connection;
    // Reconciled first (review minor 3): a refused grab or a timed-out intent stops
    // the predicted reach at once — the hands go back, not reaching indefinitely
    // until the next click happens to query the state.
    let refused = c.refused.as_ref().map(|(_, t)| *t);
    let Some(Intent::Grab { body, loose, .. }) =
        view.holding.live_intent(c.own_carried().is_some(), refused)
    else {
        return;
    };
    let Some(avatar) = c.welcome.as_ref().map(|w| w.avatar) else {
        return;
    };
    if c.own_carried().is_some() {
        return;
    }
    let load = match (body, loose) {
        (Some(id), _) => {
            let carried = Carried::new(id, DVec3::ZERO, predicted_one_hand(c.kinds.get(&id)));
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
#[path = "held_load_tests.rs"]
mod tests;

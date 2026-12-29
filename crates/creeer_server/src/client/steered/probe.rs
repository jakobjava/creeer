//! The load's replicated shape as the client prediction needs it (W3-13): its collision
//! shapes, to ask the prediction world what they touch, and its turn limit from its own
//! inertia tensor.

use super::super::Connection;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::Kind;
use creeer_physics::world::shape::Shape as PhysShape;
use creeer_sim::carry;
use std::sync::Arc;

/// What the prediction needs of the load's replicated shape: its collision shapes (to ask the
/// prediction world what they touch) and the turn's angular acceleration limit (rad/s²) from
/// the shape's own inertia tensor. A shape whose tensor is not replicated (a tree part carries
/// no mass) keeps the old flat limit.
const FALLBACK_ALPHA: f64 = 60.0;
#[derive(Clone, Debug)]
pub(super) struct Probe {
    pub(super) shapes: Vec<PhysShape>,
    pub(super) alpha: f64,
}

impl Default for Probe {
    fn default() -> Self {
        Self {
            shapes: Vec::new(),
            alpha: FALLBACK_ALPHA,
        }
    }
}

/// The probe for `kind` carried in `one_hand`: shapes and tensor from the replication itself
/// (a body's shape and mass, a solid's cells), never a guess from its size.
pub(super) fn probe_for(kind: Option<&Kind>, one_hand: bool) -> Probe {
    use creeer_net::entity::Shape as NetShape;
    let alpha = |radius: f64, largest: Option<f64>| match largest {
        Some(largest) => carry::steered_alpha(carry::steered_torque(one_hand, radius), largest),
        None => FALLBACK_ALPHA,
    };
    match kind {
        Some(Kind::Body(shape, matter)) => {
            let mass = matter.mass.max(0.05);
            let phys = match shape {
                NetShape::Box(half) => Some(PhysShape::Box { half: *half }),
                NetShape::Sphere(radius) => Some(PhysShape::Sphere { radius: *radius }),
                NetShape::Hull(corners) => creeer_physics::world::hull::Hull::new(corners)
                    .ok()
                    .map(|(h, _)| PhysShape::Hull(Arc::new(h))),
            };
            let Some(phys) = phys else {
                return Probe::default();
            };
            let inertia = phys.inertia(mass);
            let largest = [inertia.x_axis.x, inertia.y_axis.y, inertia.z_axis.z]
                .into_iter()
                .fold(0.0, f64::max);
            let radius = phys.bounding_radius();
            Probe {
                alpha: alpha(radius, (largest > 0.0).then_some(largest)),
                shapes: vec![phys],
            }
        }
        Some(Kind::Solid(sol)) => {
            let Ok(spec) = creeer_math::codec::Reader::new(&sol.spec).get() else {
                return Probe::default();
            };
            let body = creeer_sim::solid::SolidBody::from_spec(spec);
            let (_, centroid, tensor) = body.mass_properties();
            let largest = [tensor.x_axis.x, tensor.y_axis.y, tensor.z_axis.z]
                .into_iter()
                .fold(0.0, f64::max);
            let shapes: Vec<PhysShape> = body
                .physics_hulls(centroid)
                .into_iter()
                .map(|h| PhysShape::Hull(Arc::new(h)))
                .collect();
            let radius = shapes
                .iter()
                .map(PhysShape::bounding_radius)
                .fold(0.05, f64::max);
            Probe {
                alpha: alpha(radius, (largest > 0.0).then_some(largest)),
                shapes,
            }
        }
        _ => Probe::default(),
    }
}

/// What it is raised over faces up at least so much (the cosine): it is not lifted off a wall.
const FACES_UP: f64 = 0.3;
/// How nearly the height is told (m).
const NEAR: f64 = 0.004;

impl Connection {
    /// How much farther `up`, at `most`, `shapes` at `at`, turned `turn`, have to be to be `over`
    /// (m) what the prediction world has under it: the ground and all that is built, by their own
    /// shapes. Looked for from above, where it is clear: from inside a rail the way out is now up
    /// and now sideways.
    /// Nothing, if it is not clear there either (beside a wall).
    pub(in crate::client) fn rises(
        &self,
        (shapes, at, turn): (&[PhysShape], DVec3, DQuat),
        up: DVec3,
        (over, most): (f64, f64),
    ) -> f64 {
        let Some(p) = &self.predicted else { return 0.0 };
        let clear = |risen: f64| {
            let probes = super::probes_of(shapes, at + up * risen, turn);
            (p.touching(&probes, over).iter())
                .all(|t| t.gap >= 0.0 && (t.normal.dot(up) < FACES_UP || t.gap > over - NEAR))
        };
        if most <= 0.0 || clear(0.0) || !clear(most) {
            return 0.0;
        }
        let (mut low, mut high) = (0.0, most);
        while high - low > NEAR {
            let middle = 0.5 * (low + high);
            if clear(middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        high
    }
}

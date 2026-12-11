//! The load's replicated shape as the client prediction needs it (W3-13): its collision
//! shapes, to ask the prediction world what they touch, and its turn limit from its own
//! inertia tensor.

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
        Some(Kind::Tree(part)) => {
            let shapes = creeer_physics::world::hull::Hull::new(&part.hull)
                .ok()
                .map(|(h, _)| vec![PhysShape::Hull(Arc::new(h))])
                .unwrap_or_default();
            Probe {
                shapes,
                ..Probe::default()
            }
        }
        _ => Probe::default(),
    }
}

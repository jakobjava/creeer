//! Building a solid's physics body and wire bytes (split from `solids.rs` for the 400-line rule).

use super::*;
use creeer_math::codec::Writer;
use creeer_physics::world::shape::Shape;
use creeer_sim::items::kit::Densities;

/// Builds a physics [`Body`] for `solid` at world pose `(pos, turn)` with compound hulls capped
/// strictly to [`creeer_sim::solid::MAX_PHYSICS_HULLS`]. Its surface friction and
/// restitution are its material's self pair and law values from pack data
/// (`densities`), falling back to the kernel's untagged values only without data.
pub(in crate::world) fn body_for_solid(
    solid: &SolidBody,
    pos: DVec3,
    turn: DQuat,
    densities: Option<&Densities>,
) -> Option<Body> {
    let (mass, centroid, inertia) = solid.mass_properties();
    if mass <= 1e-4 || !mass.is_finite() {
        return None;
    }
    let hulls = solid.physics_hulls(centroid);
    let mut iter = hulls.into_iter();
    let first = iter.next()?;
    let mut body = Body::rigid_with(Shape::Hull(Arc::new(first)), mass, inertia, pos, DT);
    for hull in iter {
        body.shapes.push((0, Shape::Hull(Arc::new(hull))));
    }
    body.structure.orientation[0] = turn;
    if let Some(d) = densities {
        d.tag(&mut body, &solid.material);
    }
    body.solver.reset_history(&body.structure);
    Some(body)
}

/// Encodes `solid.spec()` into compact deterministic bytes for network replication.
pub(in crate::world) fn encode_solid(solid: &SolidBody) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(&solid.spec());
    w.finish()
}

/// Encodes one `SolidCut` change message (rule e).
pub(in crate::world) fn encode_cut(cut: &SolidCut) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(cut);
    w.finish()
}

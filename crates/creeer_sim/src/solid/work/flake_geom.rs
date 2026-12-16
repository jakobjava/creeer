//! Brittle-chip (flake) geometry for a grainless solid (00XX): the flake's shape
//! and extent come from the material's law fields. The process constants stay here:
//! `CRACK_SHARE` (energy bookkeeping), the swept-box cap at a third of the volume.

use super::calibration::CRACK_SHARE;
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Thickness (kerf), plane normal and half-span of one flaked chip.
pub(super) fn flake_plane(
    solid: &crate::solid::SolidBody,
    law: &MatterLaw,
    energy_j: f64,
    edge: DVec3,
    into: DVec3,
    across_edge: DVec3,
) -> (f64, DVec3, f64) {
    // Flake length: crack area A = CRACK_SHARE·E/G_c over two L×aspect·L faces
    // gives L = √(A/(2·aspect)); capped by the solid (extent share, edge span, ⅓ vol).
    let mut flake =
        (CRACK_SHARE * energy_j / law.g_split.max(1.0) / (2.0 * law.flake_aspect)).sqrt();
    let vol = solid.volume();
    let ext = solid.bounds().map_or(DVec3::splat(0.2), |(lo, hi)| hi - lo);
    let edge_span = ext.x * edge.x.abs() + ext.y * edge.y.abs() + ext.z * edge.z.abs();
    let cap = law.flake_extent_cap * ext.max_element();
    flake = flake.min(cap).min(edge_span.max(0.0));
    let swept = flake * flake * (law.flake_thick_share * flake);
    if swept > vol / 3.0 && swept > 0.0 {
        flake *= det::cbrt((vol / 3.0) / swept);
    }
    let thick = law.flake_thick_share * flake;
    let plane_n = (into + across_edge * law.flake_plane_tilt).normalize();
    (thick, plane_n, law.flake_patch_factor * flake * 0.5)
}

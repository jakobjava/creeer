//! Deterministic shared tree lean and variant choice (ADR-0046 addendum 2026-12-10).
//!
//! The curved trunk itself is the skeleton's (`skeleton.rs`): this module keeps only the
//! per-tree lean rotation (shared by the instanced mesh, the load law's `gravity_tilt` and
//! the aim) and the variant/archetype choice. The old `world_spine`/`bow_max` bow formulas
//! are deleted: a tree's bow is its skeleton centreline's, read by every system alike.

use super::Species;
use creeer_math::glam::{DQuat, DVec2, DVec3};

/// Deterministic signed hash in `[-1, 1]` from a seed.
pub fn hash_signed(seed: u64) -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    #[allow(clippy::cast_precision_loss)]
    let u = (x & 0xFFFF) as f64 / 65535.0;
    u * 2.0 - 1.0
}

/// Variant index (`0..6`: 3 girth bands × 2 archetypes) for a standing tree.
pub fn variant_of(species: &Species, dbh: f64, seed: u64) -> u8 {
    let span = (species.dbh.1 - species.dbh.0).max(0.05);
    let girth_u = ((dbh - species.dbh.0) / span).clamp(0.0, 1.0);
    let band: u8 = if girth_u < 0.30 {
        0
    } else if girth_u < 0.68 {
        1
    } else {
        2
    };
    let arch = (seed & 1) as u8;
    band * 2 + arch
}

/// Organic per-tree lean rotation in mesh Y-up frame (`up_the_stem(t.turn) * lean`).
pub fn mesh_lean(seed: u64, trunk_curve: f64) -> DQuat {
    let lean_scale = (0.45 + trunk_curve * 28.0).min(1.45);
    let lean_x = hash_signed(seed ^ 0x11) * 0.044 * lean_scale;
    let lean_z = hash_signed(seed ^ 0x29) * 0.044 * lean_scale;
    DQuat::from_rotation_x(lean_x) * DQuat::from_rotation_z(lean_z)
}

/// Mesh-frame orientation (`+Y` along leaned trunk) from standing tree frame (`+Z` up).
pub fn mesh_turn(stem_turn: DQuat, seed: u64, trunk_curve: f64) -> DQuat {
    let up_y = stem_turn * DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
    up_y * mesh_lean(seed, trunk_curve)
}

/// Tree-frame orientation (`+Z` along leaned trunk) matching [`mesh_turn`]'s exact lean.
pub fn leaned_stem_turn(stem_turn: DQuat, seed: u64, trunk_curve: f64) -> DQuat {
    mesh_turn(stem_turn, seed, trunk_curve) * DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2)
}

/// How far (m per m up the stem) the line of gravity through a point above a section meets
/// that section's plane, in stem-local `(x, y)` coordinates: the lean's share of an eccentric
/// load. A stem leaning toward +x carries its crown's weight ahead of its base by this slope
/// times the height between the crown's centre and the section, which is what tips a notched
/// stem over (ADR-0047). Gravity is −z in the tree frame (the stem's `turn` puts +z along the
/// plumb line); this turns it into the leaned stem frame by the exact lean rotation.
pub fn gravity_tilt(seed: u64, trunk_curve: f64) -> DVec2 {
    let to_standing = DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2)
        * mesh_lean(seed, trunk_curve)
        * DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let g = to_standing.conjugate() * DVec3::NEG_Z;
    DVec2::new(-g.x / g.z, -g.y / g.z)
}

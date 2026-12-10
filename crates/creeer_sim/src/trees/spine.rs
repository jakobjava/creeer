//! Deterministic shared tree lean and curved trunk spine (ADR-0046).
//!
//! Shared by GPU-instanced standing trees (`creeer_render`), client crosshair raycasting
//! (`creeer_client::tree_view`), and server collision / Option B solid-trunk promotion so
//! every system agrees on the exact curved trunk position in world space (zero visual pop).

use super::Species;
use creeer_math::det;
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

/// The trunk centreline's bow at mid-height (m), in stem-local `(x, y)` coordinates: the same
/// bow [`world_spine`] draws, `sin(π·z/H)` of it at height `z`. Its mass above a cut bears
/// ahead of (or behind) the section by the average of this over the wood above.
pub fn bow_max(seed: u64, trunk_curve: f64, height: f64) -> DVec2 {
    let amp = (trunk_curve * height * 0.85).min(0.45);
    let bow_ang = hash_signed(seed ^ 0x73) * std::f64::consts::PI;
    let (bs, bc) = det::sin_cos(bow_ang);
    let dir = DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2) * DVec3::new(bc, 0.0, -bs);
    dir.truncate() * amp
}

/// World-space trunk spine point at height `z` (m) along the leaned, curved tree stem.
pub fn world_spine(
    base: DVec3,
    stem_turn: DQuat,
    species: &Species,
    dbh: f64,
    seed: u64,
    z: f64,
) -> DVec3 {
    let h = species.height_at(dbh).max(1.5);
    let u = (z / h).clamp(0.0, 1.0);
    // Subtle deterministic bow matching the rendered species curve scale.
    let bow_amp = (species.form.trunk_curve * h * 0.85).min(0.45);
    let bow_ang = hash_signed(seed ^ 0x73) * std::f64::consts::PI;
    let (bs, bc) = det::sin_cos(bow_ang);
    let bow = det::sin(u * std::f64::consts::PI) * bow_amp;
    let local_y_up = DVec3::new(bc * bow, z, -bs * bow);
    base + mesh_turn(stem_turn, seed, species.form.trunk_curve) * local_y_up
}

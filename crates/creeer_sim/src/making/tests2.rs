//! Making by hand (continued from tests.rs): the edge a worked face leaves.

use super::*;

/// One 20 J chip blow on a lump of `mat`, through the shared contact
/// path (the server's chip, at sim level): the solid after, and the
/// material's grain (m) as the server resolves it (law, else geology).
fn chipped(mat: &str) -> (crate::solid::SolidBody, f64) {
    use crate::items::kit::Densities;
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    let densities = Densities::from_data(&creeer_data::Data::base()).unwrap();
    let law = densities.law(mat).unwrap();
    let grain = law
        .grain_size
        .unwrap_or_else(|| densities.breaks(mat).map_or(0.0, |b| b.grain));
    let mut solid = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.06),
            surface: FaceSurface::Natural,
        },
        mat,
        densities.of(mat).unwrap(),
        None,
    );
    let hit = solid
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .unwrap();
    crate::solid::work::apply_contact(
        &mut solid,
        &law,
        hit,
        &crate::solid::work::Contact {
            profile: crate::items::ContactProfile::Blunt { tip_radius: 0.015 },
            hardness_pa: 12.0e9,
            friction: 0.5,
            aim_dir: DVec3::NEG_X,
            edge_dir: DVec3::Y,
            energy_j: 20.0,
            impulse_n_s: 0.0,
        },
    )
    .unwrap();
    (solid, grain)
}

#[test]
fn a_worked_face_leaves_a_core_edge_and_thin_stone_a_flake_edge() {
    use crate::solid::{FaceSurface, SolidBase, SolidBody};
    // Chert after a chip: the steep core edge where the flake came off,
    // its radius half the grain (5 µm at chert's 10 µm grains).
    let (core, grain) = chipped("chert");
    let edge = edge_of(&core, grain).expect("the core's edge");
    assert!((edge.angle - CORE_ANGLE).abs() < 1e-12, "{}", edge.angle);
    assert!(
        (edge.radius - 5e-6).abs() < 1e-12,
        "half a grain: {}",
        edge.radius
    );
    assert!(
        edge.length > 0.0 && edge.length < 0.4,
        "patched edge {}",
        edge.length
    );
    // The same blow on granite: grains too coarse for the margin — the
    // face crumbled, no edge (the server lays that chip as grit).
    let (rock, grain) = chipped("granite");
    assert!(
        edge_of(&rock, grain).is_none(),
        "crumbled granite holds no edge"
    );
    // A thin stone carries the keen flake margin along its length.
    let flake = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::new(0.025, 0.020, 0.005),
            surface: FaceSurface::Natural,
        },
        "chert",
        2580.0,
        None,
    );
    let edge = edge_of(&flake, 1e-5).expect("the flake's edge");
    assert!((edge.angle - FLAKE_ANGLE).abs() < 1e-12, "{}", edge.angle);
    assert!(
        (edge.length - 0.05).abs() < 1e-12,
        "its length {}",
        edge.length
    );
    // A virgin chunky stone has no edge yet.
    let virgin = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.06),
            surface: FaceSurface::Natural,
        },
        "chert",
        2580.0,
        None,
    );
    assert!(edge_of(&virgin, 1e-5).is_none());
    // The piece form of a solid carries the same mass and edge.
    let piece = piece_of(&flake, 1e-5);
    assert!((piece.mass() - flake.mass()).abs() < 1e-12 * flake.mass());
    assert!(piece.edge.is_some_and(|e| e.angle == FLAKE_ANGLE));
}

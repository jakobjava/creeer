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

/// T01 (bind friction pair): the same haft, head, binding and strength, lashed
/// (no wedged term), hold in direct proportion to the friction parameter.
fn bind_parts() -> (Piece, Piece, Piece) {
    let haft = Piece::solid(
        "spruce_green",
        800.0,
        Form::Rod {
            radius: 0.015,
            length: 0.6,
        },
    );
    let head = Piece::solid(
        "chert",
        2580.0,
        Form::Lump {
            size: DVec3::new(0.12, 0.08, 0.05),
        },
    );
    let binding = Piece::solid(
        "spruce_bast",
        600.0,
        Form::Block {
            size: DVec3::new(0.9, 0.02, BARK),
        },
    );
    (haft, head, binding)
}

#[test]
fn bind_hold_follows_the_friction_parameter() {
    let (haft, head, binding) = bind_parts();
    let lo = bind_split(
        haft.clone(),
        head.clone(),
        binding.clone(),
        20e6,
        None,
        0.4,
    )
    .expect("binds");
    let hi = bind_split(haft.clone(), head.clone(), binding.clone(), 20e6, None, 0.8)
        .expect("binds");
    // With no wedged term the hold is the lashed term alone, linear in friction.
    assert_eq!(hi.hold, 2.0 * lo.hold, "{} vs {}", hi.hold, lo.hold);
    let plain = bind(haft, head, binding, 20e6, 0.4).expect("binds");
    assert_eq!(plain.hold, lo.hold);
}

/// T01 pack sensitivity, through `Densities` (the seam the server bind sites
/// resolve through): the shipped pack states every bast-on-wood pair at 0.4
/// explicitly, and the law2 invented pack restating the pair at 0.8 doubles
/// the hold a hand binding gets.
#[test]
fn bind_hold_follows_the_packs_friction_pair() {
    use crate::items::kit::Densities;
    use creeer_data::Data;
    use creeer_materials::FrictionTable;
    use std::path::Path;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shipped = Densities::from_data(&Data::base()).unwrap();
    let table = FrictionTable::from_data(&Data::base()).unwrap();
    assert_eq!(table.pair("spruce_bast", "spruce_green"), Some(0.4));
    for bast in ["spruce_bast", "pine_bast", "birch_bast", "oak_bast"] {
        for wood in [
            "spruce_c24",
            "spruce_green",
            "pine_green",
            "birch_green",
            "oak_green",
        ] {
            assert_eq!(table.pair(bast, wood), Some(0.4), "{bast} on {wood}");
        }
    }
    let data = Data::open(&root.join("data"), &[root.join("tests/packs/law2")]).unwrap();
    let invented = Densities::from_data(&data).unwrap();
    assert_eq!(invented.friction("spruce_bast", "spruce_green"), Some(0.8));
    // A pair with no self row resolves to nothing: the server bind sites turn
    // that into an error naming both materials, never a silent default.
    assert!(shipped.friction("spruce_bast", "no_such_wood").is_none());
    let (haft, head, binding) = bind_parts();
    let mu = shipped.friction("spruce_bast", "spruce_green").unwrap();
    let base = bind(haft.clone(), head.clone(), binding.clone(), 20e6, mu).unwrap();
    let mu = invented.friction("spruce_bast", "spruce_green").unwrap();
    let doubled = bind(haft, head, binding, 20e6, mu).unwrap();
    assert_eq!(doubled.hold, 2.0 * base.hold, "{} vs {}", doubled.hold, base.hold);
}

/// T01 boundary guard: a non-finite or negative friction parameter is refused
/// naming the value; zero is lawful (a frictionless lashing holds nothing by
/// friction, though a wedged head can still be held by its split walls).
#[test]
fn bind_rejects_a_nonfinite_or_negative_friction() {
    let (haft, head, binding) = bind_parts();
    for bad in [f64::NAN, -0.1] {
        let err = bind_split(
            haft.clone(),
            head.clone(),
            binding.clone(),
            20e6,
            None,
            bad,
        )
        .unwrap_err();
        assert!(err.contains(&bad.to_string()), "{err} names {bad}");
    }
    let err = bind(haft.clone(), head.clone(), binding.clone(), 20e6, -0.1).unwrap_err();
    assert!(err.contains("-0.1"), "{err}");
    let free = bind_split(haft, head, binding, 20e6, None, 0.0).expect("zero binds");
    assert_eq!(free.hold, 0.0);
}

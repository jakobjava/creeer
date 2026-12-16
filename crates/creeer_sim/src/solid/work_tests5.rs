//! Species peel sizing (g3-peel-species, ADR-0046 addendum): a tangential
//! pass takes the bark the species actually has — the hit material law's
//! `bark_thickness` (spruce 8 mm, oak 20 mm), no deeper — wedge edge or
//! blunt spud face; square blunt only bruises. No law bark, no peel.
//! (Energy metering + directionless guard: `work_tests6`.)

use super::*;
use crate::items::{ContactProfile, Edge};
use crate::solid::{FaceSurface, SolidBase, SolidHit, StemRing};
use creeer_math::glam::DVec3;

use crate::items::kit::Densities;
use creeer_materials::MatterLaw;

/// The shipped densities, once (laws and pairs come from pack data).
fn base() -> &'static Densities {
    static BASE: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    BASE.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("base pack"))
}

fn wood_law(id: &str) -> MatterLaw {
    base().law(id).expect("shipped wood law")
}

/// A Ø300 mm bark-on stem of `material`, grain along +Z (as `work_tests2`).
fn stem(material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.15,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.15,
                },
            ],
            sides: 12,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        material,
        density,
        Some(DVec3::Z),
    )
}

fn side_hit(log: &SolidBody) -> SolidHit {
    log.raycast(DVec3::new(0.6, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit")
}

/// One contact through the shared entry point, on a clone.
fn contact_cut(
    solid: &SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    aim: DVec3,
    edge: DVec3,
    tool: Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact(
        &mut solid.clone(),
        law,
        hit,
        &Contact {
            aim_dir: aim,
            edge_dir: edge,
            ..tool
        },
    )
}

/// A bark spud's working face from the packs (`bark_spud`: blunt face, tip
/// radius 20 mm) on `wood`, at `energy` J.
fn spud(wood: &str, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.02 },
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

/// Catalogue steel axe contact on `wood` (as `work_tests`'s `steel`).
fn steel(wood: &str, energy: f64) -> Contact {
    Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1.0e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: energy,
        friction: base().friction("steel_s235", wood).expect("steel pair"),
    }
}

/// Tangential travel on the side hit: mostly along the grain (+Z), banking
/// 0.2 into the surface, so `|aim · normal| ≈ 0.2` — shear-dominated,
/// well past the equal-work boundary where excess tangential work peels.
fn tangential() -> DVec3 {
    DVec3::new(-0.2, 0.0, 0.98).normalize()
}

fn peel_depth(plan: &WorkOutcome) -> f64 {
    match plan.cut {
        SolidCut::Peel { depth, .. } => depth,
        _ => panic!("expected a peel cut, got {:?}", plan.cut),
    }
}

#[test]
fn a_spud_pass_removes_bark_to_the_species_thickness_and_no_deeper() {
    // One tangential blunt pass per species: the cut's depth is that
    // species' bark thickness from its law (spruce 8 mm, oak 20 mm), the
    // oak pass takes roughly 20/8 of the spruce pass's volume over the
    // same patch, and a second identical pass takes nothing more — the
    // bark is gone and the blunt face cannot bite the wood under it.
    let mut volumes = Vec::new();
    for (id, density, expect_m) in [("spruce_green", 800.0, 0.008), ("oak_green", 1000.0, 0.020)] {
        let law = wood_law(id);
        assert_eq!(
            law.bark_thickness,
            Some(expect_m),
            "{id} bark thickness in the packs"
        );
        let log = stem(id, density);
        let hit = side_hit(&log);
        assert_eq!(hit.surface, FaceSurface::Bark, "{id} side is bark");
        let plan = contact_cut(&log, &law, hit, tangential(), DVec3::Y, spud(id, 50.0))
            .expect("a tangential spud pass must peel");
        assert!(matches!(plan.cut, SolidCut::Peel { .. }), "{id}");
        let depth = peel_depth(&plan);
        assert!(
            (depth - expect_m).abs() <= 1e-12,
            "{id}: peel depth {depth} m, species bark {expect_m} m"
        );
        assert!(plan.removed_m3 > 0.0, "{id}: the pass must move matter");
        volumes.push(plan.removed_m3);
        // No deeper: after the pass the patch's new face is cut wood, so
        // the same blunt pass there only bruises now.
        let mut grown = log.clone();
        grown.apply(plan.cut);
        let hit2 = side_hit(&grown);
        assert!(
            contact_cut(&grown, &law, hit2, tangential(), DVec3::Y, spud(id, 50.0)).is_err(),
            "{id}: a second blunt pass must not take wood under the bark"
        );
    }
    let ratio = volumes[1] / volumes[0];
    println!(
        "spud pass removed: spruce {:.3e} m³ (8 mm), oak {:.3e} m³ (20 mm), ratio {ratio:.2}",
        volumes[0], volumes[1]
    );
    // Same patch, same facets: volume grows with the layer taken. The
    // chord narrows as the cut deepens on a Ø300 mm stem, so the ratio
    // sits a little under the bare 20/8 — centred on it, far from the
    // 1.0 a species-blind fixed depth would give.
    assert!(
        (2.0..=3.0).contains(&ratio),
        "oak/spruce removed-volume ratio {ratio}"
    );
}

#[test]
fn a_tangential_blunt_contact_peels_bark() {
    // The spud/drawknife case the wedge-only seam refused: a blunt face
    // travelling tangentially along bark lifts it (here to spruce's 8 mm),
    // while a wedge grazing the same face peels to the same law depth.
    let log = stem("spruce_green", 800.0);
    let hit = side_hit(&log);
    let law = wood_law("spruce_green");
    let blunt = contact_cut(
        &log,
        &law,
        hit,
        tangential(),
        DVec3::Y,
        spud("spruce_green", 50.0),
    )
    .expect("tangential blunt contact peels");
    assert!(matches!(blunt.cut, SolidCut::Peel { .. }));
    assert!((peel_depth(&blunt) - 0.008).abs() <= 1e-12);
    assert!(blunt.removed_m3 > 0.0);
    let wedge = contact_cut(
        &log,
        &law,
        hit,
        tangential(),
        DVec3::Y,
        steel("spruce_green", 50.0),
    )
    .expect("grazing wedge peels");
    assert!(matches!(wedge.cut, SolidCut::Peel { .. }));
    assert!((peel_depth(&wedge) - 0.008).abs() <= 1e-12);
}

#[test]
fn a_square_blunt_blow_on_bark_only_bruises() {
    // Square onto the bark (aim along -normal): no tangential travel to
    // pay the cambium shear, so a blunt face only bruises — refused, and
    // the matter stays where it was.
    let log = stem("oak_green", 1000.0);
    let hit = side_hit(&log);
    let law = wood_law("oak_green");
    let err = contact_cut(
        &log,
        &law,
        hit,
        DVec3::NEG_X,
        DVec3::Y,
        spud("oak_green", 50.0),
    )
    .expect_err("a square blunt blow on bark must not peel");
    assert!(err.contains("bruised"), "{err}");
    let mut struck = log.clone();
    let square = Contact {
        aim_dir: DVec3::NEG_X,
        ..spud("oak_green", 50.0)
    };
    assert!(apply_contact(&mut struck, &law, hit, &square).is_err());
    assert_eq!(struck.volume(), log.volume(), "nothing removed");
}

#[test]
fn zero_energy_peels_nothing() {
    // The zero-energy pin on the law-set peel: no energy, no peel, in
    // either bark law and either peeling profile — and a wood whose law
    // states no bark thickness (seasoned spruce) never peels at all: the
    // grazing contact falls through to the ordinary rules.
    for id in ["spruce_green", "oak_green"] {
        let log = stem(id, 800.0);
        let hit = side_hit(&log);
        let law = wood_law(id);
        for tool in [spud(id, 0.0), steel(id, 0.0)] {
            assert!(
                contact_cut(&log, &law, hit, tangential(), DVec3::Y, tool).is_err(),
                "{id}: zero energy must peel nothing"
            );
        }
    }
    let log = stem("spruce_green", 800.0);
    let hit = side_hit(&log);
    let seasoned = wood_law("spruce_c24");
    assert_eq!(
        seasoned.bark_thickness, None,
        "seasoned timber states no bark"
    );
    if let Ok(out) = contact_cut(
        &log,
        &seasoned,
        hit,
        tangential(),
        DVec3::Y,
        steel("spruce_green", 241.0),
    ) {
        assert!(
            !matches!(out.cut, SolidCut::Peel { .. }),
            "no bark in the law, no peel"
        );
    }
    if let Ok(out) = contact_cut(
        &log,
        &seasoned,
        hit,
        tangential(),
        DVec3::Y,
        spud("spruce_green", 50.0),
    ) {
        assert!(
            !matches!(out.cut, SolidCut::Peel { .. }),
            "no bark in the law, no peel"
        );
    }
}

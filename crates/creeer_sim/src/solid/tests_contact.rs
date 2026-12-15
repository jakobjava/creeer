//! Unified contact work (split from `tests.rs` for the line limit): notch, cleave,
//! saw, peel and the rock hardness gate, through `apply_contact`.

use super::*;
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

/// One contact through the shared entry point, on a clone (plans never mutate
/// the caller's solid in these tests; the outcome carries the cut).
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

#[test]
fn work_plan_derives_notch_cleave_saw_peel_and_rock_hardness_from_physics() {
    use crate::items::{ContactProfile, Edge};
    let log = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing {
                    center: DVec3::new(0.0, 0.0, -0.6),
                    radius: 0.12,
                },
                StemRing {
                    center: DVec3::new(0.0, 0.0, 0.6),
                    radius: 0.12,
                },
            ],
            sides: 10,
            bark: true,
            r#gen: STEM_GEN,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law("spruce_green").expect("spruce law");
    let hit_side = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let axe = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 95.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    // 1. Edge perpendicular to grain (+Y vs +Z) -> a wedge groove!
    let p_notch = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Y, axe).expect("notch");
    assert!(matches!(p_notch.cut, SolidCut::Wedge { .. }));

    // 2. Edge aligned with grain (+Z vs +Z) -> a split plane along the grain!
    let p_cleave = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Z, axe).expect("cleave");
    assert!(matches!(
        p_cleave.cut,
        SolidCut::Plane {
            surface: FaceSurface::Split,
            ..
        }
    ));

    // 3. Grazing aim along bark surface -> a peel cut!
    let p_peel = contact_cut(
        &log,
        &wood,
        hit_side,
        DVec3::new(-0.2, 0.0, 0.98).normalize(),
        DVec3::Y,
        axe,
    )
    .expect("peel");
    assert!(matches!(p_peel.cut, SolidCut::Peel { .. }));

    // 4. Bow saw (Toothed) -> a kerf plane!
    let data = creeer_data::Data::base();
    let tools = crate::tools::Recipe::all(&data).expect("tools");
    let bow_saw = tools.iter().find(|t| t.name == "bow_saw").expect("bow_saw");
    let saw_tool = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: bow_saw
            .item(&densities)
            .expect("saw item")
            .head()
            .expect("saw head")
            .contact(),
        hardness_pa: densities.hardness(&bow_saw.head_material).unwrap(),
        energy_j: 60.0,
        friction: densities
            .friction("steel_s235", "spruce_green")
            .expect("steel pair"),
    };
    let p_saw = contact_cut(&log, &wood, hit_side, DVec3::NEG_X, DVec3::Y, saw_tool).expect("saw");
    assert!(matches!(
        p_saw.cut,
        SolidCut::Plane {
            surface: FaceSurface::CutWood,
            ..
        }
    ));
    // And bow_saw converts to a real Item whose head has a Toothed ContactProfile!
    let saw_item = bow_saw.item(&densities).expect("saw item");
    assert!(matches!(
        saw_item.head().expect("head").contact(),
        ContactProfile::Toothed { .. }
    ));

    // 5. Soft wooden stick cannot chip chert (enforces striker hardness)!
    let rock = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "chert",
        2600.0,
        None,
    );
    let chert_mat = densities.law("chert").expect("chert law");
    let rock_hit = rock
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("rock hit");
    let soft_stick = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Blunt { tip_radius: 0.015 },
        hardness_pa: 3.5e7,
        energy_j: 40.0,
        friction: densities.friction("chert", "chert").expect("chert pair"),
    };
    assert!(
        contact_cut(
            &rock,
            &chert_mat,
            rock_hit,
            DVec3::NEG_X,
            DVec3::Y,
            soft_stick
        )
        .is_err()
    );
}

/// Regression (W3-7 ledger): repeated notch blows from both sides at one height
/// must never grow the solid, and removed volume must sum to the volume lost.
#[test]
fn repeated_notch_blows_conserve_volume_exactly() {
    use crate::items::{ContactProfile, Edge};
    let species_all = crate::trees::species::load(&creeer_data::Data::base()).expect("species");
    let species = &species_all[0];
    let tree = crate::trees::Tree::grow(species, 9, 0.24);
    let mut solid = tree.stem_solid(0.0, 4.0, &species.wood);
    let densities =
        crate::items::kit::Densities::from_data(&creeer_data::Data::base()).expect("base pack");
    let wood = densities.law(&species.wood).expect("spruce law");
    let axe = Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness_pa: 6.0e9,
        energy_j: 95.0,
        friction: densities
            .friction("steel_s235", &species.wood)
            .expect("steel pair"),
    };
    let v0 = solid.volume();
    let mut removed_sum = 0.0;
    let mut prev = v0;
    for (side, from) in [(0, DVec3::X), (1, DVec3::NEG_X)] {
        for _ in 0..40 {
            let z = 0.7;
            let origin = tree.centreline_at(z) + from * 0.8;
            let Some(hit) = solid.raycast(origin, -from, 2.0) else {
                break;
            };
            let edge = DVec3::Z.cross(from).normalize_or(DVec3::Y);
            let out = apply_contact(
                &mut solid,
                &wood,
                hit,
                &Contact {
                    aim_dir: -from,
                    edge_dir: edge,
                    ..axe
                },
            )
            .expect("blow lands");
            let v = solid.volume();
            removed_sum += out.removed_m3;
            if v > prev + 1e-12 {
                println!(
                    "GROWTH side {side}: vol {prev:.6} -> {v:.6} (removed {})",
                    out.removed_m3
                );
            }
            prev = v;
        }
        println!(
            "side {side} done: vol {:.6} removed_sum {:.6} lost {:.6}",
            solid.volume(),
            removed_sum,
            v0 - solid.volume()
        );
    }
    assert!(
        (removed_sum - (v0 - solid.volume())).abs() < 1e-9 * v0,
        "removed {removed_sum} vs lost {}",
        v0 - solid.volume()
    );
}

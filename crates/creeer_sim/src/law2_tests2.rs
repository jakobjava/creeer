//! Law-2 made-up-material tests, part 2: the two cases once ignored as debts
//! (invented hardness and fracture energy reaching `contact_cut`), un-ignored by
//! the material-law branch. Split from `law2_tests.rs` for the 400-line limit.

use crate::items::ContactProfile;
use crate::items::kit::Densities;
use crate::solid::Contact;
use crate::solid::{
    FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut, SolidHit, WorkOutcome, apply_contact,
};
use creeer_data::Data;
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_terrain::geology::rocks::RockTable;
use std::path::{Path, PathBuf};

fn repo_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn law2_data() -> Data {
    Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")])
        .expect("the invented pack opens on the base pack")
}

fn approx(got: f64, want: f64, tol: f64) {
    assert!(
        (got - want).abs() < tol && got.is_finite(),
        "got {got}, want {want} +-{tol}"
    );
}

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
fn invented_wood_hardness_from_its_data_reaches_contact_cut() {
    // Un-ignored by the material-law branch: the invented wood's law carries its
    // own hardness (90 MPa in the pack, outside every shipped wood's 24-60 MPa
    // Janka range), and contact_cut reads hardness from the law.
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let law = densities.law("invented_wood").unwrap();
    approx(law.hardness, 90e6, 1.0);
    assert_eq!(law.hardness, densities.hardness("invented_wood").unwrap());
    // Behavioural: the same law hardness gates an auger on the invented stone
    // (needs 0.75 x its 8.2 GPa): a 5 GPa bit refuses, a 7 GPa bit bores.
    let stone_law = densities.law("invented stone").unwrap();
    approx(stone_law.hardness, 8.2e9, 1e6);
    let lump = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "invented stone",
        2600.0,
        None,
    );
    let hit = lump
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("lump hit");
    let auger = |hardness: f64| Contact {
        aim_dir: DVec3::ZERO,
        edge_dir: DVec3::ZERO,
        impulse_n_s: 0.0,
        profile: ContactProfile::Auger {
            radius: 0.01,
            pitch: 0.02,
        },
        hardness_pa: hardness,
        energy_j: 40.0,
        friction: densities
            .friction("invented stone", "invented stone")
            .unwrap(),
    };
    assert!(contact_cut(&lump, &stone_law, hit, DVec3::NEG_X, DVec3::Y, auger(5e9)).is_err());
    assert!(contact_cut(&lump, &stone_law, hit, DVec3::NEG_X, DVec3::Y, auger(7e9)).is_ok());
}

#[test]
fn invented_stone_fracture_energy_reaches_the_chip_plan() {
    // Un-ignored by the material-law branch: each rock's law carries its
    // `Breaks.fracture_energy` (38 against 80 J/m2 in the pack) into contact_cut's
    // chip span, through the same crack-area law as `making::knap`: a costlier
    // crack surface must plan the smaller chip for the same blow.
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let rocks = RockTable::from_data(&data).unwrap();
    let chip_span = |rock_name: &str| {
        let rock = &rocks.rocks[usize::from(rocks.rock(rock_name).unwrap())];
        let hardness = densities.hardness(rock_name).unwrap();
        let mat = densities.law(rock_name).unwrap();
        approx(mat.g_split, rock.breaks.unwrap().fracture_energy, 1e-9);
        let lump = SolidBody::from_base(
            SolidBase::Lump {
                half: DVec3::splat(0.10),
                surface: FaceSurface::Natural,
            },
            rock_name,
            rock.density,
            None,
        );
        let hit = lump
            .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
            .expect("lump hit");
        let tool = Contact {
            aim_dir: DVec3::ZERO,
            edge_dir: DVec3::ZERO,
            impulse_n_s: 0.0,
            profile: ContactProfile::Blunt { tip_radius: 0.015 },
            hardness_pa: hardness * 1.5,
            energy_j: 40.0,
            friction: densities.friction(rock_name, rock_name).unwrap(),
        };
        let plan = contact_cut(&lump, &mat, hit, DVec3::NEG_X, DVec3::Y, tool).expect("chip");
        let SolidCut::Plane {
            extent: Some(PlaneExtent {
                half_along: span, ..
            }),
            ..
        } = plan.cut
        else {
            panic!("chip plane");
        };
        span
    };
    let plain = chip_span("invented stone");
    let tougher = chip_span("invented stone, tougher");
    assert!(
        tougher < plain,
        "fracture energy must shrink the chip: tougher {tougher} vs plain {plain}"
    );
}

#[test]
fn invented_wood_cleaves_by_its_own_energies() {
    // GS-4 (audit row 34): at a mid grain angle the invented wood's own law
    // energies -- not any shipped-material constant -- must decide wedge
    // crushing vs split advance. Same stem, hit, edge (30 deg from grain),
    // friction and 95 J blow throughout; only law fields cloned from the
    // pack row change. Pack law (f_c_perp 6.8 MPa, g_split 350 J/m2): the
    // split's progress fraction (reach 0.044 m of the 1.2 m grain span,
    // priced at G_eff lerped by opening direction) beats the wedge depth
    // fraction (4.5 mm of the 0.24 m drive span) -- it splits. Raising
    // g_split twentyfold (7000 J/m2, no shipped wood's value) prices the
    // split below the wedge; softening f_c_perp ninefold prices crushing
    // below the split. Either change alone flips the mode, so the decision
    // reads the workpiece law and nothing else.
    use crate::items::Edge;
    use crate::solid::StemRing;
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let pack_law = densities.law("invented_wood").unwrap();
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
            r#gen: crate::solid::STEM_GEN,
        },
        "invented_wood",
        pack_law.density,
        Some(DVec3::Z),
    );
    let hit = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let th = 30.0_f64.to_radians();
    let edge = DVec3::new(0.0, det::sin(th), det::cos(th));
    let blow = |law: &MatterLaw| {
        contact_cut(
            &log,
            law,
            hit,
            DVec3::NEG_X,
            edge,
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
                energy_j: 95.0,
                friction: densities.friction("steel_s235", "invented_wood").unwrap(),
            },
        )
        .expect("mid-angle blow on invented wood")
    };
    let split = blow(&pack_law);
    assert!(
        matches!(
            split.cut,
            SolidCut::Plane {
                surface: FaceSurface::Split,
                ..
            }
        ),
        "pack invented law at 30 deg must split, got {:?}",
        split.cut
    );
    let mut tough_split = pack_law;
    tough_split.g_split *= 20.0;
    let wedged_by_g = blow(&tough_split);
    assert!(
        matches!(wedged_by_g.cut, SolidCut::Wedge { .. }),
        "g_split x20 must wedge, got {:?}",
        wedged_by_g.cut
    );
    let mut soft_crush = pack_law;
    soft_crush.f_c_perp /= 9.0;
    let wedged_by_sigma = blow(&soft_crush);
    assert!(
        matches!(wedged_by_sigma.cut, SolidCut::Wedge { .. }),
        "f_c_perp /9 must wedge, got {:?}",
        wedged_by_sigma.cut
    );
}

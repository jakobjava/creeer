//! Law-2 made-up-material tests, part 2: the two cases once ignored as debts
//! (invented hardness and fracture energy reaching `plan_cut`), un-ignored by
//! the material-law branch. Split from `law2_tests.rs` for the 400-line limit.

use crate::items::ContactProfile;
use crate::items::kit::Densities;
use crate::solid::WorkTool;
use crate::solid::{FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut, plan_cut};
use creeer_data::Data;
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

#[test]
fn invented_wood_hardness_from_its_data_reaches_plan_cut() {
    // Un-ignored by the material-law branch: the invented wood's law carries its
    // own hardness (90 MPa in the pack, outside every shipped wood's 24-60 MPa
    // Janka range), and plan_cut reads hardness from the law.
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
    let auger = |hardness: f64| WorkTool {
        profile: ContactProfile::Auger {
            radius: 0.01,
            pitch: 0.02,
        },
        hardness,
        energy: 40.0,
        friction: densities
            .friction("invented stone", "invented stone")
            .unwrap(),
    };
    assert!(plan_cut(&lump, &stone_law, hit, DVec3::NEG_X, DVec3::Y, auger(5e9)).is_err());
    assert!(plan_cut(&lump, &stone_law, hit, DVec3::NEG_X, DVec3::Y, auger(7e9)).is_ok());
}

#[test]
fn invented_stone_fracture_energy_reaches_the_chip_plan() {
    // Un-ignored by the material-law branch: each rock's law carries its
    // `Breaks.fracture_energy` (38 against 80 J/m2 in the pack) into plan_cut's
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
        let tool = WorkTool {
            profile: ContactProfile::Blunt { tip_radius: 0.015 },
            hardness: hardness * 1.5,
            energy: 40.0,
            friction: densities.friction(rock_name, rock_name).unwrap(),
        };
        let plan = plan_cut(&lump, &mat, hit, DVec3::NEG_X, DVec3::Y, tool).expect("chip");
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

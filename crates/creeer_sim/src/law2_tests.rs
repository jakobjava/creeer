//! LAWS.md law 2's made-up-material test: a test data pack (`tests/packs/law2/invented`)
//! carries an invented wood and an invented stone whose values no shipped material has.
//! Everything below must work from that data alone — no code names either material — or the
//! case is marked `#[ignore = "law 2 debt: ..."]` instead of being weakened.

use crate::items::kit::Densities;
use crate::items::{ContactProfile, Edge};
use crate::solid::{
    FaceSurface, SolidBase, SolidBody, SolidCut, StemRing, WorkKind, WorkMaterial, WorkTool,
    plan_cut,
};
use crate::tools::Tool;
use creeer_data::Data;
use creeer_materials::MaterialTable;
use creeer_materials::engineering::Kind;
use creeer_math::glam::{DVec2, DVec3};
use creeer_terrain::geology::rocks::{RockTable, Strength};
use std::path::{Path, PathBuf};

fn repo_path(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// The base pack plus the invented-materials pack, opened on purpose (see its pack.ron).
fn law2_data() -> Data {
    Data::open(&repo_path("data"), &[repo_path("tests/packs/law2")])
        .expect("the invented pack opens on the base pack")
}

fn approx(got: f64, want: f64, tol: f64) {
    assert!(
        (got - want).abs() < tol && got.is_finite(),
        "got {got}, want {want} +- {tol}"
    );
}

#[test]
fn invented_materials_load_from_data_only() {
    let data = law2_data();
    let materials = MaterialTable::from_data(&data).unwrap();
    let wood = materials.get("invented_wood").expect("invented wood");
    assert_eq!(wood.kind, Kind::Wood);
    approx(wood.density, 950.0, 1e-9);
    approx(wood.across.expect("across"), 6.8e6, 1.0);
    approx(wood.youngs_modulus.at(20.0), 13.5e9, 1.0);
    approx(wood.ultimate_strength.at(20.0), 68e6, 1.0);
    approx(wood.compressive_strength.expect("compression"), 34e6, 1.0);
    // Not a shipped wood in disguise: spruce's across-grain strength is 1.8 MPa.
    let spruce = materials.get("spruce_green").unwrap();
    assert!((wood.across.unwrap() - spruce.across.unwrap()).abs() > 1.0);

    let stone = materials.get("invented_stone").expect("invented stone");
    assert_eq!(stone.kind, Kind::Rock);
    approx(stone.compressive_strength.expect("compression"), 175e6, 1.0);

    // The invented stone as a terrain rock: density and hardness are sums over its
    // minerals (see the pack's geology/rocks.ron for the hand arithmetic).
    let rocks = RockTable::from_data(&data).unwrap();
    let rock_id = rocks.rock("invented stone").expect("invented rock");
    let rock = &rocks.rocks[usize::from(rock_id)];
    approx(rock.density, 2585.28, 1e-6);
    let Strength::Solid { compressive } = rock.strength else {
        panic!("invented stone is solid rock");
    };
    approx(compressive, 175e6, 1.0);
    let breaks = rock.breaks.expect("grain and fracture energy");
    approx(breaks.grain, 1.5e-3, 1e-12);
    approx(breaks.fracture_energy, 38.0, 1e-9);
    let densities = Densities::from_data(&data).unwrap();
    approx(densities.hardness("invented stone").unwrap(), 8.2e9, 1e6);
    assert_eq!(densities.across("invented_wood"), Some(6.8e6));

    // A species grown from the invented wood resolves from data alone.
    let species = crate::trees::species::load(&data).unwrap();
    let testpine = species
        .iter()
        .find(|s| s.name == "testpine")
        .expect("the invented species");
    approx(testpine.density, 950.0, 1e-9);
    approx(testpine.across, 6.8e6, 1.0);
    approx(testpine.bending, 68e6, 1.0);
    approx(testpine.compression, 34e6, 1.0);
    let height = testpine.height_at(0.3);
    assert!(
        height.is_finite() && (8.0..30.0).contains(&height),
        "{height}"
    );
}

/// A straight invented-wood stem segment (0.24 m across, grain along Z), as a grown
/// species' stem would be handed to the solid engine.
fn invented_stem() -> SolidBody {
    SolidBody::from_base(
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
        },
        "invented_wood",
        950.0,
        Some(DVec3::Z),
    )
}

#[test]
fn invented_wood_drives_every_cut_shape_and_the_section_check() {
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let across = densities.across("invented_wood").unwrap();
    let mat = WorkMaterial::wood(across);
    let log = invented_stem();
    let hit = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    let wedge_tool = WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness: 6.0e9,
        energy: 95.0,
    };
    let depth_of = |m: WorkMaterial| {
        let plan = plan_cut(&log, m, hit, DVec3::NEG_X, DVec3::Y, wedge_tool).expect("wedge");
        assert_eq!(plan.kind, WorkKind::Notch);
        let SolidCut::Wedge { depth, .. } = plan.cut else {
            panic!("a wedge plan");
        };
        assert!(
            depth.is_finite() && (0.01..0.06).contains(&depth),
            "{depth}"
        );
        (plan, depth)
    };
    let (notch, invented_depth) = depth_of(mat);
    // The same blow in the softer shipped spruce goes deeper: the depth is the data's.
    let spruce_across = densities.across("spruce_green").unwrap();
    let (_, spruce_depth) = depth_of(WorkMaterial::wood(spruce_across));
    assert!(
        spruce_depth > invented_depth,
        "spruce {spruce_depth} should exceed invented {invented_depth}"
    );

    // Edge along the grain splits along it; a grazing blow peels the bark; teeth saw a kerf.
    let along = plan_cut(&log, mat, hit, DVec3::NEG_X, DVec3::Z, wedge_tool).expect("along");
    assert_eq!(along.kind, WorkKind::Cleave);
    let graze = DVec3::new(-0.2, 0.0, 0.98).normalize();
    let peel = plan_cut(&log, mat, hit, graze, DVec3::Y, wedge_tool).expect("graze");
    assert_eq!(peel.kind, WorkKind::Peel);
    let tools = Tool::all(&data).unwrap();
    let bow_saw = tools.iter().find(|t| t.name == "bow_saw").unwrap();
    let sawing = WorkTool {
        profile: bow_saw.contact_profile(),
        hardness: bow_saw.hardness,
        energy: 60.0,
    };
    let sawed = plan_cut(&log, mat, hit, DVec3::NEG_X, DVec3::Y, sawing).expect("saw");
    assert_eq!(sawed.kind, WorkKind::Saw);

    // Applying the notch removes a sane, finite amount of the invented wood.
    let mut cut_log = log.clone();
    let removed = cut_log.apply(notch.cut).removed_volume;
    assert!(removed.is_finite() && removed > 0.0, "{removed}");
    assert!(cut_log.volume() < log.volume());

    // Section checks on the invented strengths: intact area is the decagon's, the
    // stronger invented wood utilises less than spruce under the same load, and the
    // notched section is smaller (still finite).
    let section = |body: &SolidBody| {
        body.slice_section(DVec3::ZERO, DVec3::Z)
            .expect("a section at z=0")
    };
    let intact = section(&log);
    let decagon = 5.0 * 0.12 * 0.12 * creeer_math::det::sin(36.0_f64.to_radians());
    approx(intact.area, decagon, decagon * 0.02);
    let load_at = intact.centroid + DVec2::new(0.04, 0.0);
    let load = 20_000.0;
    let invented_use = intact.utilisation(load, load_at, 68e6, 34e6);
    let spruce_use = intact.utilisation(load, load_at, 41e6, 18.8e6);
    assert!(invented_use.is_finite() && spruce_use.is_finite());
    assert!(
        invented_use < spruce_use,
        "invented {invented_use} should utilise less than spruce {spruce_use}"
    );
    let notched = section(&cut_log);
    assert!(
        notched.area.is_finite() && notched.area < intact.area,
        "{} vs {}",
        notched.area,
        intact.area
    );
    assert!(notched.utilisation(load, load_at, 68e6, 34e6).is_finite());
}

#[test]
fn invented_stone_chips_under_a_hard_striker_only() {
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let rocks = RockTable::from_data(&data).unwrap();
    let rock_id = rocks.rock("invented stone").unwrap();
    let rock = &rocks.rocks[usize::from(rock_id)];
    let Strength::Solid { compressive } = rock.strength else {
        panic!("solid rock");
    };
    let hardness = densities.hardness("invented stone").unwrap();
    let mat = WorkMaterial::stone(hardness, compressive);
    let lump = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "invented stone",
        rock.density,
        None,
    );
    let hit = lump
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("lump hit");
    let striker = |hardness: f64| WorkTool {
        profile: ContactProfile::Blunt { tip_radius: 0.015 },
        hardness,
        energy: 40.0,
    };
    // Hard enough (above a quarter of the invented stone's 8.2 GPa): a chip plan.
    let plan = plan_cut(&lump, mat, hit, DVec3::NEG_X, DVec3::Y, striker(12e9)).expect("chip");
    assert_eq!(plan.kind, WorkKind::Chip);
    let SolidCut::Plane {
        extent: Some((_, span)),
        ..
    } = plan.cut
    else {
        panic!("a bounded chip plane");
    };
    assert!(span.is_finite() && (0.02..=0.14).contains(&span), "{span}");
    let mut lump = lump;
    let removed = lump.apply(plan.cut).removed_volume;
    assert!(removed.is_finite() && removed > 0.0, "{removed}");

    // The gate is the invented hardness: 1.5 GPa refuses, 3 GPa (above 8.2/4) planes.
    assert!(plan_cut(&lump, mat, hit, DVec3::NEG_X, DVec3::Y, striker(1.5e9)).is_err());
    assert!(plan_cut(&lump, mat, hit, DVec3::NEG_X, DVec3::Y, striker(3e9)).is_ok());
}

#[test]
#[ignore = "law 2 debt: WorkMaterial::wood hardcodes hardness 3.5e7 Pa and cleave = 8% of across (solid/work.rs); wood data has no hardness or cleavage field, so an invented wood's own hardness cannot reach plan_cut"]
fn invented_wood_hardness_from_its_data_reaches_plan_cut() {
    let data = law2_data();
    let wood = MaterialTable::from_data(&data)
        .unwrap()
        .get("invented_wood")
        .unwrap()
        .clone();
    let mat = WorkMaterial::wood(wood.across.unwrap());
    // When the data carries the wood's hardness (invented here as 90 MPa, a dense
    // hardwood's), this must be that value arriving from the pack, not the constant.
    assert_eq!(mat.hardness, 9.0e7);
}

#[test]
#[ignore = "law 2 debt: plan_cut's stone branch spends only compressive strength (solid/work.rs); a rock's fracture_energy (Breaks) never reaches it, so invented stones differing only in fracture energy would plan identical chips"]
fn invented_stone_fracture_energy_reaches_the_chip_plan() {
    let data = law2_data();
    let rocks = RockTable::from_data(&data).unwrap();
    let rock = &rocks.rocks[usize::from(rocks.rock("invented stone").unwrap())];
    let breaks = rock.breaks.expect("fracture energy");
    assert_eq!(breaks.fracture_energy, 38.0);
    // Two stones identical but for fracture energy must not plan the same chip once
    // plan_cut takes the fracture energy; today both spans below are the strength-only
    // plan, so this asserts the difference the debt hides.
    let densities = Densities::from_data(&data).unwrap();
    let hardness = densities.hardness("invented stone").unwrap();
    let strength = 175e6;
    let lump = SolidBody::from_base(
        SolidBase::Lump {
            half: DVec3::splat(0.10),
            surface: FaceSurface::Natural,
        },
        "invented stone",
        rock.density,
        None,
    );
    let hit = lump
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("lump hit");
    let tool = WorkTool {
        profile: ContactProfile::Blunt { tip_radius: 0.015 },
        hardness: 12e9,
        energy: 40.0,
    };
    let span = |m: WorkMaterial| {
        let plan = plan_cut(&lump, m, hit, DVec3::NEG_X, DVec3::Y, tool).expect("chip");
        let SolidCut::Plane {
            extent: Some((_, span)),
            ..
        } = plan.cut
        else {
            panic!("chip plane");
        };
        span
    };
    let invented = span(WorkMaterial::stone(hardness, strength));
    let tougher = span(WorkMaterial::stone(hardness, strength));
    assert_ne!(invented, tougher, "fracture energy must change the chip");
}

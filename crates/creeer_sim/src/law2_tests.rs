//! LAWS.md law 2's made-up-material test: a test data pack (`tests/packs/law2/invented`)
//! carries an invented wood and an invented stone whose values no shipped material has.
//! Everything below must work from that data alone — no code names either material — or the
//! case is marked `#[ignore = "law 2 debt: ..."]` instead of being weakened.

use crate::items::kit::Densities;
use crate::items::{ContactProfile, Edge};
use crate::solid::{
    FaceSurface, PlaneExtent, SolidBase, SolidBody, SolidCut, StemRing, WorkKind, WorkTool,
    plan_cut,
};
use creeer_materials::MatterLaw;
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
    // Its tougher twin differs only in fracture energy (the ignored test's second stone).
    let tougher = &rocks.rocks[usize::from(rocks.rock("invented stone, tougher").unwrap())];
    approx(tougher.density, rock.density, 1e-9);
    assert_eq!(tougher.strength, rock.strength);
    approx(tougher.breaks.expect("breaks").fracture_energy, 80.0, 1e-9);
    let densities = Densities::from_data(&data).unwrap();
    approx(densities.hardness("invented stone").unwrap(), 8.2e9, 1e6);
    assert_eq!(densities.across("invented_wood"), Some(6.8e6));
    // The invented pair friction (pack friction.ron) resolves by material id,
    // symmetric in the lookup, and no shipped pair carries its value.
    assert_eq!(
        densities.friction("steel_s235", "invented_wood"),
        densities.friction("invented_wood", "steel_s235")
    );
    approx(densities.friction("steel_s235", "invented_wood").unwrap(), 0.44, 1e-12);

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

/// A straight invented-wood stem segment (0.24 m across, grain along Z, at the pack's
/// wood density), as a grown species' stem would be handed to the solid engine.
fn invented_stem(density: f64) -> SolidBody {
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
        density,
        Some(DVec3::Z),
    )
}

#[test]
fn invented_wood_drives_every_cut_shape_and_the_section_check() {
    let data = law2_data();
    let densities = Densities::from_data(&data).unwrap();
    let materials = MaterialTable::from_data(&data).unwrap();
    let wood = materials.get("invented_wood").unwrap();
    let mat = densities.law("invented_wood").unwrap();
    let log = invented_stem(wood.density);
    let hit = log
        .raycast(DVec3::new(0.5, 0.0, 0.0), DVec3::NEG_X, 2.0)
        .expect("side hit");
    // A steel axe head (steel_s235) on this wood: the pack's invented pair value.
    let wedge_tool = WorkTool {
        profile: ContactProfile::Wedge(Edge {
            angle: 25.0_f64.to_radians(),
            length: 0.09,
            radius: 1e-5,
        }),
        hardness: 6.0e9,
        energy: 95.0,
        friction: densities.friction("steel_s235", "invented_wood").unwrap(),
    };
    let depth_of = |m: &MatterLaw| {
        let plan = plan_cut(&log, m, hit, DVec3::NEG_X, DVec3::Y, wedge_tool).expect("wedge");
        assert_eq!(plan.kind, WorkKind::Notch);
        let SolidCut::Wedge { depth, .. } = plan.cut else {
            panic!("a wedge plan");
        };
        // Bound from the calibrated wedge integral (ADR-0048/tool-work,
        // no minimum depth): at this wood's 6.8 MPa across, the invented
        // 0.44 pair friction and a 95 J blow,
        // sqrt(0.28*95 / (6.8e6*3.2 * 0.09 * (tan 12.5deg + 0.44))) ≈ 4.5 mm;
        // spruce (1.8 MPa) must come out deeper, checked below.
        // (The pre-calibration 0.01 floor this bound replaced is gone.)
        assert!(
            depth.is_finite() && (0.003..0.01).contains(&depth),
            "{depth}"
        );
        (plan, depth)
    };
    let (notch, invented_depth) = depth_of(&mat);
    // The same blow in the softer shipped spruce goes deeper: the depth is the data's.
    let spruce_law = densities.law("spruce_green").unwrap();
    let (_, spruce_depth) = depth_of(&spruce_law);
    assert!(
        spruce_depth > invented_depth,
        "spruce {spruce_depth} should exceed invented {invented_depth}"
    );

    // Edge along the grain splits along it; a grazing blow peels the bark; teeth saw a kerf.
    let along = plan_cut(&log, &mat, hit, DVec3::NEG_X, DVec3::Z, wedge_tool).expect("along");
    assert_eq!(along.kind, WorkKind::Cleave);
    let graze = DVec3::new(-0.2, 0.0, 0.98).normalize();
    let peel = plan_cut(&log, &mat, hit, graze, DVec3::Y, wedge_tool).expect("graze");
    assert_eq!(peel.kind, WorkKind::Peel);
    let tools = Tool::all(&data).unwrap();
    let bow_saw = tools.iter().find(|t| t.name == "bow_saw").unwrap();
    let sawing = WorkTool {
        profile: bow_saw.contact_profile(),
        hardness: bow_saw.hardness,
        energy: 60.0,
        friction: densities.friction("steel_s235", "invented_wood").unwrap(),
    };
    let sawed = plan_cut(&log, &mat, hit, DVec3::NEG_X, DVec3::Y, sawing).expect("saw");
    assert_eq!(sawed.kind, WorkKind::Saw);

    // Applying the notch removes a sane, finite amount of the invented wood.
    let mut cut_log = log.clone();
    let removed = cut_log.apply(notch.cut).removed_volume;
    assert!(removed.is_finite() && removed > 0.0, "{removed}");
    assert!(cut_log.volume() < log.volume());

    // Section checks on the invented strengths: intact area is the round
    // stem's pi r^2 (frustum rings are area-exact since the audit H8 fix,
    // not the inscribed decagon's 0.935 pi r^2), the stronger invented wood
    // utilises less than spruce under the same load, and the notched
    // section is smaller (still finite).
    let section = |body: &SolidBody| {
        body.slice_section(DVec3::ZERO, DVec3::Z)
            .expect("a section at z=0")
    };
    let intact = section(&log);
    let round = std::f64::consts::PI * 0.12 * 0.12;
    approx(intact.area, round, round * 0.02);
    let load_at = intact.centroid + DVec2::new(0.04, 0.0);
    let load = 20_000.0;
    // Both woods' section strengths come from their pack entries (bending = ultimate at
    // 20 °C, compression alongside), as the species loader resolves them.
    let spruce = materials.get("spruce_green").unwrap();
    let strengths = |m: &creeer_materials::engineering::Material| {
        (
            m.ultimate_strength.at(20.0),
            m.compressive_strength
                .unwrap_or_else(|| m.ultimate_strength.at(20.0)),
        )
    };
    let (bend_i, comp_i) = strengths(wood);
    let (bend_s, comp_s) = strengths(spruce);
    let invented_use = intact.utilisation(load, load_at, bend_i, comp_i);
    let spruce_use = intact.utilisation(load, load_at, bend_s, comp_s);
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
    assert!(
        notched
            .utilisation(load, load_at, bend_i, comp_i)
            .is_finite()
    );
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
    let mat = densities.law("invented stone").unwrap();
    approx(mat.f_c_par, compressive, 1.0);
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
        friction: densities.friction("invented stone", "invented stone").unwrap(),
    };
    // Hard enough (above a quarter of the invented stone's 8.2 GPa): a chip plan.
    let plan = plan_cut(&lump, &mat, hit, DVec3::NEG_X, DVec3::Y, striker(12e9)).expect("chip");
    assert_eq!(plan.kind, WorkKind::Chip);
    let SolidCut::Plane {
        extent: Some(PlaneExtent {
            half_along: span, ..
        }),
        ..
    } = plan.cut
    else {
        panic!("a bounded chip plane");
    };
    // Half-span from the flake law (`making::knap`'s calibration: a 20 J hard
    // blow on chert takes off a ~4 cm flake): full length
    // sqrt(0.005 * 40 J / (1.6 * 38 J/m²)) ≈ 57 mm at this stone's fracture
    // energy, so the patch half-side is ~28.7 mm (no minimum since calibration).
    assert!(
        span.is_finite() && (0.02..=0.04).contains(&span),
        "{span}"
    );
    let mut lump = lump;
    let removed = lump.apply(plan.cut).removed_volume;
    assert!(removed.is_finite() && removed > 0.0, "{removed}");

    // The gate is the invented hardness: 1.5 GPa refuses, 3 GPa (above 8.2/4) planes.
    assert!(plan_cut(&lump, &mat, hit, DVec3::NEG_X, DVec3::Y, striker(1.5e9)).is_err());
    assert!(plan_cut(&lump, &mat, hit, DVec3::NEG_X, DVec3::Y, striker(3e9)).is_ok());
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
        friction: densities.friction("invented stone", "invented stone").unwrap(),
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

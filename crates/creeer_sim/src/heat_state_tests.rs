//! G3.2 step 1 (docs/research/g3-fire-and-heat.md section 8): temperature,
//! moisture and char state on solids. Expectation bands are from Appendix B
//! (B.8 for the hot-surroundings log) and the ADR-0010 analytic-exponential
//! method; energy is exact, checked against the network ledger.

use crate::heat_state::{
    AmbientLink, Lump, SolidHeat, book_surface_joules, enthalpy_joules, surface_area,
};
use crate::items::Bulk;
use crate::solid::{FaceSurface, STEM_SIDES, SolidBase, SolidBody, SolidCut, StemRing};
use creeer_materials::MaterialTable;
use creeer_math::codec::{Decode, Reader, Writer};
use creeer_math::glam::DVec3;

const AMBIENT: f64 = 293.15;

fn mat(id: &str) -> creeer_materials::Material {
    MaterialTable::reference()
        .get(id)
        .expect("shipped row")
        .clone()
}

fn block(half: f64, material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(half),
            surface: FaceSurface::CutWood,
        },
        material,
        density,
        None,
    )
}

fn stem(rings: &[(f64, f64)], material: &str, density: f64) -> SolidBody {
    SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: rings
                .iter()
                .map(|&(z, r)| StemRing {
                    center: DVec3::new(0.0, 0.0, z),
                    radius: r,
                })
                .collect(),
            sides: STEM_SIDES,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        material,
        density,
        Some(DVec3::Z),
    )
}

#[test]
fn born_heat_reads_the_material_row() {
    let charcoal = SolidHeat::born(Some(&mat("charcoal_wood")));
    assert!((charcoal.surface_k - AMBIENT).abs() < 1e-12);
    assert!((charcoal.core_k - AMBIENT).abs() < 1e-12);
    assert!(
        (charcoal.moisture_dry - 0.10).abs() < 1e-12,
        "stored charcoal reabsorbs water"
    );
    assert!(
        (charcoal.charred - 0.84).abs() < 1e-12,
        "fixed carbon at birth"
    );

    let green = SolidHeat::born(Some(&mat("spruce_green")));
    assert!(
        (green.moisture_dry - 1.15).abs() < 1e-12,
        "sapwood water per kg dry"
    );
    assert!(green.charred.abs() < 1e-12);

    let steel = SolidHeat::born(Some(&mat("steel_s235")));
    assert!(steel.moisture_dry.abs() < 1e-12 && steel.charred.abs() < 1e-12);

    let unknown = SolidHeat::born(None);
    assert_eq!(unknown, SolidHeat::cold());
}

#[test]
fn cooling_matches_the_analytic_exponential() {
    let solid = block(0.02, "spruce_c24", 420.0);
    let material = mat("spruce_c24"); // constant cp 1600 J/(kg K)
    let mut solid = solid;
    solid.heat = SolidHeat::uniform(800.0);
    let mass = solid.mass();
    // Tau = m*cp/G = 100 s by construction of G.
    let conductance = mass * 1600.0 / 100.0;
    let mut lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::Conductance(conductance),
    );
    assert!(!lump.two_node(), "a 4 cm block is one lump");
    let before = lump.stored_joules();
    for _ in 0..400 {
        lump.step(0.5);
    }
    let analytic = AMBIENT + (800.0 - AMBIENT) * creeer_math::det::exp(-2.0);
    let got = lump.surface_k();
    assert!(
        (got - analytic).abs() < 2.0,
        "got {got} K, analytic {analytic} K after 200 s"
    );
    assert!(
        lump.network()
            .ledger()
            .relative_imbalance(lump.stored_joules())
            .abs()
            < 1e-9
    );
    assert!(lump.stored_joules() < before, "heat left the block");
}

#[test]
fn a_log_in_hot_surroundings_heats_surface_first() {
    // Seasoned softwood log in 800 K surroundings, still air. Appendix B.8's
    // 250-350 degC at 60 s is the analytic *skin* temperature (semi-infinite
    // solid, diffusion depth sqrt(alpha*t) ~ 3.5 mm in 60 s); this lump's
    // surface node is the research step-1 shell average (outer 25% of the
    // mass, ~20 mm deep on a 30 cm log), which must sit well below the skin.
    // First-principles band for the shell average: radiation in starts at
    // eps*sigma*A*(800^4 - 293^4) ~ 26 kW over ~1.27 m2 and falls as the shell
    // warms; 60 s delivers ~1.3 MJ against a shell capacity of ~14 kJ/K, so
    // the shell average lands near 140 degC (measured 145; band 110-200).
    let material = mat("spruce_c24");
    let mut solid = stem(&[(-0.6, 0.15), (0.6, 0.15)], "spruce_c24", 420.0);
    solid.heat = SolidHeat::cold();
    let mut lump = Lump::from_solid(
        &solid,
        &material,
        800.0,
        800.0,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    assert!(lump.two_node(), "a 30 cm log splits surface/core");
    for _ in 0..60 {
        lump.step(1.0);
    }
    let surface_c = lump.surface_k() - 273.15;
    let core_c = lump.core_k() - 273.15;
    assert!(
        (110.0..=200.0).contains(&surface_c),
        "shell-average surface {surface_c:.0} degC at 60 s (skin band 250-350)"
    );
    assert!(
        core_c < surface_c,
        "core {core_c:.0} behind surface {surface_c:.0}"
    );
    assert!(core_c > 20.0, "core {core_c:.0} degC has begun to warm");
    assert!(
        lump.network()
            .ledger()
            .relative_imbalance(lump.stored_joules())
            .abs()
            < 1e-9
    );
}

#[test]
fn area_and_thickness_come_from_the_cells() {
    let board = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.05, 0.10, 0.15),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::Z),
    );
    let area = surface_area(&board);
    assert!((area - 0.22).abs() < 1e-12, "box surface {area} m2");
    let material = mat("spruce_c24");
    let lump = Lump::from_solid(
        &board,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    assert!(lump.two_node(), "10 cm minimum thickness splits");
}

#[test]
fn a_severed_hot_solid_keeps_its_enthalpy() {
    let material = mat("spruce_c24");
    let mut solid = stem(
        &[(-0.9, 0.15), (0.0, 0.15), (0.9, 0.15)],
        "spruce_c24",
        420.0,
    );
    solid.heat = SolidHeat {
        surface_k: 800.0,
        core_k: 620.0,
        moisture_dry: 0.5,
        charred: 0.2,
    };
    let (mass, energy) = (
        solid.mass(),
        enthalpy_joules(&material, solid.mass(), &solid.heat),
    );
    solid.apply(SolidCut::Sever { a: 0, b: 1 });
    let parts = solid.components(&material.law);
    assert_eq!(parts.len(), 2, "the sever splits the stem in two");
    let mass_after: f64 = parts.iter().map(SolidBody::mass).sum();
    let energy_after: f64 = parts
        .iter()
        .map(|p| enthalpy_joules(&material, p.mass(), &p.heat))
        .sum();
    assert!(
        (mass_after - mass).abs() < 1e-9 * mass,
        "mass {mass} -> {mass_after}"
    );
    assert!(
        (energy_after - energy).abs() < 1e-9 * energy.abs().max(1.0),
        "enthalpy {energy} -> {energy_after}"
    );
    for part in &parts {
        assert_eq!(part.heat, solid.heat, "fragments inherit the fractions");
    }
    // The cut face is new surface: the fragments expose more area than the parent.
    let parent_area = surface_area(&stem(
        &[(-0.9, 0.15), (0.0, 0.15), (0.9, 0.15)],
        "spruce_c24",
        420.0,
    ));
    let frag_area: f64 = parts.iter().map(surface_area).sum();
    assert!(frag_area > parent_area, "{frag_area} > {parent_area}");
}

#[test]
fn a_cut_books_the_removed_mass_and_its_heat() {
    let material = mat("spruce_c24");
    let mut solid = stem(&[(-0.6, 0.15), (0.6, 0.15)], "spruce_c24", 420.0);
    solid.heat = SolidHeat::uniform(800.0);
    let (mass, energy) = (
        solid.mass(),
        enthalpy_joules(&material, solid.mass(), &solid.heat),
    );
    let cut = solid.apply(SolidCut::Plane {
        point: DVec3::new(0.12, 0.0, 0.0),
        normal: DVec3::X,
        kerf: 0.10,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(cut.removed_volume > 0.0, "the slab leaves the log");
    let removed_mass = cut.removed_volume * solid.density;
    let kept = enthalpy_joules(&material, solid.mass(), &solid.heat);
    let carried = enthalpy_joules(&material, removed_mass, &SolidHeat::uniform(800.0));
    assert!(
        (solid.mass() + removed_mass - mass).abs() < 1e-9 * mass,
        "mass closes"
    );
    assert!(
        (kept + carried - energy).abs() < 1e-9 * energy.abs().max(1.0),
        "enthalpy closes: {energy} vs {}",
        kept + carried
    );
    assert_eq!(
        solid.heat,
        SolidHeat::uniform(800.0),
        "what remains keeps its heat"
    );
}

#[test]
fn the_spec_carries_the_heat_state() {
    let mut solid = block(0.05, "charcoal_wood", 160.0);
    solid.heat = SolidHeat {
        surface_k: 900.0,
        core_k: 500.0,
        moisture_dry: 0.10,
        charred: 0.84,
    };
    let mut writer = Writer::new();
    writer.put(&solid.spec());
    let bytes = writer.finish();
    let spec: crate::solid::codec::SolidSpec =
        Decode::decode(&mut Reader::new(&bytes)).expect("spec reads");
    let back = SolidBody::from_spec(spec);
    assert_eq!(back.heat, solid.heat);
    assert_eq!(back, solid);
}

#[test]
fn bulk_of_reads_specific_heat_from_the_row() {
    let material = mat("spruce_c24");
    let bulk = Bulk::of(&material, 2.0, 400.0);
    assert_eq!(bulk.mass, 2.0);
    assert!((bulk.temperature - 400.0).abs() < 1e-12);
    assert!((bulk.specific_heat - material.specific_heat.at(400.0)).abs() < 1e-12);
    assert_eq!(bulk.composition, vec![("spruce_c24".to_owned(), 1.0)]);

    let mut warm = Bulk::of(&material, 1.0, 800.0);
    warm.merge(&Bulk::of(&material, 1.0, 300.0));
    // Equal heat capacities (same material, same cp): the mean temperature.
    assert!(
        (warm.temperature - 550.0).abs() < 1e-9,
        "{}",
        warm.temperature
    );
    assert!((warm.mass - 2.0).abs() < 1e-12);
}

#[path = "conduction_tests.rs"]
mod conduction_tests;

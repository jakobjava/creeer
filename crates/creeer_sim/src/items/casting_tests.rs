//! Solidification tests (G3.2 S6, research sections 1.9/1.10): a mould pool
//! freezes through the alloy interval, the born casting's law lands in the
//! sand-cast bronze bands (T1), shrinkage/riser books close (T2), chill
//! refines grain and raises yield over sand (T3), the alloy enthalpy curve
//! round-trips (T6), freezing time follows Chvorinov (T8), and the 10 Hz
//! step stays far inside the 5 ms worst-tick budget (perf).

use super::super::pool::LiquidPool;
use super::{CastingNode, effusivity_of};
use crate::items::kit::Densities;
use crate::solid::FaceSurface;
use crate::solid::shapes;
use creeer_data::Data;
use creeer_materials::alloy::AlloyTable;
use creeer_math::glam::DVec3;

fn densities() -> Densities {
    Densities::from_data(&Data::base()).expect("base pack loads")
}

fn bronze_kg(mass: f64, share: f64) -> Vec<(String, f64)> {
    vec![
        ("copper_c11000".to_owned(), 0.9 * mass * share),
        ("tin_white".to_owned(), 0.1 * mass * share),
    ]
}

/// A 90/10 Cu-Sn pool of `mass` kg at `temperature_k` (the realistic charge:
/// reduced copper metal with tin stirred in, research section 1.3).
fn bronze_pool(
    mass: f64,
    temperature_k: f64,
    table: &creeer_materials::MaterialTable,
) -> LiquidPool {
    LiquidPool::from_element_masses(&bronze_kg(mass, 1.0), temperature_k, table)
        .expect("the bronze pool forms from copper and tin rows")
}

/// A plate cavity: cells, volume (m^3) and contact area (m^2) of its box.
fn plate_cavity(half: DVec3) -> (Vec<crate::solid::ConvexCell>, f64, f64) {
    let cell = shapes::cell_box(DVec3::ZERO, half, FaceSurface::Natural).expect("a box cell");
    let size = half * 2.0;
    let volume = size.x * size.y * size.z;
    assert!(
        (cell.volume - volume).abs() < 1e-12,
        "cell volume is the box"
    );
    let area = 2.0 * (size.x * size.y + size.y * size.z + size.x * size.z);
    (vec![cell], volume, area)
}

/// Steps `node` at 10 Hz until frozen or `max_steps`; returns elapsed (s).
fn freeze(
    node: &mut CastingNode,
    table: &creeer_materials::MaterialTable,
    alloys: &AlloyTable,
    max_steps: usize,
) -> f64 {
    for k in 0..max_steps {
        let step = node.step(0.1, table, alloys);
        if step.frozen {
            return (k + 1) as f64 * 0.1;
        }
    }
    panic!("the pool did not freeze in {max_steps} steps");
}

fn sand_effusivity(d: &Densities) -> f64 {
    // Fired clay's effusivity (~1137 J/(m^2 K sqrt(s))) sits in the research
    // section 1.7 dry-sand band (800-1200): the sand-mould stand-in.
    effusivity_of(d.material("fired_clay").expect("fired clay row"), 293.15)
}

/// T1: 90/10 Cu-Sn cast in a sand (fired-clay effusivity) mould at 1350 K:
/// the born solid's synthesised law lands in the section 1.10 sand-cast
/// bands (E 105-115 GPa, yield 100-180 MPa, UTS 250-350 MPa, elong 10-20 %).
/// The poured mass is the cavity's sound mass less the section 1.9.2
/// liquid+solidification shrinkage (5 % of volume, mid-band).
#[test]
fn a_sand_cast_bronze_law_lands_in_the_110_bands() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let (cells, volume, area) = plate_cavity(DVec3::new(0.03, 0.03, 0.003));
    let sound = alloys
        .sound_density(&bronze_kg(1.0, 1.0))
        .expect("sound density");
    let poured = sound * volume * 0.95;
    let pool = bronze_pool(poured, 1350.0, table);
    let mut node =
        CastingNode::new(pool, area, sand_effusivity(&d), 293.15, table, &alloys).expect("node");
    let frozen_in = freeze(&mut node, table, &alloys, 5000);
    let (solid, book) = node
        .finish(&cells, volume, table, &alloys)
        .expect("a frozen pool finishes into a casting");
    assert!(
        solid.material.starts_with("Cu-Sn"),
        "material {}",
        solid.material
    );
    assert!(
        solid
            .alloy
            .iter()
            .any(|(n, f)| n == "tin_white" && (f - 0.1).abs() < 1e-9),
        "alloy carries the tin share: {:?}",
        solid.alloy
    );
    // Born at the solidus, hot: it will cool as an ordinary hot solid.
    assert!(
        (solid.heat.surface_k - 1103.15).abs() < 40.0,
        "born at {} K, solidus 1103 K (froze in {frozen_in:.1} s)",
        solid.heat.surface_k
    );
    assert!(
        (book.poured_kg - poured).abs() < 1e-12,
        "mass in is mass born"
    );
    let law = d.law_for_solid(&solid).expect("the born law resolves");
    let e = law.e_par.expect("E") / 1e9;
    assert!((105.0..=115.0).contains(&e), "E {e} GPa");
    let y = law.yield_strength / 1e6;
    assert!((100.0..=180.0).contains(&y), "yield {y} MPa");
    let u = law.ultimate / 1e6;
    assert!((250.0..=350.0).contains(&u), "UTS {u} MPa");
    assert!(
        (0.10..=0.20).contains(&law.elongation),
        "elongation {}",
        law.elongation
    );
}

/// T2: shrinkage book closes. The unfed casting's mass deficit against the
/// sound solid of its born (shrunk) volume equals the deficit computed from
/// cavity volume and poured mass; a riser still liquid at freeze end (and
/// of larger modulus) feeds exactly that deficit out of its own mass —
/// casting mass + riser remaining = poured + riser, nothing created.
#[test]
fn shrinkage_deficit_closes_and_the_riser_feeds_it() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let (cells, volume, area) = plate_cavity(DVec3::new(0.04, 0.04, 0.005));
    let sound = alloys.sound_density(&bronze_kg(1.0, 1.0)).unwrap();
    // Poured 10 % short of the cavity's sound mass: an unfed drawdown.
    let poured = sound * volume * 0.90;

    let mut unfed = CastingNode::new(
        bronze_pool(poured, 1350.0, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .unwrap();
    freeze(&mut unfed, table, &alloys, 5000);
    let (solid, book) = unfed.finish(&cells, volume, table, &alloys).unwrap();
    let deficit = (sound * book.born_volume_m3 - poured).max(0.0);
    assert!(deficit > 0.0, "the unfed casting is short of sound");
    assert_eq!(book.fed_kg, 0.0);
    assert!(
        (book.porosity - deficit / (sound * book.born_volume_m3)).abs() < 1e-9,
        "porosity {} is the deficit share",
        book.porosity
    );
    assert!(
        (solid.mass() - poured).abs() < 1e-12,
        "unfed mass conserved"
    );

    let mut fed_node = CastingNode::new(
        bronze_pool(poured, 1350.0, table),
        area,
        sand_effusivity(&d),
        293.15,
        table,
        &alloys,
    )
    .unwrap();
    // A liquid riser (0.05 kg of the same bronze, still fully liquid) of
    // larger modulus than the casting (V/A = 4.4 mm here).
    let riser_kg = 0.05;
    fed_node.set_riser(bronze_pool(riser_kg, 1350.0, table), 0.02);
    freeze(&mut fed_node, table, &alloys, 5000);
    let (fed_solid, fed_book) = fed_node.finish(&cells, volume, table, &alloys).unwrap();
    assert!(
        (fed_book.fed_kg - deficit).abs() < 1e-12,
        "fed {} == deficit {deficit}",
        fed_book.fed_kg
    );
    assert!(
        (fed_solid.mass() + fed_node.riser_mass_kg() - (poured + riser_kg)).abs() < 1e-12,
        "casting + riser remaining conserves the poured + riser mass"
    );
    assert!(fed_book.porosity < book.porosity, "feeding cuts porosity");
    assert!(
        fed_book.porosity.abs() < 1e-9,
        "fully fed to sound, got {}",
        fed_book.porosity
    );
}

/// T3: chill (steel effusivity ~14300, research section 1.7 iron mould) vs
/// sand (~1137), same composition and poured mass: the chill casting records
/// a far higher cooling rate, a finer DAS/grain, and a higher yield (the
/// Hall-Petch bump curve), at the same porosity.
#[test]
fn chill_refines_the_grain_and_raises_the_yield_over_sand() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let (cells, volume, area) = plate_cavity(DVec3::new(0.03, 0.03, 0.003));
    let sound = alloys.sound_density(&bronze_kg(1.0, 1.0)).unwrap();
    let poured = sound * volume * 0.95;
    let cast = |effusivity: f64| {
        let mut node = CastingNode::new(
            bronze_pool(poured, 1350.0, table),
            area,
            effusivity,
            293.15,
            table,
            &alloys,
        )
        .unwrap();
        freeze(&mut node, table, &alloys, 5000);
        let (solid, book) = node.finish(&cells, volume, table, &alloys).unwrap();
        (solid, book)
    };
    let (sand, sand_book) = cast(sand_effusivity(&d));
    let chill_e = effusivity_of(d.material("steel_s235").unwrap(), 293.15);
    // The steel row at 20 degC: sqrt(53.33 W/(m K) x 7850 kg/m^3 x
    // 439.8 J/(kg K)) ~ 13569, inside research 1.7's iron order (~14000).
    assert!(
        (12000.0..15000.0).contains(&chill_e),
        "iron effusivity {chill_e}"
    );
    let (chill, chill_book) = cast(chill_e);
    assert!(
        chill_book.cooling_rate_k_s > 4.0 * sand_book.cooling_rate_k_s,
        "cooling chill {} vs sand {}",
        chill_book.cooling_rate_k_s,
        sand_book.cooling_rate_k_s
    );
    assert!(
        (chill_book.porosity - sand_book.porosity).abs() < 0.01,
        "same porosity: {} vs {}",
        chill_book.porosity,
        sand_book.porosity
    );
    let (sand_law, chill_law) = (
        d.law_for_solid(&sand).unwrap(),
        d.law_for_solid(&chill).unwrap(),
    );
    let (g_sand, g_chill) = (
        sand_law.grain_size.expect("sand grain"),
        chill_law.grain_size.expect("chill grain"),
    );
    assert!(
        g_chill < 0.5 * g_sand,
        "grain chill {g_chill} vs sand {g_sand}"
    );
    assert!(
        chill_law.yield_strength > sand_law.yield_strength + 8.0e6,
        "yield chill {:.0} MPa vs sand {:.0} MPa",
        chill_law.yield_strength / 1e6,
        sand_law.yield_strength / 1e6
    );
}

/// T6: the alloy enthalpy curve is self-consistent (research section 1.9.1
/// enthalpy lump): cooling a bronze pool by a booked enthalpy into the mushy
/// interval and reheating by the same joules returns its temperature and
/// solid fraction to rounding.
#[test]
fn the_alloy_enthalpy_round_trip_returns_the_starting_state() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let pool = bronze_pool(0.2, 1400.0, table);
    let curve = super::alloy_curve(&pool, table, &alloys).expect("the alloy curve");
    let mass = pool.mass();
    let (t0, h0) = (pool.temperature_k(), curve.at(pool.temperature_k()) * mass);
    let drop_j = mass * 90_000.0;
    let h1 = h0 - drop_j;
    let t1 = super::super::pool::temperature_at_enthalpy(&curve, h1 / mass, t0);
    let fs1 = curve.fraction_solid(h1 / mass);
    assert!(
        (0.05..0.95).contains(&fs1),
        "the drop lands inside the mushy interval (f_s {fs1} at {t1:.1} K)"
    );
    let back = super::super::pool::temperature_at_enthalpy(&curve, h0 / mass, t1);
    assert!(
        (back - t0).abs() < 0.01,
        "round trip {t0:.3} -> {back:.3} K"
    );
    let fs_back = curve.fraction_solid(curve.at(back));
    assert!(
        (fs_back - curve.fraction_solid(h0 / mass)).abs() < 1e-9,
        "solid fraction round-trips"
    );
}

/// T8 (check, not a gate): freezing time scales with the square of the
/// casting modulus (Chvorinov, research section 1.9.1) between a cube and a
/// plate of equal volume in the same sand mould. The semi-infinite-mould
/// flux gives t ~ M^2 at a fixed interface-temperature history; the pool's
/// own cooling (its interface difference falls from pour to solidus) bends
/// the ratio, so the stated band is the squared prediction within about
/// +-40 % (2.78 -> [1.8, 4.0]).
#[test]
fn freezing_time_scales_with_modulus_squared() {
    let d = densities();
    let table = d.materials();
    let alloys = d.alloys().clone();
    let sound = alloys.sound_density(&bronze_kg(1.0, 1.0)).unwrap();
    let run = |half: DVec3| {
        let (_, volume, area) = plate_cavity(half);
        let poured = sound * volume * 0.95;
        let mut node = CastingNode::new(
            bronze_pool(poured, 1350.0, table),
            area,
            sand_effusivity(&d),
            293.15,
            table,
            &alloys,
        )
        .unwrap();
        freeze(&mut node, table, &alloys, 20000)
    };
    let cube = run(DVec3::new(0.02, 0.02, 0.02));
    let plate = run(DVec3::new(0.04, 0.04, 0.005));
    let ratio = cube / plate;
    // Moduli: cube V/A = 6.4e-5/0.0096 = 6.67 mm; plate 6.4e-5/0.016 = 4.0 mm.
    let aspect = 6.67 / 4.0_f64;
    let predicted = aspect * aspect;
    println!(
        "Chvorinov: cube {cube:.1} s, plate {plate:.1} s, ratio {ratio:.2} (squared prediction {predicted:.2})"
    );
    assert!(
        (1.8..=4.0).contains(&ratio),
        "time ratio {ratio} outside the stated band around {predicted:.2}"
    );
}

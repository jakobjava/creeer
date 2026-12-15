//! S3 continued: tin through the same code path, bronze pool mixing,
//! degenerate arms, the conversion-step budget, pack-data validation and
//! the production build path. Rig helpers live in
//! `hot_site_reduce_tests.rs` (`super::reduce_tests`).

use super::reduce_tests::{
    AMBIENT_K, GRAIN_M, kg, ore_bulk, ore_site, reduction_table, species_element_kg, species_table,
};
use super::{HotSite, SLEEP_K};
use creeer_sim::items::Bulk;
use creeer_sim::items::pool::LiquidPool;
use std::time::Instant;

#[test]
#[allow(clippy::cast_possible_truncation)] // exact multiple (1800 s at 0.1 s)
fn tin_oxide_charge_yields_a_tin_pool_through_the_same_path() {
    // 1 kg cassiterite (SnO2(cr)) + charge carbon + flux on the same
    // stratified rig (2 kg bed, 300 L/min): metallic tin accumulates in
    // the pool constituent and the Sn ledger closes (pool + SnO2 left +
    // skull residual = Sn in) to 1e-9 at the end of the arm.
    let sn_frac = species_table()
        .get("SnO2(cr)")
        .expect("cassiterite species")
        .formula
        .mass_fraction(50);
    let charge = ore_bulk(
        &[("SnO2(cr)", 1.0), ("C(gr)", 0.3), ("SiO2(a-qz)", 0.05)],
        GRAIN_M,
        AMBIENT_K,
    );
    let sn_in = 1.0 * sn_frac;
    // 200 L/min on 80 lumps: inside the stratified hearth's measured
    // stable envelope (300 L/min, and 40-lump beds at 200 L/min,
    // diverge non-finite on the pure hearth past ~1150 s — per-lump
    // burnout, escalated in the ADR addendum).
    let (mut site, d) = ore_site(200.0, 80, charge);
    let table = d.materials().clone();
    let steps = (1800.0 / 0.1) as usize;
    let mut worst_residual = 0.0f64;
    for i in 0..steps {
        site.step(0.1, &table);
        if i % 600 == 599 || i + 1 == steps {
            let pool = kg(site.charge_bulk(), "tin_white");
            let left = species_element_kg(site.charge_bulk(), 50);
            worst_residual = worst_residual.max((sn_in - pool - left).abs());
        }
    }
    let pool = kg(site.charge_bulk(), "tin_white");
    println!(
        "tin arm: Sn in {:.4} kg, pool {:.4} kg ({:.1} %), worst Sn residual {:.3e} kg, \
         final charge {:.0} C",
        sn_in,
        pool,
        100.0 * pool / sn_in,
        worst_residual,
        site.charge_temperature_k()
    );
    assert!(
        pool > 0.02,
        "tin pool formed through the reduction path ({pool:.4} kg)"
    );
    assert!(
        site.charge_temperature_k() > 800.0 + 273.15,
        "tin charge stays hot on the rig (final {:.0} C; species \
         polynomials must not be extrapolated past melting)",
        site.charge_temperature_k() - 273.15
    );
    assert!(
        worst_residual <= 1e-9,
        "Sn ledger closes to 1e-9 (worst residual {worst_residual:.3e} kg)"
    );
}

#[test]
fn bronze_pool_mixing_conserves_elements() {
    // Cu pool + Sn pool -> bronze-composition pool through the S1 pool
    // facade (the pools reduction products accumulate into): elements
    // conserved to 1e-9, composition the mass-weighted share.
    let d = super::reduce_tests::densities();
    let table = d.materials().clone();
    let cu = LiquidPool::from_element_masses(&[("copper_c11000".to_string(), 0.9)], 1400.0, &table)
        .expect("copper pool");
    let sn = LiquidPool::from_element_masses(&[("tin_white".to_string(), 0.1)], 900.0, &table)
        .expect("tin pool");
    let mut bronze = cu.clone();
    bronze.merge(&sn, &table).expect("pools merge on a curve");
    let elements = bronze.elements_kg();
    let get = |name: &str| {
        elements
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0.0, |(_, k)| *k)
    };
    println!(
        "bronze mix: Cu {:.6} kg, Sn {:.6} kg, total {:.6} kg at {:.1} K",
        get("copper_c11000"),
        get("tin_white"),
        bronze.mass(),
        bronze.temperature_k()
    );
    assert!(
        (get("copper_c11000") - 0.9).abs() <= 1e-9,
        "Cu conserved in the mix ({:.9} kg)",
        get("copper_c11000")
    );
    assert!(
        (get("tin_white") - 0.1).abs() <= 1e-9,
        "Sn conserved in the mix ({:.9} kg)",
        get("tin_white")
    );
    assert!(
        (bronze.mass() - 1.0).abs() <= 1e-9,
        "bronze pool mass conserved ({:.9} kg)",
        bronze.mass()
    );
}

#[test]
fn cold_and_carbonless_charges_convert_nothing() {
    // Degenerate arms: (a) a cold/asleep site steps nothing at all
    // (bit-identical charge); (b) a hot malachite charge with no carbon
    // source in the charge forms no metallic copper (the crucible gas
    // cycle has no carbon to regenerate CO from).
    let d = super::reduce_tests::densities();
    let table = d.materials().clone();
    // Cold arm: the ore rig at ambient bed and charge temperatures.
    let cold_charge = ore_bulk(&[("Cu2CO3(OH)2(cr)", 0.2), ("C(gr)", 0.05)], GRAIN_M, 300.0);
    let (mut cold, _) = ore_site_at(300.0, 20, cold_charge, 300.0);
    assert!(
        cold.bed_temperature_k() < SLEEP_K && cold.charge_temperature_k() < SLEEP_K,
        "cold rig is below the sleep threshold"
    );
    let before = cold.charge_bulk().clone();
    for _ in 0..100 {
        let out = cold.step(0.1, &table);
        assert!(out.asleep, "cold ore site sleeps");
    }
    assert_eq!(
        *cold.charge_bulk(),
        before,
        "asleep ore site leaves the charge bit-identical (zero conversion)"
    );
    // Carbonless arm: malachite + flux only, hot rig, 600 s.
    let bare = ore_bulk(
        &[("Cu2CO3(OH)2(cr)", 0.5), ("SiO2(a-qz)", 0.05)],
        GRAIN_M,
        AMBIENT_K,
    );
    let (mut site, _) = ore_site(300.0, 40, bare);
    for _ in 0..6000 {
        site.step(0.1, &table);
    }
    let copper = kg(site.charge_bulk(), "copper_c11000");
    println!(
        "carbonless arm: copper pool {copper:.3e} kg after 600 s hot (charge {:.0} C)",
        site.charge_temperature_k()
    );
    assert_eq!(
        copper, 0.0,
        "no carbon source in the charge: zero metallic conversion"
    );
    let _ = d;
}

/// [`ore_site`] at a stated bed temperature (the cold arm's rig start).
fn ore_site_at(airflow_l_min: f64, n_lumps: usize, charge: Bulk, bed_k: f64) -> (HotSite, ()) {
    use creeer_sim::fuel::{FuelLump, equiv_radius};
    use creeer_sim::hearth::{Hearth, HearthConfig, HearthLump};
    use creeer_sim::heat_state::SolidHeat;
    let d = super::reduce_tests::densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let reaction = charcoal.reaction.clone().expect("bed reacts");
    let heat = SolidHeat {
        surface_k: bed_k,
        core_k: bed_k,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, charcoal.density);
    #[allow(clippy::cast_precision_loss)]
    let lumps: Vec<HearthLump> = (0..n_lumps)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, charcoal, radius),
            radius_m: radius,
            radiation_area_m2: super::reduce_tests::TOP_M2 / n_lumps as f64,
            velocity_scale: 1.0,
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT_K,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: super::reduce_tests::TOP_M2,
        wall_conductance_w_per_k: 1.0,
    };
    let hearth = Hearth::new(cfg, lumps, reaction, charcoal.emissivity).with_layer_count(4);
    let clay = d.material("fired_clay").expect("clay row");
    let site = HotSite::new(
        hearth,
        LiquidPool::from_bulk(charge),
        super::reduce_tests::EXCHANGE_M2,
        clay.emissivity,
        airflow_l_min * 1e-3 / 60.0,
    )
    .with_reduction(reduction_table(&d));
    (site, ())
}

#[test]
fn conversion_step_runs_one_convert_per_species_inside_budget() {
    // Perf (research section 4 budget: <=0.3 ms/site, <=1.2 ms for four
    // at 10 Hz; LAWS 11 worst tick 5 ms): one `Particle::convert` per
    // distinct (species, grain-class) per site-step — the malachite rig
    // has two acting species mid-run (malachite calcining, CuO reducing)
    // so the counter never exceeds 2 — and the measured 4-site step is
    // printed against the budget with a loose 10x assert (the S2 test's
    // estimator discipline under parallel load).
    let charge = || {
        ore_bulk(
            &[
                ("Cu2CO3(OH)2(cr)", 2.0),
                ("C(gr)", 0.44),
                ("SiO2(a-qz)", 0.1),
            ],
            GRAIN_M,
            AMBIENT_K,
        )
    };
    let d = super::reduce_tests::densities();
    let table = d.materials().clone();
    let mut sites: Vec<HotSite> = (0..4).map(|_| ore_site(300.0, 80, charge()).0).collect();
    for s in &mut sites {
        for _ in 0..2000 {
            s.step(0.1, &table);
        }
    }
    let mut max_converts = 0usize;
    for s in &sites {
        max_converts = max_converts.max(s.reduction_book().converts_last_step);
    }
    assert!(
        max_converts <= 2,
        "one convert per (species, grain-class): {max_converts} on the two-species rig"
    );
    assert!(max_converts >= 1, "the hot rig is converting");
    let rounds = 200usize;
    let start = Instant::now();
    for _ in 0..rounds {
        for s in &mut sites {
            s.step(0.1, &table);
        }
    }
    let ms = start.elapsed().as_secs_f64() * 1e3 / rounds as f64;
    println!("four ore sites: {ms:.3} ms per 4-site 0.1 s step (budget 1.2 ms)");
    assert!(
        ms < 12.0,
        "four-site ore step {ms:.3} ms inside 10x the 1.2 ms budget"
    );
}

#[test]
fn pack_table_rows_validate_against_species_metals_and_minerals() {
    // The hearth reduction table is pack data validated like the other
    // packs: every row's species exists, its metal is a material row,
    // its metal atoms match the species formula, calcination products
    // balance atoms against the reactant, and the malachite/cassiterite
    // densities restate the mineral rows (no second density truth).
    use super::super::hot_site_data::ReductionTable;
    let d = super::reduce_tests::densities();
    let table = reduction_table(&d);
    assert_eq!(table.len(), 3, "calcination + CuO + SnO2 rows");
    table.validate(d.materials()).expect("rows validate");
    let rocks = creeer_terrain::geology::rocks::RockTable::from_data(&creeer_data::Data::base())
        .expect("geology loads");
    let mineral_density = |name: &str| {
        rocks
            .minerals
            .iter()
            .find(|m| m.name == name)
            .map(|m| m.density)
            .unwrap_or_else(|| panic!("mineral {name}"))
    };
    assert!(
        (table.density_of("Cu2CO3(OH)2(cr)").expect("malachite row")
            - mineral_density("malachite"))
        .abs()
            < 1e-9,
        "malachite particle density is the mineral row's"
    );
    assert!(
        (table.density_of("SnO2(cr)").expect("cassiterite row") - mineral_density("cassiterite"))
            .abs()
            < 1e-9,
        "cassiterite particle density is the mineral row's"
    );
    // Made-up data drives behaviour with no code change: the same rig
    // with the CuO product-layer diffusivity cut 100x converts strictly
    // less copper in a hot preheated arm.
    let shipped = include_str!("../../../../data/hearth.ron");
    let slowed_text = shipped.replace("2e-5 m^2/s", "2e-7 m^2/s");
    assert_ne!(slowed_text, shipped, "the made-up table differs");
    let slowed = ReductionTable::parse(&slowed_text).expect("made-up table parses");
    let hot_charge = || ore_bulk(&[("CuO(cr)", 0.5), ("C(gr)", 0.2)], GRAIN_M, 1300.0);
    let copper_after = |site: &mut HotSite| {
        let t = d.materials().clone();
        for _ in 0..1200 {
            site.step(0.1, &t);
        }
        kg(site.charge_bulk(), "copper_c11000")
    };
    let (mut fast_site, _) = ore_site(300.0, 40, hot_charge());
    let fast = copper_after(&mut fast_site);
    // The slow arm carries the made-up table instead of the shipped one.
    let slow = {
        let (mut s, _) = ore_site(300.0, 40, hot_charge());
        s = s.with_reduction(slowed);
        copper_after(&mut s)
    };
    println!("data-driven arm: shipped table Cu {fast:.4} kg, slowed table Cu {slow:.4} kg");
    assert!(
        slow < fast,
        "pack data alone (diffusivity/100) slows conversion ({slow:.4} kg vs {fast:.4} kg)"
    );
}

#[test]
fn ore_charge_builds_a_stratified_site_through_production_build() {
    // The production build path (`build_hot_site`): a species-named ore
    // charge inside a crucible builds a site (4-layer stratified hearth,
    // reduction table attached) where S2 refused it for want of an alloy
    // curve, and the built site steps without panicking.
    use super::super::hot_site_build::build_hot_site;
    use creeer_math::glam::DVec3;
    use creeer_sim::items::{Form, Item, Piece};
    let d = super::reduce_tests::densities();
    let table = d.materials().clone();
    let reduction = reduction_table(&d);
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    let charge = ore_bulk(
        &[("Cu2CO3(OH)2(cr)", 0.5), ("C(gr)", 0.1)],
        GRAIN_M,
        AMBIENT_K,
    );
    // A hollow fired-clay cube crucible (the discover tests' staging).
    let mut piece = Piece::solid(
        "fired_clay",
        1900.0,
        Form::Block {
            size: DVec3::splat(0.06),
        },
    );
    piece.wall = 0.005;
    let _ = Item::Bulk(charge.clone());
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let disc = super::super::hot_site_discover::Discovered {
        crucible: creeer_net::entity::EntityId(9001),
        solid: creeer_net::entity::EntityId(9002),
        bed: creeer_net::entity::EntityId(9003),
        charge,
        bed_bulk: bed,
        piece,
        bed_row: "charcoal_wood".to_string(),
        solid_row: "fired_clay".to_string(),
        top_area_m2: top,
        solid_volume_m3: 0.02,
        surface_area_m2: 0.125,
        thickness_m: 0.1,
    };
    let mut site = build_hot_site(&disc, &d, &table, Some(&reduction))
        .expect("an ore charge builds a site (S3 lifts the S2 alloy-curve refusal)");
    let out = site.step(0.1, &table);
    println!(
        "production ore site: layers awake={} bed {:.0} C charge {:.0} C",
        out.asleep,
        out.bed_temperature_k - 273.15,
        out.charge_temperature_k - 273.15
    );
    assert!(!out.asleep, "the built ore site steps awake on a hot bed");
}

#[test]
fn invented_species_and_donor_names_convert_from_rows_alone() {
    // M4 proof: a made-up table naming a species no shipped row uses
    // (cuprite Cu2O(cr)) and an invented donor constituent ("ZzC")
    // converts with zero code change — the donor and gas names the
    // cycle books by are row data (the reductant/oxidised gas names
    // stay real hearth species: the shipped `Hearth` system subset
    // is fixed, `sys.index` lookup is API-forced). On the pre-fix
    // code the invented fields are unknown to the parser and the
    // donor lookup is the `"C(gr)"` literal, so this fails.
    use super::super::hot_site_data::ReductionTable;
    let text = r#"[
        (
            species: "Cu2O(cr)",
            kind: "reduction",
            density: "6100 kg/m^3",
            film: "0.05 m/s",
            diffusivity: "2e-5 m^2/s",
            surface_a: 200.0,
            activation: "70 kJ/mol",
            metal: "copper_c11000",
            metal_species: "Cu(cr)",
            metal_atoms: 2.0,
            co_per_mol: 1.0,
            carbon_per_mol: 0.5,
            reductant: "CO",
            oxidised: "CO2",
            donor: "ZzC",
        ),
    ]"#;
    let invented = ReductionTable::parse(text).expect("invented table parses");
    let d = super::reduce_tests::densities();
    invented
        .validate(d.materials())
        .expect("invented row validates");
    let charge = ore_bulk(&[("Cu2O(cr)", 0.5), ("ZzC", 0.2)], GRAIN_M, 1300.0);
    let (mut site, _) = ore_site(300.0, 40, charge);
    let site = site.with_reduction(invented);
    let table = d.materials().clone();
    let mut site = site;
    for _ in 0..1200 {
        site.step(0.1, &table);
    }
    let copper = kg(site.charge_bulk(), "copper_c11000");
    println!("invented-row arm: copper pool {copper:.4} kg from Cu2O + ZzC donor");
    assert!(
        copper > 0.01,
        "invented species + invented donor convert from row data alone ({copper:.4} kg)"
    );
}

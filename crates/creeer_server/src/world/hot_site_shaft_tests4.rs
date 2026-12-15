//! Shaft round-1 tests (R4 donor honesty, R6 discovery-loop perf):
//! multi-donor packs refuse loud instead of feeding silently from
//! the first donor; single-donor feeding derives its carbon from
//! the donor species' own stoichiometry; and the per-10 Hz
//! discovery+build+step tick stays inside the 5 ms worst-tick
//! budget at rig scale (clean-window estimator, R6).

use super::super::hot_site_data::ReductionTable;
use super::tests::{
    AMBIENT_K, DT, GRAIN_M, densities, kg, shaft_rig, species_table, standard_nodes,
};
use super::tests3::{staged_shaft_world, swap_rig_site};
use creeer_materials::elements::atomic_weight;
use creeer_sim::items::Bulk;
use std::time::Instant;

fn row_text(species: &str, donor: &str, carbon_per_mol: f64) -> String {
    format!(
        r#"(
            species: "{species}",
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
            carbon_per_mol: {carbon_per_mol},
            reductant: "CO",
            oxidised: "CO2",
            donor: "{donor}",
        ),"#
    )
}

#[test]
#[should_panic(expected = "donor")]
fn multi_donor_pack_refuses_shaft_feeding_loud() {
    // R4: two distinct reduction donors (C(gr) and an invented
    // ZzC) must refuse loud at shaft build — never feed silently
    // from the first donor in row order (today's behaviour).
    let text = format!(
        "[{}{}]",
        row_text("Cu2O(cr)", "C(gr)", 0.5),
        row_text("CuO(cr)", "ZzC", 0.5).replace("metal_atoms: 2.0", "metal_atoms: 1.0")
    );
    let table = ReductionTable::parse(&text).expect("two-row table parses");
    let d = densities();
    table.validate(d.materials()).expect("rows validate");
    let (site, _) = shaft_rig(200.0, 40, 950.0, standard_nodes());
    let _site = site.with_reduction(table);
}

#[test]
fn shaft_feeding_derives_donor_carbon_from_the_species_row() {
    // R4: with a single donor whose species row states its carbon
    // stoichiometry (CH4: one carbon per 16.04 g mole, fraction
    // 12.011/16.04 ≈ 0.749), the donor mass fed per kg of bed
    // carbon burnt follows that fraction — not a hard-coded
    // pure-carbon Z. The invented row burns no donor itself
    // (carbon_per_mol 0), isolating the feeding transfer.
    let text = format!("[{}]", row_text("Cu2O(cr)", "CH4", 0.0));
    let invented = ReductionTable::parse(&text).expect("invented table parses");
    let d = densities();
    invented.validate(d.materials()).expect("invented row validates");
    let frac = species_table()
        .get("CH4")
        .expect("methane species")
        .formula
        .mass_fraction(6);
    let node = |temp: f64| Bulk {
        mass: 1.5 + 1.0 + 1.5,
        composition: vec![
            ("Fe2O3(cr)".to_string(), 1.5 / 4.0),
            ("SiO2(a-qz)".to_string(), 1.0 / 4.0),
            ("CH4".to_string(), 1.5 / 4.0),
        ],
        temperature: temp,
        specific_heat: 900.0,
        grain: GRAIN_M,
        bulk_density: 1500.0,
        phase_fraction_solid: 1.0,
    };
    let nodes = vec![
        node(AMBIENT_K),
        node(AMBIENT_K),
        node(AMBIENT_K),
        node(AMBIENT_K),
    ];
    let donor_in: f64 = nodes.iter().map(|b| kg(b, "CH4")).sum();
    let (site, _) = shaft_rig(300.0, 80, 950.0, nodes);
    let mut site = site.with_reduction(invented);
    let table = d.materials().clone();
    let m_c = atomic_weight(6) * 1e-3;
    let mut carbon_burnt_kg = 0.0f64;
    for _ in 0..7200 {
        let out = site.step(DT, &table);
        carbon_burnt_kg += (out.oxidised_carbon_mol + out.gasified_carbon_mol) * m_c;
    }
    let donor_last: f64 = site
        .written_bulks()
        .iter()
        .map(|b| kg(b, "CH4"))
        .sum();
    let donor_fed_kg = donor_in - donor_last;
    println!(
        "donor derivation: carbon burnt {carbon_burnt_kg:.4} kg, donor fed \
         {donor_fed_kg:.4} kg (ratio {:.3}, species fraction {frac:.3}; \
         pure-carbon feeding would read 1.000)",
        donor_fed_kg / carbon_burnt_kg.max(1e-30)
    );
    assert!(
        carbon_burnt_kg > 0.05,
        "the rig burnt measurable carbon ({carbon_burnt_kg:.4} kg)"
    );
    let expected = carbon_burnt_kg / frac;
    assert!(
        donor_fed_kg >= expected - 0.05 && donor_fed_kg <= expected + 1e-9,
        "donor fed {donor_fed_kg:.4} kg matches the species-stoichiometry \
         expectation {expected:.4} kg (within one feed lump of buffer)"
    );
}

#[test]
fn shaft_discovery_tick_stays_in_the_worst_tick_budget() {
    // R6: the per-10 Hz discovery/build/step loop at rig scale,
    // clean-window estimator (60-round windows, first whose
    // maximum round is within budget passes). The bound asserted
    // here is the 5 ms worst server tick (LAWS 11) for the whole
    // hot_sites_step call — discovery included, as it runs in
    // play. (The ≤1.2 ms ShaftSite::step budget is T8's.)
    let (mut w, piece_id, solid_id, bed_id, staged_bed_volume) = staged_shaft_world();
    assert_eq!(w.hot.shaft_entries.len(), 1, "staged stack formed a site");
    swap_rig_site(&mut w, piece_id, solid_id, bed_id, staged_bed_volume, 200.0);
    for _ in 0..2000 {
        w.hot_sites_step(0.1);
    }
    let window = 60usize;
    let mut clean_max_ms = f64::INFINITY;
    for rep in 0..40 {
        let (mut max_us, mut total_us) = (0.0f64, 0.0f64);
        for _ in 0..window {
            let t0 = Instant::now();
            w.hot_sites_step(0.1);
            let us = t0.elapsed().as_secs_f64() * 1e6;
            total_us += us;
            if us > max_us {
                max_us = us;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let mean_ms = total_us / window as f64 / 1e3;
        let max_ms = max_us / 1e3;
        println!("discovery tick rep {rep}: mean {mean_ms:.3} ms, max {max_ms:.3} ms");
        if max_ms <= 5.0 {
            clean_max_ms = max_ms;
            break;
        }
    }
    assert!(
        clean_max_ms <= 5.0,
        "no clean 60-round discovery window in 40 reps (best max \
         {clean_max_ms:.3} ms) over the 5 ms worst-tick budget"
    );
}

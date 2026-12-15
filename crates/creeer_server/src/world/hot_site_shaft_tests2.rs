//! Shaft rig tests continued (T3/T4/T7/T8): cold run, slag window,
//! invented-row conversion, step budget. Helpers and the hot rig
//! live in `hot_site_shaft_tests.rs` (`super::tests`).

use super::super::hot_site_data::ReductionTable;
use super::ShaftSite;
use super::tests::{
    AMBIENT_K, DT, GRAIN_M, densities, kg, node_bulk, run_shaft, shaft_rig, species_element_kg,
    species_table, standard_nodes,
};
use creeer_materials::elements::atomic_weight;
use creeer_sim::hearth::oxygen_moles;
use creeer_sim::items::Bulk;
use std::time::Instant;


/// Iron in (kg) for the standard charge (6 kg Fe2O3).
pub(super) fn fe_in_kg() -> f64 {
    let frac = species_table()
        .get("Fe2O3(cr)")
        .expect("hematite species")
        .formula
        .mass_fraction(26);
    6.0 * frac
}

/// Element `z` mass fraction of fayalite (the slag constituent's
/// stoichiometry, read from the species formula).
fn fayalite_frac(z: u8) -> f64 {
    species_table()
        .get("Fe2SiO4(cr)")
        .expect("fayalite species")
        .formula
        .mass_fraction(z)
}

/// Fe ledger residual (kg): Fe in - metallic Fe everywhere -
/// fayalite Fe (pool + bloom-entrained) - Fe in species
/// constituents everywhere (T5, round-1 extended below with C/O).
pub(super) fn fe_residual(site: &ShaftSite) -> f64 {
    let written = site.written_bulks();
    let bloom_metal: f64 = written.iter().map(|b| kg(b, "iron_bloom")).sum();
    let slag_fe = (kg(site.slag_bulk(), "slag_fayalite")
        + kg(site.bloom_bulk(), "slag_fayalite"))
        * fayalite_frac(26);
    let all: Vec<&Bulk> = written.iter().collect();
    let species_fe = species_element_kg(&all, 26);
    (fe_in_kg() - bloom_metal - slag_fe - species_fe).abs()
}

/// Carbon ledger residual (kg, R3): carbon in (charge donor +
/// bed char at start) - bed char now - donor carbon in every
/// written bulk - carbon held in the layer gases - cumulative
/// exhaust carbon. Bound ≤1e-9 kg, same as Fe.
pub(super) fn c_residual(site: &ShaftSite, c_in_kg: f64, exhaust_carbon_kg: f64) -> f64 {
    let m_c = atomic_weight(6) * 1e-3;
    let bed_char: f64 = site
        .hearth
        .lumps
        .iter()
        .map(|h| {
            h.lump.char_kg()
                + h.lump.virgin_kg() * site.hearth.reaction.elements.carbon
        })
        .sum();
    let node_c: f64 = site
        .written_bulks()
        .iter()
        .map(|b| kg(b, "C(gr)"))
        .sum();
    let layer_c: f64 = site
        .hearth
        .layers
        .iter()
        .map(|l| l.carbon_moles(&site.hearth.sys))
        .sum::<f64>()
        * m_c;
    (c_in_kg - bed_char - node_c - layer_c - exhaust_carbon_kg).abs()
}

/// Oxygen ledger residual (kg, R3): solid oxygen in (species
/// constituents + fayalite) + air oxygen in, against solid
/// oxygen now (species + fayalite slag entry + bed virgin
/// oxygen) + layer gas oxygen + cumulative exhaust oxygen.
pub(super) fn o_residual(
    site: &ShaftSite,
    o_in_kg: f64,
    air_oxygen_kg: f64,
    exhaust_oxygen_kg: f64,
) -> f64 {
    let m_o = atomic_weight(8) * 1e-3;
    let written = site.written_bulks();
    let all: Vec<&Bulk> = written.iter().collect();
    let species_o = species_element_kg(&all, 8);
    let slag_o: f64 = written
        .iter()
        .map(|b| kg(b, "slag_fayalite"))
        .sum::<f64>()
        * fayalite_frac(8);
    let bed_o: f64 = site
        .hearth
        .lumps
        .iter()
        .map(|h| h.lump.virgin_kg() * site.hearth.reaction.elements.oxygen)
        .sum();
    let layer_o: f64 = site
        .hearth
        .layers
        .iter()
        .map(|l| oxygen_moles(&site.hearth.sys, &l.moles))
        .sum::<f64>()
        * m_o;
    (o_in_kg + air_oxygen_kg - species_o - slag_o - bed_o - layer_o - exhaust_oxygen_kg).abs()
}

#[test]
fn cold_shaft_leaves_unreduced_ore() {
    // T4: halved airflow — the 1.4.4 failure reproduced: bloom
    // recovery collapses and unreduced Fe2O3 remains in the shaft
    // inventories (thresholds vs the band edge, below).
    let cold = run_shaft(100.0, 10800.0);
    let frac = cold.bloom_fe_kg / cold.fe_in_kg;
    let unreduced_frac = cold.unreduced_fe2o3_fe_kg / cold.fe_in_kg;
    println!(
        "cold arm: bloom {:.1} %, unreduced Fe2O3 Fe {:.1} % of Fe in",
        100.0 * frac,
        100.0 * unreduced_frac
    );
    // Thresholds stated against the research band itself: the
    // cold recovery falls out of the 50-75 % band (low edge 0.50)
    // and over half the ore Fe is still hematite — the 1.4.4
    // cold-run failure (measured arms: hot 57.8 % bloom / 42.2 %
    // unreduced at 200 L/min; cold 40.7 % / 59.3 % at 100).
    assert!(
        frac < 0.50,
        "cold-run bloom recovery {:.3} fell out of the research band",
        frac
    );
    assert!(
        unreduced_frac > 0.50,
        "cold run leaves unreduced ore ({:.3} of Fe in still Fe2O3)",
        unreduced_frac
    );
}

#[test]
fn slag_is_liquid_only_in_the_hot_slag_node() {
    // T3: fayalite forms and its pool is liquid above the slag
    // solidus, and neither happens cold. Stated node inventories:
    // hot arm nodes preheated to 1550 K over a 1750 K lit bed;
    // cold arm the same charge at 900 K over a 950 K bed.
    let d = densities();
    let table = d.materials().clone();
    let hot_nodes = vec![
        node_bulk(0.5, 0.5, 0.3, 1500.0),
        node_bulk(0.5, 0.5, 0.3, 1550.0),
    ];
    let (mut hot, _) = shaft_rig(200.0, 80, 1750.0, hot_nodes);
    for _ in 0..300 {
        hot.step(DT, &table);
    }
    let slag = hot.slag_bulk().clone();
    let liquid_kg = slag.mass * (1.0 - slag.phase_fraction_solid);
    let formed = hot.book().formed_mol;
    println!(
        "hot slag arm: formed {formed:.4} mol, slag pool {:.4} kg at {:.0} C phase {:.3} (liquid {:.4} kg)",
        slag.mass,
        slag.temperature - 273.15,
        slag.phase_fraction_solid,
        liquid_kg
    );
    assert!(formed > 0.0, "fayalite forms in the hot slag node");
    assert!(
        liquid_kg > 0.0,
        "slag pool is (partly) liquid while its node is hot ({:.0} C)",
        slag.temperature - 273.15
    );
    // Cooled side: the same pool inventory read cold, the gate shut.
    let cold_nodes = vec![
        node_bulk(0.5, 0.5, 0.3, 900.0),
        node_bulk(0.5, 0.5, 0.3, 900.0),
    ];
    let (mut cold, _) = shaft_rig(200.0, 80, 950.0, cold_nodes);
    // Seed the cold site's pool with the hot arm's slag at 900 K.
    cold.slag.temperature = 900.0;
    cold.slag.mass = slag.mass;
    cold.slag.composition = slag.composition.clone();
    cold.slag.phase_fraction_solid = 1.0;
    for _ in 0..300 {
        cold.step(DT, &table);
    }
    let liquid_cold = cold.slag.mass * (1.0 - cold.slag.phase_fraction_solid);
    println!(
        "cold slag arm: formed {:.4} mol, liquid {:.4} kg at {:.0} C",
        cold.book().formed_mol,
        liquid_cold,
        cold.slag.temperature - 273.15
    );
    assert_eq!(
        cold.book().formed_mol,
        0.0,
        "no fayalite forms below the slag solidus gate"
    );
    assert_eq!(
        liquid_cold, 0.0,
        "no liquid fayalite while the slag node is cold"
    );
}

#[test]
fn invented_species_row_converts_in_the_shaft_with_no_code_change() {
    // T7 (LAWS 2): a made-up table — cuprite reduction to copper
    // with an invented donor constituent — converts through the
    // shaft pass from rows alone (mirrors the S3 invented arm).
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
    let d = densities();
    invented
        .validate(d.materials())
        .expect("invented row validates");
    let charge = |temp: f64| Bulk {
        mass: 0.7,
        composition: vec![
            ("Cu2O(cr)".to_string(), 0.5 / 0.7),
            ("ZzC".to_string(), 0.2 / 0.7),
        ],
        temperature: temp,
        specific_heat: 900.0,
        grain: GRAIN_M,
        bulk_density: 2500.0,
        phase_fraction_solid: 1.0,
    };
    let empty = vec![node_bulk(0.0, 0.1, 0.0, AMBIENT_K)];
    let mut nodes = empty;
    nodes.push(charge(1300.0));
    nodes.push(node_bulk(0.0, 0.1, 0.1, AMBIENT_K));
    let (site, _) = shaft_rig(300.0, 40, 950.0, nodes);
    let mut site = site.with_reduction(invented);
    let table = d.materials().clone();
    for _ in 0..1200 {
        site.step(DT, &table);
    }
    let copper: f64 = site
        .nodes()
        .iter()
        .chain([site.bloom_bulk(), site.slag_bulk(), site.residue_bulk()])
        .map(|b| kg(b, "copper_c11000"))
        .sum();
    println!("invented shaft arm: metallic copper {copper:.4} kg in 120 s");
    assert!(
        copper > 0.01,
        "invented species + donor convert in the shaft from rows alone ({copper:.4} kg)"
    );
}

#[test]
fn shaft_step_meets_the_hot_site_budget() {
    // T8: four rig-scale shafts at 10 Hz inside 1.2 ms (clean-window
    // estimator, strata/S3 precedent: 60-round windows, first whose
    // maximum round is <= budget passes; no mean, no ignore).
    let d = densities();
    let table = d.materials().clone();
    let mut sites: Vec<ShaftSite> = (0..4)
        .map(|_| shaft_rig(200.0, 80, 950.0, standard_nodes()).0)
        .collect();
    for s in &mut sites {
        for _ in 0..2000 {
            s.step(DT, &table);
        }
    }
    let window = 60usize;
    let mut clean_max_ms = f64::INFINITY;
    for rep in 0..40 {
        let (mut max_us, mut total_us) = (0.0f64, 0.0f64);
        for _ in 0..window {
            let t0 = Instant::now();
            for s in &mut sites {
                s.step(DT, &table);
            }
            let us = t0.elapsed().as_secs_f64() * 1e6;
            total_us += us;
            if us > max_us {
                max_us = us;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let mean_ms = total_us / window as f64 / 1e3;
        let max_ms = max_us / 1e3;
        println!("four shafts rep {rep}: mean {mean_ms:.3} ms, max {max_ms:.3} ms");
        if max_ms <= 1.2 {
            clean_max_ms = max_ms;
            break;
        }
    }
    assert!(
        clean_max_ms <= 1.2,
        "no clean 60-round window in 40 reps (best max {clean_max_ms:.3} ms) over the 1.2 ms budget"
    );
}

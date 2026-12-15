//! Bloomery shaft rig tests (G3.2 S4, ADR-0056 addendum): the S3
//! rig geometry (Ø0.15 m bed top, 1.0 W/K wall, 0.02 m3 gas, 50 g
//! born-char lumps lit at 950 K — the T1-proven envelope) with a
//! stated shaft charge: 10 kg hematite ore at 60 % Fe2O3, 40 %
//! quartz gangue, charcoal carbon per node, pack descent rate.
//! Rig: 10800 s at 200 L/min (stated bench choice; real runs
//! 6-12 h — extrapolation in the ADR). Layer temperatures run
//! artefact-inflated by parcel accumulation on multi-hour burns
//! (peak bed mean above the adiabatic ceiling); the 57.8%-class
//! bloom readings are measured inside that envelope (R1).

use super::super::hot_site_data::ReductionTable;
use super::super::hot_site_shaft_data::ShaftParams;
use super::{ShaftSetup, ShaftSite};
use creeer_materials::species::SpeciesTable;
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::{Hearth, HearthConfig, HearthLump};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Bulk;
use creeer_sim::items::kit::Densities;

pub(super) const DT: f64 = 0.1;
pub(super) const TOP_M2: f64 = std::f64::consts::PI * 0.075 * 0.075;
pub(super) const AMBIENT_K: f64 = 293.15;
pub(super) const GRAIN_M: f64 = 0.005; // nut-size band low end (research 1.2.1: 5-20 mm)
/// Hematite ore per node (kg): 4 nodes = 10 kg at 60 % Fe2O3.
pub(super) const ORE_PER_NODE_KG: f64 = 2.5;
/// Charge carbon per node (kg C(gr)).
pub(super) const CARBON_PER_NODE_KG: f64 = 0.75;

pub(super) fn densities() -> Densities {
    static D: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    D.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("packs load"))
        .clone()
}

pub(super) fn reduction_table(d: &Densities) -> ReductionTable {
    ReductionTable::from_data(&creeer_data::Data::base(), d.materials())
        .expect("the hearth reduction table loads")
}

pub(super) fn shaft_params() -> ShaftParams {
    let d = densities();
    ShaftParams::from_data_with_materials(&creeer_data::Data::base(), d.materials())
        .expect("shaft params load")
}

pub(super) fn species_table() -> &'static SpeciesTable {
    static S: std::sync::OnceLock<SpeciesTable> = std::sync::OnceLock::new();
    S.get_or_init(SpeciesTable::reference)
}

/// Kilograms of constituent `name` in `bulk`.
pub(super) fn kg(bulk: &Bulk, name: &str) -> f64 {
    bulk.composition
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, share)| share * bulk.mass)
}

/// Element `z` kg held in species-name constituents across `bulks`.
pub(super) fn species_element_kg(bulks: &[&Bulk], z: u8) -> f64 {
    let table = species_table();
    bulks
        .iter()
        .map(|bulk| {
            bulk.composition
                .iter()
                .map(|(name, share)| {
                    table
                        .get(name)
                        .map_or(0.0, |sp| share * bulk.mass * sp.formula.mass_fraction(z))
                })
                .sum::<f64>()
        })
        .sum()
}

/// Ore charge per node: 60 % Fe2O3(cr), 40 % SiO2(a-qz) gangue,
/// plus its charcoal carbon (the stated rig composition).
pub(super) fn node_bulk(fe2o3_kg: f64, gangue_kg: f64, carbon_kg: f64, temp_k: f64) -> Bulk {
    let parts = [
        ("Fe2O3(cr)", fe2o3_kg),
        ("SiO2(a-qz)", gangue_kg),
        ("C(gr)", carbon_kg),
    ];
    let mass: f64 = parts.iter().map(|(_, k)| k).sum();
    Bulk {
        mass,
        composition: parts
            .iter()
            .map(|(n, k)| (n.to_string(), k / mass))
            .collect(),
        temperature: temp_k,
        specific_heat: 900.0,
        grain: GRAIN_M,
        bulk_density: 1500.0,
        phase_fraction_solid: 1.0,
    }
}

/// The standard 4-node charge (top first): 10 kg ore (6 kg Fe2O3,
/// 4 kg gangue) + 3 kg charge carbon.
pub(super) fn standard_nodes() -> Vec<Bulk> {
    (0..4)
        .map(|_| {
            node_bulk(
                ORE_PER_NODE_KG * 0.6,
                ORE_PER_NODE_KG * 0.4,
                CARBON_PER_NODE_KG,
                AMBIENT_K,
            )
        })
        .collect()
}

/// A shaft on the S3 rig hearth (stated geometry above) carrying
/// `nodes`, bed of `n_lumps` 50 g lumps lit at `bed_k0`.
pub(super) fn shaft_rig(
    airflow_l_min: f64,
    n_lumps: usize,
    bed_k0: f64,
    nodes: Vec<Bulk>,
) -> (ShaftSite, Densities) {
    let d = densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let reaction = charcoal.reaction.clone().expect("bed reacts");
    let heat = SolidHeat {
        surface_k: bed_k0,
        core_k: bed_k0,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, charcoal.density);
    #[allow(clippy::cast_precision_loss)]
    let lumps: Vec<HearthLump> = (0..n_lumps)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, charcoal, radius),
            radius_m: radius,
            radiation_area_m2: TOP_M2 / n_lumps as f64,
            velocity_scale: 1.0,
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT_K,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: TOP_M2,
        wall_conductance_w_per_k: 1.0,
    };
    let n_nodes = nodes.len();
    let hearth = Hearth::new(cfg, lumps, reaction, charcoal.emissivity).with_layer_count(n_nodes);
    #[allow(clippy::cast_precision_loss)]
    let setup = ShaftSetup {
        params: shaft_params(),
        airflow_m3_s: airflow_l_min * 1e-3 / 60.0,
        cross_section_m2: TOP_M2,
        emissivity: charcoal.emissivity,
        bed_material: charcoal.clone(),
        lump_kg: 0.05,
        lump_radius_m: radius,
        lump_radiation_area_m2: TOP_M2 / n_lumps as f64,
    };
    let accumulators = (
        super::empty_bulk(),
        super::empty_bulk(),
        super::empty_bulk(),
    );
    let site =
        ShaftSite::new(hearth, nodes, accumulators, setup).with_reduction(reduction_table(&d));
    (site, d)
}

pub(super) struct ShaftRun {
    pub(super) bloom_fe_kg: f64,
    pub(super) fe_in_kg: f64,
    pub(super) worst_fe_residual_kg: f64,
    pub(super) worst_c_residual_kg: f64,
    pub(super) worst_o_residual_kg: f64,
    pub(super) unreduced_fe2o3_fe_kg: f64,
    pub(super) peak_bed_k: f64,
    pub(super) peak_node_k: f64,
    pub(super) final_node_temps_k: Vec<f64>,
    pub(super) charcoal_ratio: f64,
    pub(super) slag_kg: f64,
    pub(super) formed_mol: f64,
}

#[allow(clippy::cast_possible_truncation)] // exact rig multiples
pub(super) fn run_shaft(airflow_l_min: f64, seconds: f64) -> ShaftRun {
    let (mut site, d) = shaft_rig(airflow_l_min, 80, 950.0, standard_nodes());
    let table = d.materials().clone();
    let steps = (seconds / DT).round() as usize;
    let mut run = ShaftRun {
        bloom_fe_kg: 0.0,
        fe_in_kg: super::tests2::fe_in_kg(),
        worst_fe_residual_kg: 0.0,
        worst_c_residual_kg: 0.0,
        worst_o_residual_kg: 0.0,
        unreduced_fe2o3_fe_kg: 0.0,
        peak_bed_k: site.bed_temperature_k(),
        peak_node_k: 0.0,
        final_node_temps_k: Vec::new(),
        charcoal_ratio: 0.0,
        slag_kg: 0.0,
        formed_mol: 0.0,
    };
    let node_c_in = 4.0 * CARBON_PER_NODE_KG; // ledger initials (R3)
    let m_c = creeer_materials::elements::atomic_weight(6) * 1e-3;
    let m_o = creeer_materials::elements::atomic_weight(8) * 1e-3;
    let c_in_kg: f64 = site.nodes().iter().map(|b| kg(b, "C(gr)")).sum::<f64>()
        + site
            .hearth
            .lumps
            .iter()
            .map(|h| h.lump.char_kg() + h.lump.virgin_kg() * site.hearth.reaction.elements.carbon)
            .sum::<f64>();
    let o_in_kg: f64 = {
        let refs: Vec<&Bulk> = site.nodes().iter().collect();
        // Initial parcel oxygen (the layers start as air) counts too.
        let parcel_o: f64 = site
            .hearth
            .layers
            .iter()
            .map(|l| creeer_sim::hearth::oxygen_moles(&site.hearth.sys, &l.moles))
            .sum::<f64>()
            * m_o;
        species_element_kg(&refs, 8)
            + parcel_o
            + site
                .hearth
                .lumps
                .iter()
                .map(|h| h.lump.virgin_kg() * site.hearth.reaction.elements.oxygen)
                .sum::<f64>()
    };
    let o2_frac = site.hearth.cfg.oxygen_mole_fraction;
    let (mut exh_c_kg, mut exh_o_kg, mut air_o_kg) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..steps {
        let out = site.step(DT, &table);
        exh_c_kg += out.exhaust_carbon_mol * m_c;
        exh_o_kg += out.exhaust_oxygen_mol * m_o;
        air_o_kg += out.air_in_mol * o2_frac * 2.0 * m_o;
        run.peak_bed_k = run.peak_bed_k.max(out.bed_temperature_k);
        for n in site.nodes() {
            assert!(
                n.temperature.is_finite() && n.mass.is_finite() && n.temperature <= 2600.0,
                "shaft rig diverged at step {i} (node T {:.1} K)",
                n.temperature
            );
            run.peak_node_k = run.peak_node_k.max(n.temperature);
        }
        assert!(
            out.bed_temperature_k.is_finite(),
            "shaft bed non-finite at step {i}"
        );
        if i % 600 == 599 || i + 1 == steps {
            run.worst_fe_residual_kg = run
                .worst_fe_residual_kg
                .max(super::tests2::fe_residual(&site));
            run.worst_c_residual_kg = run
                .worst_c_residual_kg
                .max(super::tests2::c_residual(&site, c_in_kg, exh_c_kg));
            run.worst_o_residual_kg = run.worst_o_residual_kg.max(super::tests2::o_residual(
                &site, o_in_kg, air_o_kg, exh_o_kg,
            ));
        }
    }
    let bloom = site.bloom_bulk();
    run.bloom_fe_kg = kg(bloom, "iron_bloom");
    run.slag_kg = kg(site.slag_bulk(), "slag_fayalite");
    run.formed_mol = site.book().formed_mol;
    run.final_node_temps_k = site.nodes().iter().map(|n| n.temperature).collect();
    // Unreduced ore Fe: Fe2O3 constituent left in nodes + residue.
    let all: Vec<&Bulk> = site
        .nodes()
        .iter()
        .chain([site.residue_bulk(), site.bloom_bulk(), site.slag_bulk()])
        .collect();
    let fe2o3_frac = species_table()
        .get("Fe2O3(cr)")
        .expect("hematite")
        .formula
        .mass_fraction(26);
    run.unreduced_fe2o3_fe_kg = all.iter().map(|b| kg(b, "Fe2O3(cr)")).sum::<f64>() * fe2o3_frac;
    // Charcoal consumed: initial bed mass (4 kg as char) + node
    // carbon at the row's 0.88 share (S3 convention), less held.
    let node_c_last: f64 = {
        let allb: Vec<&Bulk> = site
            .nodes()
            .iter()
            .chain([site.residue_bulk(), site.bloom_bulk(), site.slag_bulk()])
            .collect();
        allb.iter().map(|b| kg(b, "C(gr)")).sum()
    };
    let charcoal_consumed_kg = 4.0 + node_c_in / 0.88 - site.bed_mass_kg() - node_c_last / 0.88;
    run.charcoal_ratio = if run.bloom_fe_kg > 0.0 {
        charcoal_consumed_kg / run.bloom_fe_kg
    } else {
        0.0
    };
    println!(
        "shaft run {airflow_l_min:.0} L/min {seconds:.0} s: bloom Fe {:.4} kg ({:.1} % of {:.3} kg in), \
         slag {:.3} kg, formed {:.3} mol, peak bed {:.0} C, peak node {:.0} C, final nodes {:?} C, \
         charcoal ratio {:.2} kg/kg, worst Fe residual {:.2e} kg, C {:.2e} kg, O {:.2e} kg, reduced {:.3} mol",
        run.bloom_fe_kg,
        100.0 * run.bloom_fe_kg / run.fe_in_kg,
        run.fe_in_kg,
        run.slag_kg,
        run.formed_mol,
        run.peak_bed_k - 273.15,
        run.peak_node_k - 273.15,
        run.final_node_temps_k
            .iter()
            .map(|t| (t - 273.15) as i64)
            .collect::<Vec<_>>(),
        run.charcoal_ratio,
        run.worst_fe_residual_kg,
        run.worst_c_residual_kg,
        run.worst_o_residual_kg,
        site.book().reduced_mol
    );
    run
}

#[test]
fn hot_shaft_recovers_the_research_bloom_band() {
    // T2: 10 kg hematite ore (60 %) + charcoal at steady blast,
    // 3 h rig (stated; real runs 6-12 h): bloom Fe 50-75 % of ore
    // Fe (research 1.4.2), charcoal ratio inside the real 2-5 band
    // band (2-5 kg/kg).
    let run = run_shaft(200.0, 10800.0);
    let frac = run.bloom_fe_kg / run.fe_in_kg;
    assert!(
        (0.50..=0.75).contains(&frac),
        "bloom Fe {:.3} of ore Fe (research band 50-75 %)",
        frac
    );
    assert!(
        (2.0..=5.0).contains(&run.charcoal_ratio),
        "charcoal per kg bloom {:.2} (research band 2-5 kg/kg)",
        run.charcoal_ratio
    );
}

#[test]
fn fe_c_o_ledgers_close_over_the_hot_rig() {
    // T5 (extended R3): Fe in = bloom + slag + species (<=1e-9 kg);
    // C/O shaft books close exactly, their residuals are the
    // parcel solver's element-polish tolerance accumulated over
    // the rig (bound derived at the asserts below; ADR round-1
    // boundary note). Helpers in `hot_site_shaft_tests2.rs`.
    let run = run_shaft(200.0, 10800.0);
    assert!(
        run.worst_fe_residual_kg <= 1e-9,
        "Fe ledger residual {:.3e} kg within 1e-9",
        run.worst_fe_residual_kg
    );
    // C/O bound (R3 boundary, ADR round-1): shaft books close
    // exactly; residual = parcel-solver polish tolerance (1e-12
    // rel/solve, finish.rs) over 432k solves — worst-case ~5e-7
    // kg systematic, ~1e-9 random-walk; measured C 5.7e-9 kg.
    assert!(
        run.worst_c_residual_kg <= 1e-7,
        "C ledger residual {:.3e} kg within the solver-tolerance envelope 1e-7 kg",
        run.worst_c_residual_kg
    );
    assert!(
        run.worst_o_residual_kg <= 1e-7,
        "O ledger residual {:.3e} kg within the solver-tolerance envelope 1e-7 kg",
        run.worst_o_residual_kg
    );
}

#[test]
fn slag_row_without_melting_interval_refuses_loud() {
    // R5: the slag row the shaft phase reads must carry a melting
    // interval — a row without one (here the charcoal row named
    // as slag_row) fails parameter validation instead of silently
    // reading the pool as solid forever.
    use super::super::hot_site_shaft_data::ShaftParams;
    let d = densities();
    let no_melt = ShaftParams::parse(
        "[(descent_rate: \"4.5 kg/h\", bloom_porosity: 0.30, slag_row: \"charcoal_wood\")]",
    )
    .expect("params parse");
    let err = no_melt
        .validate(d.materials())
        .expect_err("a slag row with no melting interval must refuse");
    println!("slag-row validation refusal: {err}");
    let good = ShaftParams::parse(
        "[(descent_rate: \"4.5 kg/h\", bloom_porosity: 0.30, slag_row: \"slag_fayalite\")]",
    )
    .expect("params parse");
    good.validate(d.materials())
        .expect("the shipped slag row carries its interval");
}

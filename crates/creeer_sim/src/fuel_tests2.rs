//! Fix-round-1 tests (REVIEW.md items 1, 2, 4): pyrolyse-then-oxidise
//! equivalence and dt-independence, a reaction-controlled oxidation
//! regime, and the virgin-lump adapter guard. Split from `fuel_tests`
//! for the 400-line limit (the heat_state collapse-tests pattern).

use crate::fuel::{FuelEnvironment, FuelLump, equiv_radius};
use crate::fuel_tests::{Totals, lump, mat};
use crate::heat_state::SolidHeat;
use creeer_materials::species::R;
use creeer_math::det;

const AMBIENT: f64 = 293.15;
const BATH_500C: f64 = 500.0 + 273.15;
const OXIDISE_K: f64 = 1000.0 + 273.15;

/// The oxidation-phase environment shared by the sequence and its
/// born-char comparison: existing oxidation test's temperature and film,
/// pure oxygen at 1 atm, and a 200 W/K bath link (heat-up in seconds
/// against an oxidation time scale of ~1e3-1e5 s; dt 0.1 s is stable).
fn oxidise_env() -> FuelEnvironment {
    FuelEnvironment {
        bath_k: OXIDISE_K,
        conductance_w_per_k: 200.0,
        imposed_heat_w: 0.0,
        oxygen_conc_mol_m3: 101_325.0 / (R * OXIDISE_K),
        film_m_s: 0.02,
    }
}

/// 1 kg oven-dry spruce pyrolysed at 500 °C, then oxidised 600 s.
/// The 500 °C phase carries air-strength oxygen with no film resistance:
/// at the correct char density its layer time is ~1e6 s, so oxidation
/// there is negligible (pyrolysis is inert for ledger purposes), but
/// oxygen is present while char forms — the step-3 hearth path, and the
/// path that froze the molar density at first formation on the old code.
/// Returns (lump, totals over both phases, char yield at phase 1 end,
/// initial sensible enthalpy, peak temperature at phase 1 end).
fn pyrolyse_then_oxidise(pyro_dt: f64) -> (FuelLump, Totals, f64, f64, f64) {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let mut lump = lump(1.0, &SolidHeat::uniform(AMBIENT), &material);
    let h_initial = lump.sensible_joules();
    let air_500c = 0.21 * 101_325.0 / (R * BATH_500C);
    let pyro_env = FuelEnvironment {
        bath_k: BATH_500C,
        conductance_w_per_k: 30.0,
        imposed_heat_w: 0.0,
        oxygen_conc_mol_m3: air_500c,
        film_m_s: f64::INFINITY,
    };
    let mut totals = Totals::default();
    for _ in 0..20_000 {
        if lump.virgin_kg() < 0.001 {
            break;
        }
        totals.add(&lump.step(&reaction, &pyro_env, pyro_dt));
    }
    let yield_phase1 = lump.char_kg();
    let peak_phase1 = lump.peak_k();
    let env = oxidise_env();
    for _ in 0..6000 {
        totals.add(&lump.step(&reaction, &env, 0.1));
    }
    (lump, totals, yield_phase1, h_initial, peak_phase1)
}

#[test]
fn pyrolysed_char_oxidises_like_born_char_at_the_same_state() {
    let (lump, totals, yield_phase1, h_initial, peak_phase1) = pyrolyse_then_oxidise(0.1);
    println!(
        "pyrolyse-then-oxidise: phase-1 char yield {:.4} kg, conversion after 600 s {:.4}, \
         virgin left {:.5} kg, temperature {:.0} K",
        yield_phase1,
        lump.char_conversion(),
        lump.virgin_kg(),
        lump.temperature_k()
    );
    // Phase-1 yield is peak-relative (item 6): the lump self-heats past
    // the 500 °C bath on its pyrolysis exotherm, so the expectation is
    // converted*y(peak) at the measured peak (~0.29), not the isothermal
    // FAO 0.33. Converted is within 0.1 % of 1 kg (virgin < 0.001 break),
    // hence the 2e-3 tolerance. See fuel_tests' oven test + ADR-0065.
    let material0 = mat("spruce_c24");
    let reaction0 = material0.reaction.clone().expect("spruce reacts");
    let expect_yield = reaction0.yield_at(peak_phase1);
    let rel_yield = (yield_phase1 - expect_yield).abs() / expect_yield;
    assert!(
        rel_yield <= 2e-3,
        "phase-1 yield {yield_phase1:.4} vs y(peak {peak_phase1:.0} K) {expect_yield:.4} (rel {rel_yield:e})"
    );
    assert!(
        (0.27..=0.32).contains(&yield_phase1),
        "char yield {yield_phase1:.4} of 1 kg dry (self-heated peak {peak_phase1:.0} K)"
    );
    // Absolute band at the check time (600 s of oxidation): with the
    // spruce row's layer time the right conversion is a few percent.
    let stepped = lump.char_conversion();
    assert!(
        (0.02..=0.09).contains(&stepped),
        "pyrolysed-char conversion {stepped:.4} at 600 s (band 0.02-0.09)"
    );
    // Born-char twin at the same char mass and radius (the fix-round
    // invariant): a fully charred lump whose mass is the achieved char
    // mass, at the pyrolysed lump's radius, temperature and film. (A
    // 1 kg twin with charred = yield would carry 0.68 kg of virgin fuel
    // that pyrolyses during the oxidation phase and ends with roughly
    // twice the carbon inventory — a different particle, measured 31 %
    // apart under the correct density; see the ADR fix-round note.)
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let born_heat = SolidHeat {
        surface_k: OXIDISE_K,
        core_k: OXIDISE_K,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let mut born = FuelLump::new(
        yield_phase1,
        &born_heat,
        &material,
        equiv_radius(1.0, material.density),
    );
    let env = oxidise_env();
    for _ in 0..6000 {
        born.step(&reaction, &env, 0.1);
    }
    let born_x = born.char_conversion();
    println!("born-char twin conversion at 600 s: {born_x:.4}");
    let rel = (stepped - born_x).abs() / born_x.max(1e-12);
    assert!(
        rel <= 0.30,
        "pyrolysed {stepped:.4} vs born-char {born_x:.4} (rel {rel:.3})"
    );
    // Ledgers over the whole sequence, at the house tolerances.
    let e = reaction.elements;
    let check = |name: &str, out: f64, into: f64| {
        let rel = (out - into).abs() / into.abs().max(1e-12);
        assert!(rel <= 1e-9, "{name}: out {out} vs in {into} (rel {rel:e})");
    };
    check(
        "carbon",
        lump.char_kg() + totals.vol_c + lump.virgin_kg() * e.carbon + totals.carbon_oxidised,
        e.carbon,
    );
    check(
        "hydrogen",
        totals.vol_h + lump.virgin_kg() * e.hydrogen,
        e.hydrogen,
    );
    check(
        "oxygen",
        totals.vol_o + lump.virgin_kg() * e.oxygen,
        e.oxygen,
    );
    check(
        "nitrogen",
        totals.vol_n + lump.virgin_kg() * e.nitrogen,
        e.nitrogen,
    );
    check("ash", lump.ash_kg() + lump.virgin_kg() * e.ash, e.ash);
    let vol_mass = totals.vol_c + totals.vol_h + totals.vol_o + totals.vol_n;
    let accounted = lump.mass_kg() + vol_mass + totals.carbon_oxidised + totals.water;
    assert!(
        (accounted - 1.0).abs() <= 1e-9,
        "mass ledger: accounted {accounted} of 1 kg"
    );
    let imbalance = totals.energy_imbalance(&lump, h_initial);
    assert!(imbalance <= 1e-9, "energy ledger imbalance {imbalance:e}");
}

#[test]
fn pyrolyse_then_oxidise_does_not_depend_on_the_pyrolysis_step_size() {
    let (fast, _, yield_fast, _, _) = pyrolyse_then_oxidise(0.1);
    let (slow, _, yield_slow, _, _) = pyrolyse_then_oxidise(1.0);
    let (x_fast, x_slow) = (fast.char_conversion(), slow.char_conversion());
    println!(
        "dt pair: pyrolysis dt 0.1 s -> yield {yield_fast:.4}, conversion {x_fast:.4}; \
         dt 1.0 s -> yield {yield_slow:.4}, conversion {x_slow:.4}"
    );
    let rel = (x_fast - x_slow).abs() / x_fast.max(x_slow).max(1e-12);
    assert!(
        rel <= 0.05,
        "conversions {x_fast:.4} (dt 0.1) vs {x_slow:.4} (dt 1.0), rel {rel:.3}"
    );
    // The band too: two equally frozen rates could agree with each other
    // while both saturated at full conversion (the old code's dt=0.1 arm
    // read 1.0000), so agreement alone is not independence proof.
    assert!(
        (0.02..=0.09).contains(&x_fast) && (0.02..=0.09).contains(&x_slow),
        "conversions {x_fast:.4} and {x_slow:.4} in the 0.02-0.09 band"
    );
}

#[test]
fn char_oxidation_in_a_reaction_controlled_regime() {
    // Second regime (review minor 2): 650 degC, strong film (0.2 m/s),
    // pure oxygen. There the row's surface velocity (~7.5e-3 m/s) sits
    // far below the film velocity, so the Arrhenius reaction resistance
    // — the (A, Ea) being fitted — carries most of the conversion time,
    // unlike the 1000 degC reference where it is under 1 %.
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let temp = 650.0 + 273.15;
    let film = 0.2;
    let heat = SolidHeat {
        surface_k: temp,
        core_k: temp,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let mut lump = lump(0.05, &heat, &material);
    let h_initial = lump.sensible_joules();
    let oxygen = 101_325.0 / (R * temp);
    let particle = lump.oxidation_particle(&reaction, temp, film);
    // Resistance split from the particle's own fields (the definitions
    // behind Particle::time_to): cumulative reaction-time share at the
    // closed-form conversion.
    let base = particle.density * particle.radius / (particle.b * oxygen);
    let tau_film = base / (3.0 * film);
    let tau_layer = base * particle.radius / (6.0 * particle.diffusivity);
    let tau_reaction = base / particle.surface;
    let closed = particle.convert(0.0, oxygen, 600.0);
    let reaction_time = tau_reaction * (1.0 - det::cbrt(1.0 - closed));
    let share = reaction_time / particle.time_to(closed, oxygen);
    println!(
        "reaction regime: T {temp:.0} K, surface velocity {:.4} m/s, taus film/layer/reaction \
         {tau_film:.0}/{tau_layer:.0}/{tau_reaction:.0} s, closed conversion {closed:.4}, \
         cumulative reaction share {share:.2}",
        particle.surface
    );
    assert!(
        share >= 0.5,
        "reaction share {share:.3} of conversion time (need >= 0.5)"
    );
    let env = FuelEnvironment {
        bath_k: temp,
        conductance_w_per_k: 200.0,
        imposed_heat_w: 0.0,
        oxygen_conc_mol_m3: oxygen,
        film_m_s: film,
    };
    let mut totals = Totals::default();
    for _ in 0..6000 {
        totals.add(&lump.step(&reaction, &env, 0.1));
    }
    let stepped = lump.char_conversion();
    let rel = (stepped - closed).abs() / closed;
    assert!(
        rel <= 0.30,
        "stepped {stepped:.4} vs closed form {closed:.4} (rel {rel:.3})"
    );
    // Absolute band from the fitted row at this reference (review: the
    // fit must be exercised, so the band is part of the assertion).
    assert!(
        (0.12..=0.45).contains(&closed),
        "closed-form conversion {closed:.3} at 600 s (band 0.12-0.45)"
    );
    assert!(
        lump.temperature_k() < temp + 60.0,
        "bath link holds the rig near {temp:.0} K, lump at {:.0} K",
        lump.temperature_k()
    );
    let imbalance = totals.energy_imbalance(&lump, h_initial);
    assert!(imbalance <= 1e-9, "energy ledger imbalance {imbalance:e}");
    println!(
        "reaction regime stepped conversion {stepped:.4} vs closed {closed:.4} (rel {rel:.3})"
    );
}

#[test]
fn reaction_heat_peak_rises_charge_the_secondary_loss() {
    // Telescoping invariant (step-2 review item 6): char made by pyrolysis
    // tracks converted * y(peak) — a rising peak reclassifies already-made
    // char to volatiles. External (bath) rises charge inside the pyrolysis
    // sub-step; a rise from reaction heat itself must charge too, or a
    // self-heated lump keeps char its own peak severity already forbids.
    // Two inert arms reach full conversion at the same measured peak: arm S
    // self-heats adiabatically on its pyrolysis exotherm (the row heat
    // scaled x10 — the flipped-row precedent in fuel_tests — so the
    // reaction-heat rise dominates; yield and onset are the shipped row's),
    // arm E is ramped externally to arm S's peak on the shipped row. Both
    // must leave converted * y(peak) of char, and the step energy ledger
    // must still close.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let mut hot_side = material.clone();
    hot_side
        .reaction
        .as_mut()
        .expect("spruce reacts")
        .heat_of_pyrolysis *= 10.0;
    let hot_reaction = hot_side.reaction.clone().expect("spruce reacts");

    let env_s = FuelEnvironment {
        bath_k: BATH_500C,
        conductance_w_per_k: 0.0,
        imposed_heat_w: 0.0,
        oxygen_conc_mol_m3: 0.0,
        film_m_s: f64::INFINITY,
    };
    let mut s = lump(1.0, &SolidHeat::uniform(BATH_500C), &hot_side);
    let h0s = s.sensible_joules();
    let mut totals_s = Totals::default();
    for _ in 0..20_000 {
        totals_s.add(&s.step(&hot_reaction, &env_s, 0.1));
        if s.virgin_kg() < 1e-4 {
            break;
        }
    }
    let peak_s = s.peak_k();
    let conv_s = 1.0 - s.virgin_kg();
    let char_s = s.char_kg();

    let env_e = FuelEnvironment::inert_bath(peak_s, 30.0);
    let mut e = lump(1.0, &SolidHeat::uniform(AMBIENT), &material);
    let h0e = e.sensible_joules();
    let mut totals_e = Totals::default();
    for _ in 0..20_000 {
        totals_e.add(&e.step(&reaction, &env_e, 0.1));
        if e.virgin_kg() < 1e-3 {
            break;
        }
    }
    let peak_e = e.peak_k();
    let conv_e = 1.0 - e.virgin_kg();
    let char_e = e.char_kg();

    let expect_s = conv_s * reaction.yield_at(peak_s);
    let expect_e = conv_e * reaction.yield_at(peak_e);
    println!(
        "telescoping: self-heated peak {peak_s:.0} K, converted {conv_s:.4}, \
         char {char_s:.4} vs converted*y(peak) {expect_s:.4}; external peak \
         {peak_e:.0} K, converted {conv_e:.4}, char {char_e:.4} vs {expect_e:.4}"
    );
    assert!(s.virgin_kg() < 1e-3, "self-heated arm pyrolysed fully");
    assert!(e.virgin_kg() < 1e-2, "external arm pyrolysed fully");
    // The bath arm's bath is set to the self-heated peak, but it completes
    // pyrolysis during the ramp (volatiles carry the bath heat out), so its
    // measured peak lands where it lands. The claim under test is
    // peak-relative — char = converted*y(own peak) — so exact peak equality
    // is not needed; both measured peaks sit past the 1000 °C yield point,
    // where y(peak) is the table's last value either way.
    let rel_s = (char_s - expect_s).abs() / expect_s;
    let rel_e = (char_e - expect_e).abs() / expect_e;
    assert!(
        rel_s <= 1e-6,
        "self-heated char {char_s:.4} vs converted*y(peak) {expect_s:.4} (rel {rel_s:e})"
    );
    assert!(
        rel_e <= 1e-6,
        "external char {char_e:.4} vs converted*y(peak) {expect_e:.4} (rel {rel_e:e})"
    );
    let imb_s = totals_s.energy_imbalance(&s, h0s);
    let imb_e = totals_e.energy_imbalance(&e, h0e);
    assert!(imb_s <= 1e-9, "self-heated energy ledger {imb_s:e}");
    assert!(imb_e <= 1e-9, "external energy ledger {imb_e:e}");
}

#[test]
#[should_panic(expected = "no char to oxidise")]
fn oxidation_particle_on_a_lump_with_no_char_is_refused() {
    // A virgin lump has no carbon inventory: a particle built from it
    // would carry density 0 and convert (in chem's closed form) to 1.0
    // from nothing. The fuel adapter refuses instead (fix round 1).
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let lump = lump(1.0, &SolidHeat::uniform(AMBIENT), &material);
    let _particle = lump.oxidation_particle(&reaction, OXIDISE_K, 0.02);
}

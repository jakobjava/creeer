//! G3.2 step 2 (research section 8): one lump dries, pyrolyses and
//! oxidises. Bands verbatim from the research: 500 degC inert bath char
//! yield at the lump's measured peak (the lump self-heats past the bath;
//! see the oven test); a 100 % mdb wet lump delays pyrolysis onset
//! (time to 5 % of the dry mass pyrolysed) at least 2x at the same imposed
//! heat power; char oxidation within 30 % of the Levenspiel closed form.
//! Ledgers close to 1e-9 relative (the heat_state tests' tolerance).

use crate::fuel::{FuelEnvironment, FuelLump, StepOutput, equiv_radius};
use crate::heat_state::SolidHeat;
use creeer_materials::MaterialTable;
use creeer_materials::species::R;

const AMBIENT: f64 = 293.15;
const BATH_500C: f64 = 500.0 + 273.15;

pub(crate) fn mat(id: &str) -> creeer_materials::Material {
    MaterialTable::reference()
        .get(id)
        .expect("shipped row")
        .clone()
}

pub(crate) fn lump(mass: f64, heat: &SolidHeat, material: &creeer_materials::Material) -> FuelLump {
    FuelLump::new(mass, heat, material, equiv_radius(mass, material.density))
}

#[derive(Default)]
pub(crate) struct Totals {
    pub(crate) water: f64,
    pub(crate) latent: f64,
    pub(crate) dry_pyrolysed: f64,
    pub(crate) vol_c: f64,
    pub(crate) vol_h: f64,
    pub(crate) vol_o: f64,
    pub(crate) vol_n: f64,
    pub(crate) co2: f64,
    pub(crate) oxygen: f64,
    pub(crate) carbon_oxidised: f64,
    pub(crate) pyro_heat: f64,
    pub(crate) ox_heat: f64,
    pub(crate) external: f64,
    pub(crate) departing: f64,
}

impl Totals {
    pub(crate) fn add(&mut self, o: &StepOutput) {
        self.water += o.water_kg;
        self.latent += o.latent_heat_j;
        self.dry_pyrolysed += o.dry_pyrolysed_kg;
        self.vol_c += o.volatile_elements.carbon;
        self.vol_h += o.volatile_elements.hydrogen;
        self.vol_o += o.volatile_elements.oxygen;
        self.vol_n += o.volatile_elements.nitrogen;
        self.co2 += o.co2_kg;
        self.oxygen += o.oxygen_consumed_kg;
        self.carbon_oxidised += o.carbon_oxidised_kg;
        self.pyro_heat += o.pyrolysis_heat_j;
        self.ox_heat += o.oxidation_heat_j;
        self.external += o.external_heat_j;
        self.departing += o.departing_sensible_j;
    }

    /// The step ledger of `StepOutput`: dH = external + reaction heats
    /// - latent - departing sensible, against the lump's own enthalpy.
    pub(crate) fn energy_imbalance(&self, lump: &FuelLump, h_initial: f64) -> f64 {
        let booked = self.external + self.pyro_heat + self.ox_heat - self.latent - self.departing;
        let actual = lump.sensible_joules() - h_initial;
        (actual - booked).abs() / actual.abs().max(1.0)
    }
}

#[test]
fn oven_dry_spruce_in_a_500c_inert_bath_leaves_a_third_char() {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let mut lump = lump(1.0, &SolidHeat::uniform(AMBIENT), &material);
    let h_initial = lump.sensible_joules();
    let env = FuelEnvironment::inert_bath(BATH_500C, 30.0);
    let mut totals = Totals::default();
    for _ in 0..6000 {
        totals.add(&lump.step(&reaction, &env, 0.1));
    }
    // Yield is peak-relative (row `yield_at(peak)`, telescoping): FAO's
    // 33 % at 500 °C is the isothermal value, but this lump self-heats on
    // the row's pyrolysis exotherm (+0.3 MJ/kg) well above the 773 K bath
    // (measured peak ~1036 K), so the honest expectation here is
    // converted*y(peak) ~= 0.29, not the isothermal 0.33. (Step-3 review
    // item 6: pre-fix code left the reaction-heat rise uncharged and read
    // 0.3201; ADR-0065 step-3 addendum records the change.)
    let yield_char = lump.char_kg();
    let converted = 1.0 - lump.virgin_kg();
    let expect_char = converted * reaction.yield_at(lump.peak_k());
    let rel = (yield_char - expect_char).abs() / expect_char;
    assert!(
        rel <= 1e-6,
        "char {yield_char:.4} vs converted*y(peak {:.0} K) {expect_char:.4} (rel {rel:e})",
        lump.peak_k()
    );
    assert!(
        (0.27..=0.32).contains(&yield_char),
        "char yield {yield_char:.4} kg of 1 kg dry (self-heated peak {:.0} K)",
        lump.peak_k()
    );
    assert!(lump.virgin_kg() < 0.01, "virgin left {}", lump.virgin_kg());
    assert_eq!(
        totals.carbon_oxidised, 0.0,
        "an inert bath oxidises nothing"
    );
    assert_eq!(totals.water, 0.0, "oven dry: no steam");
    // Element ledger: in (1 kg dry row composition) = char (pure C) +
    // volatiles out + virgin left + ash residue, per element.
    let e = reaction.elements;
    let check = |name: &str, out: f64, into: f64| {
        let rel = (out - into).abs() / into.abs().max(1e-12);
        assert!(rel <= 1e-9, "{name}: out {out} vs in {into} (rel {rel:e})");
    };
    check(
        "carbon",
        lump.char_kg() + totals.vol_c + lump.virgin_kg() * e.carbon,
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
    // Mass ledger: what left as volatiles is what the solid lost.
    let vol_mass = totals.vol_c + totals.vol_h + totals.vol_o + totals.vol_n;
    let lost = 1.0 - lump.mass_kg();
    assert!(
        (vol_mass - lost).abs() <= 1e-9 * lost.abs().max(1.0),
        "volatiles {vol_mass} vs solid loss {lost}"
    );
    let imbalance = totals.energy_imbalance(&lump, h_initial);
    assert!(imbalance <= 1e-9, "energy ledger imbalance {imbalance:e}");
    println!(
        "500C bath: char yield {:.2} %, virgin left {:.2} %, energy imbalance {imbalance:e}",
        yield_char * 100.0,
        lump.virgin_kg() * 100.0
    );
}

#[test]
fn a_wet_lump_delays_pyrolysis_onset_at_the_same_heat_power() {
    // Onset, stated: the time until 5 % of the dry mass has pyrolysed.
    // Both lumps carry 1 kg dry; the wet one carries 1 kg water more
    // (100 % moisture dry basis). Same imposed 1000 W into each.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let env = FuelEnvironment::imposed(1000.0, 0.0, f64::INFINITY);
    let onset = |moisture: f64, mass: f64| {
        let heat = SolidHeat {
            surface_k: AMBIENT,
            core_k: AMBIENT,
            moisture_dry: moisture,
            charred: 0.0,
        };
        let mut lump = lump(mass, &heat, &material);
        let mut t = 0.0;
        for _ in 0..40_000 {
            lump.step(&reaction, &env, 0.5);
            t += 0.5;
            if 1.0 - lump.virgin_kg() >= 0.05 {
                break;
            }
        }
        (t, lump)
    };
    let (dry_t, _dry) = onset(0.0, 1.0);
    let (wet_t, wet) = onset(1.0, 2.0);
    assert!(dry_t > 0.0 && dry_t < 5000.0, "dry onset {dry_t} s");
    assert!(
        wet_t >= 2.0 * dry_t,
        "wet onset {wet_t} s vs dry {dry_t} s (ratio {:.2})",
        wet_t / dry_t
    );
    // The mechanism is the drying: at the dry lump's onset the wet lump
    // is still paying latent heat (most of its water still in it is not
    // required — by its own onset it has dried; the delay is the cost).
    assert!(
        wet.water_kg() < 0.05,
        "wet lump dried before pyrolysing, water left {}",
        wet.water_kg()
    );
    println!(
        "onset (5 % pyrolysed) at 1000 W: dry {dry_t:.0} s, wet {wet_t:.0} s, ratio {:.2}",
        wet_t / dry_t
    );
}

#[test]
fn char_oxidation_follows_the_shrinking_core_closed_form() {
    // The fitted row (step 2): the behaviour below must come from these
    // shipped values, so pin them here as data, not code constants.
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    assert!((reaction.oxidation_activation - 150_000.0).abs() < 1.0);
    assert!((reaction.oxidation_a - 2.3e6).abs() < 1.0);
    assert!(reaction.oxidation_beta.abs() < 1e-12);
    assert!((reaction.ash_diffusivity - 1e-4).abs() < 1e-12);

    // Fully charred 50 g lump at 1000 degC in a pure-oxygen stream at
    // 1 atm (concentration stated), film coefficient 0.02 m/s (forced
    // draft scale; step 3's correlation will state it from geometry).
    let temp = 1000.0 + 273.15;
    let heat = SolidHeat {
        surface_k: temp,
        core_k: temp,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let mut lump = lump(0.05, &heat, &material);
    let h_initial = lump.sensible_joules();
    let oxygen = 101_325.0 / (R * temp);
    let film = 0.02;
    let particle = lump.oxidation_particle(&reaction, temp, film);
    let env = FuelEnvironment {
        bath_k: temp,
        conductance_w_per_k: 20.0,
        imposed_heat_w: 0.0,
        oxygen_conc_mol_m3: oxygen,
        film_m_s: film,
    };
    let mut totals = Totals::default();
    for _ in 0..6000 {
        totals.add(&lump.step(&reaction, &env, 0.1));
    }
    // Levenspiel closed form (the chem tests' pattern): conversion after
    // 600 s from the same particle, by exact inversion.
    let closed = particle.convert(0.0, oxygen, 600.0);
    let stepped = lump.char_conversion();
    let rel = (stepped - closed).abs() / closed;
    assert!(
        rel <= 0.30,
        "stepped {stepped:.4} vs closed form {closed:.4} (rel {rel:.3})"
    );
    // Absolute sanity of the fit at this reference: a 50 g lump at
    // 1000 degC in pure oxygen is roughly two-fifths burnt in 10 min
    // (full burnout inside the hour, not seconds or days).
    assert!(
        (0.2..=0.8).contains(&closed),
        "closed-form conversion {closed:.3} at 600 s"
    );
    assert!(
        lump.temperature_k() < 1600.0,
        "no thermal runaway in the rig"
    );
    assert_eq!(
        totals.dry_pyrolysed, 0.0,
        "fully charred: nothing to pyrolyse"
    );
    // Stoichiometry of what left: CO2 and O2 per carbon, from the atoms.
    let co2_per_c = (12.011 + 2.0 * 15.999) / 12.011;
    let o2_per_c = (2.0 * 15.999) / 12.011;
    assert!(
        (totals.co2 - totals.carbon_oxidised * co2_per_c).abs() <= 1e-9 * totals.co2.max(1.0),
        "CO2 {} vs carbon {}",
        totals.co2,
        totals.carbon_oxidised
    );
    assert!(
        (totals.oxygen - totals.carbon_oxidised * o2_per_c).abs() <= 1e-9 * totals.oxygen.max(1.0),
        "O2 {} vs carbon {}",
        totals.oxygen,
        totals.carbon_oxidised
    );
    let imbalance = totals.energy_imbalance(&lump, h_initial);
    assert!(imbalance <= 1e-9, "energy ledger imbalance {imbalance:e}");
    println!(
        "char oxidation at 600 s: stepped {stepped:.4}, closed form {closed:.4} \
         (rel diff {:.2} %), lump temperature {:.0} K",
        rel * 100.0,
        lump.temperature_k()
    );
}

#[test]
fn flipping_the_rows_heat_of_pyrolysis_flips_the_heats_book() {
    // Data, not code: identical lumps, one step at 500 degC adiabatic.
    // The row heat is the only difference, so the booked reaction heats
    // are exact opposites and the sensible gap is exactly their spread.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let mut flipped = material.clone();
    flipped
        .reaction
        .as_mut()
        .expect("spruce reacts")
        .heat_of_pyrolysis *= -1.0;
    let flipped_reaction = flipped.reaction.clone().expect("spruce reacts");
    let heat = SolidHeat::uniform(BATH_500C);
    let mut a = lump(1.0, &heat, &material);
    let mut b = lump(1.0, &heat, &flipped);
    let h0a = a.sensible_joules();
    let h0b = b.sensible_joules();
    let env = FuelEnvironment::imposed(0.0, 0.0, f64::INFINITY);
    let out_a = a.step(&reaction, &env, 10.0);
    let out_b = b.step(&flipped_reaction, &env, 10.0);
    assert!(
        out_a.pyrolysis_heat_j > 0.0,
        "the shipped row releases on pyrolysis"
    );
    assert!(out_b.pyrolysis_heat_j < 0.0, "the flipped row absorbs");
    let rel =
        (out_a.pyrolysis_heat_j + out_b.pyrolysis_heat_j).abs() / out_a.pyrolysis_heat_j.abs();
    assert!(rel <= 1e-9, "reaction heats {rel:e} from opposite");
    // Sensible gap = heat spread less the departing-sensible difference:
    // the shipped (exothermic) arm's temperature rises on its own heat, so
    // it also charges the secondary char loss (item 6) and departs more
    // sensible enthalpy than the flipped arm. Each arm's own ledger
    // (dH = reaction heat - departing, no external heat here) must close.
    let gap = (a.sensible_joules() - h0a) - (b.sensible_joules() - h0b);
    let spread = (out_a.pyrolysis_heat_j - out_a.departing_sensible_j)
        - (out_b.pyrolysis_heat_j - out_b.departing_sensible_j);
    let rel = (gap - spread).abs() / spread.abs();
    assert!(rel <= 1e-9, "sensible gap {rel:e} from the booked heats");
    assert_eq!(out_a.dry_pyrolysed_kg, out_b.dry_pyrolysed_kg);
}

#[test]
fn a_fuel_lump_syncs_back_to_the_solid_heat_state() {
    // Moisture and char fractions ride the dry basis as mass leaves:
    // after drying a wet lump in a hot bath its SolidHeat reads dry.
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let heat = SolidHeat {
        surface_k: AMBIENT,
        core_k: AMBIENT,
        moisture_dry: 0.5,
        charred: 0.0,
    };
    let mut lump = lump(1.5, &heat, &material);
    let env = FuelEnvironment::inert_bath(BATH_500C, 30.0);
    for _ in 0..3000 {
        lump.step(&reaction, &env, 0.1);
    }
    let state = lump.heat_state();
    assert!(state.valid(), "synced state valid: {state:?}");
    assert!(
        state.moisture_dry < 0.01,
        "dried in the bath, moisture {}",
        state.moisture_dry
    );
    assert!(
        state.charred > 0.2,
        "pyrolysed in the bath, charred {}",
        state.charred
    );
    assert!((state.surface_k - lump.temperature_k()).abs() < 1e-12);
}

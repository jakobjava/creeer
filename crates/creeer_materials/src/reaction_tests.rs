//! Step 0 of G3.2 (docs/research/g3-fire-and-heat.md §8): the reaction and
//! refractory data rows load, interpolate, and are refused when broken.
//! Well-formed rows are in `data/materials/engineering.ron` (every wood carries
//! the FAO Table 4 yield fit; charcoal, unfired/fired clay and fireclay are new).

use crate::MaterialTable;
use crate::reaction::{Elements, Reaction, Refractory, Volatiles};

const C: f64 = 273.15;

/// A well-formed softwood reaction (the shipped spruce fit), for mutations.
fn good() -> Reaction {
    Reaction {
        elements: Elements {
            carbon: 0.50,
            hydrogen: 0.06,
            oxygen: 0.43,
            nitrogen: 0.002,
            ash: 0.008,
        },
        higher_heating_value: 19.0e6,
        lower_heating_value: 17.7e6,
        heat_of_pyrolysis: -0.3e6,
        pyrolysis_onset: 280.0 + C,
        ignition_surface: 320.0 + C,
        yield_char: vec![
            (300.0 + C, 0.42),
            (500.0 + C, 0.33),
            (700.0 + C, 0.30),
            (1000.0 + C, 0.25),
        ],
        oxidation_a: 3.5e6,
        oxidation_beta: 0.0,
        oxidation_activation: 180.0e3,
        ash_diffusivity: 2.0e-6,
        volatiles: Volatiles {
            co: 0.205,
            co2: 0.345,
            h2o: 0.317,
            h2: 0.030,
            ch4: 0.100,
            n2: 0.003,
        },
        born_moisture: 1.15,
        born_char: 0.0,
    }
}

#[test]
fn the_shipped_reaction_and_refractory_rows_load() {
    let table = MaterialTable::reference();
    let charcoal = table.get("charcoal_wood").expect("charcoal row");
    let reaction = charcoal.reaction.as_ref().expect("charcoal reacts");
    // FAO Table 7 mid-band for an 84 % fixed-carbon softwood charcoal.
    assert!(
        (reaction.higher_heating_value - 32.0e6).abs() < 1.0,
        "{}",
        reaction.higher_heating_value
    );
    assert!((reaction.yield_at(500.0 + C) - 0.84).abs() < 1e-12);
    assert!((reaction.born_char - 0.84).abs() < 1e-12, "born carbonised");
    assert!(
        (reaction.born_moisture - 0.10).abs() < 1e-12,
        "reabsorbed moisture"
    );

    let spruce = table.get("spruce_green").expect("green spruce");
    let wood = spruce.reaction.as_ref().expect("wood reacts");
    assert!((wood.pyrolysis_onset - (280.0 + C)).abs() < 1e-9);
    assert!(
        (wood.born_moisture - 1.15).abs() < 1e-12,
        "sapwood water, dry basis"
    );
    assert!(
        (wood.yield_at(500.0 + C) - 0.33).abs() < 1e-12,
        "FAO Table 4"
    );

    let fired = table.get("clay_fired").expect("fired clay row");
    let refractory = fired.refractory.expect("clay is refractory data");
    assert!((refractory.service_limit - (1050.0 + C)).abs() < 1e-9);
    assert!(table.get("clay_unfired").is_some());
    assert!(table.get("fireclay").is_some());

    let granite = table.get("granite").expect("granite");
    let (at, growth) = granite
        .refractory
        .expect("granite refractory")
        .inversion
        .expect("quartz");
    assert!(
        (at - (573.0 + C)).abs() < 1e-9,
        "quartz alpha-beta inversion"
    );
    assert!((growth - 0.01).abs() < 1e-12);
}

#[test]
fn yield_char_interpolates_between_its_points() {
    let reaction = good();
    assert!(
        (reaction.yield_at(200.0 + C) - 0.42).abs() < 1e-12,
        "constant below"
    );
    assert!(
        (reaction.yield_at(400.0 + C) - 0.375).abs() < 1e-12,
        "straight between 300 and 500"
    );
    assert!(
        (reaction.yield_at(1300.0 + C) - 0.25).abs() < 1e-12,
        "constant above"
    );
}

#[test]
fn broken_reaction_rows_are_refused() {
    let mut bad = good();
    bad.elements.carbon += 0.05;
    assert!(
        bad.check(None).unwrap_err().contains("composition"),
        "sum must be 1"
    );

    let mut bad = good();
    bad.yield_char[1].1 = 0.45; // rises from 300 to 500 degC
    assert!(
        bad.check(None).unwrap_err().contains("yield"),
        "yield must not rise"
    );

    let mut bad = good();
    bad.volatiles.ch4 = 0.5; // proxy no longer sums to 1
    assert!(
        bad.check(None).unwrap_err().contains("volatile"),
        "proxy must sum to 1"
    );

    let mut bad = good();
    bad.volatiles.co = 0.317;
    bad.volatiles.h2o = 0.205; // still sums to 1, but the elements no longer close
    assert!(
        bad.check(None).unwrap_err().contains("balance"),
        "elements must close at 500 degC"
    );

    let mut bad = good();
    bad.oxidation_a = -1.0;
    assert!(
        bad.check(None).unwrap_err().contains("oxidation"),
        "rates cannot be negative"
    );

    let mut bad = good();
    bad.born_char = 1.5;
    assert!(
        bad.check(None).unwrap_err().contains("born"),
        "born fractions are fractions"
    );

    let mut bad = good();
    bad.pyrolysis_onset = 700.0 + C;
    let err = bad.check(Some(600.0 + C)).unwrap_err();
    assert!(err.contains("onset") && err.contains("service"), "{err}");
}

#[test]
fn nan_and_infinite_reaction_fields_are_refused() {
    // FIX FIRST item 5: every numeric field is finite-validated. Comparisons
    // written as `<` pass silently on NaN, so a RON NaN used to load clean.
    let mut bad = good();
    bad.volatiles.co = f64::NAN;
    let err = bad.check(None).unwrap_err();
    assert!(err.contains("volatile"), "{err}");

    let mut bad = good();
    bad.ignition_surface = f64::NAN;
    let err = bad.check(None).unwrap_err();
    assert!(err.contains("ignition"), "{err}");

    let mut bad = good();
    bad.ignition_surface = f64::INFINITY;
    let err = bad.check(None).unwrap_err();
    assert!(err.contains("ignition"), "{err}");

    let mut bad = good();
    bad.yield_char.last_mut().expect("yield points").0 = f64::NAN;
    let err = bad.check(None).unwrap_err();
    assert!(err.contains("yield"), "{err}");

    let err = good().check(Some(f64::NAN)).unwrap_err();
    assert!(err.contains("service"), "{err}");

    let bad = Refractory {
        service_limit: f64::INFINITY,
        shock_gradient: 300.0,
        inversion: None,
    };
    let err = bad.check().unwrap_err();
    assert!(err.contains("refractory"), "{err}");
}

#[test]
fn shipped_rows_carry_one_decomposition_truth_and_no_charcoal_refractory() {
    // FIX FIRST items 4 and 6a.
    let table = MaterialTable::reference();
    for m in table.all() {
        assert!(
            !(m.reaction.is_some() && m.decomposes.is_some()),
            "{} carries both `decomposes` and a reaction onset",
            m.id
        );
    }
    let spruce = table.get("spruce_c24").expect("seasoned spruce");
    assert!(
        spruce.decomposes.is_none(),
        "reaction onset is the one truth"
    );
    let onset = spruce
        .reaction
        .as_ref()
        .expect("spruce reaction")
        .pyrolysis_onset;
    assert!(
        (onset - (280.0 + C)).abs() < 1e-9,
        "280 degC onset: {onset}"
    );

    let charcoal = table.get("charcoal_wood").expect("charcoal row");
    assert!(charcoal.reaction.is_some(), "charcoal is a fuel");
    assert!(
        charcoal.refractory.is_none(),
        "charcoal is fuel, not an enclosure wall: no refractory service limit"
    );
}

#[test]
fn broken_shipped_rows_are_refused_through_parse() {
    let good_text = include_str!("../../../data/materials/engineering.ron");
    let wrong_sum = good_text.replacen("carbon: 0.50", "carbon: 0.55", 1);
    assert!(
        MaterialTable::parse(&wrong_sum)
            .unwrap_err()
            .contains("composition")
    );
    let rising = good_text.replacen("0.42", "0.20", 1);
    assert!(MaterialTable::parse(&rising).unwrap_err().contains("yield"));
    // A second decomposition temperature beside the reaction onset (item 4).
    let dual = good_text.replacen(
        "reaction: Some((",
        "decomposes: Some(\"280 °C\"), reaction: Some((",
        1,
    );
    let err = MaterialTable::parse(&dual).unwrap_err();
    assert!(err.contains("decomposes"), "{err}");
    // A NaN volatile fraction taking the real load path (item 5).
    let nan_proxy = good_text.replacen("co: 0.205", "co: NaN", 1);
    let err = MaterialTable::parse(&nan_proxy).unwrap_err();
    assert!(err.contains("volatile"), "{err}");
}

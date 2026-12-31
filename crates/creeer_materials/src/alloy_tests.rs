//! Alloy-law synthesis tests (G3.2 S6, research sections 1.3/1.9/1.10): the
//! shipped Cu-Sn curves reproduce the sand-cast bronze bands at 10 % Sn, and
//! the melting interval is the wide Cu-Sn one (not the S1 mixed-row weighted
//! sharp melt). Numbers are the research table's, pinned before the data.

use super::AlloyTable;
use creeer_data::Data;

fn bronze_90_10() -> Vec<(String, f64)> {
    vec![
        ("copper_c11000".to_owned(), 0.90),
        ("tin_white".to_owned(), 0.10),
    ]
}

#[test]
fn the_shipped_alloy_curves_parse_and_pin_the_bronze_sound_row() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("the shipped alloy curves parse");
    // Family match: 10 % Sn by mass of the base+solute pair.
    let (family, pct) = alloys
        .family_for(&bronze_90_10())
        .expect("Cu-Sn family matches a copper/tin pool");
    assert_eq!(family, "Cu-Sn");
    assert!((pct - 10.0).abs() < 1e-9, "solute percent {pct}");
    // Sound density by inverse mixing (research Appendix A): 8745 kg/m^3.
    let sound = alloys
        .sound_density(&bronze_90_10())
        .expect("sound density");
    assert!((8740.0..8760.0).contains(&sound), "sound density {sound}");
    // The wide interval (research section 1.3): solidus 830 degC, liquidus
    // 1000 degC at 10 % Sn.
    let melting = alloys.melting(&bronze_90_10()).expect("melting");
    assert!(
        (melting.solidus - (830.0 + 273.15)).abs() < 2.0,
        "{melting:?}"
    );
    assert!(
        (melting.liquidus - (1000.0 + 273.15)).abs() < 2.0,
        "{melting:?}"
    );
    assert!(
        (melting.latent_heat - 170_000.0).abs() < 1000.0,
        "{melting:?}"
    );
}

/// T1 at the table level: a sound (zero-porosity) 90/10 casting at a sand
/// cooling rate (~3 K/s through the freezing range) resolves E/yield/UTS/
/// elongation inside the research section 1.10 sand-cast bands.
#[test]
fn a_sound_sand_cooled_bronze_law_lands_in_the_110_bands() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    let sound = alloys.sound_density(&bronze_90_10()).unwrap();
    let law = alloys
        .law(&bronze_90_10(), sound, 3.0)
        .expect("the alloy law resolves");
    let e = law.e_par.expect("E present") / 1e9;
    assert!((105.0..=115.0).contains(&e), "E {e} GPa outside 105-115");
    let y = law.yield_strength / 1e6;
    assert!(
        (100.0..=180.0).contains(&y),
        "yield {y} MPa outside 100-180"
    );
    let u = law.ultimate / 1e6;
    assert!((250.0..=350.0).contains(&u), "UTS {u} MPa outside 250-350");
    assert!(
        (0.10..=0.20).contains(&law.elongation),
        "elongation {} outside 10-20 %",
        law.elongation
    );
    let h = law.hardness / 1e9;
    assert!((0.8..=1.2).contains(&h), "hardness {h} GPa outside 0.8-1.2");
}

/// Porosity moves yield/UTS/elongation far more than E (research 1.10 note,
/// data curves): at 10 % porosity (density 0.9 x sound) E falls by roughly
/// the curve's 2 % per 1 % porosity, yield by much more.
#[test]
fn porosity_knocks_yield_down_far_more_than_modulus() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    let sound = alloys.sound_density(&bronze_90_10()).unwrap();
    let clean = alloys.law(&bronze_90_10(), sound, 3.0).unwrap();
    let porous = alloys.law(&bronze_90_10(), 0.9 * sound, 3.0).unwrap();
    let e_ratio = porous.e_par.unwrap() / clean.e_par.unwrap();
    let y_ratio = porous.yield_strength / clean.yield_strength;
    assert!((0.72..=0.88).contains(&e_ratio), "E ratio {e_ratio}");
    assert!(y_ratio < 0.75, "yield ratio {y_ratio}");
    assert!(y_ratio < e_ratio - 0.05, "yield {y_ratio} vs E {e_ratio}");
}

/// Round-1 item 5 (porosity plateau): the porosity curves must keep
/// weakening past their old 0.20 end — a 30 % porous casting's law differs
/// from (is weaker than) a 20 % porous one's, never a silent clamp plateau.
#[test]
fn porosity_past_the_old_curve_end_keeps_weakening() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    let sound = alloys.sound_density(&bronze_90_10()).unwrap();
    let p20 = alloys.law(&bronze_90_10(), 0.80 * sound, 3.0).unwrap();
    let p30 = alloys.law(&bronze_90_10(), 0.70 * sound, 3.0).unwrap();
    // Material differences (not ulp rounding at the old clamp): 30 %
    // porosity is at least 5 % weaker than 20 % on every knocked property.
    assert!(
        p30.yield_strength < 0.95 * p20.yield_strength,
        "yield p30 {:.0} MPa must be materially below p20 {:.0} MPa",
        p30.yield_strength / 1e6,
        p20.yield_strength / 1e6
    );
    assert!(
        p30.e_par.unwrap() < 0.95 * p20.e_par.unwrap(),
        "E p30 must be materially below E p20 (no clamp plateau)"
    );
    assert!(
        p30.elongation < 0.95 * p20.elongation,
        "elongation p30 {} materially below p20 {}",
        p30.elongation,
        p20.elongation
    );
}

/// Round-1 item 6 (domain refusal): the Cu-Sn curves end at 12 % Sn; a 25 %
/// Sn composition is out of domain and must refuse loudly (no family, no
/// law, no melting) — never silently take the 12 % values under a new name.
/// The boundary itself (12 %) still resolves.
#[test]
fn out_of_domain_solute_refuses_instead_of_clamping() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    let bronze_75_25 = vec![
        ("copper_c11000".to_owned(), 0.75),
        ("tin_white".to_owned(), 0.25),
    ];
    assert!(
        alloys.family_for(&bronze_75_25).is_none(),
        "25 % Sn is beyond the Cu-Sn curve domain (ends 12 %)"
    );
    assert!(
        alloys.law(&bronze_75_25, 8600.0, 3.0).is_none(),
        "no law is synthesised out of domain"
    );
    assert!(
        alloys.melting(&bronze_75_25).is_none(),
        "no melting interval is synthesised out of domain"
    );
    let at_edge = vec![
        ("copper_c11000".to_owned(), 0.88),
        ("tin_white".to_owned(), 0.12),
    ];
    assert!(
        alloys.family_for(&at_edge).is_some(),
        "12 % Sn, the last curve point, still resolves"
    );
}

/// The solute alone is no alloy of the family: pure tin is cast and worked by its own row,
/// not refused as a bronze of 100 % tin.
#[test]
fn the_pure_solute_is_not_refused_as_an_alloy() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    let tin = |share: f64| {
        vec![
            ("copper_c11000".to_owned(), 1.0 - share),
            ("tin_white".to_owned(), share),
        ]
    };
    assert!(!alloys.family_domain_refused(&tin(1.0)));
    assert!(alloys.family_for(&tin(1.0)).is_none());
    assert!(alloys.family_domain_refused(&tin(0.9)));
}

/// A composition naming no family (a single shipped row, or strangers)
/// resolves no alloy law: the caller falls back, never a guessed family.
#[test]
fn an_unmatched_composition_resolves_no_family() {
    let alloys = AlloyTable::from_data(&Data::base()).expect("alloy curves parse");
    assert!(
        alloys
            .family_for(&[("bronze_sn10_cast".to_owned(), 1.0)])
            .is_none()
    );
    assert!(alloys.family_for(&[("nope".to_owned(), 1.0)]).is_none());
    assert!(
        alloys
            .law(&[("nope".to_owned(), 1.0)], 8000.0, 3.0)
            .is_none()
    );
}

//! The species data against the tables they were fitted to: JANAF (M. W. Chase, NIST-JANAF
//! Thermochemical Tables, 4th ed., 1998) and Gurvich et al. (Thermodynamic Properties of
//! Individual Substances, 4th ed.) where NASA cites them (`L` in a species' note).

use crate::species::{Phase, SpeciesTable};

/// (species, T (K), ΔH from the elements at 298.15 K plus H(T) − H(298.15) (kJ/mol),
/// S (J/(mol·K)), c_p (J/(mol·K))), from the JANAF tables but for two whose heats of formation
/// NASA took from later work: methane Gurvich's (−74.600 kJ/mol; JANAF −74.873, the Active
/// Thermochemical Tables −74.52) and OH Ruščić's (2002: 37.30 kJ/mol; JANAF 38.987), its c_p
/// Gurvich's (29.886 J/(mol·K); JANAF 29.986).
const JANAF: [(&str, f64, f64, f64, f64); 14] = [
    ("H2O", 298.15, -241.826, 188.834, 33.590),
    ("H2O", 1000.0, -241.826 + 26.000, 232.738, 41.268),
    ("H2O(L)", 298.15, -285.830, 69.950, 75.351),
    ("CO2", 298.15, -393.522, 213.795, 37.135),
    ("CO2", 1000.0, -393.522 + 33.397, 269.299, 54.308),
    ("CO", 298.15, -110.527, 197.653, 29.141),
    ("CH4", 298.15, -74.600, 186.369, 35.69),
    ("O2", 298.15, 0.0, 205.147, 29.376),
    ("O2", 2000.0, 59.199, 268.748, 37.788),
    ("N2", 298.15, 0.0, 191.609, 29.124),
    ("NH3", 298.15, -45.898, 192.774, 35.652),
    ("Fe(a)", 298.15, 0.0, 27.280, 25.094),
    ("C(gr)", 298.15, 0.0, 5.740, 8.517),
    ("OH", 298.15, 37.30, 183.708, 29.886),
];

#[test]
fn the_shipped_species_parse_and_match_janaf() {
    let table = SpeciesTable::reference();
    assert!(table.all().len() > 900, "{} species", table.all().len());
    for (name, t, h, s, cp) in JANAF {
        let sp = table.get(name).unwrap_or_else(|| panic!("{name} missing"));
        // NASA's fits reproduce the tables to a few J/mol and hundredths of J/(mol·K).
        assert!(
            (sp.h(t) / 1e3 - h).abs() < 0.05,
            "{name} at {t} K: H {} kJ/mol, JANAF {h}",
            sp.h(t) / 1e3
        );
        assert!(
            (sp.s(t) - s).abs() < 0.05,
            "{name} at {t} K: S {}, JANAF {s}",
            sp.s(t)
        );
        assert!(
            (sp.cp(t) / cp - 1.0).abs() < 2e-3,
            "{name} at {t} K: c_p {}, JANAF {cp}",
            sp.cp(t)
        );
    }
    let water = table.get("H2O").unwrap();
    // (the G3.2 estimate species are pinned in the_g32_species below)
    // From the game's atomic weights (IUPAC's abridged: mass balances add up from the same ones).
    assert!(
        (water.molar_mass - 18.015e-3).abs() < 1e-9,
        "{}",
        water.molar_mass
    );
    assert_eq!(table.get("H2O(L)").unwrap().phase, Phase::Liquid);
    assert_eq!(table.get("Fe(a)").unwrap().phase, Phase::Solid);
    assert_eq!(table.get("SiO2(a-qz)").unwrap().phase, Phase::Solid);
    assert_eq!(table.get("SiO2(L)").unwrap().phase, Phase::Liquid);
}

/// Each species' polynomials join where their ranges meet: H continuous (to the fits'
/// constraint; a jump in H would be a latent heat no phase change has). But for two, kept as
/// NASA gives them: SnS(cr) jumps by 0.092·RT at 875 K, its α→β transition within the one
/// species (a latent heat); ALN(L) by 3.03·RT at 2700 K, as Gurvich (1996) tabulates it.
#[test]
fn polynomials_join_at_their_range_boundaries() {
    let table = SpeciesTable::reference();
    let mut worst = (0.0f64, String::new());
    for sp in table.all() {
        let (low, high) = sp.range();
        let mut t = low;
        // Probe just either side of every interior boundary.
        for _ in 0..8 {
            let next = (low..high).contains(&t).then_some(t);
            let Some(t0) = next else { break };
            let boundary = (1..)
                .map(|k| t0 + f64::from(k))
                .find(|&b| (sp.cp_r(b - 1e-6) - sp.cp_r(b + 1e-6)).abs() > 1e-3 || b >= high);
            let Some(b) = boundary.filter(|&b| b < high) else {
                break;
            };
            let jump = (sp.h_rt(b - 1e-6) - sp.h_rt(b + 1e-6)).abs();
            let known = [("SnS(cr)", 0.093), ("ALN(L)", 3.04)];
            if let Some((_, most)) = known.iter().find(|(n, _)| *n == sp.name) {
                assert!(jump < *most, "{} jumps by {jump}", sp.name);
                continue;
            }
            if jump > worst.0 {
                worst = (jump, format!("{} at {b} K", sp.name));
            }
            t = b + 1.0;
        }
    }
    assert!(worst.0 < 1e-3, "H/RT jumps by {} ({})", worst.0, worst.1);
}

/// The G3.2 S0 estimate species (docs/research/g3-metal-casting.md §4 S0):
/// NASA has no malachite or fayalite entry, so these polynomials are fitted
/// estimates (flagged in species.ron and the ADR-0056 addendum) to the
/// measured heats/entropies pinned here, and to the two reaction directions
/// the furnace chemistry will rely on: malachite calcines when hot, and
/// fayalite forms from wüstite + quartz at bloomery temperature.
#[test]
fn the_g32_species() {
    let table = SpeciesTable::reference();
    let sp = |name: &str| table.get(name).unwrap_or_else(|| panic!("{name} missing"));
    // Malachite Cu2CO3(OH)2: fitted ΔHf° = −1186.6 kJ/mol (calcination
    // enthalpy 240 kJ/mol against NASA's CuO/CO2/H2O), S° = 176 J/(mol·K),
    // c_p(298) ≈ 197 J/(mol·K). The −1517 kJ/mol sometimes quoted cannot be
    // reconciled with malachite decomposing near 300 °C (ADR-0056 addendum).
    let mal = sp("Cu2CO3(OH)2(cr)");
    assert_eq!(mal.phase, Phase::Solid);
    assert!(
        (mal.molar_mass - 221.114e-3).abs() < 1e-6,
        "{}",
        mal.molar_mass
    );
    assert!(
        (mal.h(298.15) / 1e3 + 1186.6).abs() < 2.0,
        "{}",
        mal.h(298.15) / 1e3
    );
    assert!((mal.s(298.15) - 176.0).abs() < 1.0, "{}", mal.s(298.15));
    assert!((mal.cp(298.15) - 197.5).abs() < 3.0, "{}", mal.cp(298.15));
    let calcination_g =
        |t: f64| 2.0 * sp("CuO(cr)").g(t) + sp("CO2").g(t) + sp("H2O").g(t) - mal.g(t);
    assert!(
        calcination_g(298.15) > 100e3,
        "{}",
        calcination_g(298.15) / 1e3
    );
    assert!(
        calcination_g(1200.0) < 0.0,
        "{}",
        calcination_g(1200.0) / 1e3
    );
    // Fayalite Fe2SiO4: fitted ΔHf° = −1500 kJ/mol, S° = 142 J/(mol·K),
    // c_p(298) ≈ 175 J/(mol·K); liquid from the 1205 °C (1478 K) melting point.
    let fay = sp("Fe2SiO4(cr)");
    let fay_l = sp("Fe2SiO4(L)");
    assert_eq!(fay.phase, Phase::Solid);
    assert_eq!(fay_l.phase, Phase::Liquid);
    assert!(
        (fay.molar_mass - 203.771e-3).abs() < 1e-6,
        "{}",
        fay.molar_mass
    );
    assert!(
        (fay.h(298.15) / 1e3 + 1500.0).abs() < 2.0,
        "{}",
        fay.h(298.15) / 1e3
    );
    assert!((fay.s(298.15) - 142.0).abs() < 1.0, "{}", fay.s(298.15));
    assert!((fay.cp(298.15) - 175.1).abs() < 3.0, "{}", fay.cp(298.15));
    // 2 Fe0.947O + SiO2 + 0.106 Fe → Fe2SiO4 (atoms balance: Fe 2, Si 1, O 4):
    // ΔG < 0 at 1200 °C (1473 K), so slag forms in a bloomery-hot charge.
    let t = 1473.15;
    let dg = fay.g(t)
        - (2.0 * sp("Fe.947O(cr)").g(t) + sp("SiO2(a-qz)").g(t) + 0.106 * sp("Fe(a)").g(t));
    assert!(dg < -5e3, "fayalite formation ΔG {dg} J/mol at 1473 K");
    // The liquid joins the solid at 1478 K with ΔH_fus = 85 kJ/mol.
    let fus = fay_l.h(1478.15) - fay.h(1478.15);
    assert!((fus - 85e3).abs() < 1e3, "{fus}");
    assert!(fay_l.g(1400.0) > fay.g(1400.0), "solid wins cold");
    assert!(fay_l.g(1600.0) < fay.g(1600.0), "liquid wins hot");
}

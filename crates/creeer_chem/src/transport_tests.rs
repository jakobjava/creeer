//! Gas viscosities and conductivities against reference data at 300 K (E. W. Lemmon and
//! R. T. Jacobsen, Int. J. Thermophys. 25, 2004, for N₂, O₂, Ar and air; NIST's REFPROP
//! values for CO₂, CH₄, H₂, He) and steam's at 400 K (IAPWS). Measured: η within 2.5 %, λ of the
//! polyatomic gases 4–8 % high (the modified Eucken correction's bias), the rest within 1 %.

use crate::System;
use crate::real::{liquid_volume, second_virial};
use crate::transport::{mixture, pure};
use creeer_data::manifest::Manifest;
use creeer_data::{Data, Pack};
use creeer_materials::species::SpeciesTable;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[test]
fn pure_gases_follow_their_reference_viscosities() {
    let table = SpeciesTable::reference();
    let sys = System::new(&table, &["N2", "O2", "Ar", "CO2", "CH4", "H2", "He", "H2O"]).unwrap();
    for (name, t, eta_ref, lambda_ref) in [
        ("N2", 300.0, 17.89e-6, 0.02597),
        ("O2", 300.0, 20.65e-6, 0.02648),
        ("Ar", 300.0, 22.74e-6, 0.01772),
        ("CO2", 300.0, 15.02e-6, 0.01681),
        ("CH4", 300.0, 11.17e-6, 0.03415),
        ("H2", 300.0, 8.96e-6, 0.1853),
        ("He", 300.0, 19.95e-6, 0.1559),
        ("H2O", 400.0, 13.34e-6, 0.02664),
    ] {
        let (eta, lambda) = pure(&sys, sys.index(name).unwrap(), t).unwrap();
        assert!(
            (eta / eta_ref - 1.0).abs() < 0.03,
            "{name}: η {eta}, reference {eta_ref}"
        );
        assert!(
            (lambda / lambda_ref - 1.0).abs() < 0.08,
            "{name}: λ {lambda}, reference {lambda_ref}"
        );
    }
}

/// Air as its nitrogen, oxygen and argon by Wilke's rule: 18.54 µPa·s and 26.24 mW/(m·K) at
/// 300 K (Lemmon et al.).
#[test]
fn air_mixes_to_its_viscosity_and_conductivity() {
    let table = SpeciesTable::reference();
    let sys = System::new(&table, &["N2", "O2", "Ar"]).unwrap();
    let mut moles = vec![0.0; 3];
    for (name, x) in [("N2", 0.7812), ("O2", 0.2096), ("Ar", 0.0092)] {
        moles[sys.index(name).unwrap()] = x;
    }
    let (eta, lambda) = mixture(&sys, &moles, 300.0);
    assert!((eta / 18.54e-6 - 1.0).abs() < 0.02, "η {eta}");
    assert!((lambda / 0.02624 - 1.0).abs() < 0.05, "λ {lambda}");
}

/// A pack whose species are invented here (LAWS law 2): `Inventium` states critical
/// constants (500 K, 2.5 MPa, acentric 0.20, polar 0.01/0.005), Lennard-Jones σ/ε,
/// dilute-gas coefficients and liquid-density points in its `chemistry/real.ron` row;
/// `Secondium` states only Lennard-Jones values (σ 4.0 Å, ε/k 50 K); `Plainium` states
/// no real-gas row at all.
fn invented_table() -> SpeciesTable {
    fn pack(files: [(&str, &str); 2]) -> Pack {
        Pack {
            manifest: Manifest {
                name: "base".to_owned(),
                version: "1".to_owned(),
                description: String::new(),
                requires: Vec::new(),
                remove: BTreeMap::new(),
            },
            root: PathBuf::new(),
            files: files
                .into_iter()
                .map(|(path, text)| (path.to_owned(), text.to_owned()))
                .collect(),
            binaries: BTreeMap::new(),
        }
    }
    let species = r#"[
        (name: "Inventium", atoms: [("He", 1.0)], phase: Gas, ranges: [200.0, 6000.0], polynomials: [[0.0, 0.0, 3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]], note: "invented"),
        (name: "Secondium", atoms: [("Ne", 1.0)], phase: Gas, ranges: [200.0, 6000.0], polynomials: [[0.0, 0.0, 3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]], note: "invented"),
        (name: "Plainium", atoms: [("He", 1.0)], phase: Gas, ranges: [200.0, 6000.0], polynomials: [[0.0, 0.0, 3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]], note: "invented"),
    ]"#;
    let real = r#"[
        (name: "Inventium", critical_t: Some("500 K"), critical_p: Some("2.5 MPa"), acentric: Some(0.2), polar_a: Some(0.01), polar_b: Some(0.005), virial: Some(true), rackett_z: Some(0.27), density_298: Some(900.0), lj_sigma_angstrom: Some(3.0), lj_epsilon_k: Some(120.0), steam_dilute: Some(([1.5, 2.0, 0.5, -0.2], [0.002, 0.01, 0.005, -0.002, 0.0003])), liquid_density_points: Some([(300.0, 900.0), (450.0, 700.0)])),
        (name: "Secondium", lj_sigma_angstrom: Some(4.0), lj_epsilon_k: Some(50.0)),
    ]"#;
    let data = Data::from_packs(
        pack([
            ("chemistry/species.ron", species),
            ("chemistry/real.ron", real),
        ]),
        Vec::new(),
    )
    .unwrap();
    SpeciesTable::from_data(&data).unwrap()
}

/// The made-up-material test for real-gas data (LAWS law 2): an invented species gets
/// non-ideal virial, dilute transport and liquid volume from the numbers its pack row
/// states, with no code change. Expected values are those numbers put through the
/// Tsonopoulos (1974) virial, the IAPWS dilute fits (at T/Tc = 400/500) and the
/// Chapman–Enskog equation (σ in Å as stated: in metres every viscosity would be
/// 10^20 times smaller); a species stating no row stays ideal.
#[test]
fn invented_species_get_their_nonideal_behaviour_from_their_pack_rows() {
    let table = invented_table();
    let sys = System::new(&table, &["Inventium", "Secondium", "Plainium"]).unwrap();
    let (a, b, c) = (
        sys.index("Inventium").unwrap(),
        sys.index("Secondium").unwrap(),
        sys.index("Plainium").unwrap(),
    );
    let b400 = second_virial(&sys.species[a], 400.0).unwrap();
    assert!(
        (b400 / -0.000_934_389_340_132_907_6 - 1.0).abs() < 1e-9,
        "B(400 K) {b400} m³/mol"
    );
    let (eta, lambda) = pure(&sys, a, 400.0).unwrap();
    assert!(
        (eta / 2.037_129_545_337_886_6e-5 - 1.0).abs() < 1e-9,
        "dilute η {eta} Pa·s"
    );
    assert!(
        (lambda / 0.046_734_026_103_883_76 - 1.0).abs() < 1e-9,
        "dilute λ {lambda} W/(m·K)"
    );
    let m = sys.species[a].molar_mass;
    let v375 = liquid_volume(&sys.species[a], 375.0).unwrap();
    assert!((v375 / (m / 800.0) - 1.0).abs() < 1e-12, "V(375 K) {v375}");
    let v250 = liquid_volume(&sys.species[a], 250.0).unwrap();
    assert!((v250 / (m / 900.0) - 1.0).abs() < 1e-12, "V(250 K) {v250}");
    assert_eq!(
        liquid_volume(&sys.species[a], 500.0),
        None,
        "at Tc: no liquid"
    );
    let (eta_b, _) = pure(&sys, b, 300.0).unwrap();
    assert!(
        (eta_b / 1.450_513_551_223_359e-5 - 1.0).abs() < 1e-9,
        "Lennard-Jones η {eta_b} Pa·s"
    );
    assert_eq!(second_virial(&sys.species[b], 300.0), None);
    assert_eq!(pure(&sys, c, 300.0), None);
    assert_eq!(second_virial(&sys.species[c], 300.0), None);
    assert_eq!(liquid_volume(&sys.species[c], 300.0), None);
}

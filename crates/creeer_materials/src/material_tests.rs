//! The shipped materials load, follow their standards, and obey the physics that ties their
//! properties together.

use crate::{Curve, Kind, MaterialTable};

const C: f64 = 273.15;

#[test]
fn the_shipped_materials_load() {
    let table = MaterialTable::reference();
    // 26: 16 (oak_green, hand, steel_hardened) plus the six G3.2 S0 rows
    // (tin_white, bronze_sn10_cast, iron_bloom, charcoal, fired_clay,
    // slag_fayalite) pinned in the_g32_metal_rows below, and the four G3.2
    // steps 0-1 rows (charcoal_wood, clay_unfired, clay_fired, fireclay),
    // kept distinct from the S0 charcoal/fired_clay at merge (engineering.ron).
    assert_eq!(table.all().len(), 26);
    for id in [
        "steel_s235",
        "aluminium_6061_t6",
        "copper_c11000",
        "spruce_c24",
        "spruce_bast",
        "spruce_green",
        "pine_green",
        "birch_green",
        "concrete_c30",
        "ice",
    ] {
        assert!(table.get(id).is_some(), "{id}");
    }
}

/// The G3.2 S0 metal rows (docs/research/g3-metal-casting.md §4 S0, §1.10):
/// each named row exists with its reference-round values, so a dropped or
/// revalued row fails here before any furnace code reads it. Sources and
/// bands are in engineering.ron and the ADR-0056 addendum.
#[test]
fn the_g32_metal_rows() {
    let table = MaterialTable::reference();
    let close = |id: &str, got: f64, want: f64| {
        assert!((got / want - 1.0).abs() < 1e-9, "{id}: {got} != {want}");
    };
    // (id, density kg/m³, E GPa, yield MPa, UTS MPa, hardness GPa)
    for (id, rho, e, y, u, h) in [
        ("tin_white", 7310.0, 50e9, 15e6, 30e6, 0.1e9),
        ("bronze_sn10_cast", 8750.0, 110e9, 140e6, 300e6, 1.0e9),
        ("iron_bloom", 7850.0, 200e9, 210e6, 310e6, 0.95e9),
        ("charcoal", 350.0, 0.5e9, 2e6, 2e6, 50e6),
        ("fired_clay", 1900.0, 20e9, 10e6, 10e6, 1.0e9),
        ("slag_fayalite", 3600.0, 60e9, 20e6, 20e6, 5.0e9),
    ] {
        let m = table.get(id).unwrap_or_else(|| panic!("{id} missing"));
        close(id, m.density, rho);
        close(id, m.youngs_modulus.at(293.15), e);
        close(id, m.yield_strength.at(293.15), y);
        close(id, m.ultimate_strength.at(293.15), u);
        close(id, m.law.hardness, h);
        assert!(!m.sources.is_empty(), "{id} cites no source");
    }
    // Tin melts sharp at 231.93 °C (CRC); cast 10 % bronze freezes over the
    // wide Cu–Sn interval (solidus ~830 °C, liquidus ~1000 °C), the width
    // that makes it mushy and porous-prone (research §1.3).
    let melt = |id: &str| table.get(id).unwrap().melting.expect(id);
    let tin = melt("tin_white");
    close("tin_white liquidus", tin.liquidus, 231.93 + C);
    close("tin_white solidus", tin.solidus, tin.liquidus);
    let bronze = melt("bronze_sn10_cast");
    close("bronze solidus", bronze.solidus, 830.0 + C);
    close("bronze liquidus", bronze.liquidus, 1000.0 + C);
    close("bronze latent", bronze.latent_heat, 170e3);
    // Fayalite slag is liquid at the fayalite melting point, 1205 °C.
    close(
        "slag_fayalite liquidus",
        melt("slag_fayalite").liquidus,
        1205.0 + C,
    );
    // Kinds: ductile metals, glassy slag, brittle rock-like charcoal/clay
    // (fired clay carries its compressive strength apart from its tensile).
    assert_eq!(table.get("tin_white").unwrap().kind, Kind::Metal);
    assert_eq!(table.get("bronze_sn10_cast").unwrap().kind, Kind::Metal);
    assert_eq!(table.get("iron_bloom").unwrap().kind, Kind::Metal);
    assert_eq!(table.get("slag_fayalite").unwrap().kind, Kind::Glass);
    assert_eq!(table.get("charcoal").unwrap().kind, Kind::Rock);
    assert_eq!(table.get("fired_clay").unwrap().kind, Kind::Rock);
    close(
        "fired_clay compressive",
        table.get("fired_clay").unwrap().law.f_c_par,
        40e6,
    );
    close(
        "charcoal compressive",
        table.get("charcoal").unwrap().law.f_c_par,
        5e6,
    );
}

#[test]
fn steel_follows_en_1993_1_2_in_a_fire() {
    let table = MaterialTable::reference();
    let s235 = table.get("steel_s235").unwrap();
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs();
    // Reduction factors (Table 3.1): yield 0.47 and stiffness 0.31 at 600 °C.
    assert!(close(s235.yield_strength.at(600.0 + C), 0.47 * 235e6));
    assert!(close(s235.youngs_modulus.at(600.0 + C), 0.31 * 210e9));
    // Conductivity 54 − 0.0333·θ, straight between its ends: exact anywhere on the line.
    assert!((s235.conductivity.at(400.0 + C) - (54.0 - 0.0333 * 400.0)).abs() < 0.01);
    // The heat-capacity peak of the austenite transition.
    assert!(close(s235.specific_heat.at(735.0 + C), 5000.0));
    // Interpolated between table points, constant beyond.
    assert!(close(
        s235.yield_strength.at(450.0 + C),
        0.5 * (235e6 + 183.3e6)
    ));
    assert!(close(s235.yield_strength.at(2000.0 + C), 4.7e6));
    assert!(close(s235.yield_strength.at(-40.0 + C), 235e6));
}

#[test]
fn good_conductors_obey_wiedemann_franz() {
    // Electrons carry both heat and charge in metals: k·ρ/T = L = 2.44e-8 W·Ω/K² (within the
    // scatter of alloys, whose lattice adds a little heat conduction).
    let lorenz = 2.44e-8;
    let table = MaterialTable::reference();
    for m in table.all().iter().filter(|m| m.kind == Kind::Metal) {
        let t = 20.0 + C;
        let (k, rho) = (m.conductivity.at(t), m.resistivity.at(t));
        if k < 50.0 {
            continue; // titanium alloys: lattice conduction dominates
        }
        let ratio = k * rho / t / lorenz;
        assert!(
            (0.8..1.25).contains(&ratio),
            "{}: k·ρ/(L·T) = {ratio:.2}",
            m.id
        );
    }
}

#[test]
fn isotropic_materials_have_a_poisson_ratio_between_0_and_one_half() {
    let table = MaterialTable::reference();
    for m in table.all().iter().filter(|m| m.kind != Kind::Wood) {
        for &(t, e) in m.youngs_modulus.points() {
            let nu = e / (2.0 * m.shear_modulus.at(t)) - 1.0;
            assert!(
                (0.15..0.45).contains(&nu),
                "{} at {:.0} K: ν = {nu:.3}",
                m.id,
                t
            );
        }
    }
}

#[test]
fn heat_spreads_through_metals_far_faster_than_through_wood() {
    let table = MaterialTable::reference();
    let a = |id: &str| table.get(id).unwrap().diffusivity(293.15);
    // Copper ≈ 1.1e-4 m²/s, steel ≈ 1.5e-5, wood ≈ 2e-7.
    assert!((1.0e-4..1.3e-4).contains(&a("copper_c11000")));
    assert!((1.3e-5..1.7e-5).contains(&a("steel_s235")));
    assert!((1e-7..3e-7).contains(&a("spruce_c24")));
}

#[test]
fn bad_data_is_refused() {
    let good = include_str!("../../../data/materials/engineering.ron");
    let start = good.find("    (\n        id: \"steel_s235\"").unwrap();
    let end = start + good[start..].find("\n    ),").unwrap() + 6;
    let twice = format!("[{0}, {0}]", &good[start..end]);
    assert!(MaterialTable::parse(&twice).unwrap_err().contains("twice"));
    let wrong_unit = good.replacen("density: \"7850 kg/m^3\"", "density: \"7850 kg\"", 1);
    assert!(MaterialTable::parse(&wrong_unit).is_err());
    let weak = good.replacen(
        "ultimate_strength: \"220 MPa\"",
        "ultimate_strength: \"20 MPa\"",
        1,
    );
    assert!(
        MaterialTable::parse(&weak)
            .unwrap_err()
            .contains("ultimate")
    );
    assert!(Curve::new(vec![(300.0, 1.0), (300.0, 2.0)]).is_err());
}

#[test]
fn steel_lengthens_as_en_1993_1_2_says() {
    // EN 1993-1-2 3.4.1.1: Δl/l against θ (°C), from 20 °C.
    let en = |c: f64| {
        if c < 750.0 {
            1.2e-5 * c + 0.4e-8 * c * c - 2.416e-4
        } else if c <= 860.0 {
            1.1e-2
        } else {
            2e-5 * c - 6.2e-3
        }
    };
    let table = MaterialTable::reference();
    let steel = table.get("steel_s235").unwrap();
    for c in [100.0, 400.0, 700.0, 800.0, 1000.0, 1200.0] {
        let ours = steel.expansion.integral(293.15, 273.15 + c);
        assert!((ours - en(c)).abs() < 5e-5, "{c} °C: {ours} vs {}", en(c));
    }
    // Cooling back down undoes it, exactly.
    let up = steel.expansion.integral(293.15, 900.0);
    assert!((up + steel.expansion.integral(900.0, 293.15)).abs() < 1e-18);
}

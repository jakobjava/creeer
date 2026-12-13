//! The shipped materials load, follow their standards, and obey the physics that ties their
//! properties together.

use crate::{Curve, Kind, MaterialTable};

const C: f64 = 273.15;

#[test]
fn the_shipped_materials_load() {
    let table = MaterialTable::reference();
    // 30: 26 plus the four G3 hand-work rows (pine_bast, birch_bast, oak_bast,
    // tallow) pinned in the_hand_work_material_rows below. The 26 were: 16
    // (oak_green, hand, steel_hardened) plus the six G3.2 S0 rows
    // (tin_white, bronze_sn10_cast, iron_bloom, charcoal, fired_clay,
    // slag_fayalite) pinned in the_g32_metal_rows below, and the four G3.2
    // steps 0-1 rows (charcoal_wood, clay_unfired, clay_fired, fireclay),
    // kept distinct from the S0 charcoal/fired_clay at merge (engineering.ron).
    assert_eq!(table.all().len(), 30);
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

/// One flora species row, only what the bark equality check reads
/// (`data/flora/trees.ron` `growth` is (ring width, sapwood, bark) in m),
/// scanned from the text: the species rows carry forms this crate does not
/// model, and the equality needs only the wood id and the growth triple.
fn flora_wood_and_bark(text: &str) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("wood: \"") {
        let after = &rest[at + "wood: \"".len()..];
        let wood = after[..after.find('"').expect("wood id closes")].to_owned();
        let growth_at = after.find("growth: (").expect("growth stated");
        let triple = &after[growth_at + "growth: (".len()..];
        let triple = &triple[..triple.find(')').expect("growth closes")];
        let bark: f64 = triple
            .split_whitespace()
            .last()
            .expect("bark stated")
            .parse()
            .expect("bark is a number");
        out.push((wood, bark));
        rest = after;
    }
    out
}

/// G3 hand-work packs (docs/plans/g3-trees-later.md `g3-packs-hand-tools`,
/// research `g3-hand-lumber.md` L0): each green wood's law states the species
/// bark thickness (the flora row's value, one source checked against the
/// other), a positive cambium separation energy, and the species bast
/// material the peeled strip is laid as. The thickness is a surface layer:
/// at most 50 mm, below the smallest stem radius the flora grows (birch
/// dbh 140 mm), so a unit slip cannot pose as bark.
#[test]
fn bark_law_matches_the_flora_rows() {
    let table = MaterialTable::reference();
    let flora = flora_wood_and_bark(include_str!("../../../data/flora/trees.ron"));
    assert_eq!(flora.len(), 4, "spruce, pine, birch, oak");
    for (wood, flora_bark) in &flora {
        let m = table
            .get(wood)
            .unwrap_or_else(|| panic!("{wood}: wood row missing"));
        let thickness = m
            .law
            .bark_thickness
            .unwrap_or_else(|| panic!("{wood}: no bark thickness in its law"));
        assert!(
            (thickness - flora_bark).abs() < 1e-12,
            "{wood}: law bark {thickness} m vs flora {flora_bark} m"
        );
        assert!(
            (0.0..=0.05).contains(&thickness),
            "{wood}: bark {thickness} m outside (0, 50 mm]"
        );
        let separation = m.law.bark_separation.expect("separation stated");
        assert!(
            separation > 0.0 && separation <= 1000.0,
            "{wood}: separation {separation} J/m^2 outside (0, 1000]"
        );
        let bast_id = m.bark_material.as_deref().expect("bast id stated");
        let bast = table
            .get(bast_id)
            .unwrap_or_else(|| panic!("{wood}: bast {bast_id} missing"));
        assert_eq!(bast.kind, Kind::Wood, "{wood}: bast is not a wood row");
    }
    // A sawn timber and a bast strip itself carry no bark law.
    for id in ["spruce_c24", "spruce_bast"] {
        let m = table.get(id).expect(id);
        assert!(
            m.law.bark_thickness.is_none() && m.law.bark_separation.is_none(),
            "{id}: bark stated"
        );
        assert!(m.bark_material.is_none(), "{id}: bast id stated");
    }
}

/// The bark ranges refuse unit slips and half-stated bark (the validator half
/// of the law check): a thickness of metres, a zero separation, or a
/// separation with no thickness each fail the row.
#[test]
fn bark_range_checks_refuse_bad_rows() {
    let good = include_str!("../../../data/materials/engineering.ron");
    let metres = good.replacen(
        "bark_thickness: Some(\"8 mm\")",
        "bark_thickness: Some(\"8 m\")",
        1,
    );
    assert!(
        MaterialTable::parse(&metres).unwrap_err().contains("bark"),
        "8 m of bark accepted"
    );
    let zero = good.replacen(
        "bark_separation: Some(\"4 J/m^2\")",
        "bark_separation: Some(\"0 J/m^2\")",
        1,
    );
    assert!(
        MaterialTable::parse(&zero).unwrap_err().contains("bark"),
        "zero separation accepted"
    );
    let half = good.replacen("bark_thickness: Some(\"8 mm\"), ", "", 1);
    assert!(
        MaterialTable::parse(&half).unwrap_err().contains("bark"),
        "separation without thickness accepted"
    );
}

/// LAWS law 2 pattern: an invented wood with invented bark values carries its
/// bark law with no code change (the row reads the stated numbers). The
/// invented row is the shipped spruce row renamed with its bark values
/// changed, parsed as a whole table.
#[test]
fn an_invented_wood_carries_its_own_bark_law() {
    let good = include_str!("../../../data/materials/engineering.ron");
    let mut invented = good.to_owned();
    for (from, to) in [
        ("id: \"spruce_green\"", "id: \"testwood_green\""),
        (
            "bark_thickness: Some(\"8 mm\")",
            "bark_thickness: Some(\"11 mm\")",
        ),
        (
            "bark_separation: Some(\"4 J/m^2\")",
            "bark_separation: Some(\"7 J/m^2\")",
        ),
        (
            "bark_material: Some(\"spruce_bast\")",
            "bark_material: Some(\"testwood_bast\")",
        ),
    ] {
        invented = invented.replacen(from, to, 1);
    }
    let table = MaterialTable::parse(&invented).expect("invented wood table parses");
    let m = table.get("testwood_green").expect("invented wood present");
    assert_eq!(m.law.bark_thickness, Some(0.011));
    assert_eq!(m.law.bark_separation, Some(7.0));
    assert_eq!(m.bark_material.as_deref(), Some("testwood_bast"));
}

/// The G3 hand-work material rows (research `g3-hand-lumber.md` L0,
/// `g3-shafts-and-gears.md` S0): the three species bast strips beside
/// spruce_bast, and rendered tallow (rho ~910 kg/m^3, melting through the
/// hand-to-bearing-warmth band 40-50 °C). Estimates are flagged in the rows'
/// sources; these pins keep a dropped or revalued row visible.
#[test]
fn the_hand_work_material_rows() {
    let table = MaterialTable::reference();
    for (id, rho) in [
        ("pine_bast", 600.0),
        ("birch_bast", 620.0),
        ("oak_bast", 700.0),
    ] {
        let m = table.get(id).unwrap_or_else(|| panic!("{id} missing"));
        assert!((m.density - rho).abs() < 1e-9, "{id}: density");
        assert_eq!(m.kind, Kind::Wood, "{id}");
        assert!(!m.sources.is_empty(), "{id} cites no source");
    }
    let tallow = table.get("tallow").expect("tallow missing");
    assert!((tallow.density - 910.0).abs() < 1e-9, "tallow density");
    let melt = tallow.melting.expect("tallow melts");
    assert!((melt.solidus - (40.0 + C)).abs() < 1e-9, "tallow solidus");
    assert!((melt.liquidus - (50.0 + C)).abs() < 1e-9, "tallow liquidus");
    assert!(!tallow.sources.is_empty(), "tallow cites no source");
}

/// Greased wood runs at the tallow film's coefficient (0.12, research
/// `g3-shafts-and-gears.md` S0 band 0.10-0.18), and every new hand-work
/// material carries its self pair (the validator's rule).
#[test]
fn greased_pairs_read_the_tallow_band() {
    let friction =
        crate::FrictionTable::parse(include_str!("../../../data/friction.ron")).expect("pairs");
    for wood in [
        "spruce_green",
        "pine_green",
        "birch_green",
        "oak_green",
        "spruce_c24",
    ] {
        let mu = friction
            .pair(wood, "tallow")
            .unwrap_or_else(|| panic!("{wood}/tallow pair missing"));
        assert!((mu - 0.12).abs() < 1e-12, "{wood}/tallow {mu}");
    }
    for id in ["pine_bast", "birch_bast", "oak_bast", "tallow"] {
        assert!(friction.self_mu(id).is_some(), "{id} has no self pair");
    }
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

//! FIX FIRST item 1 (REVIEW.md): a solid at or below the two-node thickness
//! whose surface and core temperatures differ must still book its exact
//! mass-weighted enthalpy. The 0.05 m charcoal board below is the branch's own
//! save-v25 fixture geometry (900 K surface, 500 K core): dropping the core
//! books m*H(900) instead of m*(0.25*H(900) + 0.75*H(500)) and invents energy
//! the moment a one-node lump or a cut ledger touches it (LAWS law 3).

use crate::heat_state::{AmbientLink, Lump, SolidHeat, enthalpy_joules, min_thickness};
use crate::solid::{FaceSurface, STEM_SIDES, SolidBase, SolidBody, SolidCut, StemRing};
use creeer_materials::MaterialTable;
use creeer_math::glam::DVec3;
use creeer_thermal::Enthalpy;

const AMBIENT: f64 = 293.15;

fn mat(id: &str) -> creeer_materials::Material {
    MaterialTable::reference()
        .get(id)
        .expect("shipped row")
        .clone()
}

/// The fixture gradient: hot shell over a cold core.
fn gradient() -> SolidHeat {
    SolidHeat {
        surface_k: 900.0,
        core_k: 500.0,
        moisture_dry: 0.10,
        charred: 0.84,
    }
}

/// Independent expectation: mass-weighted specific enthalpy over the row's
/// own enthalpy curve (25 % shell, 75 % core, as the two-node split books).
fn weighted(material: &creeer_materials::Material, mass: f64, heat: &SolidHeat) -> f64 {
    let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
    mass * (0.25 * enthalpy.at(heat.surface_k) + 0.75 * enthalpy.at(heat.core_k))
}

fn rel_close(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs().max(1.0),
        "{what}: got {got}, want {want} (rel. tol. 1e-9)"
    );
}

/// The v25 fixture solid: 0.15 x 0.05 x 2.0 m charcoal, thinnest extent 0.05 m.
fn thin_charcoal_board() -> SolidBody {
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.075, 0.025, 1.0),
            surface: FaceSurface::CutWood,
        },
        "charcoal_wood",
        160.0,
        Some(DVec3::Z),
    );
    solid.heat = gradient();
    solid
}

fn thin_stem(rings: &[(f64, f64)]) -> SolidBody {
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: rings
                .iter()
                .map(|&(z, r)| StemRing {
                    center: DVec3::new(0.0, 0.0, z),
                    radius: r,
                })
                .collect(),
            sides: STEM_SIDES,
            bark: true,
            r#gen: crate::solid::STEM_GEN,
        },
        "charcoal_wood",
        160.0,
        Some(DVec3::Z),
    );
    solid.heat = gradient();
    solid
}

#[test]
fn thin_gradient_enthalpy_books_the_mass_weighted_state() {
    let material = mat("charcoal_wood");
    let solid = thin_charcoal_board();
    assert!(
        (min_thickness(&solid) - 0.05).abs() < 1e-12,
        "fixture thickness {} m",
        min_thickness(&solid)
    );
    let want = weighted(&material, solid.mass(), &solid.heat);
    rel_close(
        enthalpy_joules(&material, solid.mass(), &solid.heat),
        want,
        "booked enthalpy of a thin gradient solid",
    );
    let lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    assert!(!lump.two_node(), "0.05 m is a one-node lump");
    rel_close(
        lump.stored_joules(),
        want,
        "one-node lump stored heat before any step",
    );
    // Charcoal's row holds cp constant (1200 J/(kg K)), so the enthalpy-mean
    // temperature is the arithmetic mass mean: 0.25*900 + 0.75*500 = 600 K.
    assert!(
        (solid.heat.enthalpy_mean_k(&material) - 600.0).abs() < 1e-6,
        "enthalpy-mean temperature {}",
        solid.heat.enthalpy_mean_k(&material)
    );
}

#[test]
fn thin_gradient_collapse_inverts_enthalpy_over_a_varying_cp() {
    // Granite's cp rises 790 -> 1000 J/(kg K) between 20 and 500 degC, so the
    // arithmetic mean (600 K) does NOT preserve enthalpy; the collapse must
    // invert the weighted enthalpy H on the row's curve instead.
    let material = mat("granite");
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.025),
            surface: FaceSurface::Natural,
        },
        "granite",
        2650.0,
        None,
    );
    solid.heat = SolidHeat {
        surface_k: 900.0,
        core_k: 500.0,
        moisture_dry: 0.0,
        charred: 0.0,
    };
    let want = weighted(&material, solid.mass(), &solid.heat);
    rel_close(
        enthalpy_joules(&material, solid.mass(), &solid.heat),
        want,
        "booked enthalpy over a varying cp",
    );
    let lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    assert!(!lump.two_node());
    rel_close(lump.stored_joules(), want, "stored heat over a varying cp");

    let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
    let h_mean = 0.25 * enthalpy.at(900.0) + 0.75 * enthalpy.at(500.0);
    let want_k = enthalpy.temperature(h_mean, 600.0);
    assert!(
        (want_k - 600.0).abs() > 1.0,
        "sanity: granite enthalpy mean {want_k} K differs from arithmetic 600 K"
    );
    assert!(
        (lump.surface_k() - want_k).abs() < 1e-4,
        "collapsed lump temperature {} K, enthalpy-inverted {want_k} K",
        lump.surface_k()
    );
}

#[test]
fn syncing_a_one_node_lump_collapses_the_gradient_without_losing_enthalpy() {
    // Intentional, documented collapse: a one-node lump holds one temperature,
    // so syncing writes that temperature to both fields. The gradient is lost
    // as information; its enthalpy must not be.
    let material = mat("charcoal_wood");
    let solid = thin_charcoal_board();
    let want = weighted(&material, solid.mass(), &solid.heat);
    let lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::StillAir,
    );
    let mut synced = solid.clone();
    lump.sync_into(&mut synced);
    assert_eq!(
        synced.heat.surface_k, synced.heat.core_k,
        "one node, one temperature"
    );
    rel_close(
        enthalpy_joules(&material, synced.mass(), &synced.heat),
        want,
        "enthalpy after the one-node collapse",
    );
}

#[test]
fn severing_a_thin_gradient_solid_keeps_mass_and_weighted_enthalpy() {
    let material = mat("charcoal_wood");
    let mut solid = thin_stem(&[(-0.6, 0.025), (0.0, 0.025), (0.6, 0.025)]);
    assert!(
        !crate::heat_state::Lump::from_solid(
            &solid,
            &material,
            AMBIENT,
            AMBIENT,
            101_325.0,
            9.81,
            AmbientLink::StillAir,
        )
        .two_node()
    );
    let (mass, want) = (solid.mass(), weighted(&material, solid.mass(), &solid.heat));
    solid.apply(SolidCut::Sever { a: 0, b: 1 });
    let parts = solid.components(&material.law);
    assert_eq!(parts.len(), 2, "the sever splits the thin stem in two");
    let mass_after: f64 = parts.iter().map(SolidBody::mass).sum();
    assert!(
        (mass_after - mass).abs() < 1e-9 * mass,
        "mass {mass} -> {mass_after}"
    );
    let energy_after: f64 = parts
        .iter()
        .map(|p| enthalpy_joules(&material, p.mass(), &p.heat))
        .sum();
    rel_close(energy_after, want, "severed fragments' weighted enthalpy");
    for part in &parts {
        assert_eq!(part.heat, gradient(), "fragments inherit the state");
    }
}

#[test]
fn cutting_a_thin_gradient_solid_books_the_removed_weighted_enthalpy() {
    let material = mat("charcoal_wood");
    let mut solid = thin_stem(&[(-0.6, 0.025), (0.6, 0.025)]);
    let (mass, want) = (solid.mass(), weighted(&material, solid.mass(), &solid.heat));
    let cut = solid.apply(SolidCut::Plane {
        point: DVec3::new(0.012, 0.0, 0.0),
        normal: DVec3::X,
        kerf: 0.01,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(cut.removed_volume > 0.0, "the slab leaves the thin stem");
    assert_eq!(solid.heat, gradient(), "what remains keeps its heat");
    let removed_mass = cut.removed_volume * solid.density;
    let kept = enthalpy_joules(&material, solid.mass(), &solid.heat);
    let carried = enthalpy_joules(&material, removed_mass, &gradient());
    rel_close(kept + carried, want, "kept + removed weighted enthalpy");
    assert!(
        (solid.mass() + removed_mass - mass).abs() < 1e-9 * mass,
        "mass closes: {mass} vs {}",
        solid.mass() + removed_mass
    );
}

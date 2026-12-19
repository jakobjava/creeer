use super::*;

#[test]
fn surface_to_core() {
    // Friction step 3: shell-booked joules migrate surface -> core inside the
    // lump, isolated (zero conductance, no surroundings): enthalpy may not
    // leave while the surface cools and the core warms, or across syncing.
    let material = mat("spruce_c24");
    let mut solid = block(0.05, "spruce_c24", 420.0);
    solid.heat = SolidHeat::cold();
    let mass = solid.mass();
    let joules = 3360.0;
    let before = enthalpy_joules(&material, mass, &solid.heat);
    book_surface_joules(&mut solid, &material, joules);
    let booked = enthalpy_joules(&material, mass, &solid.heat) - before;
    assert!(
        (booked - joules).abs() <= 1e-9 * joules,
        "booked {booked} vs {joules}"
    );
    assert!(
        solid.heat.surface_k > solid.heat.core_k,
        "shell hot, core cold"
    );
    let mut lump = Lump::from_solid(
        &solid,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::Conductance(0.0),
    );
    assert!(lump.two_node(), "a 10 cm cube splits surface/core");
    let stored0 = lump.stored_joules();
    let surface0 = lump.surface_k();
    let core0 = lump.core_k();
    assert!(surface0 > core0, "born with the surface/core gradient");
    for i in 0..20000 {
        lump.step(1.0);
        if i == 199 {
            assert!(
                lump.surface_k() < surface0,
                "the surface cools towards the core"
            );
            assert!(lump.core_k() > core0, "the core warms");
        }
    }
    let surface_f = lump.surface_k();
    let core_f = lump.core_k();
    assert!(
        (surface_f - core_f).abs() < 0.5,
        "surface {surface_f} K vs core {core_f} K"
    );
    let stored_f = lump.stored_joules();
    assert!(
        (stored_f - stored0).abs() <= 1e-9 * stored0.abs().max(1.0),
        "isolated lump kept its enthalpy: {stored0} -> {stored_f}"
    );
    assert!(lump.network().ledger().relative_imbalance(stored_f).abs() < 1e-9);
    // Thermodynamics: equilibrium is the uniform temperature whose specific enthalpy holds the stored joules per kilogram.
    let enthalpy = creeer_thermal::Enthalpy::new(&material.specific_heat, material.melting);
    let t_eq = enthalpy.temperature(stored0 / mass, AMBIENT);
    assert!(
        (surface_f - t_eq).abs() < 1.5,
        "surface {surface_f} K vs {t_eq} K"
    );
    assert!((core_f - t_eq).abs() < 1.5, "core {core_f} K vs {t_eq} K");
    lump.sync_into(&mut solid);
    let after_sync = enthalpy_joules(&material, mass, &solid.heat);
    assert!(
        (after_sync - stored_f).abs() <= 1e-9 * stored_f.abs().max(1.0),
        "syncing kept the lump's enthalpy: {stored_f} -> {after_sync}"
    );
    assert!(
        (after_sync - stored0).abs() <= 1e-9 * stored0.abs().max(1.0),
        "the round trip lost no enthalpy"
    );
}

#[test]
fn thin_single_node_holds_booked_joules_isolated() {
    let material = mat("spruce_c24");
    let mut thin = block(0.02, "spruce_c24", 420.0);
    thin.heat = SolidHeat::cold();
    let mass = thin.mass();
    let joules = 430.0;
    let before = enthalpy_joules(&material, mass, &thin.heat);
    book_surface_joules(&mut thin, &material, joules);
    let booked = enthalpy_joules(&material, mass, &thin.heat) - before;
    assert!(
        (booked - joules).abs() <= 1e-9 * joules,
        "one node took exactly the booked joules"
    );
    assert_eq!(
        thin.heat.surface_k, thin.heat.core_k,
        "one node, one temperature"
    );
    let hot = thin.heat.surface_k;
    let mut lump = Lump::from_solid(
        &thin,
        &material,
        AMBIENT,
        AMBIENT,
        101_325.0,
        9.81,
        AmbientLink::Conductance(0.0),
    );
    assert!(!lump.two_node(), "a 4 cm cube is one lump");
    let stored0 = lump.stored_joules();
    for _ in 0..100 {
        lump.step(1.0);
    }
    assert!(
        (lump.surface_k() - hot).abs() <= 1e-6,
        "isolated single node keeps its temperature"
    );
    assert!((lump.stored_joules() - stored0).abs() <= 1e-9 * stored0.abs().max(1.0));
    lump.sync_into(&mut thin);
    let after = enthalpy_joules(&material, mass, &thin.heat);
    assert!(
        (after - before - joules).abs() <= 1e-9 * joules.abs().max(1.0),
        "syncing kept the booked joules"
    );
}

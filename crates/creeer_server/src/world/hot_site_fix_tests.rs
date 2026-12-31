//! Fix-round-1 tests (REVIEW items 1-3): each fails on the pre-fix HEAD
//! for its stated reason and passes after its fix. Staging is shared with
//! `hot_site_discover_tests.rs::stage`.

use super::tests::{crucible, densities, stage};
use super::*;
use creeer_sim::items::{Bulk, Item};

fn bed_bulk() -> Bulk {
    let d = densities();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    bed
}

fn bronze_charge() -> Item {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    Item::Bulk(Bulk::of(bronze, 0.05, 293.15))
}

/// Item 1: an unbuildable-but-discoverable charge (species-named, so no
/// alloy curve — it can never enter `entries`) resting in its crucible
/// must not re-trigger full discovery per tick through `lay_resting`.
/// Discoveries outside the 10 Hz pass must be zero.
#[test]
fn unbuildable_candidate_never_rescans_per_tick() {
    // A species-named bulk: discovery picks it as the charge, building a
    // pool from it always refuses (no material row of that name).
    let ore = Bulk {
        mass: 0.05,
        composition: vec![("Cu2O(cr)".to_string(), 1.0)],
        temperature: 293.15,
        specific_heat: 500.0,
        grain: 0.0,
        bulk_density: 6100.0,
        phase_fraction_solid: 1.0,
    };
    let (mut w, staged) = stage(crucible(vec![Item::Bulk(ore)]), bed_bulk());
    assert!(
        w.hot.entries.iter().all(|e| e.crucible.is_none()),
        "unbuildable matter forms no site: the bed is alone"
    );
    let before = w.hot.discoveries.get();
    for _ in 0..12 {
        w.step();
    }
    let delta = w.hot.discoveries.get() - before;
    println!("item1: discoveries in 12 ticks = {delta} (10 Hz passes alone = 2)");
    assert_eq!(
        delta, 2,
        "zero discoveries outside the 10 Hz pass (measured {delta} in 12 ticks)"
    );
    // The exemption itself stands: discovered hot matter is not laid.
    assert!(
        w.items.bodies.contains_key(&staged.crucible_id),
        "discovered crucible was not laid as scenery"
    );
    assert!(
        w.items.bodies.contains_key(&staged.bed_id),
        "the bed body is still a body"
    );
}

/// Item 2: with a zero-mass bulk ahead of the charge inside the crucible,
/// write-back must land on the positive-mass charge discovery picked —
/// otherwise heat goes to the empty bulk and `stale()` rebuilds the site
/// every step, so the real charge never heats.
#[test]
fn charge_write_back_hits_the_discovered_bulk() {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let contents = vec![Item::Bulk(Bulk::of(bronze, 0.0, 293.15)), bronze_charge()];
    let (mut w, staged) = stage(crucible(contents), bed_bulk());
    for _ in 0..360 {
        w.step();
    }
    let inside_temp = |w: &ServerWorld, idx: usize| match &w.items.bodies[&staged.crucible_id] {
        Item::Piece(_, inside) => match &inside[idx] {
            Item::Bulk(b) => b.temperature,
            other => panic!("bulk expected, got {other:?}"),
        },
        other => panic!("crucible piece expected, got {other:?}"),
    };
    let t_charge = inside_temp(&w, 1);
    let t_zero = inside_temp(&w, 0);
    println!("item2: charge bulk {t_charge:.1} K, zero-mass bulk {t_zero:.1} K");
    assert_eq!(w.hot.entries.len(), 1, "one site, persisting");
    assert!(
        t_charge > 320.0,
        "the discovered (positive-mass) charge heated ({t_charge:.1} K)"
    );
    assert_eq!(
        t_zero, 293.15,
        "the zero-mass bulk ahead of it was never written"
    );
    // No per-step stale-rebuild loop: the charge keeps climbing from the
    // previous step's state instead of resetting to the cold bulk.
    // (Fire step 9: this staged world has no avatar, so the site is
    // parked and steps at 1 Hz; the window covers two parked seconds
    // instead of the 0.2 s that held ten 10 Hz steps.)
    let t0 = t_charge;
    for _ in 0..120 {
        w.step();
    }
    let t1 = inside_temp(&w, 1);
    assert!(
        t1 > t0,
        "charge keeps heating across steps ({t0:.1} K -> {t1:.1} K), no rebuild reset"
    );
}

/// Item 3: bed write-back must keep the physics body's solver mass in
/// agreement with the burnt-down bulk mass (the `change_container`
/// invariant), immediately after write-back. The staged slab's big top
/// radiates a 0.2 kg bed cold in seconds, so the burn runs on a
/// production-built site at step-3 rig scale (1 kg bed, Ø0.15 m top,
/// wall 1.0 W/K via the measured surface/thickness fields) swapped into
/// the staged entry, with the world bed bulk set to match it — the
/// arrangement a player-built hearth of that scale presents.
#[test]
fn bed_solver_mass_follows_the_burn() {
    let (mut w, staged) = stage(crucible(vec![bronze_charge()]), bed_bulk());
    assert_eq!(w.hot.entries.len(), 1, "buildable site staged");
    let d = densities();
    let table = d.materials().clone();
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let mut bed1 = Bulk::of(charcoal, 1.0, 950.0);
    bed1.grain = 0.0; // step-3 discretisation: 20 x 50 g lumps
    let piece = match &w.items.bodies[&staged.crucible_id] {
        Item::Piece(p, _) => p.clone(),
        other => panic!("crucible piece expected, got {other:?}"),
    };
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let charge0 = Bulk::of(bronze, 0.05, 293.15);
    let disc = super::Discovered {
        vessel: Some(super::super::hot_site_discover::Vessel {
            crucible: staged.crucible_id,
            piece,
            charge: charge0.clone(),
            pieces: false,
            on_heap: false,
        }),
        solid: staged.solid_id,
        bed: staged.bed_id,
        bed_bulk: bed1,
        bed_row: "charcoal_wood".to_string(),
        solid_row: "fired_clay".to_string(),
        top_area_m2: top,
        solid_volume_m3: 0.02,
        surface_area_m2: 0.125,
        thickness_m: 0.1,
    };
    let reduction =
        super::super::hot_site_data::ReductionTable::from_data(&creeer_data::Data::base(), &table)
            .expect("reduction table loads");
    let site = super::super::hot_site_build::build_hot_site(&disc, &d, &table, Some(&reduction))
        .expect("rig-scale site builds");
    w.hot.entries[0].site = site;
    w.hot.entries[0].site.set_airflow_m3_s(300.0 * 1e-3 / 60.0);
    // The world bed and charge bulks match the swapped site (no stale
    // rebuild), and the bed body carries the matching solver mass.
    // The lumps' summed mass, bit for bit (20 x 0.05 is not exactly 1.0 —
    // the stale compare is exact, so the arrangement syncs to the sum).
    let rig_mass = w.hot.entries[0].site.bed_mass_kg();
    if let Item::Bulk(b) = &mut w.items.bodies.get_mut(&staged.bed_id).unwrap() {
        b.mass = rig_mass;
        b.temperature = 950.0;
        // Same heap volume at the rig mass (0.2 kg at 160 kg/m3), so the
        // settled seat discovery sees is unchanged.
        b.bulk_density = 800.0;
    }
    if let Item::Piece(_, inside) = &mut w.items.bodies.get_mut(&staged.crucible_id).unwrap()
        && let Item::Bulk(b) = &mut inside[0]
    {
        b.temperature = charge0.temperature;
        b.specific_heat = charge0.specific_heat;
        b.phase_fraction_solid = charge0.phase_fraction_solid;
    }
    if let Some(i) = w.index(staged.bed_id) {
        let body = &mut w.world.bodies[i];
        body.solver.set_mass(&mut body.structure, 0, rig_mass);
    }
    let bulk_mass = |w: &ServerWorld| match &w.items.bodies[&staged.bed_id] {
        Item::Bulk(b) => b.mass,
        other => panic!("bed bulk expected, got {other:?}"),
    };
    let m0 = bulk_mass(&w);
    for _ in 0..6000 {
        w.hot_sites_step(0.1);
    }
    let m1 = bulk_mass(&w);
    let solver = w.world.bodies[w.index(staged.bed_id).unwrap()]
        .structure
        .masses()[0];
    println!(
        "item3: bed bulk {m0:.4} kg -> {m1:.4} kg ({:.1}% burnt), solver mass {solver:.4} kg",
        100.0 * (1.0 - m1 / m0)
    );
    assert!(
        m1 <= 0.9 * m0,
        "bed burnt at least 10% ({m0:.4} kg -> {m1:.4} kg)"
    );
    let rel = (solver - m1).abs() / m1;
    assert!(
        rel <= 1e-9,
        "solver mass equals bulk mass after write-back (rel diff {rel:.3e}: \
         solver {solver:.6} kg vs bulk {m1:.6} kg)"
    );
}

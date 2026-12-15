//! Fire step 9 parked stepping and save continuation (LAWS 4/10):
//! a live hot site with no player within the LOD radius steps at
//! 1 Hz (the same step at dt = 1 s, no catch-up), a near site at
//! 10 Hz; and a site saved mid-burn resumes bit for bit after load.

use super::tests::{crucible, densities, stage};
use super::*;
use creeer_sim::items::{Bulk, Item};

fn lit_world() -> (ServerWorld, EntityId, EntityId) {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, 0.2, 950.0);
    bed.grain = 0.03;
    let (mut w, staged) = stage(
        crucible(vec![Item::Bulk(Bulk::of(bronze, 0.05, 293.15))]),
        bed,
    );
    // A stated airflow so the bed is unmistakably burning (the
    // discovery default is 0 until an air mover is discovered).
    for e in &mut w.hot.entries {
        e.site.set_airflow_m3_s(300.0 * 1e-3 / 60.0);
    }
    // Sync the world bulks to the site bit for bit (the fix-round
    // arrangement): the stale compare is exact, so an unsynced bulk
    // would rebuild the site every call and hide the cadence.
    let (rig_mass, rig_temp, charge) = {
        let e = &w.hot.entries[0];
        (
            e.site.bed_mass_kg(),
            e.site.bed_temperature_k(),
            e.site.charge_bulk().clone(),
        )
    };
    if let Item::Bulk(b) = &mut w.items.bodies.get_mut(&staged.bed_id).unwrap() {
        b.mass = rig_mass;
        b.temperature = rig_temp;
    }
    if let Item::Piece(_, inside) = &mut w.items.bodies.get_mut(&staged.crucible_id).unwrap()
        && let Item::Bulk(b) = &mut inside[0]
    {
        b.temperature = charge.temperature;
        b.specific_heat = charge.specific_heat;
        b.phase_fraction_solid = charge.phase_fraction_solid;
    }
    if let Some(i) = w.index(staged.bed_id) {
        let body = &mut w.world.bodies[i];
        body.solver.set_mass(&mut body.structure, 0, rig_mass);
    }
    (w, staged.bed_id, staged.crucible_id)
}

fn snapshot_of(w: &ServerWorld) -> creeer_sim::hearth::HearthState {
    w.hot.entries[0].site.hearth_snapshot()
}

/// No avatar in the staged world: the site is unobserved, so nine
/// 10 Hz calls step nothing and the tenth steps the parked second —
/// state bit-identical until it steps, then moved.
#[test]
fn an_unobserved_site_steps_at_one_hertz() {
    let (mut w, _, _) = lit_world();
    // Align on a completed parked step (credit wraps to zero only
    // when the parked second steps), whatever phase staging left.
    for _ in 0..20 {
        w.hot_sites_step(0.1);
        if w.hot.entries[0].parked_credit_s == 0.0 {
            break;
        }
    }
    assert_eq!(
        w.hot.entries[0].parked_credit_s, 0.0,
        "a parked step completes within twenty calls"
    );
    let before = snapshot_of(&w);
    for _ in 0..9 {
        w.hot_sites_step(0.1);
    }
    assert_eq!(
        snapshot_of(&w),
        before,
        "parked calls inside the second step nothing"
    );
    w.hot_sites_step(0.1);
    assert_ne!(
        snapshot_of(&w),
        before,
        "the tenth call steps the parked second"
    );
}

/// An avatar beside the site (the staged spot is at the spawn): the
/// site is active and steps on every 10 Hz call.
#[test]
fn an_observed_site_steps_every_call() {
    let (mut w, _, _) = lit_world();
    let _ada = w.avatar_of("ada");
    for _ in 0..10 {
        w.hot_sites_step(0.1);
    }
    let before = snapshot_of(&w);
    w.hot_sites_step(0.1);
    assert_ne!(snapshot_of(&w), before, "an observed site steps at 10 Hz");
}

/// Save mid-burn, load, continue: the loaded world's site resumes
/// from the persisted hearth state exactly, and both arms then step
/// identically (parked cadence included).
#[test]
fn a_saved_site_continues_bit_identically_after_load() {
    let (mut w, _, _) = lit_world();
    for _ in 0..600 {
        w.hot_sites_step(0.1);
    }
    let mid = snapshot_of(&w);
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    loaded.hot_sites_step(0.1);
    assert_eq!(
        snapshot_of(&loaded),
        mid,
        "the loaded site resumes from the persisted hearth state"
    );
    for _ in 0..600 {
        w.hot_sites_step(0.1);
        loaded.hot_sites_step(0.1);
    }
    assert_eq!(
        snapshot_of(&loaded),
        snapshot_of(&w),
        "loaded and uninterrupted burns agree bit for bit"
    );
}

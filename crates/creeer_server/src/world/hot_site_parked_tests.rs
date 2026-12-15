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
    // Minor 6 (fix round 1): the charge bulk resumes exactly too.
    assert_eq!(
        loaded.hot.entries[0].site.charge_bulk(),
        w.hot.entries[0].site.charge_bulk(),
        "the loaded charge bulk matches bit for bit"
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
    assert_eq!(
        loaded.hot.entries[0].site.charge_bulk(),
        w.hot.entries[0].site.charge_bulk(),
        "charge bulks agree bit for bit after continuation"
    );
}

/// Aligns the parked credit to a completed step (credit wraps to
/// zero only when the parked second steps).
fn align_credit(w: &mut ServerWorld) {
    for _ in 0..20 {
        w.hot_sites_step(0.1);
        if w.hot.entries[0].parked_credit_s == 0.0 {
            return;
        }
    }
    panic!("a parked step completes within twenty calls");
}

/// Minor 5 (fix round 1): crossing from parked to observed must not
/// drop the accumulated partial second. Five parked calls bank
/// 0.5 s; the approach call steps that credit plus its own 0.1 s —
/// exactly the forked site stepped 0.5 s then 0.1 s by hand.
#[test]
fn parked_credit_is_stepped_not_dropped_on_approach() {
    let (mut w, _, _) = lit_world();
    align_credit(&mut w);
    for _ in 0..20 {
        w.hot_sites_step(0.1);
    }
    align_credit(&mut w);
    for _ in 0..5 {
        w.hot_sites_step(0.1);
    }
    #[allow(clippy::float_cmp)] // the credit is exactly five 0.1 calls summed
    let credit = w.hot.entries[0].parked_credit_s;
    assert!(
        (credit - 0.5).abs() < 1e-9,
        "banked 0.5 s parked (got {credit})"
    );
    let before = snapshot_of(&w);
    let fields = w.hot.entries[0].site.site_fields();
    let _ada = w.avatar_of("ada");
    w.hot_sites_step(0.1);
    let after = snapshot_of(&w);
    assert_eq!(
        w.hot.entries[0].parked_credit_s, 0.0,
        "the transition consumes the credit"
    );
    // Fork the site back to the pre-approach snapshot and step the
    // same partition by hand: identical books, no lag, no double.
    let densities = w.items.densities.as_ref().expect("densities");
    let bed_row_name = w.hot.entries[0].bed_row.clone();
    let row = densities.material(&bed_row_name).expect("bed row");
    let table = densities.materials();
    let (airflow, exchange, emissivity) = fields;
    w.hot.entries[0].site.restore_hearth(
        creeer_sim::hearth::Hearth::from_snapshot(before, row),
        airflow,
        exchange,
        emissivity,
    );
    w.hot.entries[0].site.step(0.5, table);
    w.hot.entries[0].site.step(0.1, table);
    assert_eq!(
        snapshot_of(&w),
        after,
        "approach stepping equals stepping the banked credit plus the call"
    );
}

/// Minor 2 (fix round 1): a site dropped mid-game (its bed unseated,
/// as when LOD parks the island) stashes its parcel; waking it
/// (reseated, or after save/load while stashed) restores that
/// parcel bit for bit instead of a fresh rebuild.
#[test]
fn a_dropped_site_resumes_its_stashed_parcel_on_wake() {
    let (mut w, bed_id, _) = lit_world();
    align_credit(&mut w);
    for _ in 0..20 {
        w.hot_sites_step(0.1);
    }
    align_credit(&mut w);
    let before = snapshot_of(&w);
    let (pos0, east) = {
        let i = w.index(bed_id).expect("bed body");
        let pos = w.world.bodies[i].structure.position[0];
        let up = pos.normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        (pos, east)
    };
    let move_bed = |w: &mut ServerWorld, by: DVec3, to: DVec3| {
        let i = w.index(bed_id).expect("bed body");
        w.world.bodies[i].structure.position[0] = to + by;
    };
    // Unseat the bed: discovery drops the entry and stashes it.
    move_bed(&mut w, east * 5.0, pos0);
    w.hot_sites_step(0.1);
    assert!(
        w.hot.entries.is_empty(),
        "the unseated site drops its entry"
    );
    assert!(
        w.hot.pending.iter().any(|h| h.bed == bed_id.0),
        "the dropped parcel is stashed pending"
    );
    // Wake in the same world: reseat, one call rebuilds + restores
    // (credit 0.1, no step yet), so the parcel reads exactly.
    move_bed(&mut w, DVec3::ZERO, pos0);
    w.hot_sites_step(0.1);
    assert_eq!(snapshot_of(&w), before, "wake resumes the stashed parcel");
    // Drop again, save while stashed, load, wake: still exact.
    align_credit(&mut w);
    let before2 = snapshot_of(&w);
    move_bed(&mut w, east * 5.0, pos0);
    w.hot_sites_step(0.1);
    assert!(w.hot.entries.is_empty());
    let bytes = w.to_save().to_bytes();
    let mut loaded = ServerWorld::from_save(
        w.data.clone(),
        creeer_sim::save::Save::from_bytes(&bytes).expect("reads"),
        w.terrain.clone(),
    );
    assert!(
        loaded.hot.pending.iter().any(|h| h.bed == bed_id.0),
        "the stash survives the save"
    );
    {
        let i = loaded.index(bed_id).expect("bed body after load");
        loaded.world.bodies[i].structure.position[0] = pos0;
    }
    loaded.hot_sites_step(0.1);
    assert_eq!(
        snapshot_of(&loaded),
        before2,
        "load-while-parked resumes the stashed parcel on wake"
    );
}

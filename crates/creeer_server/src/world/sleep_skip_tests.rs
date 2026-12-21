//! Tests for sleep time-skip and thermal fast-forward (ADR-0123).

use super::hot_site::SLEEP_K;
use super::hot_site_discover::tests::{crucible, densities, stage};
use super::sleep_skip::{SLEEP_MIN_S, SleepStop};
use super::*;
use creeer_sim::items::{Bulk, Item};
use std::time::Instant;

/// Stages a real burning hearth (same matter setup as `hot_site_parked_tests`):
/// fired-clay slab, hollow crucible with bronze charge, and lit charcoal bed.
fn lit_hearth_world(
    bed_mass_kg: f64,
    bed_temp_k: f64,
    airflow_m3_s: f64,
) -> (ServerWorld, EntityId, EntityId) {
    let d = densities();
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let mut bed = Bulk::of(charcoal, bed_mass_kg, bed_temp_k);
    bed.grain = 0.03;
    let (mut w, staged) = stage(
        crucible(vec![Item::Bulk(Bulk::of(bronze, 0.05, 293.15))]),
        bed,
    );
    assert_eq!(w.hot.entries.len(), 1, "expected one discovered hot site");
    w.hot.entries[0].site.set_airflow_m3_s(airflow_m3_s);
    // Sync matter bulks bit-for-bit to the site so the next tick sees no stale mismatch.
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
        *b = charge;
    }
    if let Some(i) = w.index(staged.bed_id) {
        let body = &mut w.world.bodies[i];
        body.solver.set_mass(&mut body.structure, 0, rig_mass);
    }
    (w, staged.bed_id, staged.crucible_id)
}

fn bed_bulk(w: &ServerWorld, bed_id: EntityId) -> Bulk {
    match &w.items.bodies[&bed_id] {
        Item::Bulk(b) => b.clone(),
        other => panic!("expected bed bulk, got {other:?}"),
    }
}

fn charge_bulk(w: &ServerWorld, crucible_id: EntityId) -> Bulk {
    match &w.items.bodies[&crucible_id] {
        Item::Piece(_, inside) => match &inside[0] {
            Item::Bulk(b) => b.clone(),
            other => panic!("expected charge bulk, got {other:?}"),
        },
        other => panic!("expected crucible piece, got {other:?}"),
    }
}

#[test]
fn overnight_burn_completes_fast_conserves_matter_and_has_no_nan() {
    let (mut w, bed_id, crucible_id) = lit_hearth_world(0.2, 950.0, 300.0 * 1e-3 / 60.0);
    let bed0 = bed_bulk(&w, bed_id);
    let charge0 = charge_bulk(&w, crucible_id);
    let tick0 = w.tick;

    let eight_hours_s = 8.0 * 3600.0;
    let started = Instant::now();
    let report = w.advance_sleep(eight_hours_s).expect("sleep succeeds");
    let wall = started.elapsed();

    let bed1 = bed_bulk(&w, bed_id);
    let charge1 = charge_bulk(&w, crucible_id);
    eprintln!(
        "8h sleep: wall={:.3}s steps={} bed_mass {:.4}->{:.4} kg bed_T {:.1}->{:.1} K charge_T {:.1}->{:.1} K",
        wall.as_secs_f64(),
        report.steps,
        bed0.mass,
        bed1.mass,
        bed0.temperature,
        bed1.temperature,
        charge0.temperature,
        charge1.temperature,
    );

    assert_eq!(report.stop, SleepStop::Completed);
    assert!((report.elapsed_s - eight_hours_s).abs() < 1e-6);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let expected_ticks = (eight_hours_s / DT).round() as u64;
    assert_eq!(
        w.tick - tick0,
        expected_ticks,
        "world tick advances by exact slept duration"
    );
    assert!(
        wall.as_secs_f64() < 2.0,
        "8-hour burn took {:.3}s wall-clock (budget < 2.0s)",
        wall.as_secs_f64()
    );
    assert!(bed1.mass.is_finite() && bed1.temperature.is_finite());
    assert!(charge1.mass.is_finite() && charge1.temperature.is_finite());
    assert!(bed1.mass < bed0.mass, "real fuel was consumed overnight");
    assert!(bed1.mass >= 0.0, "fuel mass never goes negative");
    assert!(
        (charge1.mass - charge0.mass).abs() < 1e-12,
        "metal charge mass conserved exactly"
    );
    assert!(
        bed1.temperature < SLEEP_K && bed1.temperature >= 200.0,
        "spent bed cooled below sleep threshold without runaway: {:.1} K",
        bed1.temperature
    );
    assert!(
        charge1.temperature > 200.0 && charge1.temperature < 2500.0,
        "charge stayed in physical temperature bounds: {:.1} K",
        charge1.temperature
    );
    // Also verify a sustained insulated burn (stays hot for hours, running real
    // active `Hearth::step` calls rather than sleeping cold) finishes in < 2.0 s.
    let (mut ins, ins_bed, ins_crucible) = lit_hearth_world(0.2, 1100.0, 2.0 * 1e-3 / 60.0);
    {
        let h = &mut ins.hot.entries[0].site.hearth;
        h.cfg.wall_conductance_w_per_k = 0.05;
        for hl in &mut h.lumps {
            hl.radiation_area_m2 *= 0.02;
        }
    }
    let ins_bed0 = bed_bulk(&ins, ins_bed);
    let ins_started = Instant::now();
    let ins_report = ins.advance_sleep(eight_hours_s).expect("insulated sleep");
    let ins_wall = ins_started.elapsed();
    let ins_bed1 = bed_bulk(&ins, ins_bed);
    let ins_charge1 = charge_bulk(&ins, ins_crucible);
    eprintln!(
        "8h insulated burn: wall={:.3}s steps={} bed_mass {:.4}->{:.4} kg bed_T {:.1}->{:.1} K charge_T {:.1} K",
        ins_wall.as_secs_f64(),
        ins_report.steps,
        ins_bed0.mass,
        ins_bed1.mass,
        ins_bed0.temperature,
        ins_bed1.temperature,
        ins_charge1.temperature,
    );
    assert_eq!(ins_report.stop, SleepStop::Completed);
    assert!(
        ins_wall.as_secs_f64() < 2.0,
        "insulated 8-hour burn took {:.3}s wall-clock (budget < 2.0s)",
        ins_wall.as_secs_f64()
    );
    assert!(
        ins_report.steps > 1000,
        "expected sustained active burning steps, got {}",
        ins_report.steps
    );
    assert!(ins_bed1.mass < ins_bed0.mass && ins_bed1.mass.is_finite());
    assert!(ins_bed1.temperature.is_finite() && ins_charge1.temperature.is_finite());
    // Next normal hot pass sees zero stale rebuild and stays finite.
    w.hot_sites_step(0.1);
    ins.hot_sites_step(0.1);
    assert!(w.hot.entries[0].site.bed_temperature_k().is_finite());
    assert!(ins.hot.entries[0].site.bed_temperature_k().is_finite());
}

#[test]
fn coarse_sleep_matches_fine_stepping_within_tolerance() {
    let duration_s = 60.0_f64;
    let airflow = 300.0 * 1e-3 / 60.0;
    let (mut fine, fine_bed, fine_crucible) = lit_hearth_world(0.2, 950.0, airflow);
    let (mut coarse, coarse_bed, coarse_crucible) = lit_hearth_world(0.2, 950.0, airflow);

    // Fine reference: normal 10 Hz hot-site steps (600 calls = 60 s), observed.
    let _ada = fine.avatar_of("ada");
    fine.hot.entries[0].parked_credit_s = 0.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fine_steps = (duration_s / 0.1).round() as usize;
    for _ in 0..fine_steps {
        fine.hot_sites_step(0.1);
    }

    // Coarse fast-forward: advance_sleep(60.0) without stepping 60 Hz ticks.
    let report = coarse.advance_sleep(duration_s).expect("sleep succeeds");
    assert_eq!(report.stop, SleepStop::Completed);

    let fb = bed_bulk(&fine, fine_bed);
    let cb = bed_bulk(&coarse, coarse_bed);
    let fc = charge_bulk(&fine, fine_crucible);
    let cc = charge_bulk(&coarse, coarse_crucible);
    eprintln!(
        "60s fine vs coarse: bed_mass {:.5} vs {:.5} kg | bed_T {:.1} vs {:.1} K | charge_T {:.1} vs {:.1} K | steps={}",
        fb.mass,
        cb.mass,
        fb.temperature,
        cb.temperature,
        fc.temperature,
        cc.temperature,
        report.steps
    );
    // Documented physical tolerance for adaptive coarse explicit-split steps vs 0.1 s:
    // mass within 10%, temperatures within 10% (or 40 K floor).
    let mass_rel = (fb.mass - cb.mass).abs() / fb.mass.max(1e-6);
    let bed_t_rel = (fb.temperature - cb.temperature).abs() / fb.temperature.max(1.0);
    let charge_t_rel = (fc.temperature - cc.temperature).abs() / fc.temperature.max(1.0);
    assert!(
        mass_rel < 0.10,
        "bed mass diverged: fine {:.5} vs coarse {:.5} ({:.1}%)",
        fb.mass,
        cb.mass,
        mass_rel * 100.0
    );
    assert!(
        bed_t_rel < 0.10 || (fb.temperature - cb.temperature).abs() < 40.0,
        "bed temp diverged: fine {:.1} vs coarse {:.1} K",
        fb.temperature,
        cb.temperature
    );
    assert!(
        charge_t_rel < 0.10 || (fc.temperature - cc.temperature).abs() < 40.0,
        "charge temp diverged: fine {:.1} vs coarse {:.1} K",
        fc.temperature,
        cc.temperature
    );
}

#[test]
fn sleep_fast_forward_is_bit_identical_across_runs() {
    let airflow = 300.0 * 1e-3 / 60.0;
    let (mut a, a_bed, a_crucible) = lit_hearth_world(0.2, 950.0, airflow);
    let (mut b, b_bed, b_crucible) = lit_hearth_world(0.2, 950.0, airflow);

    let ra = a.advance_sleep(3600.0).expect("sleep A");
    let rb = b.advance_sleep(3600.0).expect("sleep B");
    assert_eq!(ra, rb);
    assert_eq!(a.tick, b.tick);
    assert_eq!(
        a.hot.entries[0].site.hearth_snapshot(),
        b.hot.entries[0].site.hearth_snapshot(),
        "hearth state must be bit-identical"
    );
    assert_eq!(
        bed_bulk(&a, a_bed).mass.to_bits(),
        bed_bulk(&b, b_bed).mass.to_bits()
    );
    assert_eq!(
        bed_bulk(&a, a_bed).temperature.to_bits(),
        bed_bulk(&b, b_bed).temperature.to_bits()
    );
    assert_eq!(
        charge_bulk(&a, a_crucible).temperature.to_bits(),
        charge_bulk(&b, b_crucible).temperature.to_bits()
    );
}

#[test]
fn invalid_durations_are_rejected_without_mutating_state() {
    let (mut w, bed_id, crucible_id) = lit_hearth_world(0.2, 950.0, 300.0 * 1e-3 / 60.0);
    let tick0 = w.tick;
    let bed0 = bed_bulk(&w, bed_id);
    let charge0 = charge_bulk(&w, crucible_id);
    let snap0 = w.hot.entries[0].site.hearth_snapshot();

    for bad in [
        0.0,
        -1.0,
        -3600.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert!(w.advance_sleep(bad).is_err(), "expected refusal for {bad}");
        assert!(
            w.apply(&Command::Sleep { seconds: bad }, None).is_err(),
            "Command::Sleep must refuse {bad}"
        );
    }
    assert_eq!(w.tick, tick0);
    assert_eq!(bed_bulk(&w, bed_id), bed0);
    assert_eq!(charge_bulk(&w, crucible_id), charge0);
    assert_eq!(w.hot.entries[0].site.hearth_snapshot(), snap0);
}

#[test]
fn cold_unlit_hearth_stays_cold_during_sleep() {
    let (mut w, bed_id, crucible_id) = lit_hearth_world(0.2, 293.15, 300.0 * 1e-3 / 60.0);
    let bed0 = bed_bulk(&w, bed_id);
    let charge0 = charge_bulk(&w, crucible_id);

    let report = w.advance_sleep(8.0 * 3600.0).expect("sleep cold world");
    assert_eq!(report.stop, SleepStop::Completed);
    assert_eq!(
        bed_bulk(&w, bed_id),
        bed0,
        "cold bed must not ignite or burn"
    );
    assert_eq!(
        charge_bulk(&w, crucible_id),
        charge0,
        "cold charge must stay cold"
    );
}

#[test]
fn multiplayer_sleep_waits_for_all_players_and_uses_shortest_request() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let ben = w.avatar_of("ben");
    let idle = AvatarInput::default();
    for _ in 0..30 {
        w.steer(ada, &idle);
        w.steer(ben, &idle);
        w.step();
    }
    let tick0 = w.tick;

    // First player waits.
    w.apply(&Command::Sleep { seconds: 3600.0 }, Some(ada))
        .expect("ada sleeps");
    assert_eq!(w.tick, tick0, "must wait for ben");
    assert!(w.is_sleeping(ada));

    // Second player triggers sleep at the shorter clamped duration (60 s minimum).
    w.apply(&Command::Sleep { seconds: 10.0 }, Some(ben))
        .expect("ben sleeps");
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let expected_min_ticks = (SLEEP_MIN_S / DT).round() as u64;
    assert_eq!(
        w.tick - tick0,
        expected_min_ticks,
        "clamped minimum duration applied"
    );
    assert!(!w.is_sleeping(ada));
    assert!(!w.is_sleeping(ben));
}

//! GS-6 step-0 bench (ignored, slow): tick/sleep/detect costs of staged
//! compounds — a 2-piece compound and a ~100-piece crown-scale compound
//! dropped on flat ground — measured on the registry path as it stands.
//! Run with `--ignored --nocapture`; numbers recorded in the ADR-0071
//! GS-6 addendum. The physics profile's detect slot is reported so a
//! hull-bound tick says so (that path is the sibling hull task's).

use super::compound_registry_tests::{Extra, flat_spot, stage_compound, stick, turn_z_to_east};
use super::trees_tests::{put, wait};
use super::*;
use creeer_math::glam::DQuat;

#[allow(clippy::cast_possible_truncation)] // tick counts and percentile indexes are small
fn measure(w: &mut ServerWorld, ada: EntityId, root: EntityId, ticks: u64, label: &str) {
    let _want = creeer_core::profile::want();
    let _ = creeer_physics::profile::take();
    let mut times: Vec<f64> = Vec::with_capacity(ticks as usize);
    let mut prof_tot = [0u64; creeer_physics::profile::SLOTS];
    let mut worst_prof = [0u64; creeer_physics::profile::SLOTS];
    let (mut worst_ms, mut worst_tick) = (0.0f64, 0u64);
    let mut asleep_at: Option<u64> = None;
    for tick in 1..=ticks {
        let started = std::time::Instant::now();
        wait(w, ada, 1);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1e3;
        times.push(elapsed_ms);
        let delta = creeer_physics::profile::take();
        for i in 0..creeer_physics::profile::SLOTS {
            prof_tot[i] += delta[i];
        }
        if elapsed_ms > worst_ms {
            worst_ms = elapsed_ms;
            worst_prof = delta;
            worst_tick = tick;
        }
        let idx = w.index(root).expect("the compound body");
        if asleep_at.is_none() && w.world.bodies[idx].sleep.asleep {
            asleep_at = Some(tick);
        }
    }
    times.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss)]
    let at = |q: f64| times[(q * (times.len() - 1) as f64) as usize];
    let shapes = w.world.bodies[w.index(root).unwrap()].shapes.len();
    println!(
        "{label}: shapes {shapes}, p50 {:.2} ms p99 {:.2} ms worst {:.2} ms (tick {worst_tick}), asleep at {asleep_at:?} ticks ({:.2} s)",
        at(0.5),
        at(0.99),
        worst_ms,
        asleep_at.map_or(-1.0, |t| t as f64 / 60.0)
    );
    let show = |name: &str, vals: &[u64; creeer_physics::profile::SLOTS], div: f64| {
        let mut rows: Vec<(u64, &str, bool)> = creeer_physics::profile::NAMES
            .iter()
            .enumerate()
            .map(|(i, (slot, n))| (vals[i], *n, creeer_physics::profile::is_count(*slot)))
            .filter(|(v, _, _)| *v > 0)
            .collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.0));
        println!("  {name}:");
        for (v, slot_name, is_count) in rows.iter().take(8) {
            #[allow(clippy::cast_precision_loss)]
            let per = *v as f64 / div;
            if *is_count {
                println!("    {slot_name}: {per:.1} /tick");
            } else {
                println!("    {slot_name}: {:.3} ms/tick", per / 1e6);
            }
        }
    };
    show("mean profile", &prof_tot, times.len() as f64);
    show("worst tick profile", &worst_prof, 1.0);
}

/// PERF BENCH (ignored): builds the 2-piece compound, then a 100-piece
/// compound (root stick + 99 side sticks alternating along it, carried
/// loads riding every bond), drops each 0.3 m over flat ground, and times
/// 600 ticks of each.
#[test]
#[ignore = "slow: measures staged compound tick costs"]
fn staged_compound_tick_measure() {
    let mut w = super::tests::world();
    let ada = w.avatar_of("ada");
    let (feet, east, _north, up) = flat_spot(&w);
    let away = w.ground_under(feet + east * -12.0);
    put(&mut w, ada, away);
    let turn = turn_z_to_east(east, up);
    let side_turn = DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    // 2-piece.
    let (root2, _ids2) = stage_compound(
        &mut w,
        stick(2.0, 0.15),
        feet + up * 0.45,
        turn,
        vec![Extra {
            solid: stick(1.2, 0.07),
            pos: DVec3::new(0.0, 0.6, 0.35),
            turn: side_turn,
            anchor_root: DVec3::new(0.0, 0.1, 0.35),
            anchor_piece: DVec3::new(0.0, 0.0, -0.5),
            carried_kg: 2.5,
            base_radius: 0.07,
        }],
    );
    measure(&mut w, ada, root2, 600, "2-PIECE");
    // ~100-piece: a 3 m root stick, 99 side sticks along it.
    let mut extras = Vec::new();
    for i in 0..99u32 {
        #[allow(clippy::cast_precision_loss)]
        let frac = i as f64 / 98.0;
        let z = -1.35 + 2.7 * frac;
        let len = 0.9 + 0.3 * ((i % 5) as f64) / 4.0;
        let radius = 0.04 + 0.005 * f64::from(i % 3);
        let toward = if i % 2 == 0 { 1.0 } else { -1.0 };
        let piece_turn = if toward > 0.0 {
            DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2)
        } else {
            DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2)
        };
        extras.push(Extra {
            solid: stick(len, radius),
            pos: DVec3::new(0.0, toward * (len / 2.0 + 0.01), z),
            turn: piece_turn,
            anchor_root: DVec3::new(0.0, toward * 0.09, z),
            anchor_piece: DVec3::new(0.0, 0.0, -(len / 2.0 - 0.08)),
            carried_kg: 0.4 + 0.1 * f64::from(i % 5),
            base_radius: radius,
        });
    }
    let started = std::time::Instant::now();
    let drop_at = w.ground_under(feet + east * 20.0);
    let (root100, _ids100) =
        stage_compound(&mut w, stick(3.0, 0.18), drop_at + up * 0.48, turn, extras);
    println!(
        "100-PIECE build (hulls for 100 pieces): {:.1} ms",
        started.elapsed().as_secs_f64() * 1e3
    );
    measure(&mut w, ada, root100, 600, "100-PIECE");
}

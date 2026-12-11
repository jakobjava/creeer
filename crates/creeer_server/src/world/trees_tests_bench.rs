//! Crown rest bench (ignored, slow): tick cost of a felled tree's crown at rest.

use super::trees_tests::{axehand, stand, strike_until, tree_is_down, wait};
use super::*;

/// PERF BENCH (ignored): fells one real tree (notch + back cut), then steps 20 s of
/// rest timing every tick and reporting when the crown goes fully asleep. Run with
/// `--ignored --nocapture`. Numbers recorded in AGENT_REPORT.md.
#[test]
#[ignore = "slow: measures crown tick cost at rest"]
#[allow(clippy::cast_possible_truncation)] // percentile index into the tick times
fn crown_rest_measure() {
    let (mut w, ada, t, tree, east) = axehand();
    let r = tree.radius(0.7);
    stand(&mut w, ada, &t, east, r + 0.6);
    let whole = std::f64::consts::PI * r * r;
    let half = |w: &ServerWorld| {
        w.solids
            .standing
            .get(&t.id)
            .and_then(|s| s.slice_section(DVec3::new(0.0, 0.0, 0.7), DVec3::Z))
            .is_some_and(|sec| sec.area <= 0.46 * whole)
    };
    strike_until(&mut w, ada, &t, 400, half);
    stand(&mut w, ada, &t, -east, r + 0.6);
    wait(&mut w, ada, 90);
    let is_down = |w: &ServerWorld| tree_is_down(w, t.id);
    strike_until(&mut w, ada, &t, 400, is_down);

    let crown_ids = |w: &ServerWorld| -> Vec<EntityId> {
        let mut ids: Vec<EntityId> = w.tree_parts();
        ids.extend(w.solids.bodies.keys().copied());
        ids.sort();
        ids.dedup();
        ids
    };
    let max_vel = |w: &ServerWorld, ids: &[EntityId]| -> f64 {
        ids.iter()
            .filter_map(|id| w.index(*id))
            .map(|i| {
                let s = &w.world.bodies[i].structure;
                s.velocity[0].length().max(s.angular_velocity[0].length())
            })
            .fold(0.0, f64::max)
    };
    let mut times: Vec<f64> = Vec::with_capacity(1200);
    let mut asleep_at: Option<u64> = None;
    for tick in 0..1200u64 {
        let started = std::time::Instant::now();
        w.steer(ada, &AvatarInput::default());
        w.step();
        times.push(started.elapsed().as_secs_f64() * 1e3);
        if tick % 120 == 119 {
            let ids = crown_ids(&w);
            let asleep = ids
                .iter()
                .filter(|id| {
                    w.index(**id)
                        .is_some_and(|i| w.world.bodies[i].sleep.asleep)
                })
                .count();
            let mut fast: Vec<(f64, EntityId, f64, f64, u32)> = ids
                .iter()
                .filter_map(|id| {
                    let i = w.index(*id)?;
                    let s = &w.world.bodies[i].structure;
                    Some((
                        s.velocity[0].length().max(s.angular_velocity[0].length()),
                        *id,
                        s.velocity[0].length(),
                        s.angular_velocity[0].length(),
                        w.world.bodies[i].solver.last_iterations,
                    ))
                })
                .collect();
            fast.sort_by(|a, b| b.0.total_cmp(&a.0));
            let iters: u32 = fast.iter().map(|f| f.4).sum();
            println!(
                "tick {}: crown asleep {asleep}/{} (bodies asleep {}/{}), max crown vel {:.4} m/s, contacts {}, crown solver iters {}, last tick {:.2} ms; fastest {:?}",
                tick + 1,
                ids.len(),
                w.world.sleeping(),
                w.world.bodies.len(),
                max_vel(&w, &ids),
                w.world.contacts.len(),
                iters,
                times.last().copied().unwrap_or(0.0),
                &fast[..fast.len().min(3)]
            );
            if asleep == ids.len() && asleep_at.is_none() {
                asleep_at = Some(tick + 1);
            }
        }
    }
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[(q * (times.len() - 1) as f64) as usize];
    println!(
        "CROWNREST p50 {:.2} ms p99 {:.2} ms worst {:.2} ms; all-asleep at {:?} ticks ({} s); bodies {}",
        at(0.5),
        at(0.99),
        at(1.0),
        asleep_at,
        asleep_at.map_or(-1.0, |t| t as f64 / 60.0),
        w.world.bodies.len()
    );
}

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
        // A bonded crown is one compound body per stem: its pieces have no
        // bodies of their own, so the stems are the bodies to sleep-count.
        w.tree_parts()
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
    // Per-tick physics profile deltas: the worst tick's composition is the
    // landing-tick cost breakdown (detect vs solve vs turn redos). Needs the
    // `profile` feature on creeer_physics (zeros without it).
    let mut prof_tot = [0u64; creeer_physics::profile::SLOTS];
    let mut worst_prof = [0u64; creeer_physics::profile::SLOTS];
    let mut worst_ms = 0.0f64;
    let mut worst_tick = 0u64;
    let mut worst_contacts = 0usize;
    let mut worst_awake = 0usize;
    let _ = creeer_physics::profile::take(); // drain the felling phase's counters
    // Server-step sections (creeer_core scopes in `world::step`): physics slots
    // alone left most of the wall tick unaccounted, so sum the frame totals too.
    let _want = creeer_core::profile::want();
    let mut clock = creeer_core::profile::clock(7);
    let mut seen_frame = 0u64;
    let mut scope_tot: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    let mut frames_seen = 0u64;
    for tick in 0..1200u64 {
        let started = std::time::Instant::now();
        w.steer(ada, &AvatarInput::default());
        w.step();
        let elapsed_ms = started.elapsed().as_secs_f64() * 1e3;
        times.push(elapsed_ms);
        // `take` drains the counters, so this tick's delta is the take itself.
        let delta = creeer_physics::profile::take();
        for i in 0..creeer_physics::profile::SLOTS {
            prof_tot[i] += delta[i];
        }
        if elapsed_ms > worst_ms {
            worst_ms = elapsed_ms;
            worst_prof = delta;
            worst_tick = tick + 1;
            worst_contacts = w.world.contacts.len();
            worst_awake = w.world.bodies.len() - w.world.sleeping();
        }
        if let Some(clock) = clock.as_mut() {
            clock.end_tick(tick);
        }
        for frame in creeer_core::profile::frames_since(&mut seen_frame) {
            frames_seen += 1;
            for (name, ns) in frame.totals() {
                *scope_tot.entry(name.to_owned()).or_default() += ns;
            }
        }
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
    // Worst tick composition and mean-per-tick profile (ns slots as ms/tick,
    // count slots raw/tick), largest first.
    let show = |label: &str, vals: [u64; creeer_physics::profile::SLOTS], div: f64| {
        let mut rows: Vec<(u64, &str, bool)> = creeer_physics::profile::NAMES
            .iter()
            .enumerate()
            .map(|(i, (slot, name))| (vals[i], *name, creeer_physics::profile::is_count(*slot)))
            .filter(|(v, _, _)| *v > 0)
            .collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.0));
        println!("{label}:");
        for (v, name, count) in rows.iter().take(12) {
            if *count {
                #[allow(clippy::cast_precision_loss)]
                let per = *v as f64 / div;
                println!("  {name}: {per:.1} /tick");
            } else {
                #[allow(clippy::cast_precision_loss)]
                let per_tick = *v as f64 / div / 1e6;
                println!("  {name}: {per_tick:.3} ms/tick");
            }
        }
    };
    println!(
        "WORSTTICK tick {worst_tick} {:.2} ms contacts {worst_contacts} awake {worst_awake}",
        worst_ms
    );
    show("worst tick profile", worst_prof, 1.0);
    show("mean over 1200 ticks", prof_tot, 1200.0);
    println!("server scopes over {frames_seen} frames (ms/tick):");
    let mut scopes: Vec<(u64, &String)> = scope_tot.iter().map(|(k, v)| (*v, k)).collect();
    scopes.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (ns, name) in scopes {
        #[allow(clippy::cast_precision_loss)]
        let per = ns as f64 / frames_seen.max(1) as f64 / 1e6;
        println!("  {name}: {per:.3}");
    }
}

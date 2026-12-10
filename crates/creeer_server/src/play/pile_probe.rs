//! The pile left by *log_bridge*'s collapse (G2P P1, run by hand): the scene played to tick `AT`,
//! its world written once (players taken out), then stepped by any build, tick by tick: the work,
//! the physics' phases, and each group of more than one body (its size, whether its step was an
//! impact's, its most Newton iterations in a substep), so a change is measured on the same state.
//!
//! `AT=1100 STATE=pile.bin cargo test -p creeer_server --release --features creeer_physics/profile
//! pile_write -- --ignored --nocapture`, then `pile_step` with `TICKS=60`.

use super::Play;
use super::scenes::{scene, terrain};
use creeer_physics::world::World;
use creeer_sim::TerrainGround;
use std::sync::Arc;

fn state_file() -> String {
    std::env::var("STATE").unwrap_or_else(|_| "pile.bin".into())
}

fn env(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The scene played to tick `AT`, its held bodies (the players) taken out, written to `STATE`.
#[test]
#[ignore = "slow: a measurement, run by hand"]
fn pile_write() {
    let s = scene("log_bridge").expect("the scene");
    let terrain = terrain();
    let mut play = Play::new((s.build)(terrain.clone()), s.name, s.players, &terrain);
    for tick in 0..env("AT", 1100) {
        let acts = (s.script)(tick, &play);
        play.tick(&acts);
    }
    let mut world = play.server.world.world.clone();
    world.retain_bodies(|_, b| !b.held);
    std::fs::write(state_file(), world.to_bytes()).expect("written");
    println!("{} bodies written", world.bodies.len());
}

/// The written state stepped `TICKS` ticks.
#[test]
#[ignore = "slow: a measurement, run by hand"]
fn pile_step() {
    let bytes = std::fs::read(state_file()).expect("the state (pile_write)");
    let mut world = World::from_bytes(&bytes).expect("a world");
    world.ground = Some(Arc::new(TerrainGround(terrain())));
    let mut total = 0;
    for tick in 0..env("TICKS", 60) {
        let before: u64 = world.bodies.iter().map(|b| b.solver.iterations_total).sum();
        let _ = creeer_physics::profile::take();
        let t = std::time::Instant::now();
        world.step();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let phases = creeer_physics::profile::take();
        let work = world
            .bodies
            .iter()
            .map(|b| b.solver.iterations_total)
            .sum::<u64>()
            - before;
        total += work;
        let counts: Vec<String> = (creeer_physics::profile::NAMES.iter())
            .filter(|(s, _)| phases[*s as usize] > 0 && creeer_physics::profile::is_count(*s))
            .map(|(s, n)| format!("{n} {}", phases[*s as usize]))
            .collect();
        println!(
            "tick {tick}: {ms:.1} ms, {work} iterations; {}",
            counts.join(", ")
        );
        for (bodies, _) in world.group_contacts() {
            if bodies.len() < 2 {
                continue;
            }
            let most = bodies
                .iter()
                .map(|&b| world.bodies[b].solver.last_iterations);
            let awake = bodies
                .iter()
                .filter(|&&b| !world.bodies[b].sleep.asleep)
                .count();
            let fastest = (bodies.iter())
                .map(|&b| {
                    world.bodies[b]
                        .structure
                        .velocity
                        .iter()
                        .map(|v| v.length())
                })
                .flat_map(|v| v.collect::<Vec<_>>())
                .fold(0.0, f64::max);
            println!(
                "  group of {} ({awake} awake): most {} iterations, fastest {fastest:.3} m/s",
                bodies.len(),
                most.max().unwrap_or(0),
            );
        }
    }
    println!("{total} iterations in all");
}

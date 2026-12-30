//! One shaving down a cog's tooth with the knife across it (ADR-0160).

use super::*;
use crate::play::one_board::BoardSite;
use crate::world::pare::side_tests::{LEANS, SIDE, gap_of};
use crate::world::trees_tests::wait;
use creeer_math::det;
use creeer_net::message::Target;
use std::time::Instant;

type All = (ServerWorld, BoardSite, EntityId);

/// The gap's side to the east: where it begins on the blank's top, the way down it and into the
/// tooth beside it.
fn side((w, site, _): &All) -> (DVec3, DVec3, DVec3) {
    let cog = &site.cog;
    let (s, c) = det::sin_cos(-LEANS);
    let (pos, turn) = w.piece_world_pose(site.board).expect("posed");
    let (lo, hi) = w.solids.bodies[&site.board].bounds().expect("solid");
    let top = pos + turn * DVec3::new(0.5 * (lo.x + hi.x), 0.5 * (lo.y + hi.y), hi.z);
    (
        top + cog.east * (SIDE + 0.5 * 0.0022 / c),
        cog.east * s - cog.up() * c,
        cog.east * c + cog.up() * s,
    )
}

/// A shaving from `from` to `to` down that side (m), held to take one so thick: kg gone, and the
/// longest a command or a tick took (ms).
fn shaves(
    all: &mut All,
    (begins, down, into): (DVec3, DVec3, DVec3),
    (from, to): (f64, f64),
    takes: f64,
) -> (f64, f64) {
    let (w, site, ada) = all;
    // (From where the side is now.)
    let at = begins + down * from;
    let (pos, turn) = w.piece_world_pose(site.board).expect("posed");
    let own = turn.conjugate();
    let hit =
        w.solids.bodies[&site.board].raycast(own * (at - into * 5e-3 - pos), own * into, 0.03);
    let at = hit.map_or(at, |h| pos + turn * h.point);
    let mass = |w: &ServerWorld| w.solids.bodies[&site.board].mass();
    let (before, mut worst) = (mass(w), 0.0_f64);
    let mut far = 0.0;
    while far < to - from {
        far = (far + 0.012).min(to - from);
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        let stroke = Stroke {
            target: Target {
                body: Some(site.board),
                at,
                seen,
            },
            into,
            along: site.cog.north,
            travel: takes,
            swept: down * far,
            narrow: true,
        };
        let began = Instant::now();
        w.stroke(*ada, &stroke).expect("pushed");
        worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
        for _ in 0..3 {
            let began = Instant::now();
            wait(w, *ada, 1);
            worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
        }
    }
    wait(w, *ada, 4);
    (before - mass(w), worst)
}

/// How deep the side is each half millimetre down it (mm).
fn deep((w, site, _): &All, (begins, down, into): (DVec3, DVec3, DVec3)) -> Vec<f64> {
    let (pos, turn) = w.piece_world_pose(site.board).expect("posed");
    let own = turn.conjugate();
    (4..75)
        .map(|k| {
            let from = begins + down * (4.7e-4 * f64::from(k) + 1.3e-4) - into * 5e-3;
            let hit = w.solids.bodies[&site.board].raycast(own * (from - pos), own * into, 0.03);
            hit.map_or(99.0, |h| 1e3 * h.distance - 5.0)
        })
        .collect()
}

fn steepest(deep: &[f64]) -> f64 {
    let steps = deep.windows(2).map(|w| (w[1] - w[0]).abs());
    steps.fold(0.0, f64::max)
}

/// Shaved down it from the top five times the side has gone back evenly, all across, with no steps.
#[test]
fn a_tooths_side_shaved_down_is_smooth() {
    let mut all = gap_of(0.092, 2);
    let at = side(&all);
    let (mut gone, mut worst) = (0.0, 0.0_f64);
    for _ in 0..5 {
        let (kg, ms) = shaves(&mut all, at, (0.0, 0.035), 3e-4);
        assert!(kg > 0.0, "nothing gone");
        (gone, worst) = (gone + kg, worst.max(ms));
    }
    let d = deep(&all, at);
    let solid = &all.0.solids.bodies[&all.1.board];
    println!(
        "{:.3} g gone, {} cells, {worst:.2} ms\n{d:.2?}",
        1e3 * gone,
        solid.cells().len()
    );
    let should = 5.0 * 3e-4 * 35e-3 * 0.022 * solid.density;
    assert!((gone / should - 1.0).abs() < 0.2, "{gone} kg of {should}");
    assert!(steepest(&d) < 0.1, "{}", steepest(&d));
}

/// Held for a thicker one than the hand parts, it takes what that parts.
#[test]
fn it_takes_no_more_than_the_hand_parts() {
    let (mut thick, mut thin) = (gap_of(0.092, 2), gap_of(0.092, 2));
    let at = side(&thick);
    let most = shaves(&mut thick, at, (0.0, 0.035), 2e-3).0;
    let little = shaves(&mut thin, at, (0.0, 0.035), 1e-4).0;
    println!("{:.3} g, {:.3} g", 1e3 * most, 1e3 * little);
    assert!(
        most > 2.0 * little && most < 5.0 * little,
        "{most} and {little}"
    );
}

/// Forty shavings, begun and ended anywhere: each takes wood, it stays one piece of few cells with a
/// smooth face, light on the tick.
#[test]
fn tick_budget_a_tooths_side_shaved_anyhow() {
    let mut all = gap_of(0.092, 2);
    let at = side(&all);
    let (mut idle, mut worst) = (0, 0.0_f64);
    for k in 0..40_i32 {
        let from = 5e-3 * f64::from(k * 7 % 6);
        let to = (from + 0.01 + 5e-3 * f64::from(k * 3 % 5)).min(0.045);
        let (gone, ms) = shaves(&mut all, at, (from, to), 5e-5 * f64::from(2 + k % 6));
        idle += u32::from(gone <= 0.0);
        worst = worst.max(ms);
    }
    let d = deep(&all, at);
    let cells = all.0.solids.bodies[&all.1.board].cells().len();
    println!(
        "{idle} took none, {cells} cells, steepest {:.3} mm, worst {worst:.2} ms\n{d:.2?}",
        steepest(&d)
    );
    assert_eq!(idle, 0, "took none");
    assert!(cells < 64, "{cells} cells");
    assert!(steepest(&d) < 0.15, "{} mm at once", steepest(&d));
    #[cfg(not(debug_assertions))]
    assert!(worst < 5.0, "{worst:.2} ms");
}

/// Pushed on at once for the next, the hand has cut all it went of the last. (A new one was begun in
/// its place, and up to 4.5 mm of a shaving were left standing.)
#[test]
fn the_next_shaving_waits_for_the_rest_of_the_last() {
    let gone = |both: bool| {
        let mut all = gap_of(0.092, 2);
        let (begins, down, into) = side(&all);
        let (w, site, ada) = &mut all;
        let before = w.solids.bodies[&site.board].mass();
        let mut tells = |from: f64| {
            #[allow(clippy::cast_precision_loss)]
            let target = Target {
                body: Some(site.board),
                at: begins + down * from,
                seen: w.tick as f64,
            };
            let stroke = Stroke {
                target,
                into,
                along: site.cog.north,
                travel: 3e-4,
                swept: down * 0.010,
                narrow: true,
            };
            w.stroke(*ada, &stroke).expect("pushed");
        };
        tells(0.0);
        if both {
            tells(0.020);
        }
        wait(w, *ada, 8);
        before - w.solids.bodies[&site.board].mass()
    };
    let (one, two) = (gone(false), gone(true));
    println!("{:.3} g, {:.3} g", 1e3 * one, 1e3 * two);
    assert!(one > 0.0 && two > 1.5 * one, "{one} kg and {two} kg");
}

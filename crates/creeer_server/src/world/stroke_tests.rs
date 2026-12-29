//! One board sawn through by strokes told as a client tells them (ADR-0129): the kerf is where
//! the blade was laid and nowhere else, the work is a man's, and it stays light on the tick.

use super::super::tests::terrain;
use super::super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::CogSite;
use crate::play::one_board::{BOARD, MIDDLE, board_world};
use crate::world::bench_cost_tests::{timed, within_budget};
use creeer_building::bench::TOP_HEIGHT;
use creeer_net::message::Target;

const KERF: f64 = 2.2e-3;

/// Ada before the board's free end, the saw in her hand.
fn sawyer() -> (ServerWorld, EntityId, CogSite, EntityId) {
    let (mut w, site) = board_world(terrain());
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(0.45, 0.0, -0.75));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let saw = site.tools[0];
    let i = w.index(saw).expect("the saw");
    let at = w.world.bodies[i].structure.position[0];
    let load = (i, 0);
    w.take_hold(ada, load, at).expect("takes the saw");
    wait(&mut w, ada, 60);
    (w, ada, site.cog, site.board)
}

/// The blade laid on the board's top `x` along the bench and drawn `travel` across it, `turned`
/// (rad) from square.
fn laid(
    w: &ServerWorld,
    cog: &CogSite,
    body: EntityId,
    x: f64,
    travel: f64,
    turned: f64,
) -> Stroke {
    let (s, c) = creeer_math::det::sin_cos(turned);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Stroke {
        target: Target {
            body: Some(body),
            at: cog.at(x, TOP_HEIGHT + BOARD.y, MIDDLE.1),
            seen,
        },
        into: -cog.up(),
        along: cog.north * c + cog.east * s,
        travel,
        swept: DVec3::ZERO,
        narrow: false,
    }
}

/// Every solid's mass and its reach along the bench.
fn pieces(w: &ServerWorld, cog: &CogSite) -> Vec<(f64, f64, f64)> {
    let mut all: Vec<_> = (w.solids.bodies.iter())
        .map(|(id, solid)| {
            let (pos, turn) = w.piece_world_pose(*id).expect("posed");
            let x = |p: DVec3| (pos + turn * p - cog.ground).dot(cog.east);
            let cells = solid.cells();
            let xs = || cells.iter().flat_map(|c| &c.vertices).map(|p| x(*p));
            let (lo, hi) = (xs().fold(f64::MAX, f64::min), xs().fold(f64::MIN, f64::max));
            (solid.mass(), lo, hi)
        })
        .collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all
}

/// Its middle 12 cm off the board and the rest of it on the wood, a blade cuts as well. (It showed
/// its line and took nothing.)
#[test]
fn a_blade_cuts_with_its_middle_off_the_wood() {
    let (mut w, ada, cog, board) = sawyer();
    let before = w.solids.bodies[&board].mass();
    for _ in 0..12 {
        let mut stroke = laid(&w, &cog, board, 0.4, 0.3, 0.0);
        stroke.target.at -= cog.north * 0.12;
        w.stroke(ada, &stroke).expect("drawn");
        wait(&mut w, ada, 30);
    }
    let gone = before - w.solids.bodies[&board].mass();
    println!("{:.2} g sawn", 1e3 * gone);
    assert!(gone > 5e-4);
}

#[test]
fn a_board_is_sawn_square_through_where_the_blade_is_laid() {
    let (mut w, ada, cog, board) = sawyer();
    let whole = pieces(&w, &cog);
    assert_eq!(whole.len(), 1);
    let density = whole[0].0 / (BOARD.x * BOARD.y * BOARD.z);
    let mut steps: Vec<f64> = Vec::new();
    let (mut told, mut worst) = (0.0, 0.0_f64);
    while w.solids.bodies.len() == 1 && told < 40.0 {
        let stroke = laid(&w, &cog, board, 0.72, 0.05, 0.0);
        let began = std::time::Instant::now();
        w.apply(&Command::Stroke(stroke), Some(ada))
            .expect("draws the saw");
        let cut = began.elapsed().as_secs_f64() * 1e3;
        for _ in 0..3 {
            let began = std::time::Instant::now();
            wait(&mut w, ada, 1);
            steps.push(began.elapsed().as_secs_f64() * 1e3);
        }
        worst = worst.max(cut);
        told += 0.05;
    }
    steps.sort_by(f64::total_cmp);
    let usual = steps[steps.len() * 9 / 10];
    println!("{told:.2} m of strokes; a cut {worst:.2} ms at most, a step {usual:.2} ms");
    let cells: Vec<usize> = w.solids.bodies.values().map(|s| s.cells().len()).collect();
    let after = pieces(&w, &cog);
    assert_eq!(after.len(), 2, "sawn in two");
    // A man saws through 12 cm of spruce board, 22 mm thick, in some 10 to 20 strokes of 40 cm out
    // and as much back. (Under 4 m of them until ADR-0150: three seconds, "way too quick".)
    assert!((8.0..16.0).contains(&told), "{told} m of strokes");
    // Only the kerf is gone, to its dust; and each side ends where the blade was.
    let gone = (whole[0].0 - after[0].0 - after[1].0) / (density * BOARD.y * BOARD.z);
    assert!((gone - KERF).abs() < 2e-4, "{} mm gone", gone * 1e3);
    let left = after[0].0 / (density * BOARD.y * BOARD.z);
    let end = MIDDLE.0 - 0.5 * BOARD.x + left;
    assert!((end - (0.72 - 0.5 * KERF)).abs() < 1e-3, "ends at {end}");
    assert!(cells.iter().all(|c| *c <= 3), "whole pieces, not crumbs");
}

/// A hand that shakes a little does not widen the cut; one laid elsewhere starts another.
#[test]
fn the_kerf_guides_the_blade_and_another_line_starts_another() {
    let (mut w, ada, cog, board) = sawyer();
    let mass = |w: &ServerWorld| w.solids.bodies[&board].mass();
    let whole = mass(&w);
    for k in 0..60 {
        let shaken = 0.72 + 1.0e-3 * f64::from(k % 3 - 1);
        let stroke = laid(&w, &cog, board, shaken, 0.05, 0.01 * f64::from(k % 2));
        w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
        wait(&mut w, ada, 3);
    }
    let bounds = |w: &ServerWorld| {
        let s = &w.solids.bodies[&board];
        s.cells()
            .iter()
            .filter(|c| {
                let xs = c.vertices.iter().map(|p| p.x);
                xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min) < 1e-3
            })
            .count()
    };
    assert!(mass(&w) < whole);
    assert_eq!(bounds(&w), 0, "no slivers beside the kerf");
    let one = mass(&w);
    for _ in 0..30 {
        let stroke = laid(&w, &cog, board, 0.60, 0.05, 0.0);
        w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
        wait(&mut w, ada, 3);
    }
    assert!(mass(&w) < one, "a second kerf");
    assert_eq!(w.solids.bodies.len(), 1);
}

/// However much is told at once, a hand is no faster and no stronger; and no blade, no cut.
#[test]
fn told_too_much_or_without_a_blade_it_does_not_cut_more() {
    let (mut w, ada, cog, board) = sawyer();
    let whole = w.solids.bodies[&board].mass();
    let stroke = laid(&w, &cog, board, 0.72, 1e6, 0.0);
    w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
    let lost = whole - w.solids.bodies[&board].mass();
    assert!(lost < 0.02 * whole, "{lost} kg at one blow");
    w.apply(&Command::Drop, Some(ada)).expect("lets go");
    wait(&mut w, ada, 5);
    let before = w.solids.bodies.get(&board).map(SolidBody::mass);
    let stroke = laid(&w, &cog, board, 0.60, 0.05, 0.0);
    assert!(w.apply(&Command::Stroke(stroke), Some(ada)).is_err());
    assert_eq!(w.solids.bodies.get(&board).map(SolidBody::mass), before);
}

/// Draws the saw through the board on the bench, three ticks a stroke, and times each tick.
fn sawn_through() -> (ServerWorld, EntityId, Vec<f64>) {
    let (mut w, ada, cog, board) = sawyer();
    let mut ticks = Vec::new();
    for _ in 0..300 {
        if w.solids.bodies.len() > 1 {
            break;
        }
        let stroke = laid(&w, &cog, board, 0.72, 0.05, 0.0);
        w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
        (0..3).for_each(|_| timed(&mut w, ada, &mut ticks));
    }
    assert!(w.solids.bodies.len() > 1, "not sawn through");
    (w, ada, ticks)
}

#[test]
fn tick_budget_a_board_sawn_through_on_the_bench() {
    let (_, _, ticks) = sawn_through();
    within_budget("sawing", ticks);
}

/// The end cut off lands against the bench's leg and rattles there (17 ms at worst before ADR-0135).
#[test]
fn tick_budget_an_end_cut_off_falls_beside_the_bench() {
    let (mut w, ada, _) = sawn_through();
    let mut ticks = Vec::new();
    (0..150).for_each(|_| timed(&mut w, ada, &mut ticks));
    within_budget("after sawing", ticks);
}

//! The board's end pared with a knife, told as a client tells it (ADR-0130): shavings where the
//! edge goes, none elsewhere, the wood never split, and light on the tick.

use super::super::tests::terrain;
use super::super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::CogSite;
use crate::play::one_board::{BOARD, MIDDLE, board_world};
use creeer_building::bench::TOP_HEIGHT;
use creeer_net::message::Target;

/// Ada at the board's free end, the knife in her hand.
fn with_knife() -> (ServerWorld, EntityId, CogSite, EntityId) {
    let (mut w, site) = board_world(terrain());
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(1.35, 0.0, MIDDLE.1));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let knife = site.tools[2];
    let i = w.index(knife).expect("the knife");
    let at = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), at).expect("takes the knife");
    wait(&mut w, ada, 60);
    (w, ada, site.cog, site.board)
}

/// Where the board's free end is along the bench, by its own matter.
fn end(w: &ServerWorld, cog: &CogSite, board: EntityId) -> f64 {
    let (pos, turn) = w.piece_world_pose(board).expect("posed");
    (w.solids.bodies[&board].cells().iter())
        .flat_map(|c| c.vertices.clone())
        .map(|p| (pos + turn * p - cog.ground).dot(cog.east))
        .fold(f64::MIN, f64::max)
}

/// The edge upright on the end, pushed from `z` on by `step` across it.
fn push(w: &ServerWorld, cog: &CogSite, board: EntityId, z: f64, step: f64) -> Stroke {
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Stroke {
        target: Target {
            body: Some(board),
            at: cog.at(end(w, cog, board), TOP_HEIGHT + 0.5 * BOARD.y, z + step),
            seen,
        },
        into: -cog.east,
        along: -cog.up(),
        travel: 0.0,
        swept: cog.north * step,
        narrow: false,
    }
}

/// One stroke over the whole end, a centimetre every other tick: the longest a command took (ms),
/// and into `steps` every step.
fn over(
    w: &mut ServerWorld,
    ada: EntityId,
    cog: &CogSite,
    board: EntityId,
    steps: &mut Vec<f64>,
) -> f64 {
    let mut cut = 0.0_f64;
    let from = MIDDLE.1 - 0.5 * BOARD.z - 0.01;
    for k in 0..14 {
        let stroke = push(w, cog, board, from + 0.01 * f64::from(k), 0.01);
        let began = std::time::Instant::now();
        w.apply(&Command::Stroke(stroke), Some(ada))
            .expect("pushes the knife");
        cut = cut.max(began.elapsed().as_secs_f64() * 1e3);
        for _ in 0..2 {
            let began = std::time::Instant::now();
            wait(w, ada, 1);
            steps.push(began.elapsed().as_secs_f64() * 1e3);
        }
    }
    cut
}

#[test]
fn a_sawn_end_is_pared_clean_shaving_by_shaving() {
    let (mut w, ada, cog, board) = with_knife();
    let (whole, was) = (w.solids.bodies[&board].mass(), end(&w, &cog, board));
    let (mut cut, mut steps) = (0.0_f64, Vec::new());
    for _ in 0..10 {
        cut = cut.max(over(&mut w, ada, &cog, board, &mut steps));
    }
    steps.sort_by(f64::total_cmp);
    let (usual, step) = (steps[steps.len() / 2], steps[steps.len() - 1]);
    let solid = &w.solids.bodies[&board];
    let off = was - end(&w, &cog, board);
    println!(
        "{:.2} mm off in 10 strokes, {} strips; a push {cut:.2} ms at most, a step {usual:.2} ms, {step:.2} at most",
        off * 1e3,
        solid.shaved.len()
    );
    // Thin shavings, one a stroke; the board whole, its end still one flat face.
    assert!((0.5e-3..5.1e-3).contains(&off), "{off} m off");
    assert_eq!((w.solids.bodies.len(), solid.cells().len()), (1, 1));
    assert!(solid.shaved.len() <= 4, "{} strips", solid.shaved.len());
    // (In its own frame: it need not lie dead true.) Only the shavings are gone.
    let (lo, hi) = solid.bounds().expect("a board");
    let box_of = |e: DVec3| e.x * e.y * e.z * solid.density;
    assert!((solid.mass() - box_of(hi - lo)).abs() < 1e-9);
    assert!((hi.y - lo.y - BOARD.y).abs() < 1e-9 && (hi.z - lo.z - BOARD.z).abs() < 1e-9);
    assert!(solid.mass() < whole);
}

#[test]
fn half_an_end_pared_is_clean_there_only() {
    let (mut w, ada, cog, board) = with_knife();
    let was = end(&w, &cog, board);
    for k in 0..6 {
        let z = MIDDLE.1 - 0.5 * BOARD.z + 0.01 * f64::from(k);
        let stroke = push(&w, &cog, board, z, 0.01);
        w.apply(&Command::Stroke(stroke), Some(ada))
            .expect("pushes");
        wait(&mut w, ada, 2);
    }
    let solid = &w.solids.bodies[&board];
    // (As deep at its end as at its start: it does not dig itself in, ADR-0137.)
    assert_eq!(solid.shaved.len(), 1, "one stroke");
    assert!((1e-4..5e-4).contains(&solid.shaved[0].depth));
    assert!((end(&w, &cog, board) - was).abs() < 1e-4);
    let (pos, turn) = w.piece_world_pose(board).expect("posed");
    let on = |z: f64| {
        let p = cog.at(end(&w, &cog, board), TOP_HEIGHT + 0.5 * BOARD.y, z);
        turn.conjugate() * (p - pos)
    };
    let clean = |z: f64| solid.shaved.iter().any(|s| s.covers(on(z)));
    assert!(clean(MIDDLE.1 - 0.05) && !clean(MIDDLE.1 + 0.03));
}

/// Slid along itself it does not cut; laid with too much of itself on end grain it does not bite, and says
/// so; told of a leap it goes no farther than a hand; and out of reach, not at all.
#[test]
fn it_cuts_only_as_a_hand_can_push_it() {
    let (mut w, ada, cog, board) = with_knife();
    let mass = w.solids.bodies[&board].mass();
    let none = |w: &ServerWorld| w.solids.bodies[&board].shaved.is_empty();
    // Slid along itself.
    let mut slid = push(&w, &cog, board, MIDDLE.1, 0.01);
    slid.swept = cog.up() * 0.01;
    w.apply(&Command::Stroke(slid), Some(ada)).expect("slides");
    assert!(none(&w));
    // Lying along the end: 95 mm of end grain at once.
    let mut wide = push(&w, &cog, board, MIDDLE.1, 0.0);
    (wide.along, wide.swept) = (cog.north, -cog.up() * 0.01);
    w.apply(&Command::Stroke(wide), Some(ada)).expect("tries");
    assert!(none(&w));
    let told = w.take_notes();
    assert!(
        told.iter().any(|n| n.1.contains("turn the blade")),
        "{told:?}"
    );
    // A leap.
    let leap = push(&w, &cog, board, MIDDLE.1 - 2.0, 2.0);
    w.apply(&Command::Stroke(leap), Some(ada)).expect("pushes");
    let s = w.solids.bodies[&board].shaved[0];
    assert!((s.to - s.from).length() < 0.45, "{s:?}");
    // Far off.
    let mut far = push(&w, &cog, board, MIDDLE.1, 0.01);
    far.target.at += cog.east * 9.0;
    assert!(w.apply(&Command::Stroke(far), Some(ada)).is_err());
    assert!((w.solids.bodies[&board].mass() - mass).abs() < 1e-4 * mass);
}

/// The bench as it comes, then the end pared over ten strokes, then left.
#[test]
fn tick_budget_a_board_pared_on_the_bench() {
    use crate::world::bench_cost_tests::{timed, within_budget};
    let (mut w, ada, cog, board) = with_knife();
    let (mut before, mut steps, mut rest) = (Vec::new(), Vec::new(), Vec::new());
    (0..30).for_each(|_| timed(&mut w, ada, &mut before));
    let from = MIDDLE.1 - 0.5 * BOARD.z - 0.01;
    for _ in 0..10 {
        for k in 0..14 {
            let stroke = push(&w, &cog, board, from + 0.01 * f64::from(k), 0.01);
            w.apply(&Command::Stroke(stroke), Some(ada))
                .expect("pushes");
            (0..2).for_each(|_| timed(&mut w, ada, &mut steps));
        }
    }
    (0..60).for_each(|_| timed(&mut w, ada, &mut rest));
    within_budget("before paring", before);
    within_budget("paring", steps);
    within_budget("after paring", rest);
}

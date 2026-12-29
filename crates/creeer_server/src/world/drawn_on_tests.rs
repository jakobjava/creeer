//! A line drawn on the board with the scribe, told as a client tells it (ADR-0134): where the
//! point went and nowhere else, up to the wood's edges, no matter gone, and light on the tick.

use super::super::tests::terrain;
use super::super::trees_tests::{put, wait};
use super::*;
use crate::play::cog::CogSite;
use crate::play::one_board::{BOARD, MIDDLE, board_world};
use creeer_building::bench::TOP_HEIGHT;
use creeer_net::message::Target;
use creeer_sim::solid::{MARK_LINE, Mark};

/// Where along the bench the board is sawn.
const ACROSS_AT: f64 = 0.66;

/// Ada at the board's side, the scribe in her hand.
fn with_scribe() -> (ServerWorld, EntityId, CogSite, EntityId) {
    let (mut w, site) = board_world(terrain());
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(0.35, 0.0, -0.70));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let scribe = site.tools[1];
    let i = w.index(scribe).expect("the scribe");
    let at = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), at).expect("takes the scribe");
    wait(&mut w, ada, 60);
    (w, ada, site.cog, site.board)
}

/// The point pressed down on the board's top, gone from `from` to `to` (along the bench, across).
fn drawn(
    w: &ServerWorld,
    cog: &CogSite,
    board: EntityId,
    (from, to): ((f64, f64), (f64, f64)),
) -> Stroke {
    let on = |(x, z): (f64, f64)| cog.at(x, TOP_HEIGHT + BOARD.y, z);
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Stroke {
        target: Target {
            body: Some(board),
            at: on(to),
            seen,
        },
        into: -cog.up(),
        along: cog.north,
        travel: 0.0,
        swept: on(to) - on(from),
        narrow: false,
    }
}

/// Draws through `way`'s places, a part every other tick.
fn draw(
    w: &mut ServerWorld,
    ada: EntityId,
    (cog, board): (&CogSite, EntityId),
    way: &[(f64, f64)],
) {
    for two in way.windows(2) {
        let stroke = drawn(w, cog, board, (two[0], two[1]));
        w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
        wait(w, ada, 2);
    }
}

fn marks(w: &ServerWorld, board: EntityId) -> &[Mark] {
    &w.solids.bodies[&board].marks
}

/// A place on the board's top, in the board's own frame.
fn own(w: &ServerWorld, cog: &CogSite, board: EntityId, (x, z): (f64, f64)) -> DVec3 {
    let (pos, turn) = w.piece_world_pose(board).expect("posed");
    turn.conjugate() * (cog.at(x, TOP_HEIGHT + BOARD.y, z) - pos)
}

/// Begun before the near edge and ended past the far one, a straight line is one mark from edge
/// to edge, on the face.
#[test]
fn a_line_drawn_across_goes_from_edge_to_edge() {
    let (mut w, ada, cog, board) = with_scribe();
    let whole = w.solids.bodies[&board].mass();
    let way: Vec<(f64, f64)> = (0..=14)
        .map(|k| (ACROSS_AT, MIDDLE.1 - 0.07 + 0.01 * f64::from(k)))
        .collect();
    draw(&mut w, ada, (&cog, board), &way);
    let solid = &w.solids.bodies[&board];
    assert_eq!(solid.marks.len(), 1, "{:?}", solid.marks);
    let m = solid.marks[0];
    assert_eq!(m.style, MARK_LINE);
    let long = (m.b - m.a).length();
    assert!((long - BOARD.z).abs() < 0.5e-3, "{long} m long");
    let (_, hi) = solid.bounds().expect("a board");
    for p in [m.a, m.b] {
        assert!((p.y - hi.y).abs() < 1e-6, "{p} is not on the face");
        assert!((p.x - own(&w, &cog, board, way[0]).x).abs() < 1e-3);
    }
    assert!((solid.mass() - whole).abs() < 1e-12, "no wood goes");
}

/// A curve lies where the point went, and nothing lies where it did not.
#[test]
fn a_curve_lies_where_the_point_went_and_nowhere_else() {
    let (mut w, ada, cog, board) = with_scribe();
    let way: Vec<(f64, f64)> = (0..=40)
        .map(|k| {
            let (sin, cos) = creeer_math::det::sin_cos(0.07 * f64::from(k));
            (ACROSS_AT - 0.04 * cos, MIDDLE.1 - 0.02 + 0.04 * sin)
        })
        .collect();
    draw(&mut w, ada, (&cog, board), &way);
    let middle = own(&w, &cog, board, (ACROSS_AT, MIDDLE.1 - 0.02));
    let marks = marks(&w, board);
    assert!(marks.len() > 5);
    for m in marks {
        for k in 0..=4 {
            let p = m.a.lerp(m.b, 0.25 * f64::from(k));
            let off = ((p - middle).length() - 0.04).abs();
            assert!(off < 0.7e-3, "{off} m off the curve");
        }
    }
    for two in marks.windows(2) {
        assert!((two[0].b - two[1].a).length() < 0.5e-3, "a gap");
    }
}

/// Set down it leaves a dot; told of a leap it goes no farther than a hand; beside the wood it
/// leaves nothing; out of reach it does not go.
#[test]
fn it_marks_only_as_a_hand_can_draw_it() {
    let (mut w, ada, cog, board) = with_scribe();
    let at = (ACROSS_AT, MIDDLE.1);
    let beside = (ACROSS_AT, MIDDLE.1 - 0.5 * BOARD.z - 0.02);
    let told = |w: &mut ServerWorld, from, to| {
        let stroke = drawn(w, &cog, board, (from, to));
        w.apply(&Command::Stroke(stroke), Some(ada))
    };
    told(&mut w, beside, beside).expect("beside it");
    assert!(marks(&w, board).is_empty());
    told(&mut w, at, at).expect("set down");
    assert!(matches!(marks(&w, board), [m] if m.a == m.b));
    told(&mut w, (at.0 - 3.0, at.1), at).expect("a leap");
    let last = *marks(&w, board).last().expect("a mark");
    assert!((last.b - last.a).length() < 0.45, "{last:?}");
    assert!(told(&mut w, at, (at.0 + 9.0, at.1)).is_err());
}

/// The bench as it comes, then a curving line drawn for some seconds, then left.
#[test]
fn tick_budget_a_line_drawn_on_the_bench() {
    use crate::world::bench_cost_tests::{timed, within_budget};
    let (mut w, ada, cog, board) = with_scribe();
    let (mut before, mut steps, mut rest) = (Vec::new(), Vec::new(), Vec::new());
    (0..30).for_each(|_| timed(&mut w, ada, &mut before));
    let on = |k: i32| {
        let (sin, cos) = creeer_math::det::sin_cos(0.15 * f64::from(k));
        (ACROSS_AT - 0.04 * cos, MIDDLE.1 + 0.04 * sin)
    };
    let mut told = 0.0_f64;
    for k in 0..140 {
        let stroke = drawn(&w, &cog, board, (on(k), on(k + 1)));
        let began = std::time::Instant::now();
        w.apply(&Command::Stroke(stroke), Some(ada)).expect("draws");
        told = told.max(began.elapsed().as_secs_f64() * 1e3);
        (0..2).for_each(|_| timed(&mut w, ada, &mut steps));
    }
    (0..60).for_each(|_| timed(&mut w, ada, &mut rest));
    println!(
        "a part told {told:.2} ms at most, {} marks",
        marks(&w, board).len()
    );
    assert!(told < 5.0, "{told} ms");
    within_budget("before drawing", before);
    within_budget("drawing", steps);
    within_budget("after drawing", rest);
}

/// However much is drawn on a board, what is told of a new line is that line, not the board.
#[test]
fn only_the_new_line_is_told() {
    let (mut w, ada, cog, board) = with_scribe();
    let mut most = 0;
    for k in 0..30 {
        let (x, side) = (ACROSS_AT + 0.004 * f64::from(k), f64::from(k % 2));
        let z = MIDDLE.1 - 0.02 + 0.01 * side;
        draw(&mut w, ada, (&cog, board), &[(x, z), (x + 0.003, z + 0.02)]);
        let (whole, told) = (w.take_changed(), w.take_marked());
        // (The first makes the board a thing that can be drawn on: told whole.)
        if k == 0 {
            continue;
        }
        assert!(!whole.contains(&board), "the whole board told at line {k}");
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].0, told[0].1.entity), (board, board));
        most = most.max(told[0].1.marks.len());
    }
    assert!(marks(&w, board).len() >= 30);
    assert!(most <= 2 * 49 + 4, "{most} bytes");
}

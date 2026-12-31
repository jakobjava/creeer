//! What a vice holds (ADR-0149), on the bench of the drawing scene.

use super::*;
use crate::play::one_board::{BLANK, BoardSite, VICE_AT, blank_world};
use crate::play::scenes::terrain;
use crate::world::bench_cost_tests::{timed, within_budget};
use crate::world::trees_tests::{put, wait};
use creeer_building::bench::TOP_HEIGHT;
use creeer_math::det;
use creeer_math::glam::DMat3;
use creeer_net::message::{Stroke, Target};

/// The blank stood in the open vice, its middle `up` over the bench's top, a little askew.
pub(crate) fn stood(up: f64) -> (ServerWorld, BoardSite) {
    let (mut w, site) = blank_world(terrain());
    let cog = &site.cog;
    let at = cog.at(VICE_AT + 0.02, TOP_HEIGHT + up, -0.28 - 0.025);
    // (Its broad side, its own y, to the player.)
    let turn = DQuat::from_mat3(&DMat3::from_cols(cog.east, -cog.north, cog.up()));
    let askew = DQuat::from_axis_angle(cog.up(), 0.1);
    w.stand_at(site.board, Frame64::new(at, (askew * turn).normalize()));
    w.vice_takes(site.board);
    (w, site)
}

/// The vice's mouth as its bench stands now.
fn mouth(w: &ServerWorld) -> Frame64 {
    w.node_pose(w.vices[0].host).expect("the bench") * w.vices[0].mouth
}

fn at(w: &ServerWorld, id: EntityId) -> DVec3 {
    w.pose_of(id).expect("there").position
}

/// Let go of between the jaws, a piece is drawn flat to the bench's edge and stays there; the jaw
/// closes on it.
#[test]
fn what_is_let_go_of_between_the_jaws_is_held_flat() {
    let (mut w, site) = stood(0.0);
    assert!(w.in_vice(site.board));
    for _ in 0..90 {
        w.step();
    }
    let mouth = mouth(&w);
    let out = |p: DVec3| (p - mouth.position).dot(mouth.rotation * DVec3::Z);
    let p = w.pose_of(site.board).expect("there");
    let flat = (p.rotation * DVec3::Y).dot(mouth.rotation * DVec3::Z);
    assert!(flat > 1.0 - 1e-9, "not flat");
    assert!((out(p.position) - 0.5 * BLANK.y).abs() < 1e-6);
    let jaw = at(&w, site.vice.expect("a vice"));
    let gap = out(jaw) - 0.5 * w.vices[0].measures.jaw.z;
    assert!((gap - BLANK.y).abs() < 1e-6, "the jaw stands {gap} m off");
    for _ in 0..180 {
        w.step();
    }
    assert!((at(&w, site.board) - p.position).length() < 1e-6);
}

/// Let go of anywhere else it falls as it did.
#[test]
fn what_is_let_go_of_over_the_vice_falls() {
    let (mut w, site) = stood(0.30);
    assert!(!w.in_vice(site.board));
    let was = at(&w, site.board);
    for _ in 0..30 {
        w.step();
    }
    assert!((at(&w, site.board) - was).length() > 0.1);
}

/// Taken in hand it comes out, and the vice opens; the vice itself is not to be taken.
#[test]
fn taken_it_comes_out_and_the_vice_opens() {
    let (mut w, site) = stood(0.0);
    let jaw = site.vice.expect("a vice");
    for _ in 0..60 {
        w.step();
    }
    assert!(w.vice_lets_go(jaw).is_err());
    w.vice_lets_go(site.board).expect("out");
    let i = w.index(site.board).expect("there");
    assert!(!w.world.bodies[i].structure.held_fast(0));
    for _ in 0..60 {
        w.step();
    }
    assert!((w.vices[0].open - w.vices[0].measures.opens).abs() < 1e-9);
    assert!(!w.in_vice(site.board));
}

/// Taken out, it leaves nothing behind that is held: the jaw is opened for it. (An offcut held on
/// beside it, nothing went in any more.)
#[test]
fn what_else_is_between_the_jaws_falls_as_one_is_taken_out() {
    let (mut w, site) = stood(0.0);
    let other = site.tools[1];
    let mut vices = std::mem::take(&mut w.vices);
    let held = vices[0].holds[0].clone();
    vices[0].holds.push(Held { id: other, ..held });
    w.grips(&vices[0], other);
    w.vices = vices;
    let fast = |w: &ServerWorld| {
        let i = w.index(other).expect("there");
        w.world.bodies[i].structure.held_fast(0)
    };
    assert!(fast(&w) && w.in_vice(other));
    w.vice_lets_go(site.board).expect("out");
    assert!(!fast(&w) && !w.in_vice(other));
}

/// The blank in the vice and Ada before it, the saw in her hand.
fn sawyer() -> (ServerWorld, BoardSite, EntityId) {
    let (mut w, site) = stood(0.0);
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(VICE_AT, 0.0, -0.85));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let i = w.index(site.tools[0]).expect("the saw");
    let on = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), on).expect("takes the saw");
    wait(&mut w, ada, 60);
    (w, site, ada)
}

/// Draws the saw level across the blank's top edge, `x` from the vice's middle, its cut going down
/// `leant` (rad) aside, for `ticks`; what the server said last.
fn saws(
    (w, site, ada): &mut (ServerWorld, BoardSite, EntityId),
    (x, leant): (f64, f64),
    ticks: u32,
) -> Result<(), String> {
    let (s, c) = det::sin_cos(leant);
    let cog = site.cog.clone();
    let mut said = Ok(());
    for _ in 0..ticks {
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        let told = w.stroke(
            *ada,
            &Stroke {
                target: Target {
                    body: Some(site.board),
                    at: cog.at(
                        VICE_AT + x,
                        TOP_HEIGHT + 0.5 * BLANK.x,
                        -0.28 - 0.5 * BLANK.y,
                    ),
                    seen,
                },
                into: cog.east * s - cog.up() * c,
                along: cog.north,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: false,
            },
        );
        wait(w, *ada, 1);
        if told.is_err() {
            said = told;
            break;
        }
    }
    said
}

/// Two cuts that lean to one another free a wedge of what stands in the vice (it lies loose in its
/// notch); the rest stays exactly where it was, as fast as before.
#[test]
fn two_cuts_take_a_wedge_out_and_the_rest_stays() {
    let mut all = sawyer();
    let before = {
        let (w, site, _) = &all;
        w.pose_of(site.board).expect("there")
    };
    let corner = |w: &ServerWorld, id: EntityId| {
        // (The middle of its mass moves as it is cut: its lowest corner does not.)
        let (pos, turn) = w.piece_world_pose(id).expect("posed");
        let solid = &w.solids.bodies[&id];
        // (Down, and a little along the bench: one of the lowest.)
        let up = pos.normalize() + turn * DVec3::new(0.1, 0.03, 0.0);
        let cells = solid.cells();
        (cells.iter().flat_map(|c| &c.vertices))
            .map(|p| pos + turn * *p)
            .min_by(|a, b| a.dot(up).total_cmp(&b.dot(up)))
            // (Off the vice's mouth: the bench under it gives by a micrometre.)
            .map(|p| mouth(w).inverse().transform_point(p))
            .expect("a corner")
    };
    let id = all.1.board;
    let low = corner(&all.0, id);
    let many = all.0.solids.bodies.len();
    saws(&mut all, (-0.02, 0.45), 600).expect("cuts");
    if all.0.solids.bodies.len() == many {
        saws(&mut all, (0.02, -0.45), 1600).expect("cuts");
    }
    let (w, _, ada) = &mut all;
    wait(w, *ada, 60);
    assert!(w.solids.bodies.len() > many, "no wedge came out");
    let held: Vec<EntityId> = (w.solids.bodies.keys().copied())
        .filter(|id| w.in_vice(*id))
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    let off = (corner(w, held[0]) - low).length();
    println!("off by {off:e} m");
    assert!(off < 1e-6, "it slipped {off} m");
    let turn = w.pose_of(held[0]).expect("there").rotation;
    assert!(turn.dot(before.rotation).abs() > 1.0 - 1e-9);
    for (id, solid) in &w.solids.bodies {
        if *id != held[0] {
            assert!(solid.mass() < 0.1, "the wedge");
            let i = w.index(*id).expect("there");
            assert!(!w.world.bodies[i].structure.held_fast(0));
        }
    }
}

/// Clients are told each cut of what stands in it, and that it is held once: not the whole piece
/// again with every one of them. (45 times in five strokes, its kerf seconds behind the saw;
/// 2026-12-26.)
#[test]
fn what_is_sawn_in_it_is_told_cut_by_cut() {
    let (mut w, site) = stood(0.0);
    let told = |w: &mut ServerWorld| w.take_in_other_hands().contains(&site.board);
    assert!(told(&mut w), "that it is held");
    w.vice_lets_go(site.board).expect("out");
    assert!(told(&mut w), "that it is free");
    let mut all = sawyer();
    all.0.take_changed();
    all.0.take_cut_notes();
    saws(&mut all, (0.0, 0.0), 240).expect("cuts");
    let cuts = all.0.take_cut_notes().len();
    assert!(cuts > 10, "{cuts} cuts");
    assert!(!all.0.take_changed().contains(&site.board), "told whole");
}

/// Down at the jaws the blade is stopped by them, and the player told: over a board of the bench and
/// over a gap between two, where only the jaw is. (The jaw was missed there, and a blank sawn in
/// half.)
#[test]
fn the_blade_stops_at_the_jaws() {
    for x in [-0.06, -0.02, 0.02, 0.06] {
        let mut all = sawyer();
        let said = saws(&mut all, (x, 0.0), 6000);
        assert!(said.is_err_and(|e| e.contains("in the way")), "at {x}");
        let (w, site, ada) = &mut all;
        wait(w, *ada, 30);
        let whole: Vec<f64> = w.solids.bodies.values().map(|s| s.mass()).collect();
        assert_eq!(whole.len(), 1, "at {x} it broke apart: {whole:?}");
        assert!(w.in_vice(site.board));
    }
}

/// Sawing in the vice stays light on the tick.
#[test]
fn tick_budget_sawing_what_stands_in_the_vice() {
    let mut all = sawyer();
    let mut ticks = Vec::new();
    for _ in 0..360 {
        saws(&mut all, (0.0, 0.0), 1).expect("cuts");
        let (w, _, ada) = &mut all;
        timed(w, *ada, &mut ticks);
    }
    within_budget("sawing in the vice", ticks);
}

/// With no player near, what rests is put away, but not a bench its vice is on, nor what that
/// holds. (The bench away, the vice fell off for good: who joined slowly found none, and a piece
/// brought to it fell to the ground; seen 2026-12-26.)
#[test]
fn a_vice_stays_on_its_bench_with_nobody_near() {
    let (mut w, site) = stood(0.0);
    let mut held = DVec3::ZERO;
    for k in 0..900 {
        w.regions(&[]);
        w.step();
        if k == 120 {
            held = at(&w, site.board); // (Drawn flat by now.)
        }
    }
    println!("{:?} put away", w.parked());
    assert_eq!(w.vices.len(), 1, "the vice fell off");
    assert!(w.in_vice(site.board));
    assert!((at(&w, site.board) - held).length() < 1e-4);
    w.vice_lets_go(site.board).expect("out");
    w.regions(&[]);
    w.step();
    assert_eq!(w.vices.len(), 1);
}

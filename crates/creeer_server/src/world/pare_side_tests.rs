//! The knife on the side of a cog's tooth (ADR-0150): a face that leans, in a gap no wider than a
//! finger, its grain end on.

use super::*;
use crate::play::one_board::{BoardSite, VICE_AT, blank_world};
use crate::play::scenes::terrain;
use crate::world::trees_tests::{put, wait};
use creeer_building::bench::TOP_HEIGHT;
use creeer_math::glam::DMat3;
use creeer_math::{Frame64, det};
use creeer_net::message::Target;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};
use std::time::Instant;

/// How far the gap's sides lean (rad), and where on the blank's top they begin (m from its middle).
pub(in crate::world) const LEANS: f64 = 0.30;
pub(in crate::world) const SIDE: f64 = 0.026;
const KERF: f64 = 0.0022;
/// The side's width, and what a push takes off its end grain (m).
const WIDE: f64 = 0.022;
const SHAVING: f64 = 0.324e-3;

/// The blank in the vice with a gap sawn out, and Ada before it, the knife in her hand.
fn gapped() -> (ServerWorld, BoardSite, EntityId) {
    gap_of(0.092, 2)
}

/// The same, its cuts gone `far` down their way (m; they meet after 88 mm), with the scene's tool
/// number `tool`.
pub(in crate::world) fn gap_of(far: f64, tool: usize) -> (ServerWorld, BoardSite, EntityId) {
    let (mut w, site) = blank_world(terrain());
    let cog = &site.cog;
    let turn = DQuat::from_mat3(&DMat3::from_cols(cog.east, -cog.north, cog.up()));
    let at = cog.at(VICE_AT + 0.02, TOP_HEIGHT, -0.28 - 0.025);
    w.stand_at(site.board, Frame64::new(at, turn));
    let mut solid = w.solids.bodies[&site.board].clone();
    for side in [-1.0, 1.0] {
        let (s, c) = det::sin_cos(-side * LEANS);
        let (into, normal) = (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s));
        let top = DVec3::new(side * SIDE, 0.0, 0.16);
        solid.apply(SolidCut::Kerf {
            point: top,
            normal,
            kerf: KERF,
            extent: PlaneExtent {
                center: top + into * (0.5 * far - 0.001),
                along: into,
                half_along: 0.5 * far + 0.001,
                across: DVec3::Y,
                half_across: 0.013,
            },
            surface: FaceSurface::CutWood,
        });
    }
    let mut parts = solid.components_with_law(None);
    parts.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
    assert_eq!(parts.len(), 2, "no wedge");
    w.commit_solid(site.board, parts.swap_remove(0), None);
    w.vice_takes(site.board);
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(site.cog.at(VICE_AT, 0.0, -0.85));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 30);
    let i = w.index(site.tools[tool]).expect("the tool");
    let on = w.world.bodies[i].structure.position[0];
    w.take_hold(ada, (i, 0), on).expect("takes the tool");
    wait(&mut w, ada, 60);
    (w, site, ada)
}

/// Pushes the knife down the gap's `side` as a hand does, `parts` of 5 mm; kg gone.
fn pares(all: &mut (ServerWorld, BoardSite, EntityId), side: f64, parts: i32) -> f64 {
    pushes(all, side, (1, parts), 0.0).0
}

/// The same from part to part, each `out` farther (m) to the front, up the side if the last is the lower one: kg gone, and the longest a command or a tick took (ms).
fn pushes(
    (w, site, ada): &mut (ServerWorld, BoardSite, EntityId),
    side: f64,
    (from, to): (i32, i32),
    out: f64,
) -> (f64, f64) {
    let cog = site.cog.clone();
    let mass = |w: &ServerWorld| w.solids.bodies[&site.board].mass();
    let (before, mut worst) = (mass(w), 0.0_f64);
    let (s, c) = det::sin_cos(-side * LEANS);
    let down = cog.east * s - cog.up() * c;
    // (Into the tooth beside the gap.)
    let into = (cog.east * c + cog.up() * s) * side;
    let (pos, turn) = w.piece_world_pose(site.board).expect("posed");
    let solid = &w.solids.bodies[&site.board];
    let (lo, hi) = solid.bounds().expect("solid");
    let top = pos + turn * DVec3::new(0.5 * (lo.x + hi.x), 0.5 * (lo.y + hi.y), hi.z);
    let begins = top + cog.east * (side * (SIDE + 0.5 * KERF / c));
    {
        let way = if to < from { -1 } else { 1 };
        for k in 0..=(to - from).abs() {
            let gone = 5e-3 * f64::from(from + way * k) - 2e-3;
            #[allow(clippy::cast_precision_loss)]
            let seen = w.tick as f64;
            let stroke = Stroke {
                target: Target {
                    body: Some(site.board),
                    at: begins + down * gone - cog.north * (out * f64::from(k)),
                    seen,
                },
                into,
                along: cog.north,
                travel: 0.0,
                swept: down * (5e-3 * f64::from(way)) - cog.north * out,
                narrow: false,
            };
            let began = Instant::now();
            w.stroke(*ada, &stroke).expect("pushed");
            worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
            wait(w, *ada, 2);
        }
    }
    for _ in 0..15 {
        let began = Instant::now();
        wait(w, *ada, 1);
        worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
    }
    (before - mass(w), worst)
}

/// Pushed down a tooth's side the knife takes wood off it, on the one as on the other.
#[test]
fn a_tooths_side_is_pared_in_its_gap() {
    for side in [-1.0, 1.0] {
        let mut all = gapped();
        // One push down half of it: that shaving is gone once it is over. (It was kept till the
        // whole side was gone over, or till a place was 1.5 mm deep: "i dont think any material is
        // removed"; the user, 2026-12-26.)
        for k in 1..=5 {
            let gone = pares(&mut all, side, 7);
            println!("side {side}, push {k}: {:.3} g gone", 1e3 * gone);
            let shaving = 35e-3 * WIDE * SHAVING * all.0.solids.bodies[&all.1.board].density;
            assert!(
                (gone / shaving - 1.0).abs() < 0.2,
                "side {side}, push {k}: {gone} kg"
            );
        }
        let solid = &all.0.solids.bodies[&all.1.board];
        println!("{} cells", solid.cells().len());
        assert!(solid.cells().len() < 24);
    }
}

/// Pushed up the side and out past its end or its front, as a hand does, it takes as much. (It was looked for
/// where the knife had stopped, in the air, and nothing went.)
#[test]
fn a_push_that_ends_past_the_wood_takes_it_too() {
    let mut all = gapped();
    // (From 38 mm down, to the front not all the way up.)
    for (k, (to, out, long)) in [(-4, 0.0, 38e-3), (1, 2.5e-3, 35e-3), (1, 2.5e-3, 35e-3)]
        .into_iter()
        .enumerate()
    {
        let (gone, _) = pushes(&mut all, 1.0, (7, to), out);
        println!("push {k}: {:.3} g gone", 1e3 * gone);
        let shaving = long * WIDE * SHAVING * all.0.solids.bodies[&all.1.board].density;
        assert!((gone / shaving - 1.0).abs() < 0.25, "push {k}: {gone} kg");
    }
}

/// Forty pushes, begun and ended anywhere: each takes wood, and it stays one piece of few cells,
/// light on the tick.
#[test]
fn tick_budget_a_tooths_side_pared_anyhow() {
    let mut all = gapped();
    let (mut gone, mut went, mut worst, mut idle) = (0.0, 0.0, 0.0_f64, 0);
    for k in 0..40_i32 {
        let from = 1 + k * 7 % 9;
        let to = (from + 3 + k * 5 % 8).min(14);
        let (off, took) = pushes(&mut all, 1.0, (from, to), 0.0);
        idle += u32::from(off <= 0.0);
        gone += off;
        went += 5e-3 * f64::from(to + 1 - from);
        worst = worst.max(took);
    }
    let solid = &all.0.solids.bodies[&all.1.board];
    let cells = solid.cells().len();
    println!(
        "{:.2} g gone, {idle} took none, {cells} cells, worst {worst:.2} ms",
        1e3 * gone
    );
    // (As much as the edge went over, and no more: once all of the side went with every push, and
    // twelve in forty took nothing.)
    let shavings = went * WIDE * SHAVING * solid.density;
    // (Less where the edge rode on a step an earlier one left.)
    let share = gone / shavings;
    assert!(share > 0.8 && share < 1.02, "{gone} kg of {shavings}");
    assert_eq!(idle, 0, "took none");
    assert!(cells < 64, "{cells} cells");
    #[cfg(not(debug_assertions))]
    assert!(worst < 5.0, "{worst:.2} ms");
}

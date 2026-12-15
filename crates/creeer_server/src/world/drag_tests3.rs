//! Round-1 fix tests: scribe fresh-session reset, compound piece-switch
//! entry reset, and non-engaging tools never engaging (review items
//! 1, 4, 6). Player-action level throughout: streamed aims and strikes
//! a client sends, physical outcomes checked.

use super::super::drag_tests::{
    hold, recipe_item, slab_world_t, stream_release, stream_tick, top_path, world_at,
};
use super::super::trees_tests::{axehand, wait};
use super::super::trees_tests_d::{down_directly, stage_at, surface_point, wait_for_rest};
use super::super::*;
use creeer_math::glam::DVec3;
use creeer_net::message::Target;

#[test]
fn a_reengaged_scribe_starts_fresh_without_joining_the_old_line() {
    // Review item 4: release + re-engage ≥50 mm away must not draw a
    // connector from the previous line's end.
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_green", DVec3::new(0.15, 0.06, 0.025), 800.0);
    hold(&mut w, ada, recipe_item("scribe"));
    let first = top_path(pose, 0.025, 0.0, -0.10, -0.02, 0.008);
    for at in &first {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let second = top_path(pose, 0.025, 0.0, 0.06, 0.12, 0.008);
    for at in &second {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let solid = &w.solids.bodies[&slab];
    assert_eq!(
        solid.marks.len(),
        2,
        "two separate strokes, no connector: {:?}",
        solid.marks
    );
    for m in &solid.marks {
        let joined = (m.a.x < -0.01 && m.b.x > 0.05) || (m.b.x < -0.01 && m.a.x > 0.05);
        assert!(!joined, "no segment spans the release gap: {m:?}");
    }
}

#[test]
fn a_blunt_tool_stream_engages_nothing() {
    // Review item 1 (server half): a pickaxe (Blunt, no mark) dragged
    // across a slab engages no session and moves no matter.
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("pickaxe"));
    let path = top_path(pose, 0.026, 0.0, -0.08, 0.08, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let rel = ((w.solids.bodies[&slab].mass() - before) / before).abs();
    assert!(rel < 1e-12, "a blunt drag moves no matter: rel {rel}");
    assert!(w.drag_sessions.is_empty(), "no session lingers");
}

#[test]
fn an_auger_stream_engages_nothing_but_its_strikes_still_bore() {
    // Review item 1 (server half): an auger (Auger profile) engages no
    // drag session (step 7 owns rotary strokes), while its ordinary
    // strikes keep boring at the ordinary cadence.
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("auger_25"));
    let path = top_path(pose, 0.026, 0.0, -0.08, 0.08, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    assert_eq!(
        w.solids.bodies[&slab].mass(),
        before,
        "an auger drag stream bores nothing (step 7 owns it)"
    );
    // Ordinary strikes still land: two presses, each waited out. (The
    // staging clamp reads as infinite effective mass to a swing's
    // collision energy, so free the blank for the strike half.)
    if let Some(idx) = w.index(slab) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Free);
    }
    for x in [-0.04_f64, 0.04] {
        let at = world_at(&w, slab, DVec3::new(x, 0.0, 0.026));
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::Strike {
                target: Target {
                    body: Some(slab),
                    at,
                    seen: now,
                },
                started: now,
            },
            Some(ada),
        )
        .expect("the strike begins");
        for _ in 0..80 {
            if !w.swing_active(ada) {
                break;
            }
            wait(&mut w, ada, 10);
        }
        assert!(
            !w.swing_active(ada),
            "the swing fell at the ordinary cadence"
        );
    }
    assert!(
        w.solids.bodies[&slab].mass() < before,
        "auger strikes bored matter away"
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)] // station distances ×1000 fit i64
fn a_drag_across_a_piece_switch_resets_the_entry_frame() {
    // Review item 6: dragging from a branch piece's side face onto the
    // root stem's upper face must judge the new piece in its own frame
    // (fresh entry normal + travel origin), or the root cut follows
    // the branch's stale sideways normal and never bites the top.
    let (mut w, ada, t, tree, _east) = axehand();
    let root = down_directly(&mut w, &t, &tree);
    wait_for_rest(&mut w, ada, &[root]);
    let mut axe = w.carried(ada).expect("the axe in hand");
    let (branch, at_local) = w
        .solids
        .bonds
        .iter()
        .filter_map(|bond| {
            let solid = w.solids.bodies.get(&bond.branch)?;
            let mid = solid.pith[solid.pith.len() / 2];
            let (pos, turn) = w.piece_world_pose(bond.branch)?;
            let world = pos + turn * mid;
            let height = (world - w.ground_under(world)).dot(world.normalize());
            Some((bond.branch, mid, height))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(b, _p, _)| {
            // Stage near the branch base (junction), not its mid: the
            // root station must stay within reach of the hands there.
            let solid = &w.solids.bodies[&b];
            let near_base = solid.pith[solid.pith.len().saturating_sub(1).min(2)];
            (b, near_base)
        })
        .expect("a reachable bonded branch");
    let (bpos, bturn) = w.piece_world_pose(branch).expect("branch pose");
    let axis_pt = bpos + bturn * at_local;
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let prefer = (me - axis_pt)
        .reject_from(axis_pt.normalize())
        .normalize_or(DVec3::X);
    stage_at(&mut w, ada, &mut axe, branch, at_local, prefer);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let stream = |w: &mut ServerWorld, at: DVec3| {
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::DragAim {
                target: Target {
                    body: Some(root),
                    at,
                    seen: now,
                },
                held: true,
            },
            Some(ada),
        )
        .expect("the stream is accepted");
        w.steer(ada, &AvatarInput::default());
        w.step();
    };
    // Phase A: three aims along the root stem's upper surface (the
    // root piece survives its kerf; a cut branch piece retires its id
    // — measured). Aims recomputed from the current pose each tick (a
    // felled crown creeps; stale world points miss it).
    let root_before = w.solids.bodies[&root].mass();
    let root_pith = w.solids.bodies[&root].pith.clone();
    // The root station nearest Ada now (mid-stem is out of reach from
    // the branch staging — measured; the crown creeps during staging
    // waits, so distance is judged at aim time, not staging time).
    let ada_pos = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let ada_up = character::plumb(&w.world, ada_pos);
    let hands = creeer_sim::reach::hands(ada_pos, ada_up);
    let (rpos0, rturn0) = w.piece_world_pose(root).expect("root pose");
    let near_station = root_pith
        .iter()
        .enumerate()
        .min_by_key(|(_, a)| {
            let d = (rpos0 + rturn0 * **a - hands).length();
            (d * 1000.0) as i64
        })
        .map(|(i, _)| i)
        .expect("root pith");
    // Stage Ada beside the root aim point (the branch staging leaves
    // the root station at the edge of reach — measured).
    {
        let (pos, turn) = w.piece_world_pose(root).expect("root pose");
        let axis = pos + turn * root_pith[near_station];
        let up0 = axis.normalize();
        let aim0 = surface_point(&w, root, axis, up0);
        let side = (ada_pos - aim0).reject_from(up0).normalize_or(DVec3::X);
        let feet = w.ground_under(aim0 + side * 0.55);
        super::super::trees_tests::put(&mut w, ada, feet);
        wait(&mut w, ada, 25);
    }
    // One root aim (travel zero: engages the entry frame, cuts
    // nothing — a cut that splits a compound piece retires its id at
    // commit, measured, so the switch is staged without a root cut).
    {
        let (pos, turn) = w.piece_world_pose(root).expect("root pose");
        let axis = pos + turn * root_pith[near_station];
        let up = axis.normalize();
        let aim = surface_point(&w, root, axis, up);
        stream(&mut w, aim);
    }
    assert!(
        (w.solids.bodies.get(&root).map_or(0.0, |s| s.mass()) - root_before).abs() < 1e-6,
        "the travel-zero root aim cut nothing"
    );
    assert_eq!(
        w.drag_sessions[&ada].into_local.map(|(p, _)| p),
        Some(root),
        "the engaged entry frame is the root piece's"
    );
    // Phase B: aims move onto the branch piece's side surface. The
    // entry frame must re-key to the branch on the switch tick (not
    // inherit the root's stale normal), and the branch must take the
    // cut in its own frame.
    let branch_pith = w.solids.bodies[&branch].pith.clone();
    let tangent_local_b = (branch_pith.last().copied().unwrap_or(DVec3::Z)
        - branch_pith.first().copied().unwrap_or(DVec3::ZERO))
    .normalize_or(DVec3::Z);
    let total_before: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    // Clamp the crown root for Phase B (the holdfast staging the slab
    // stream tests use): since GS-8 the crown is one compound body and
    // still creeps ~6 mm/tick at the branch station in the step
    // (measured), so an aim resolved after that step misses the
    // slender branch more often than not. Clamped, the aims judge the
    // piece switch itself, exactly as Phase A's aims did on the
    // resting stem.
    if let Some(idx) = w.index(root) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
    }
    for i in 0..2 {
        let (pos, turn) = w.piece_world_pose(branch).expect("branch pose");
        let axis = pos + turn * (at_local + tangent_local_b * (i as f64 * 0.008));
        let side = surface_point(&w, branch, axis, prefer);
        stream(&mut w, side);
        if i == 0 {
            assert_eq!(
                w.drag_sessions[&ada].into_local.map(|(p, _)| p),
                Some(branch),
                "the piece switch re-keyed the entry frame to the branch"
            );
        }
    }
    stream_release(&mut w, ada);
    let total_after: f64 = w.solids.bodies.values().map(|s| s.mass()).sum();
    assert!(
        total_after < total_before,
        "phase B kerfed the branch piece in its own frame"
    );
}

#[test]
fn a_saw_stream_on_a_built_member_never_engages_but_strikes_still_land() {
    // Round 2 item 3: a built FEA member is not a drag target — the
    // stream engages nothing there, and ordinary strikes still sever
    // it at the ordinary cadence (no dead suppression).
    use super::super::building_cut_tests::{board, mid_face};
    let (mut w, ada, id) = board();
    hold(&mut w, ada, recipe_item("bow_saw"));
    for _ in 0..5 {
        let (at, _way) = mid_face(&w, id);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::DragAim {
                target: Target {
                    body: Some(id),
                    at,
                    seen: now,
                },
                held: true,
            },
            Some(ada),
        )
        .expect("the stream is accepted harmlessly");
        w.steer(ada, &AvatarInput::default());
        w.step();
        assert!(
            w.drag_sessions.is_empty(),
            "no session engages on a built member"
        );
    }
    // Ordinary strikes still land at the ordinary cadence (the
    // suppression bug would have eaten them): three player Strikes,
    // each accepted, swung and landed on the board. (Severance itself
    // is pinned by building_cut_tests' direct-call blows; a player
    // axe swing carries far less than their 100 J staging energy.)
    hold(&mut w, ada, recipe_item("axe"));
    let axe = w.carried(ada).expect("the axe in hand");
    for _ in 0..3 {
        let (at, _way) = mid_face(&w, id);
        assert!(
            super::super::trees_tests_d::strike_at(&mut w, ada, axe, id, at, 0.8),
            "the strike was accepted"
        );
        for _ in 0..80 {
            if !w.swing_active(ada) {
                break;
            }
            wait(&mut w, ada, 10);
        }
        assert!(
            !w.swing_active(ada),
            "the swing fell at the ordinary cadence"
        );
        let reports = w.take_reports();
        assert!(
            reports.iter().any(|r| r.on == Some(id) && !r.missed),
            "the blow landed on the built board: {reports:?}"
        );
        assert!(
            w.drag_sessions.is_empty(),
            "no drag session engaged from strikes"
        );
    }
}

#[test]
fn a_saw_stream_on_a_container_never_engages() {
    // Round 2 item 3: a hollow container (wall > 0) is unworkable
    // matter for strikes and drags alike — the stream engages
    // nothing, moves nothing, and the swing still falls.
    use super::super::trees_tests::axehand;
    use creeer_sim::items::{Form, Item, Piece};
    let (mut w, ada, _t, _tree, east) = axehand();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    super::super::trees_tests::put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let mut piece = Piece::solid(
        "spruce_c24",
        420.0,
        Form::Block {
            size: DVec3::new(0.4, 0.3, 0.3),
        },
    );
    piece.wall = 0.018;
    let spot = w.ground_under(feet + east * 0.55);
    let id = w.add_item(Item::Piece(piece, Vec::new()), spot + up * 0.2, true);
    wait(&mut w, ada, 60);
    let beside = w.ground_under(spot - east * 0.45);
    super::super::trees_tests::put(&mut w, ada, beside);
    wait(&mut w, ada, 10);
    let before = w.items.bodies[&id].mass();
    hold(&mut w, ada, recipe_item("bow_saw"));
    let (pos, _turn) = w.piece_world_pose(id).unwrap_or_else(|| {
        let i = w.index(id).expect("container body");
        (
            w.world.bodies[i].structure.position[0],
            w.world.bodies[i].structure.orientation[0],
        )
    });
    for k in 0..5 {
        let at = pos + up * 0.16 + east * ((k as f64 - 2.0) * 0.008);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::DragAim {
                target: Target {
                    body: Some(id),
                    at,
                    seen: now,
                },
                held: true,
            },
            Some(ada),
        )
        .expect("the stream is accepted harmlessly");
        w.steer(ada, &AvatarInput::default());
        w.step();
        assert!(
            w.drag_sessions.is_empty(),
            "no session engages on a container"
        );
    }
    assert_eq!(
        w.items.bodies[&id].mass(),
        before,
        "the container moved nothing"
    );
}

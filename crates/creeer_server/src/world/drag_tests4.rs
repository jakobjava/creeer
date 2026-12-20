//! Perf gate (round 2 item 5): worst server tick on a drag-carved
//! ≥150-cell blank, saw dragging — see ADR-00XX Perf (escalated).

use super::super::drag_tests::{
    hold, recipe_item, slab_world_t, stream_release, stream_tick, top_path,
};
use super::super::trees_tests::wait;
use super::super::*;
use creeer_math::glam::DVec3;

#[test]
#[allow(clippy::cast_precision_loss)] // pass indices are small
fn tick_budget_worst_tick_mid_cut_with_the_saw_dragging_stays_in_budget() {
    // Review item 2: worst tick over EVERY tick including the first,
    // on a ≥150-cell blank carved there by player drags (LAWS 12) —
    // no staged pristine cells, no skipped ticks, no median.
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    wait(&mut w, ada, 60);
    hold(&mut w, ada, recipe_item("bow_saw"));
    // Carve: many short saw drags (2 aims each: engage + one 4 mm
    // cutting tick, ≈3.5 mm kerf) at spread angles/offsets, until
    // the blank carries ≥150 cells. Long passes trench through (the
    // patch deepens every tick over its whole blade length — measured:
    // sever on pass 1) and wedge passes trench via their ±160 mm
    // profile; short crossing kerfs leave the nonconvex cell
    // population a real mid-carve blank carries, at ≈3.5 mm a line.
    let mut passes = 0usize;
    while w.solids.bodies.get(&slab).map_or(0, |s| s.cells().len()) < 150 && passes < 80 {
        let ang = (passes as f64) * 2.399963; // golden-angle spread
        let (sin, cos) = creeer_math::det::sin_cos(ang);
        let dir = DVec3::new(cos, sin, 0.0);
        let perp = DVec3::new(-sin, cos, 0.0);
        let off = (((passes * 53) % 25) as f64 - 12.0) * 0.01;
        let start = perp * off - dir * 0.02;
        let aims = [
            DVec3::new(start.x, start.y, 0.026),
            DVec3::new(start.x + dir.x * 0.004, start.y + dir.y * 0.004, 0.026),
        ];
        for at in &aims {
            if !w.solids.bodies.contains_key(&slab) {
                break;
            }
            stream_tick(&mut w, ada, slab, *at);
        }
        stream_release(&mut w, ada);
        passes += 1;
        if passes.is_multiple_of(10) {
            eprintln!(
                "PERF carve {passes} drags: {} cells",
                w.solids.bodies.get(&slab).map_or(0, |s| s.cells().len())
            );
        }
        if !w.solids.bodies.contains_key(&slab) {
            break;
        }
    }
    let cell_count = w.solids.bodies[&slab].cells().len();
    assert!(
        cell_count >= 150,
        "the carved blank carries {cell_count} cells after {passes} passes"
    );
    hold(&mut w, ada, recipe_item("bow_saw"));
    // Context only: no-stream baseline ticks (printed, not asserted —
    // periodic harness costs like trunk laying live there too).
    for i in 0..30 {
        w.steer(ada, &AvatarInput::default());
        let t = std::time::Instant::now();
        w.step();
        eprintln!(
            "PERF base {i}: {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    let path = top_path(pose, 0.026, 0.0, -0.12, 0.12, 0.008);
    // Sample every path tick across the cut (round 2, item 5): when
    // the carved blank severs mid-drag its id is gone, so sampling
    // re-engages the largest fragment (as a player re-aims at the
    // piece now lying there) and keeps timing — 31 path ticks in
    // total instead of the 3 the severance-truncated loop sampled.
    let mut worst_ms = 0.0f64;
    let mut tick_ms: Vec<f64> = Vec::new();
    let mut current = slab;
    for (i, at) in path.iter().enumerate() {
        if !w.solids.bodies.contains_key(&current) {
            let Some(next) = w
                .solids
                .bodies
                .iter()
                .max_by(|(_, a), (_, b)| a.mass().total_cmp(&b.mass()))
                .map(|(&id, _)| id)
            else {
                panic!(
                    "drag perf: no body left to re-engage at tick {i} of {}; run incomplete",
                    path.len()
                );
            };
            eprintln!("PERF drag severed at tick {i}; re-engaging fragment {next:?}");
            current = next;
        }
        let t = std::time::Instant::now();
        stream_tick(&mut w, ada, current, *at);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        eprintln!("PERF drag {i}: {ms:.2} ms");
        worst_ms = worst_ms.max(ms);
        tick_ms.push(ms);
    }
    assert!(
        tick_ms.len() == path.len(),
        "drag perf: timed {} of {} path ticks; run incomplete (target lost or loop exited early)",
        tick_ms.len(),
        path.len()
    );
    let sampled = tick_ms.len();
    let mut sorted = tick_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let median_ms = if sorted.is_empty() {
        0.0
    } else {
        sorted[sorted.len() / 2]
    };
    stream_release(&mut w, ada);
    #[allow(clippy::cast_precision_loss)]
    let bytes = creeer_net::message::to_bytes(&Command::DragAim {
        target: creeer_net::message::Target {
            body: Some(slab),
            at: path[0],
            seen: 1.0,
        },
        held: true,
    })
    .len();
    eprintln!(
        "drag perf: {cell_count} cells carved in {passes} passes, {sampled} ticks sampled across the cut, worst tick {worst_ms:.3} ms, median {median_ms:.3} ms, stream {bytes} bytes/tick"
    );
    assert!(
        worst_ms <= 5.0,
        "worst mid-carve drag tick {worst_ms:.3} ms over {cell_count} carved cells (every tick timed incl. first)"
    );
}

#[test]
fn a_wobbly_reciprocating_saw_drag_cuts_one_clean_kerf() {
    use super::super::drag_tests::{depth_at, ledger, world_at};
    // Real hand motion wobbles a few millimetres sideways while drawing back
    // and forth: once the rigid blade seats in its kerf, the kerf walls guide
    // reciprocation so one clean straight cut deepens without dicing the blank.
    let (mut w, ada, slab, _east, up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.175, 0.175, 0.020), 420.0);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("bow_saw"));
    // Touchdown at (-0.10, 0), initiate along +X, then reciprocate back and
    // forth with ±5 mm lateral wobble.
    let strokes: &[(f64, f64)] = &[
        (-0.10, 0.000),
        (-0.08, 0.000),
        (-0.05, 0.005),
        (-0.02, -0.004),
        (0.02, 0.005),
        (0.06, -0.005),
        (0.09, 0.004),
        (0.05, -0.005),
        (0.00, 0.005),
        (-0.05, -0.004),
        (-0.09, 0.005),
        (-0.04, -0.005),
        (0.01, 0.004),
        (0.06, -0.004),
    ];
    let mut severed = false;
    for &(x, y) in strokes {
        if !w.solids.bodies.contains_key(&slab) {
            severed = true;
            break;
        }
        stream_tick(&mut w, ada, slab, DVec3::new(x, y, 0.020));
    }
    stream_release(&mut w, ada);
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    assert!(solids1 < solids0, "reciprocating strokes removed wood");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass ledger closes: rel {rel}");
    if severed {
        assert_eq!(
            w.solids.bodies.len(),
            2,
            "one clean kerf parts the blank into 2 halves, not {} shards",
            w.solids.bodies.len()
        );
    } else {
        let on_line = depth_at(
            &w,
            slab,
            world_at(&w, slab, DVec3::new(0.0, 0.0, 0.020)),
            up,
        );
        let side_pos = depth_at(
            &w,
            slab,
            world_at(&w, slab, DVec3::new(0.0, 0.035, 0.020)),
            up,
        );
        let side_neg = depth_at(
            &w,
            slab,
            world_at(&w, slab, DVec3::new(0.0, -0.035, 0.020)),
            up,
        );
        assert!(on_line >= 0.015, "kerf deepened along line: {on_line} m");
        assert!(
            side_pos < 0.001 && side_neg < 0.001,
            "no stray diagonal cuts off the kerf line: {side_pos} / {side_neg}"
        );
    }
}

#[test]
fn sawing_on_the_cog_bench_keeps_the_blank_flat_and_the_bench_intact() {
    use super::super::drag_tests::ledger;
    use super::super::trees_tests::put;
    use crate::play::cog::{CogSite, cog_world};
    let terrain = crate::play::scenes::terrain();
    let (mut w, site) = cog_world(terrain);
    w.prepare_workpiece(site.slab).expect("stage workpiece");
    let up = site.up();
    let stand = site.ground - site.north * 0.54 + site.east * site.slab_centre().x;
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(stand);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    let bench_elems0 = w
        .index(site.bench)
        .map(|i| w.world.bodies[i].structure.element_count())
        .expect("bench present");
    let mut max_tilt_cos = 1.0_f64;
    let strokes: &[(f64, f64)] = &[
        (-0.08, 0.000),
        (-0.06, 0.000),
        (-0.02, 0.003),
        (0.03, -0.003),
        (0.07, 0.002),
        (0.03, -0.002),
        (-0.02, 0.003),
    ];
    for &(dx, dz) in strokes {
        if !w.solids.bodies.contains_key(&site.slab) {
            break;
        }
        let (pos, turn) = w.piece_world_pose(site.slab).expect("slab pose");
        let slab_up = turn * DVec3::Y;
        max_tilt_cos = max_tilt_cos.min(slab_up.dot(up).abs());
        let at = pos + site.east * dx + site.north * dz + up * (CogSite::SLAB_THICK * 0.5);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::DragAim {
                target: creeer_net::message::Target {
                    body: Some(site.slab),
                    at,
                    seen: now,
                },
                held: true,
            },
            Some(ada),
        )
        .expect("drag aim accepted");
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    stream_release(&mut w, ada);
    let bench_elems1 = w
        .index(site.bench)
        .map(|i| w.world.bodies[i].structure.element_count())
        .expect("bench still present");
    assert_eq!(bench_elems1, bench_elems0, "bench stayed completely intact");
    assert!(
        max_tilt_cos > 0.99,
        "blank stayed flat on the bench during sawing (min |up·slab_up| = {max_tilt_cos:.4})"
    );
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    assert!(solids1 < solids0, "sawing removed wood from the cog blank");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass conserved on cog bench: rel {rel}");
}

#[test]
fn bench_stance_sawing_cuts_down_from_top_face_locks_kerf_and_keeps_grain_on_sever() {
    use super::super::drag_tests::depth_at;
    use super::super::trees_tests::put;
    use crate::play::cog::{CogSite, cog_world};
    let (mut w, site) = cog_world(crate::play::scenes::terrain());
    w.prepare_workpiece(site.slab).expect("stage workpiece");
    let up = site.up();
    let stand = site.ground - site.north * 0.54 + site.east * site.slab_centre().x;
    let ada = w.avatar_of("ada");
    let feet = w.ground_under(stand);
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let (pos0, _) = w.piece_world_pose(site.slab).expect("slab pose");
    let top_mid = pos0 + up * (CogSite::SLAB_THICK * 0.5);
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    w.apply(
        &Command::Stance {
            target: creeer_net::message::Target {
                body: Some(site.slab),
                at: top_mid,
                seen: now,
            },
            on: true,
        },
        Some(ada),
    )
    .expect("stance accepted");
    w.steer(ada, &AvatarInput::default());
    w.step();
    assert!(w.solids.stances.contains_key(&ada), "bench stance active");
    let mut into_dots = Vec::new();
    let mut severed = false;
    let xs: &[f64] = &[
        -0.08, -0.05, -0.01, 0.04, 0.08, 0.04, -0.01, -0.06, -0.02, 0.03, 0.07, 0.02, -0.04,
    ];
    for (k, &dx) in xs.iter().enumerate() {
        if !w.solids.bodies.contains_key(&site.slab) {
            severed = true;
            break;
        }
        let (_, turn) = w.piece_world_pose(site.slab).expect("slab pose");
        let wobble = if k % 2 == 0 { 0.002 } else { -0.002 };
        let at = top_mid + site.east * dx + site.north * (0.06 + wobble);
        #[allow(clippy::cast_precision_loss)]
        let now = w.tick as f64;
        w.apply(
            &Command::DragAim {
                target: creeer_net::message::Target {
                    body: Some(site.slab),
                    at,
                    seen: now,
                },
                held: true,
            },
            Some(ada),
        )
        .expect("drag aim accepted");
        w.steer(ada, &AvatarInput::default());
        w.step();
        if let Some((_, into_local)) = w.drag_sessions.get(&ada).and_then(|d| d.into_local) {
            into_dots.push((turn * into_local).normalize_or_zero().dot(-up));
        }
    }
    stream_release(&mut w, ada);
    assert!(
        !into_dots.is_empty() && into_dots.iter().all(|&d| d > 0.95),
        "bench sawing cuts straight down from top face: {into_dots:?}"
    );
    if severed {
        let frags: Vec<_> = w
            .solids
            .bodies
            .iter()
            .filter(|(_, s)| s.material == "spruce_c24")
            .collect();
        assert_eq!(frags.len(), 2, "clean kerf parts blank into 2 pieces");
        for (fid, frag) in &frags {
            assert_eq!(frag.paint_seed, site.slab.0, "{fid:?} keeps paint_seed");
            assert!(
                frag.grain_origin.length() > 0.01,
                "{fid:?} tracks recenter offset: {:?}",
                frag.grain_origin
            );
        }
    } else {
        let on_line = depth_at(&w, site.slab, top_mid + site.north * 0.06, up);
        let beside = depth_at(&w, site.slab, top_mid - site.north * 0.06, up);
        assert!(on_line >= 0.01, "kerf deepened on line: {on_line}");
        assert!(beside < 0.001, "wood off kerf untouched: {beside}");
    }
}

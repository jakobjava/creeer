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

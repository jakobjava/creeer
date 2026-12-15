//! Drag-stroke bounds, scribe drag, scratch and the perf gate (the
//! player-action half is `drag_tests.rs`; bands in
//! `docs/adr/00XX-hand-strokes-streamed-aim.md`).

use super::drag_tests::{
    depth_at, hold, ledger, recipe_item, slab_world_t, stream_release, stream_tick, top_path,
    world_at,
};
use super::trees_tests::wait;
use super::*;
use creeer_math::glam::DVec3;

#[test]
fn a_pushed_wedge_pares_along_a_drag_and_release_ends_it() {
    // No chisel row ships in the pack; the adze (wedge 35°, 90 mm edge)
    // is the pushed-wedge stand-in (ADR). The push runs across the
    // grain (local Y): arm-capped ticks size the notch groove from the
    // wedge integral at ≈1.5 mm (band [0.4, 5] mm). (Along the grain
    // the same push cleaves instead — item 3 test below.)
    let (mut w, ada, slab, _east, up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("adze"));
    let path = top_path(pose, 0.026, 0.0, -0.04, 0.04, 0.008);
    let path: Vec<DVec3> = path.iter().map(|p| DVec3::new(0.0, p.x, p.z)).collect();
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    assert!(solids1 < solids0, "the push pared matter away");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass ledger closes while paring: rel {rel}");
    let depth = depth_at(&w, slab, world_at(&w, slab, path[path.len() / 2]), up);
    // Claim corrected (review item 3): a wedge pushed into its own
    // groove trenches — each tick sizes from the groove floor, as a
    // repeated blow into a notch does — so depth after the drag is
    // the accumulated bite (≈1.5 mm/tick × ticks at the midpoint),
    // not one tick's ≈1.5 mm. Asserted: a real trench, ledger still
    // exact, and the item-3 test proves it stays on the travel line.
    assert!(
        depth >= 0.004,
        "the push trenched the groove to {depth} m at the midpoint"
    );
    // Releasing Use mid-stroke ends contact emission: no phantom cuts.
    stream_release(&mut w, ada);
    let (solids2, dust2) = ledger(&w, "spruce_c24");
    for _ in 0..30 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    let (solids3, dust3) = ledger(&w, "spruce_c24");
    assert_eq!(solids2, solids3, "no contacts after the release tick");
    assert_eq!(dust2, dust3, "no dust laid after the release tick");
}

#[test]
fn a_scribe_drag_lays_one_joined_line_and_moves_no_matter() {
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_green", DVec3::new(0.15, 0.06, 0.025), 800.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("scribe"));
    let path = top_path(pose, 0.025, 0.0, -0.10, 0.10, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let solid = w.solids.bodies[&slab].clone();
    assert_eq!(
        solid.marks.len(),
        1,
        "collinear drag coalesces to one line: {:?}",
        solid.marks
    );
    let m = solid.marks[0];
    let (a, b) = (DVec3::new(-0.10, 0.0, 0.025), DVec3::new(0.10, 0.0, 0.025));
    assert!(
        (m.a - a).length() <= 0.005 && (m.b - b).length() <= 0.005,
        "the line spans the aimed path: {m:?}"
    );
    for (i, local) in path.iter().copied().enumerate() {
        let ab = m.b - m.a;
        let t = ((local - m.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let dev = (local - (m.a + ab * t)).length();
        assert!(
            dev <= 0.0005,
            "aim point {i} deviates {dev} m off the laid line"
        );
    }
    let rel = ((solid.mass() - before) / before).abs();
    assert!(rel < 1e-9, "a mark drag removes no matter: rel {rel}");
}

#[test]
fn a_slow_knife_drag_plans_a_scratch_the_clip_culls() {
    // Plan exists, sub-cell cull deferred (ADR, review item 9): sizing
    // plans a ≈0.075 mm groove for one 0.1 mm stroke tick (pinned in
    // `work_tests8::a_scratch_sized_wedge_is_culled_below_cell_resolution`:
    // planned depth ≤0.1 mm, `changed = false`), so through the player
    // stream the drag materialises exactly nothing — no groove is
    // faked, and no matter moves.
    let (mut w, ada, slab, _east, up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("spokeshave"));
    // Across the grain (local Y): an along-grain slow tick would
    // cleave (edge along grain), which is not the scratch claim.
    let path = top_path(pose, 0.026, 0.0, -0.002, 0.002, 0.0001);
    let path: Vec<DVec3> = path.iter().map(|p| DVec3::new(0.0, p.x, p.z)).collect();
    for at in &path[..2] {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let depth = depth_at(&w, slab, world_at(&w, slab, path[1]), up);
    // The plan itself is positive (round 2, item 4): one 0.1 mm tick
    // prices >0 energy, and the sim pin proves the sized depth lies
    // in (0, 0.1 mm] — so the server-side zero below is the cull,
    // not an empty plan.
    let law = w.workpiece_law("spruce_c24").expect("spruce law");
    let planned_energy = creeer_sim::solid::work::stroke_energy(
        &law,
        creeer_sim::items::ContactProfile::Wedge(creeer_sim::items::Edge {
            angle: 28.0_f64.to_radians(),
            length: 0.055,
            radius: 1.5e-5,
        }),
        0.3,
        0.0001,
        0.12,
        0.0001,
        creeer_sim::carry::STRENGTH,
    );
    assert!(
        planned_energy > 0.0,
        "the slow tick plans positive work: {planned_energy} J"
    );
    assert!(
        depth < 1e-6,
        "the planned scratch is culled below cell resolution: depth {depth} m (no groove faked)"
    );
    let rel = ((w.solids.bodies[&slab].mass() - before) / before).abs();
    assert!(rel < 1e-9, "the culled scratch moves no matter: rel {rel}");
}

#[test]
fn the_mark_cap_refuses_beyond_2048_and_never_evicts() {
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_green", DVec3::new(0.15, 0.06, 0.025), 800.0);
    let first;
    {
        let solid = w.solids.bodies.get_mut(&slab).expect("slab");
        for i in 0..2048 {
            let x = -0.14 + (i % 280) as f64 * 0.001;
            let y = if i % 2 == 0 { -0.04 } else { 0.04 };
            let p = DVec3::new(x, y, 0.025);
            assert!(solid.lay_mark(
                p,
                p + DVec3::new(0.0005, 0.0, 0.0),
                creeer_sim::solid::MARK_LINE
            ));
        }
        first = solid.marks[0];
    }
    hold(&mut w, ada, recipe_item("scribe"));
    let path = top_path(pose, 0.025, 0.0, -0.05, 0.05, 0.01);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let solid = &w.solids.bodies[&slab];
    assert_eq!(
        solid.marks.len(),
        2048,
        "the cap refuses beyond, never evicts"
    );
    assert_eq!(solid.marks[0], first, "the first mark stands untouched");
}

#[test]
fn a_stale_stream_nonfinite_aim_and_tool_swap_end_cleanly() {
    let (mut w, ada, slab, _east, _up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let path = top_path(pose, 0.026, 0.0, -0.20, 0.20, 0.008);
    for at in &path[..6] {
        stream_tick(&mut w, ada, slab, *at);
    }
    let (cut, _) = ledger(&w, "spruce_c24");
    for _ in 0..40 {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
    let (stale, _) = ledger(&w, "spruce_c24");
    assert_eq!(cut, stale, "a silent stream emits no further contacts");
    // The next aim opens a fresh session: one tick, no travel, no cut.
    stream_tick(&mut w, ada, slab, path[20]);
    let (fresh, _) = ledger(&w, "spruce_c24");
    assert_eq!(
        stale, fresh,
        "the first aim of a new session carries no travel"
    );
    // A non-finite aim is refused whole (never stored, never wedging).
    #[allow(clippy::cast_precision_loss)]
    let now = w.tick as f64;
    let refused = w.apply(
        &Command::DragAim {
            target: creeer_net::message::Target {
                body: Some(slab),
                at: DVec3::new(f64::NAN, 0.0, 0.0),
                seen: now,
            },
            held: true,
        },
        Some(ada),
    );
    assert!(refused.is_err(), "a non-finite aim is refused: {refused:?}");
    // The stream still works after the refusal.
    let before_swap = ledger(&w, "spruce_c24").0;
    for at in &path[21..24] {
        stream_tick(&mut w, ada, slab, *at);
    }
    assert!(
        ledger(&w, "spruce_c24").0 < before_swap,
        "dragging resumes after a refused aim"
    );
    // Tool swap ends the engagement: the swap tick lays no stroke.
    hold(&mut w, ada, recipe_item("axe"));
    let swapped = ledger(&w, "spruce_c24").0;
    stream_tick(&mut w, ada, slab, path[24]);
    assert_eq!(
        swapped,
        ledger(&w, "spruce_c24").0,
        "the swap tick carries no stroke"
    );
}
#[test]
#[allow(clippy::cast_precision_loss)] // pass indices are small
fn the_worst_tick_mid_cut_with_the_saw_dragging_stays_in_budget() {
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
                break;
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
fn a_pushed_wedge_groove_follows_travel_along_and_across_grain() {
    // Review item 3: the wedge edge lies along the hand's travel (as
    // the saw's does), so the groove channels along the push in both
    // grain directions — never prismatic across it from a grain rule.
    // Along the grain (local X = grain):
    let (mut w, ada, slab, _east, up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("adze"));
    // Short path: along-grain ticks cleave ≈0.2 m patches that would
    // sever the blank outright over a long drag (measured).
    let path = top_path(pose, 0.026, 0.0, -0.03, 0.03, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let centre = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(0.0, 0.0, 0.026)),
        up,
    );
    let beside_a = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(0.0, 0.018, 0.026)),
        up,
    );
    let beside_b = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(0.0, -0.018, 0.026)),
        up,
    );
    assert!(centre >= 0.0004, "along-grain groove exists: {centre} m");
    assert!(
        beside_a <= 0.0002 && beside_b <= 0.0002,
        "along-grain groove stays on the travel line: beside {beside_a}/{beside_b} m vs centre {centre} m"
    );
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass ledger exact (along grain): rel {rel}");
    // Across the grain (local Y push):
    let (mut w, ada, slab, _east, up, pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("adze"));
    let path = top_path(pose, 0.026, 0.0, -0.04, 0.04, 0.008);
    // top_path walks local X; rotate the path into local Y by hand.
    let path: Vec<DVec3> = path.iter().map(|p| DVec3::new(0.0, p.x, p.z)).collect();
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let centre = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(0.0, 0.0, 0.026)),
        up,
    );
    let beside_a = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(0.018, 0.0, 0.026)),
        up,
    );
    let beside_b = depth_at(
        &w,
        slab,
        world_at(&w, slab, DVec3::new(-0.018, 0.0, 0.026)),
        up,
    );
    assert!(centre >= 0.0004, "across-grain groove exists: {centre} m");
    assert!(
        beside_a <= 0.0002 && beside_b <= 0.0002,
        "across-grain groove stays on the travel line: beside {beside_a}/{beside_b} m vs centre {centre} m"
    );
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass ledger exact (across grain): rel {rel}");
}

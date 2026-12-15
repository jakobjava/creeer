//! Drag-stroke bounds, scribe drag, scratch and the perf gate (the
//! player-action half is `drag_tests.rs`; bands in
//! `docs/adr/00XX-hand-strokes-streamed-aim.md`).

use super::drag_tests::{depth_at, hold, ledger, recipe_item, slab_world_t, stream_release, stream_tick, top_path};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::solid::{ConvexCell, ConvexFace, FaceSurface, SolidBody};

#[test]
fn a_pushed_wedge_pares_along_a_drag_and_release_ends_it() {
    // No chisel row ships in the pack; the adze (wedge 35°, 90 mm edge)
    // is the pushed-wedge stand-in (ADR). Arm-capped ticks size the
    // groove from the wedge integral at ≈1.5 mm (band [0.4, 5] mm).
    let (mut w, ada, slab, _east, up, pose) = slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let (solids0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("adze"));
    let path = top_path(pose, 0.026, 0.0, -0.10, 0.10, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    let (solids1, dust1) = ledger(&w, "spruce_c24");
    assert!(solids1 < solids0, "the push pared matter away");
    let rel = (((solids1 + dust1) - (solids0 + dust0)) / (solids0 + dust0)).abs();
    assert!(rel < 1e-9, "mass ledger closes while paring: rel {rel}");
    let depth = depth_at(&w, slab, path[path.len() / 2], up);
    assert!(
        (0.0004..=0.005).contains(&depth),
        "pared groove depth {depth} m outside the derived [0.4, 5] mm band"
    );
    // Releasing Use mid-stroke ends contact emission: no phantom cuts.
    stream_release(&mut w, ada);
    let (solids2, dust2) = ledger(&w, "spruce_c24");
    for _ in 0..30 {
        w.step();
    }
    let (solids3, dust3) = ledger(&w, "spruce_c24");
    assert_eq!(solids2, solids3, "no contacts after the release tick");
    assert_eq!(dust2, dust3, "no dust laid after the release tick");
}

#[test]
fn a_scribe_drag_lays_one_joined_line_and_moves_no_matter() {
    let (mut w, ada, slab, _east, _up, pose) = slab_world_t("spruce_green", DVec3::new(0.15, 0.06, 0.025), 800.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("scribe"));
    let path = top_path(pose, 0.025, 0.0, -0.10, 0.10, 0.008);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let solid = w.solids.bodies[&slab].clone();
    assert_eq!(solid.marks.len(), 1, "collinear drag coalesces to one line: {:?}", solid.marks);
    let m = solid.marks[0];
    let (a, b) = (DVec3::new(-0.10, 0.0, 0.025), DVec3::new(0.10, 0.0, 0.025));
    assert!(
        (m.a - a).length() <= 0.005 && (m.b - b).length() <= 0.005,
        "the line spans the aimed path: {m:?}"
    );
    for i in 0..path.len() {
        let local = pose.1.conjugate() * (path[i] - pose.0);
        let ab = m.b - m.a;
        let t = ((local - m.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let dev = (local - (m.a + ab * t)).length();
        assert!(dev <= 0.0005, "aim point {i} deviates {dev} m off the laid line");
    }
    let rel = ((solid.mass() - before) / before).abs();
    assert!(rel < 1e-9, "a mark drag removes no matter: rel {rel}");
}

#[test]
fn a_slow_knife_drag_scratches_shallow_through_the_contact_path() {
    // Bearing-down knife scribe, shipped (ADR): at 0.1 mm/tick the wedge
    // integral sizes depth ≈ 0.75·travel ≈ 0.075 mm ≤ 0.1 mm.
    let (mut w, ada, slab, _east, up, pose) = slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    hold(&mut w, ada, recipe_item("spokeshave"));
    let path = top_path(pose, 0.026, 0.0, -0.002, 0.002, 0.0001);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let depth = depth_at(&w, slab, path[path.len() / 2], up);
    assert!(
        (0.00002..=0.00012).contains(&depth),
        "slow-drag scratch depth {depth} m: a ≤0.1 mm groove charged through apply_contact"
    );
}

#[test]
fn the_mark_cap_refuses_beyond_2048_and_never_evicts() {
    let (mut w, ada, slab, _east, _up, pose) = slab_world_t("spruce_green", DVec3::new(0.15, 0.06, 0.025), 800.0);
    let first;
    {
        let solid = w.solids.bodies.get_mut(&slab).expect("slab");
        for i in 0..2048 {
            let x = -0.14 + (i % 280) as f64 * 0.001;
            let y = if i % 2 == 0 { -0.04 } else { 0.04 };
            let p = DVec3::new(x, y, 0.025);
            assert!(solid.lay_mark(p, p + DVec3::new(0.0005, 0.0, 0.0), creeer_sim::solid::MARK_LINE));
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
    assert_eq!(solid.marks.len(), 2048, "the cap refuses beyond, never evicts");
    assert_eq!(solid.marks[0], first, "the first mark stands untouched");
}

#[test]
fn a_stale_stream_nonfinite_aim_and_tool_swap_end_cleanly() {
    let (mut w, ada, slab, _east, _up, pose) = slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    hold(&mut w, ada, recipe_item("bow_saw"));
    let path = top_path(pose, 0.026, 0.0, -0.20, 0.20, 0.008);
    for at in &path[..6] {
        stream_tick(&mut w, ada, slab, *at);
    }
    let (cut, _) = ledger(&w, "spruce_c24");
    for _ in 0..40 {
        w.step();
    }
    let (stale, _) = ledger(&w, "spruce_c24");
    assert_eq!(cut, stale, "a silent stream emits no further contacts");
    // The next aim opens a fresh session: one tick, no travel, no cut.
    stream_tick(&mut w, ada, slab, path[20]);
    let (fresh, _) = ledger(&w, "spruce_c24");
    assert_eq!(stale, fresh, "the first aim of a new session carries no travel");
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
    assert!(ledger(&w, "spruce_c24").0 < before_swap, "dragging resumes after a refused aim");
    // Tool swap ends the engagement: the swap tick lays no stroke.
    hold(&mut w, ada, recipe_item("axe"));
    let swapped = ledger(&w, "spruce_c24").0;
    stream_tick(&mut w, ada, slab, path[24]);
    assert_eq!(swapped, ledger(&w, "spruce_c24").0, "the swap tick carries no stroke");
}

fn box_cell(lo: DVec3, hi: DVec3) -> ConvexCell {
    let v = [
        DVec3::new(lo.x, lo.y, lo.z),
        DVec3::new(hi.x, lo.y, lo.z),
        DVec3::new(hi.x, hi.y, lo.z),
        DVec3::new(lo.x, hi.y, lo.z),
        DVec3::new(lo.x, lo.y, hi.z),
        DVec3::new(hi.x, lo.y, hi.z),
        DVec3::new(hi.x, hi.y, hi.z),
        DVec3::new(lo.x, hi.y, hi.z),
    ];
    let face = |normal: DVec3, ring: [usize; 4]| ConvexFace {
        normal,
        offset: normal.dot(v[ring[0]]),
        ring: ring.to_vec(),
        surface: FaceSurface::CutWood,
    };
    let faces = vec![
        face(DVec3::Z, [4, 5, 6, 7]),
        face(DVec3::NEG_Z, [0, 3, 2, 1]),
        face(DVec3::NEG_Y, [0, 1, 5, 4]),
        face(DVec3::Y, [3, 7, 6, 2]),
        face(DVec3::NEG_X, [0, 4, 7, 3]),
        face(DVec3::X, [1, 2, 6, 5]),
    ];
    ConvexCell::from_mesh(v.to_vec(), faces).expect("a box cell")
}

#[test]
fn the_worst_tick_mid_carve_with_the_saw_dragging_stays_in_budget() {
    // Research §3.6 worst case: a gear blank mid-carve (≥150 cells),
    // bow saw dragging. Every tick (aim applied + world stepped) is
    // timed; the no-stream baseline is printed beside it.
    let (mut w, ada, slab, _east, _up, pose) = slab_world_t("spruce_c24", DVec3::new(0.15, 0.15, 0.026), 420.0);
    {
        let mut cells = Vec::new();
        for ix in 0..15 {
            for iy in 0..10 {
                cells.push(box_cell(
                    DVec3::new(-0.15 + ix as f64 * 0.02, -0.15 + iy as f64 * 0.03, -0.026),
                    DVec3::new(-0.15 + (ix + 1) as f64 * 0.02, -0.15 + (iy + 1) as f64 * 0.03, 0.026),
                ));
            }
        }
        assert_eq!(cells.len(), 150);
        let gear = SolidBody::from_cells(cells, "spruce_c24", 420.0, Some(DVec3::X));
        w.solids.bodies.insert(slab, gear);
    }
    let cell_count = w.solids.bodies[&slab].cells().len();
    assert!(cell_count >= 150, "the blank carries {cell_count} cells");
    hold(&mut w, ada, recipe_item("bow_saw"));
    let mut baseline_ms = 0.0f64;
    for _ in 0..30 {
        let t = std::time::Instant::now();
        w.step();
        baseline_ms = baseline_ms.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let path = top_path(pose, 0.026, 0.0, -0.12, 0.12, 0.008);
    let mut worst_ms = 0.0f64;
    for at in &path {
        let t = std::time::Instant::now();
        stream_tick(&mut w, ada, slab, *at);
        worst_ms = worst_ms.max(t.elapsed().as_secs_f64() * 1000.0);
    }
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
        "drag perf: {cell_count} cells, worst tick {worst_ms:.3} ms, no-stream baseline {baseline_ms:.3} ms, stream {bytes} bytes/tick"
    );
    assert!(
        worst_ms <= 5.0,
        "worst mid-carve drag tick {worst_ms:.3} ms over {cell_count} cells (baseline {baseline_ms:.3} ms)"
    );
}

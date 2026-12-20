//! Drag-stroke bounds, scribe drag and scratch (submodule of
//! `drag_tests` for the 400-line gate; bands in ADR-00XX).

use super::super::drag_tests::{
    depth_at, hold, ledger, recipe_item, slab_world_t, stream_release, stream_tick, top_path,
    world_at,
};
use super::super::trees_tests::{put, wait};
use super::super::*;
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

#[test]
fn a_drag_aim_only_the_outward_cast_resolves_engages_as_a_strike() {
    // Round-10 minor 4: an aim beside the slab's end, driven along
    // local Y, passes both aim casts (0.45 m and 0.8 m behind the
    // aimed point) — only the outward cast, squarely in from outside
    // (`contact_work/resolve.rs`), meets the flank. Judged exactly as
    // a strike's blow, the drag must engage and lay its mark at that
    // outward hit, in the strike's own pose.
    let (mut w, ada, slab, _east, _up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.22, 0.06, 0.026), 420.0);
    hold(&mut w, ada, recipe_item("scribe"));
    // Stand Ada on the slab's -Y side so her aim runs along +Y local.
    let feet = w.ground_under(world_at(&w, slab, DVec3::new(0.5, -1.0, 0.0)));
    put(&mut w, ada, feet);
    wait(&mut w, ada, 10);
    let (pos, turn) = w.piece_world_pose(slab).expect("slab pose");
    let at_local = DVec3::new(0.5, 0.0, 0.0);
    let at_w = pos + turn * at_local;
    let centre = w.world.bodies[w.index(ada).expect("ada")]
        .structure
        .position[0];
    let way = (at_w - centre).normalize_or_zero();
    let solid = w.solids.bodies[&slab].clone();
    let aim_local = (turn.conjugate() * way).normalize_or(DVec3::NEG_Z);
    assert!(
        solid
            .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
            .is_none(),
        "near aim cast passes the flank"
    );
    assert!(
        solid
            .raycast(at_local - aim_local * 0.8, aim_local, 2.5)
            .is_none(),
        "far aim cast passes the flank"
    );
    let outward = DVec3::new(at_local.x, at_local.y, 0.0).normalize_or(DVec3::Y);
    let outward_hit = solid
        .raycast(at_local + outward * 0.45, -outward, 1.5)
        .expect("the outward cast meets the end face");
    let (_s, piece, hpos, _hturn, hit) = w
        .aim_hit(slab, at_w, way)
        .expect("the outward-only aim resolves");
    assert_eq!(piece, slab);
    assert!(
        (hpos - pos).length() < 1e-6,
        "same pose origin as the strike frame"
    );
    assert!(
        (hit.point - outward_hit.point).length() < 1e-6,
        "same point the strike's outward cast resolves: {:?} vs {:?}",
        hit.point,
        outward_hit.point
    );
    // Engage: two streamed ticks (dot, then joined) keep the session.
    stream_tick(&mut w, ada, slab, at_local);
    stream_tick(&mut w, ada, slab, DVec3::new(0.5, 0.01, 0.0));
    assert!(w.drag_sessions.contains_key(&ada), "the drag stays engaged");
    let solid = &w.solids.bodies[&slab];
    let near = solid
        .marks
        .iter()
        .any(|m| (m.midpoint() - DVec3::new(0.22, 0.0, 0.0)).length() <= 0.01);
    assert!(
        near,
        "the mark lies at the outward-resolved flank point: {:?}",
        solid.marks
    );
    stream_release(&mut w, ada);
}

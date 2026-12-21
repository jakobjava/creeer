//! Rotary auger drag strokes (G3.1 g3-boring): streamed aims that circle
//! the bore axis turn the bit through `drag_rotary.rs`; the work is priced
//! from the player's wrist/arm torque budget and capped by power, then
//! sized by the one `SolidCut::Bore` law an ordinary auger strike takes.
//! Player-action level throughout: streamed aims and strikes a client
//! sends, physical outcomes checked.

use super::drag_tests::{
    depth_at, hold, ledger, recipe_item, slab_world_t, stream_release, stream_tick, top_path,
    world_at,
};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Slab-local aim points circling `centre` (on the top face) at `radius`,
/// every `step` rad, `turns` full circles.
#[allow(clippy::cast_possible_truncation)] // small counts fit i64
fn circle_path(centre: DVec3, radius: f64, step: f64, turns: f64) -> Vec<DVec3> {
    let n = (turns * 2.0 * std::f64::consts::PI / step).round() as i64;
    (0..n)
        .map(|k| {
            let a = k as f64 * step;
            let (s, c) = det::sin_cos(a);
            DVec3::new(centre.x + radius * c, centre.y + radius * s, centre.z)
        })
        .collect()
}

#[test]
fn a_circling_auger_stream_bores_progressively_deeper_conserving_mass() {
    let (mut w, ada, slab, _east, up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let (solid0, dust0) = ledger(&w, "spruce_c24");
    hold(&mut w, ada, recipe_item("auger_25"));
    let half = DVec3::new(0.15, 0.06, 0.026);
    let centre = DVec3::new(0.0, 0.0, half.z);
    let mut path = vec![centre];
    path.extend(circle_path(centre, 0.03, 0.3, 2.0));
    let hole_local = centre;
    let mut depths: Vec<f64> = Vec::new();
    for (k, local) in path.iter().enumerate() {
        stream_tick(&mut w, ada, slab, *local);
        if k % 10 == 9 {
            let at = world_at(&w, slab, hole_local);
            depths.push(depth_at(&w, slab, at, up));
        }
    }
    stream_release(&mut w, ada);
    let mut deepened = false;
    for pair in depths.windows(2) {
        if pair[1] > pair[0] + 1e-9 {
            deepened = true;
        }
    }
    assert!(
        deepened,
        "the circling aim bored progressively deeper: {depths:?}"
    );
    let hole = world_at(&w, slab, centre);
    assert!(
        depth_at(&w, slab, hole, up) > 0.004,
        "a hole runs into the slab: {:?}",
        depth_at(&w, slab, hole, up)
    );
    let (solid1, dust1) = ledger(&w, "spruce_c24");
    let total = solid1 + dust1;
    assert!(
        (total - (solid0 + dust0)).abs() <= 1e-9 * (solid0 + dust0).max(1.0),
        "mass conserved: {total} vs {}",
        solid0 + dust0
    );
    assert!(dust1 > dust0, "chips came off as bulk matter");
    let removed = (solid0 - solid1).max(0.0);
    assert!(removed > 0.0, "matter was bored away");
}

#[test]
fn a_stationary_auger_stream_prices_no_rotary_work() {
    let (mut w, ada, slab, _east, _up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("auger_25"));
    let local = DVec3::new(0.0, 0.0, 0.026);
    for _ in 0..20 {
        stream_tick(&mut w, ada, slab, local);
    }
    stream_release(&mut w, ada);
    let rel = ((w.solids.bodies[&slab].mass() - before) / before).abs();
    assert!(
        rel < 1e-12,
        "a stationary auger stream prices nothing: rel {rel}"
    );
}

#[test]
fn a_non_sweeping_auger_stream_prices_no_rotary_work() {
    let (mut w, ada, slab, _east, _up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.15, 0.06, 0.026), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("auger_25"));
    // Aims along one ray out of the touchdown point: the aim direction
    // about the locked bore axis never rotates.
    let path = top_path(_pose, 0.026, 0.0, 0.0, 0.06, 0.01);
    for at in &path {
        stream_tick(&mut w, ada, slab, *at);
    }
    stream_release(&mut w, ada);
    let rel = ((w.solids.bodies[&slab].mass() - before) / before).abs();
    assert!(
        rel < 1e-12,
        "a non-sweeping auger stream prices nothing: rel {rel}"
    );
}

#[test]
fn boring_through_a_thin_plank_makes_a_through_hole() {
    let (mut w, ada, slab, _east, up, _pose) =
        slab_world_t("spruce_c24", DVec3::new(0.1, 0.05, 0.005), 420.0);
    let before = w.solids.bodies[&slab].mass();
    hold(&mut w, ada, recipe_item("auger_25"));
    let half = DVec3::new(0.1, 0.05, 0.005);
    let centre = DVec3::new(0.0, 0.0, half.z);
    let mut path = vec![centre];
    path.extend(circle_path(centre, 0.02, 0.3, 3.0));
    for local in &path {
        stream_tick(&mut w, ada, slab, *local);
    }
    stream_release(&mut w, ada);
    // A cast straight down the hole's centre passes through it.
    let solid = &w.solids.bodies[&slab];
    let (pos, turn) = w.piece_world_pose(slab).expect("pose");
    let inv = turn.conjugate();
    let local = inv * (world_at(&w, slab, centre) - pos);
    let up_local = (inv * up).normalize();
    let through = solid
        .raycast(local + up_local * 0.5, -up_local, 2.0)
        .is_none();
    assert!(through, "the bore passed through the plank");
    // Beside the hole the plank still stands: unrelated geometry intact.
    let beside = inv * (world_at(&w, slab, DVec3::new(0.05, 0.0, half.z)) - pos);
    let hits = solid
        .raycast(beside + up_local * 0.5, -up_local, 2.0)
        .is_some();
    assert!(hits, "the plank beside the hole is still solid");
    let rel = ((before - w.solids.bodies[&slab].mass()) / before).abs();
    assert!(rel > 1e-6, "matter was bored away");
    assert!(w.solids.bodies[&slab].mass() > 0.0, "the plank is not gone");
}

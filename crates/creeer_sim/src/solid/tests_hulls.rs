//! Tick-budget bench and cache-transparency pins for `SolidBody::physics_hulls`.
//!
//! The workload is the shapes-and-strokes bench blank (g3-hand-strokes, ~154
//! cells): a block punched with a grid of through bores, in the style of
//! `bore_prism_punches_hole_and_physics_hulls_obey_strict_budget`. A small cut
//! lands, then the server path re-derives the physics hulls. LAWS 11 budgets
//! the worst server tick at 5 ms; the hull derivation inside one such tick
//! must stay inside it (base code measured far above it: see the ADR-0071
//! addendum for the numbers and the grouping/Hull::new split).
//!
//! Timing uses the house clean-window estimator (see
//! `the_freeze_step_stays_far_inside_the_tick_budget`): the score is the
//! smallest per-window worst over repeated windows, judging the derivation
//! itself at 5 ms. Raw overall worst and p50 are printed for the record.
//! Base code (before the incremental-hull fix, development machine): this
//! test measured clean-window worst 36.5 ms, overall worst 44.6 ms, p50
//! 36.3 ms derivation per small cut on the 162-cell blank (cf. the 52 ms
//! g3-hand-strokes stall), while cut application itself stayed <= 2.1 ms.
//! With the fix (best-partner grouping + exact-input hull reuse): clean
//! worst ~1.6 ms, p50 ~1.5 ms on the same blank (ADR-0071 addendum).

use super::*;
use std::time::Instant;

/// A 0.5 m block punched with a 7x7 grid of through hexagonal bores (the
/// `bore_prism` pattern at bench scale): a many-cell solid whose cells are
/// slices between and around the bore walls.
pub(super) fn bored_blank() -> SolidBody {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.25, 0.25, 0.25),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    for &y in &[-0.186, -0.124, -0.062, 0.0, 0.062, 0.124, 0.186] {
        for &x in &[-0.186, -0.124, -0.062, 0.0, 0.062, 0.124, 0.186] {
            let res = block.apply(SolidCut::Bore {
                point: DVec3::new(x, y, -0.28),
                axis: DVec3::Z,
                radius: 0.020,
                depth: 0.56,
                sides: 6,
                surface: FaceSurface::CutWood,
            });
            assert!(res.changed, "bore at ({x}, {y}) removed nothing");
        }
    }
    block
}

/// One small wedge stroke on the +X face: `z` picks the station along the
/// face, `depth` grows between passes over the same station so every stroke
/// removes fresh matter.
pub(super) fn stroke(z: f64, depth: f64) -> SolidCut {
    SolidCut::Wedge {
        point: DVec3::new(0.25, 0.0, z),
        into: DVec3::NEG_X,
        edge: DVec3::Y,
        depth,
        half_angle: std::f64::consts::FRAC_PI_6,
        half_width: 0.06,
        surface: FaceSurface::CutWood,
    }
}

fn hulls_now(solid: &SolidBody) -> Vec<creeer_physics::world::hull::Hull> {
    let (_, centroid, _) = solid.mass_properties();
    solid.physics_hulls(centroid)
}

#[test]
fn many_cell_blank_cut_ticks_stay_in_tick_budget() {
    let mut blank = bored_blank();
    let cells0 = blank.cells().len();
    assert!(
        cells0 >= 150,
        "bench blank must work on >=150 cells (g3-hand-strokes scale), got {cells0}"
    );
    // Warm derivation: the blank is already in play (its body exists) before
    // the strokes land, exactly as in the hand-stroke workload.
    let warm = hulls_now(&blank);
    assert!(!warm.is_empty() && warm.len() <= MAX_PHYSICS_HULLS);

    let windows = 5usize;
    let per_window = 8usize;
    let mut samples_ms: Vec<f64> = Vec::new();
    let mut apply_ms: Vec<f64> = Vec::new();
    let mut clean_worst_ms = f64::INFINITY;
    for w in 0..windows {
        let mut worst_ms = 0.0f64;
        for k in 0..per_window {
            let i = w * per_window + k;
            #[allow(clippy::cast_precision_loss)]
            let z = -0.18 + 0.045 * (i % 9) as f64;
            #[allow(clippy::cast_precision_loss)]
            let depth = 0.010 + 0.0035 * ((i / 9) % 5) as f64;
            let t_apply = Instant::now();
            let res = blank.apply(stroke(z, depth));
            let laid = t_apply.elapsed().as_secs_f64() * 1e3;
            assert!(
                res.changed,
                "stroke {i} at z={z:.3} depth={depth:.4} removed nothing"
            );
            let (_, centroid, _) = blank.mass_properties();
            let t0 = Instant::now();
            let hulls = blank.physics_hulls(centroid);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            assert!(
                !hulls.is_empty() && hulls.len() <= MAX_PHYSICS_HULLS,
                "stroke {i}: {} hulls broke the {MAX_PHYSICS_HULLS} cap",
                hulls.len()
            );
            samples_ms.push(ms);
            apply_ms.push(laid);
            worst_ms = worst_ms.max(ms);
        }
        clean_worst_ms = clean_worst_ms.min(worst_ms);
    }
    let mut sorted = samples_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let p50 = sorted[sorted.len() / 2];
    let worst = sorted[sorted.len() - 1];
    let apply_worst = apply_ms.iter().copied().reduce(f64::max).unwrap_or(0.0);
    eprintln!(
        "hull derivation after small cuts on a {cells0}-cell blank ({} final cells): \
         clean-window worst {clean_worst_ms:.3} ms, overall worst {worst:.3} ms, p50 {p50:.3} ms; \
         cut application worst {apply_worst:.3} ms",
        blank.cells().len()
    );
    assert!(
        clean_worst_ms <= 5.0,
        "worst hull derivation {clean_worst_ms:.3} ms (clean window; overall worst \
         {worst:.3} ms, p50 {p50:.3} ms) exceeds the 5 ms worst-tick budget (LAWS 11)"
    );
}

#[test]
fn hull_cache_warm_matches_fresh_body() {
    // Many-cell path: a body driven through cuts, then compared with a fresh
    // body built from the identical cells (the cache must be transparent).
    let mut blank = bored_blank();
    for k in 0..4 {
        #[allow(clippy::cast_precision_loss)]
        let z = -0.10 + 0.05 * k as f64;
        assert!(blank.apply(stroke(z, 0.014)).changed);
    }
    let warm = hulls_now(&blank);
    let fresh_body = SolidBody::from_cells(
        blank.cells().to_vec(),
        blank.material.clone(),
        blank.density,
        blank.grain,
    );
    let fresh = hulls_now(&fresh_body);
    assert_eq!(
        warm, fresh,
        "warm-cache hulls differ from a fresh body's hulls"
    );

    // Per-cell path (cells within the cap): same transparency after a cut.
    let mut small = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.2, 0.2),
            surface: FaceSurface::CutWood,
        },
        "spruce",
        450.0,
        Some(DVec3::Z),
    );
    assert!(
        small
            .apply(SolidCut::Wedge {
                point: DVec3::new(0.2, 0.0, 0.0),
                into: DVec3::NEG_X,
                edge: DVec3::Y,
                depth: 0.05,
                half_angle: std::f64::consts::FRAC_PI_6,
                half_width: 0.06,
                surface: FaceSurface::CutWood,
            })
            .changed
    );
    let warm = hulls_now(&small);
    let fresh_body = SolidBody::from_cells(
        small.cells().to_vec(),
        small.material.clone(),
        small.density,
        small.grain,
    );
    assert_eq!(warm, hulls_now(&fresh_body));
}

#[test]
fn stale_hulls_are_never_served_after_a_cut() {
    let mut blank = bored_blank();
    let before = hulls_now(&blank);
    let vol_before: f64 = before
        .iter()
        .map(creeer_physics::world::hull::Hull::volume)
        .sum();
    // Shave a 2 cm slab off the whole +X face: the extreme geometry the
    // hulls must follow is gone, so stale hulls would keep the old extent.
    let res = blank.apply(SolidCut::Plane {
        point: DVec3::new(0.24, 0.0, 0.0),
        normal: DVec3::X,
        kerf: 0.02,
        extent: None,
        surface: FaceSurface::CutWood,
    });
    assert!(res.changed && res.removed_volume > 0.0);
    let after = hulls_now(&blank);
    let vol_after: f64 = after
        .iter()
        .map(creeer_physics::world::hull::Hull::volume)
        .sum();
    assert_ne!(before, after, "hulls kept the pre-cut shape");
    assert!(
        vol_after < vol_before,
        "hull volume {vol_after:.6} did not drop after shaving the face (was {vol_before:.6})"
    );
    assert!(after.len() <= MAX_PHYSICS_HULLS);
}

#[test]
fn hulls_survive_drop_cache() {
    let mut blank = bored_blank();
    assert!(blank.apply(stroke(0.0, 0.016)).changed);
    let before = hulls_now(&blank);
    blank.drop_cache();
    let after = hulls_now(&blank);
    assert_eq!(before, after, "dropping the cache changed the hulls");
    // And the dropped-cache result is still the fresh body's result.
    let fresh_body = SolidBody::from_cells(
        blank.cells().to_vec(),
        blank.material.clone(),
        blank.density,
        blank.grain,
    );
    assert_eq!(after, hulls_now(&fresh_body));
}

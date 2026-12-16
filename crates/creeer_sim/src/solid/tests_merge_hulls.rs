//! The excess-bounded hull merge (ADR-0119): no overlap at kerfs and bores,
//! warm re-derivation equals fresh, and the derivation costs.

use super::tests_hulls::{bored_blank, stroke};
use super::tests_sever_hulls::{pocket, worst_overlap};
use super::*;
use creeer_physics::world::hull::Hull;
use std::time::Instant;

fn v_tol() -> f64 {
    let tau = hull_tolerance();
    4.0 / 3.0 * std::f64::consts::PI * tau * tau * tau
}

fn hulls_of(solid: &SolidBody) -> Vec<Hull> {
    solid.physics_hulls(DVec3::ZERO)
}

fn fresh_copy(solid: &SolidBody) -> SolidBody {
    SolidBody::from_cells(
        solid.cells().to_vec(),
        solid.material.clone(),
        solid.density,
        solid.grain,
    )
}

#[test]
fn kerf_scenes_have_no_overlap_between_pieces() {
    for (cx, cy, h) in [
        (0.1, 0.1, 0.03),
        (0.0, 0.0, 0.05),
        (-0.12, 0.05, 0.02),
        (0.15, -0.15, 0.06),
    ] {
        let mut blank = bored_blank();
        pocket(&mut blank, cx, cy, h);
        let parts = blank.components_with_law(None);
        assert!(parts.len() >= 2, "scene {cx},{cy},{h} did not part");
        let worst = worst_overlap(&parts);
        assert!(worst < 1e-6, "scene {cx},{cy},{h}: overlap {worst} m");
        for p in &parts {
            assert!(hulls_of(p).len() >= p.cells().len().min(8));
        }
    }
}

#[test]
fn bores_stay_open_and_each_hull_covers_at_most_the_tolerance() {
    let blank = bored_blank();
    let hulls = hulls_of(&blank);
    assert!(hulls.len() > 100, "bores bridged: {} hulls", hulls.len());
    let covered: f64 = hulls.iter().map(Hull::volume).sum();
    let excess = covered - blank.volume();
    let allowed = hulls.len() as f64 * v_tol();
    assert!(
        excess <= allowed + 1e-12,
        "hulls cover {excess:.3e} m3 of emptiness, allowed {allowed:.3e}"
    );
    // The axis of every bore is empty: no hull contains it.
    for &y in &[-0.186, -0.124, -0.062, 0.0, 0.062, 0.124, 0.186] {
        for &x in &[-0.186, -0.124, -0.062, 0.0, 0.062, 0.124, 0.186] {
            for z in [-0.1, 0.0, 0.1] {
                let p = DVec3::new(x, y, z);
                let (_, centroid, _) = blank.mass_properties();
                let inside = blank.physics_hulls(centroid).iter().any(|h| {
                    h.faces()
                        .iter()
                        .all(|f| f.normal.dot(p - centroid) <= f.offset)
                });
                assert!(!inside, "bore axis point {p:?} is inside a hull");
            }
        }
    }
}

#[test]
fn flat_cut_pieces_still_merge_into_one_convex_hull() {
    let mut block = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.2, 0.2),
            surface: FaceSurface::CutWood,
        },
        "oak",
        700.0,
        Some(DVec3::Z),
    );
    // A shallow wedge notch leaves a convex outline of cells: where the union is
    // convex they must not stay as many hulls.
    assert!(
        block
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
    let hulls = hulls_of(&block);
    assert!(hulls.len() <= block.cells().len());
    let covered: f64 = hulls.iter().map(Hull::volume).sum();
    assert!(covered - block.volume() <= hulls.len() as f64 * v_tol() + 1e-12);
}

#[test]
fn warm_rederivation_after_cuts_equals_fresh() {
    let mut blank = bored_blank();
    let _ = hulls_of(&blank);
    for k in 0..4 {
        let z = -0.10 + 0.05 * f64::from(k);
        assert!(blank.apply(stroke(z, 0.014)).changed);
        let warm = hulls_of(&blank);
        assert_eq!(warm, hulls_of(&fresh_copy(&blank)), "stroke {k}");
    }
    pocket(&mut blank, 0.0, 0.0, 0.05);
    for part in blank.components_with_law(None) {
        assert_eq!(hulls_of(&part), hulls_of(&fresh_copy(&part)));
    }
}

fn clean_window_ms(windows: usize, mut run: impl FnMut() -> f64) -> (f64, f64) {
    let (mut clean, mut worst) = (f64::INFINITY, 0.0f64);
    for _ in 0..windows {
        let mut w = 0.0f64;
        for _ in 0..8 {
            w = w.max(run());
        }
        clean = clean.min(w);
        worst = worst.max(w);
    }
    (clean, worst)
}

#[test]
fn hull_merge_tick_budget_fresh_and_warm_derivation() {
    let blank = bored_blank();
    let cells = blank.cells().len();
    assert!(cells >= 150, "{cells} cells");
    let (fresh_clean, fresh_worst) = clean_window_ms(5, || {
        let body = fresh_copy(&blank);
        let t = Instant::now();
        let n = hulls_of(&body).len();
        assert!(n > 100);
        t.elapsed().as_secs_f64() * 1e3
    });
    let mut cut = fresh_copy(&blank);
    let _ = hulls_of(&cut);
    let mut i = 0usize;
    let (warm_clean, warm_worst) = clean_window_ms(5, || {
        let z = -0.18 + 0.045 * (i % 9) as f64;
        let depth = 0.010 + 0.0035 * ((i / 9) % 5) as f64;
        i += 1;
        assert!(cut.apply(stroke(z, depth)).changed);
        let t = Instant::now();
        let n = hulls_of(&cut).len();
        assert!(n > 100);
        t.elapsed().as_secs_f64() * 1e3
    });
    eprintln!(
        "ADR-0119 derivation on {cells} cells: fresh clean {fresh_clean:.3} ms (worst \
         {fresh_worst:.3}), warm after one cut clean {warm_clean:.3} ms (worst {warm_worst:.3})"
    );
    assert!(
        fresh_clean <= 3.0,
        "fresh derivation {fresh_clean:.3} ms > 3 ms"
    );
    assert!(
        warm_clean <= 2.0,
        "warm re-derivation {warm_clean:.3} ms > 2 ms"
    );
}

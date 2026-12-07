//! Unit tests for 2D radial-symmetry patterns and manual wood carving (`carve.rs`).

use super::*;

#[test]
fn radial_symmetry_replicates_sector_points_around_circle() {
    let mut pat = CarvePattern::gear_guide(12);
    assert_eq!(pat.symmetry, 12);
    assert_eq!(pat.full_contour().len(), 48);
    // Drawing a point in ANY sector wraps cleanly into the canonical sector and mirrors 12x.
    pat.add_radial_point([-0.14, 0.02]);
    let full = pat.full_contour();
    assert_eq!(full.len(), pat.sector_points.len() * 12);
}

#[test]
fn saw_cuts_and_chisel_strokes_shape_real_wood_and_score_precision() {
    let pat = CarvePattern::gear_guide(12);
    let mut wp = CarveWorkpiece::from_pattern(pat);
    let before = wp.metrics();
    assert!(before.waste_pct > 95.0);
    assert!(!before.ready);

    // Saw off the four corners of the square blank cleanly outside the gear tip circle.
    let tip = wp.pattern.outer_radius() + 0.005;
    let d = tip * std::f64::consts::SQRT_2;
    for (a, b) in [
        ([d, 0.0], [0.0, d]),
        ([0.0, d], [-d, 0.0]),
        ([-d, 0.0], [0.0, -d]),
        ([0.0, -d], [d, 0.0]),
    ] {
        assert!(wp.apply_saw_cut(a, b) > 0.0, "corner saw cut removes wood");
    }
    let after_saw = wp.metrics();
    assert!(
        after_saw.waste_pct < before.waste_pct * 0.7,
        "corner cuts dropped waste from {:.1}% to {:.1}%",
        before.waste_pct,
        after_saw.waste_pct
    );

    // Chisel neatly around the scribed outline with a fine 6 mm paring chisel and bore the hub.
    for _ in 0..8 {
        for i in 0..BINS {
            let a = bin_angle(i);
            let (s, c) = det::sin_cos(a);
            let r = wp.target_r[i];
            let p = [r * c, r * s];
            wp.apply_chisel_stroke(p, p, 0.006);
        }
    }
    for _ in 0..10 {
        wp.apply_auger(0.6);
    }
    let done = wp.metrics();
    assert!(done.bore_done);
    assert!(done.ready, "cleanly carved gear must be ready: {done:?}");
    assert!(
        done.efficiency > 0.94,
        "neat cut gets high efficiency: {done:?}"
    );
    assert_eq!(wp.carved_contour_f32().len(), BINS);
}

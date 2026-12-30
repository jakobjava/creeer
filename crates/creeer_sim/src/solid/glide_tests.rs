//! A knife on a cog's tooth (`glide.rs`, `peel.rs`): what it leaves is smooth, and only what it went
//! over is gone.

use super::super::super::peel::Peeled;
use super::super::super::shapes::cell_box;
use super::super::super::{FaceSurface, SolidBody};
use super::super::Seen;
use super::*;
use creeer_math::glam::DVec3;

pub(super) const THICK: f64 = 0.022;

/// Wood 22 mm thick, 60 by 40 mm, seen along its thickness: x to the right, y up, its top at nought.
pub(super) fn wood() -> (SolidBody, Seen) {
    let half = DVec3::new(0.03, 0.02, 0.5 * THICK);
    let cell = cell_box(DVec3::new(0.0, -0.02, 0.0), half, FaceSurface::CutWood).expect("wood");
    let solid = SolidBody::from_cells(vec![cell], "spruce_dry", 450.0, None);
    let seen = Seen {
        from: DVec3::ZERO,
        along: DVec3::Z,
        x: DVec3::X,
        y: DVec3::Y,
        ends: (-0.0475, 0.0475),
    };
    (solid, seen)
}

/// How far under `path` the lowest place is that `was` wood and `is` not (m): a slit, if any.
fn slit((was, is): (&Profile, &Profile), path: &[DVec2], out: DVec2) -> f64 {
    let mut deepest = 0.0_f64;
    for (x, y) in (0..240).flat_map(|x| (0..170).map(move |y| (x, y))) {
        let p = DVec2::new(-0.03 + 2.5e-4 * f64::from(x), -0.04 + 2.5e-4 * f64::from(y));
        // (Seams are one to 10 um, a merge may move a face by as much.)
        let by = [
            DVec2::ZERO,
            DVec2::X,
            DVec2::Y,
            DVec2::ONE,
            DVec2::new(1.0, -1.0),
        ];
        let by = by.map(|v| v * 5e-5);
        // (Flakes stand at its outer edges: cut off at the foot they fall.)
        let round = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
        if !round.iter().all(|v| was.has(p + *v * 2e-4))
            || by.iter().any(|v| is.has(p + *v) || is.has(p - *v))
        {
            continue;
        }
        let under = path.windows(2).map(|w| {
            let long = w[1] - w[0];
            let share = ((p - w[0]).dot(long) / long.length_squared().max(1e-18)).clamp(0.0, 1.0);
            let off = p - w[0].lerp(w[1], share);
            let up = long.perp() * long.perp().dot(out).signum();
            (off.length(), off.dot(up) < 0.0)
        });
        let near = under.min_by(|a, b| a.0.total_cmp(&b.0));
        deepest = near.filter(|n| n.1).map_or(deepest, |n| deepest.max(n.0));
    }
    deepest
}

/// A shaving from `at` toward `toward`, `far` on, and out again.
fn shaves(
    solid: &mut SolidBody,
    seen: &Seen,
    (at, toward): (DVec2, DVec2),
    far: f64,
    takes: f64,
) -> (f64, f64) {
    let profile = solid.profile(seen, 0.2);
    let on = profile.nearest(at, 0.02).map_or(at, |s| s.at);
    let Some(shaving) = Shaving::of(&profile, on, toward, Set { takes, dives: 0.12 }) else {
        return (0.0, 0.0);
    };
    let (out, path) = (shaving.out, shaving.path(far));
    let by = Peeled::of(*seen, &shaving, far);
    match solid.peeled(&by) {
        Some((cut, gone)) => {
            let under = slit((&profile, &cut.profile(seen, 0.2)), &path, out);
            *solid = cut;
            (gone, under)
        }
        None => (0.0, 0.0),
    }
}

/// How high the wood stands at each half millimetre (mm).
fn heights(solid: &SolidBody) -> Vec<f64> {
    (-58..=58)
        .map(|k| {
            let from = DVec3::new(5e-4 * f64::from(k), 0.01, 0.0);
            let hit = solid.raycast(from, DVec3::NEG_Y, 0.05);
            hit.map_or(-99.0, |h| 1e3 * h.point.y)
        })
        .collect()
}

/// Set down in the middle of a face it dives in, takes an even shaving and comes out: no steps.
#[test]
fn a_shaving_leaves_no_steps() {
    let (mut solid, seen) = wood();
    let (gone, _) = shaves(
        &mut solid,
        &seen,
        (DVec2::new(-0.02, 0.003), DVec2::X),
        0.03,
        5e-4,
    );
    let h = heights(&solid);
    let step = h
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    let low = h.iter().copied().fold(0.0, f64::min);
    println!(
        "{:.0} mm3 gone, {low:.3} mm deep, steepest {step:.3} mm in 0.5, {} cells",
        gone * 1e9,
        solid.cells().len()
    );
    println!("{h:.2?}");
    assert!((low + 0.5).abs() < 0.1, "{low}");
    assert!(step < 0.2, "{step} mm at once");
    assert!(solid.components_with_law(None).len() == 1);
}

/// Steps and spikes left by other tools go first: shaved over a few times the face is flat.
#[test]
fn it_flattens_what_is_rough() {
    let (_, seen) = wood();
    let rough: Vec<_> = (0..6_u32)
        .map(|k| {
            let high = [0.9e-3, 0.5e-3, 1.2e-3, 0.6e-3, 1.5e-3, 0.5e-3][k as usize];
            let mid = DVec3::new(-0.025 + 0.01 * f64::from(k), 0.5 * high - 0.02, 0.0);
            let half = DVec3::new(0.005, 0.5 * high + 0.02, 0.5 * THICK);
            cell_box(mid, half, FaceSurface::CutWood).expect("a step")
        })
        .collect();
    let mut solid = SolidBody::from_cells(rough, "spruce_dry", 450.0, None);
    let rough = |s: &SolidBody| {
        let h = heights(s);
        h.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max)
    };
    let before = rough(&solid);
    for _ in 0..8 {
        shaves(
            &mut solid,
            &seen,
            (DVec2::new(-0.031, 0.001), DVec2::X),
            0.062,
            4e-4,
        );
    }
    let after = rough(&solid);
    println!(
        "{before:.2} mm steps, then {after:.3}; {} cells\n{:.2?}",
        solid.cells().len(),
        heights(&solid)
    );
    assert!(before > 1.0 && after < 0.06, "{after} mm");
}

/// Anything from -1 to 1.
pub(super) fn thrown(seed: &mut u64) -> f64 {
    *seed = (seed.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1_442_695_040_888_963_407);
    #[allow(clippy::cast_precision_loss)]
    let share = (*seed >> 33) as f64 / f64::from(1_u32 << 30);
    share - 1.0
}

/// Shaved three hundred times from anywhere any way, it is one piece of few cells, and nothing is ever
/// gone from under the edge's way: no slit, however thin.
#[test]
fn shaved_all_over_it_stays_one_piece_of_few_cells() {
    let (mut solid, seen) = wood();
    let (mut seed, mut most, mut slow, mut more) = (5_u64, 0, 0.0_f64, 0.0_f64);
    let mut dice = || thrown(&mut seed);
    for k in 0..300 {
        let at = DVec2::new(0.035 * dice(), -0.015 + 0.02 * dice());
        let toward = DVec2::new(dice(), dice());
        let (far, takes) = (0.025 + 0.02 * dice(), 6e-4 + 5e-4 * dice());
        let began = std::time::Instant::now();
        let (_, under) = shaves(&mut solid, &seen, (at, toward), far, takes);
        slow = slow.max(began.elapsed().as_secs_f64());
        more = more.max(under);
        assert_eq!(solid.components_with_law(None).len(), 1, "{k}: in pieces");
        most = most.max(solid.cells().len());
    }
    println!(
        "{most} cells at most, {:.1} ms at most, {:.2} mm under its way at most, {:.1} g left",
        slow * 1e3,
        more * 1e3,
        solid.mass() * 1e3
    );
    assert!(most <= 90, "{most} cells");
    assert!(more < 0.1e-3, "{more} m under the edge's way");
}

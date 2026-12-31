//! The ground cover's leafy shapes (ADR-0169): a fern and a fallen leaf, built as they grow.

use crate::cover::{CoverVertex, normalize};

/// Fronds of a fern, and pairs of leaflets on each.
const FRONDS: u32 = 6;
const PAIRS: u32 = 8;

/// A fern: fronds arching out from one root, each a row of pointed leaflets that shorten towards
/// its tip and droop a little.
#[allow(clippy::cast_precision_loss)] // a few fronds and leaflets
pub fn fern() -> (Vec<CoverVertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for f in 0..FRONDS {
        let k = f as f32;
        // Spread round, no two alike in reach or height.
        let angle = k * std::f32::consts::TAU / FRONDS as f32 + 0.5 * (k * 1.7).sin();
        let (s, c) = angle.sin_cos();
        let (out, side) = ([c, 0.0, s], [-s, 0.0, c]);
        let reach = 0.36 + 0.11 * (k * 0.618).fract();
        let tall = 0.72 + 0.28 * (k * 0.414).fract();
        // The frond's rib: rising steeply, then arching over.
        let rib = |t: f32| (reach * t, tall * (1.0 - (1.0 - t / 0.62).powi(2)));
        for p in 0..PAIRS {
            let t = 0.16 + 0.84 * p as f32 / (PAIRS - 1) as f32;
            let (r, y) = rib(t);
            let (r1, y1) = rib((t + 0.05).min(1.0));
            let long = 0.145 * (std::f32::consts::PI * (0.22 + 0.72 * t)).sin();
            for sign in [-1.0f32, 1.0] {
                let at = |along: f32, across: f32, up: f32| {
                    let r = (r + along).min(0.5);
                    let w = sign * across;
                    [
                        (out[0] * r + side[0] * w).clamp(-0.5, 0.5),
                        (y + up).clamp(0.0, 1.0),
                        (out[2] * r + side[2] * w).clamp(-0.5, 0.5),
                    ]
                };
                let normal = normalize([
                    out[0] * 0.35 + side[0] * sign * 0.3,
                    0.85,
                    out[2] * 0.35 + side[2] * sign * 0.3,
                ]);
                let first = u32::try_from(vertices.len()).expect("small mesh");
                let wide = 0.032 + 0.5 * (r1 - r);
                for (position, tip) in [
                    (at(0.0, 0.0, 0.0), 0.0),
                    (at(-0.1 * wide, 0.4 * long, 0.012), 0.5),
                    (at(wide, 0.36 * long, 0.012 + 0.5 * (y1 - y)), 0.5),
                    (at(0.7 * wide, long, -0.05), 1.0),
                ] {
                    vertices.push(CoverVertex {
                        position,
                        normal,
                        along: (0.25 + 0.55 * t + 0.2 * tip).min(1.0),
                    });
                }
                indices.extend([first, first + 1, first + 2, first + 1, first + 3, first + 2]);
            }
        }
    }
    (vertices, indices)
}

/// A fallen leaf: an oval folded a little along its rib, its rim and tip curled up as it dried.
pub fn leaf() -> (Vec<CoverVertex>, Vec<u32>) {
    // Along x (its length), across z, up y; `along`: darker in the fold, lighter at the rim.
    let points = [
        ([-0.5f32, 0.35, 0.0], 0.4),
        ([-0.16, 0.05, 0.0], 0.45),
        ([0.2, 0.0, 0.0], 0.5),
        ([0.5, 0.75, 0.04], 1.0),
        ([-0.24, 0.55, 0.23], 0.9),
        ([0.14, 0.8, 0.25], 1.0),
        ([-0.2, 0.7, -0.24], 0.95),
        ([0.18, 0.5, -0.22], 0.85),
    ];
    let vertices = (points.iter())
        .map(|&([x, y, z], along)| CoverVertex {
            position: [x, y, z],
            normal: normalize([-0.25 * x, 1.0, -0.9 * z]),
            along,
        })
        .collect();
    let indices = vec![
        0, 4, 1, 1, 4, 5, 1, 5, 2, 2, 5, 3, 0, 1, 6, 1, 7, 6, 1, 2, 7, 2, 3, 7,
    ];
    (vertices, indices)
}

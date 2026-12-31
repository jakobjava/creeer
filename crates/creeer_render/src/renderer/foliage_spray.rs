//! The leafy sprays of broad-leaved trees, for the foliage atlas (`foliage_atlas.rs`, ADR-0169):
//! a twig with side shoots, and separate leaves with their ribs along each.

use super::{leaf_hash, smoothstep};
use std::f32::consts::PI;

/// A leaf of a spray: where its stalk leaves the twig, which way it points (sin, cos from up the
/// card), its length and half its width (in the card's lengths).
#[derive(Clone, Copy)]
pub(super) struct Leaf {
    at: [f32; 2],
    turn: (f32, f32),
    long: f32,
    half: f32,
    pub(super) tone: f32,
}

/// A card is so many of its lengths wide to either side (`tree_foliage.rs`).
pub(super) const CARD: f32 = 0.54;

/// A spray of a broad-leaved tree: a twig, side shoots leaving it by turns, and leaves by turns
/// along each and at its tip, so between them one sees through.
pub(super) fn spray(seed: f32, lobed: bool) -> (Vec<[f32; 4]>, Vec<Leaf>) {
    let (mut twigs, mut leaves) = (Vec::new(), Vec::new());
    let (long, slim) = if lobed { (0.185, 0.31) } else { (0.155, 0.36) };
    // (Where it starts, which way, how long, how many leaves.)
    let mut shoots = vec![(0.0f32, 0.0f32, 0.88f32, 5u32)];
    for (k, y) in [0.10f32, 0.22, 0.34, 0.47, 0.60].into_iter().enumerate() {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let j = leaf_hash(y * 9.7 + seed * 31.0) - 0.5;
        shoots.push((y, side * (0.92 + 0.3 * j), 0.47 - 0.33 * y + 0.06 * j, 6));
    }
    for (n, &(y, angle, reach, count)) in shoots.iter().enumerate() {
        let (s, c) = angle.sin_cos();
        let from = [0.0, y];
        let along = |t: f32| [from[0] + s * reach * t, from[1] + c * reach * t];
        let tip = along(1.0);
        twigs.push([from[0], from[1], tip[0], tip[1]]);
        for k in 0..=count {
            #[allow(clippy::cast_precision_loss)] // a few leaves
            let (fk, t) = (k as f32, (k as f32 + 0.9) / (count as f32 + 0.9));
            // The main twig carries its leaves above the shoots only.
            if n == 0 && t < 0.72 && k != count {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let own = fk * 4.7 + n as f32 * 13.1 + seed * 41.0;
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let out = if k == count { 0.12 } else { 0.85 };
            let turn = angle + side * out + 0.5 * (leaf_hash(own) - 0.5);
            let size = long * (0.78 + 0.4 * leaf_hash(own + 2.3));
            let (ts, tc) = turn.sin_cos();
            let root = along(t);
            leaves.push(Leaf {
                // (On a stalk a tenth its length.)
                at: [root[0] + ts * 0.1 * size, root[1] + tc * 0.1 * size],
                turn: (ts, tc),
                long: size,
                half: size * slim,
                tone: leaf_hash(own + 5.9),
            });
        }
    }
    (twigs, leaves)
}

/// How far `p` lies outside `leaf` (below 0: within it), and how near its ribs (0–1).
pub(super) fn one_leaf(p: [f32; 2], leaf: &Leaf, lobed: bool) -> [f32; 2] {
    let (dx, dy) = (p[0] - leaf.at[0], p[1] - leaf.at[1]);
    if dx * dx + dy * dy > 1.3 * leaf.long * leaf.long {
        return [1.0, 0.0];
    }
    let (s, c) = leaf.turn;
    let along = dx * s + dy * c;
    let across = (dx * c - dy * s).abs();
    let t = along / leaf.long;
    // Its stalk.
    let stalk = (across - 0.004).max(-0.12 - t).max(t - 0.02);
    if !(0.0..=1.0).contains(&t) {
        return [stalk, 0.0];
    }
    // Widest below its middle and pointed (birch, aspen); an oak's widest above it, in lobes.
    let profile = if lobed {
        (t.powf(1.25) * PI).sin().max(0.0).powf(0.65) * (0.80 + 0.24 * (t * 21.0).sin())
    } else {
        (t.powf(0.72) * PI).sin().max(0.0).powf(0.85)
    };
    let sdf = across - leaf.half * profile;
    // Its midrib, and side ribs slanting up from it.
    let rib = 1.0 - smoothstep(0.0, 0.09, across / leaf.half);
    let slant = ((t - 0.35 * across / leaf.long) * 7.0).fract() - 0.5;
    let side = 0.6 * (1.0 - smoothstep(0.05, 0.16, slant.abs()));
    [sdf.min(stalk), rib.max(side)]
}

/// How far `p` lies outside the twig from (`a`, `b`) to (`c`, `d`).
pub(super) fn one_twig(p: [f32; 2], [a, b, c, d]: [f32; 4]) -> f32 {
    let (ex, ey) = (c - a, d - b);
    let (px, py) = (p[0] - a, p[1] - b);
    let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
    let (dx, dy) = (px - ex * t, py - ey * t);
    (dx * dx + dy * dy).sqrt() - 0.0065 * (1.0 - 0.6 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spray is leaves all over, with gaps between: its middle is as leafy as its rim. (The
    /// leaves once stood in two bands about an empty middle, and every tree wore green rings.)
    #[test]
    fn a_spray_is_leafy_all_over() {
        for lobed in [false, true] {
            let (twigs, leaves) = spray(0.37, lobed);
            assert!(twigs.len() > 4 && leaves.len() > 25);
            let share = |x: std::ops::Range<i32>, y: std::ops::Range<i32>| {
                let (mut on, mut all) = (0, 0);
                for (i, j) in x.flat_map(|i| y.clone().map(move |j| (i, j))) {
                    #[allow(clippy::cast_precision_loss)]
                    let p = [i as f32 / 100.0, j as f32 / 100.0];
                    all += 1;
                    on += i32::from(leaves.iter().any(|l| one_leaf(p, l, lobed)[0] < 0.0));
                }
                f64::from(on) / f64::from(all)
            };
            let (left, middle, right) = (
                share(-40..-13, 20..90),
                share(-13..13, 20..90),
                share(13..40, 20..90),
            );
            for s in [left, middle, right] {
                assert!((0.2..0.85).contains(&s), "{left} {middle} {right}");
            }
        }
    }
}

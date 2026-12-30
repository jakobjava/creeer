//! A path told with no more corners than it needs (`glide.rs`): each is a part of the floor it leaves,
//! and what wood is told in grows with those.

use creeer_math::glam::DVec2;

/// How far off itself a path may be told straighter (m).
const STRAIGHT: f64 = 6.0e-5;
/// A stretch no straight line does for may still be the start of one that does, so many places on.
const ON: usize = 12;

/// `path` with no more corners than it needs: from each as far on as one straight line does. (Parted
/// where it was farthest off, it had more: a hollow of one bend was four parts for three.)
pub fn straightened(path: &[DVec2]) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(path.len());
    out.extend(path.first());
    let mut from = 0;
    while from + 1 < path.len() {
        let (mut to, mut k) = (from + 1, from + 2);
        while k < path.len() && k <= to + ON {
            if is_straight(&path[from..=k]) {
                to = k;
            }
            k += 1;
        }
        out.push(path[to]);
        from = to;
    }
    out
}

/// Whether one line from its first place to its last does for all of it.
fn is_straight(path: &[DVec2]) -> bool {
    let (first, last) = (path[0], path[path.len() - 1]);
    let way = (last - first).try_normalize();
    path.iter().all(|p| {
        let off = way.map_or((*p - first).length(), |w| w.perp_dot(*p - first).abs());
        off <= STRAIGHT
    })
}

//! A path told with no more corners than it needs (`glide.rs`): each is a part of the floor it leaves,
//! and what wood is told in grows with those.

use creeer_math::glam::DVec2;

/// How far off itself a path may be told straighter (m).
const STRAIGHT: f64 = 6.0e-5;

/// `path` with no more corners than it needs.
pub fn straightened(path: &[DVec2]) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(path.len());
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return out;
    };
    out.push(*first);
    between(path, &mut out);
    if path.len() > 1 {
        out.push(*last);
    }
    out
}

fn between(path: &[DVec2], out: &mut Vec<DVec2>) {
    let [first, .., last] = path else { return };
    let long = (*last - *first).try_normalize();
    let off = |p: &DVec2| match long {
        Some(way) => way.perp_dot(*p - *first).abs(),
        None => (*p - *first).length(),
    };
    let most = (path.iter().enumerate())
        .map(|(k, p)| (k, off(p)))
        .fold((0, STRAIGHT), |m, o| if o.1 > m.1 { o } else { m });
    if most.0 > 0 {
        between(&path[..=most.0], out);
        out.push(path[most.0]);
        between(&path[most.0..], out);
    }
}

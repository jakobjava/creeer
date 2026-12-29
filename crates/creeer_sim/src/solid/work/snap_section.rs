//! The section through a solid of what hangs together at one place (`snap.rs`), cell by cell.

use crate::solid::clip::ConvexCell;
use crate::solid::section::{CrossSection, slice_section_of};
use creeer_math::glam::{DVec2, DVec3};

/// Two cells' sections touch if their edges are no farther apart than this (m).
pub(super) const TOUCH: f64 = 2e-6;

/// How far the solid's matter goes on without a gap from `from` along `way` (m).
pub(super) fn run(cells: &[ConvexCell], from: DVec3, way: DVec3) -> f64 {
    let mut spans: Vec<(f64, f64)> = (cells.iter())
        .filter_map(|cell| {
            let (mut enters, mut leaves) = (f64::MIN, f64::MAX);
            for f in &cell.faces {
                let (toward, left) = (f.normal.dot(way), f.offset - f.normal.dot(from));
                if toward.abs() < 1e-12 {
                    if left < -TOUCH {
                        return None;
                    }
                } else if toward > 0.0 {
                    leaves = leaves.min(left / toward);
                } else {
                    enters = enters.max(left / toward);
                }
            }
            (leaves > enters).then_some((enters, leaves))
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut on = 0.0;
    for (enters, leaves) in spans {
        if enters <= on + TOUCH && leaves > on {
            on = leaves;
        }
    }
    on
}

/// Whether two polygons share a stretch of an edge.
fn meet(a: &[DVec2], b: &[DVec2]) -> bool {
    let edges = |p: &[DVec2]| {
        let p = p.to_vec();
        (0..p.len()).map(move |k| (p[k], p[(k + 1) % p.len()]))
    };
    edges(a).any(|(a0, a1)| {
        let Some(along) = (a1 - a0).try_normalize() else {
            return false;
        };
        let off = |p: DVec2| (p - a0).perp_dot(along).abs() < TOUCH;
        edges(b).any(|(b0, b1)| {
            let (s, t) = ((b0 - a0).dot(along), (b1 - a0).dot(along));
            let common = s.max(t).min((a1 - a0).dot(along)) - s.min(t).max(0.0);
            off(b0) && off(b1) && common > 10.0 * TOUCH
        })
    })
}

fn within(p: DVec2, polygon: &[DVec2]) -> bool {
    (0..polygon.len()).all(|k| {
        let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        (b - a).perp_dot(p - a) >= -TOUCH * (b - a).length()
    })
}

/// The cells the plane across `normal` through `at` goes through in what hangs together there, and
/// how large the section is (m2): not another part of the solid that the same plane goes through.
fn through(cells: &[ConvexCell], at: DVec3, normal: DVec3) -> Option<(Vec<usize>, f64)> {
    let cut: Vec<(usize, CrossSection)> = (cells.iter().enumerate())
        .filter(|(_, c)| {
            let (lo, hi) = c.bounds;
            let (middle, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
            (middle - at).dot(normal).abs() <= half.dot(normal.abs())
        })
        .filter_map(|(k, c)| Some((k, slice_section_of(std::iter::once(c), at, normal)?)))
        .collect();
    let first = (cut.iter()).position(|(_, s)| within(DVec2::ZERO, &s.polygons[0]))?;
    let (mut own, mut next) = (vec![first], 0);
    while next < own.len() {
        let here = &cut[own[next]].1.polygons[0];
        for (k, (_, other)) in cut.iter().enumerate() {
            if !own.contains(&k) && meet(here, &other.polygons[0]) {
                own.push(k);
            }
        }
        next += 1;
    }
    own.sort_unstable();
    let area = own.iter().map(|k| cut[*k].1.area).sum();
    Some((own.into_iter().map(|k| cut[k].0).collect(), area))
}

/// How large the section is there (m2), if there is any.
pub(super) fn area(cells: &[ConvexCell], at: DVec3, normal: DVec3) -> Option<f64> {
    through(cells, at, normal).map(|(_, area)| area)
}

/// That section, and the cells it goes through.
pub(super) fn section(
    cells: &[ConvexCell],
    at: DVec3,
    normal: DVec3,
) -> Option<(CrossSection, Vec<usize>)> {
    let (own, _) = through(cells, at, normal)?;
    let whole = slice_section_of(own.iter().map(|k| &cells[*k]), at, normal)?;
    Some((whole, own))
}

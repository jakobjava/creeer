//! Oriented kerf/crack patch rectangles for `super::plan_cut` (audit M1,
//! ADR-0052): a bounded patch sized by the plan's own reach and split
//! width along the blade axes, never an infinite plane and never a
//! square rotated arbitrarily in the cut plane.

use super::VecFallback;
use crate::solid::{PlaneExtent, SolidBody};
use creeer_math::glam::DVec3;

/// Saw kerf patch: `reach` deep along `into` from the hit, blade-length
/// (`half_line`) wide along `edge`. Covers the solid only by covering it.
pub(super) fn saw_extent(
    hit_point: DVec3,
    into: DVec3,
    edge: DVec3,
    reach: f64,
    half_line: f64,
) -> PlaneExtent {
    PlaneExtent {
        center: hit_point + into * (reach * 0.5),
        along: into,
        half_along: reach * 0.5,
        across: edge,
        half_across: half_line,
    }
}

/// Cleave crack patch: `reach` along the grain centred on the wedge and
/// `split_width` deep along `into` from it, so the patch area equals the
/// budgeted fracture area (`reach * split_width`) by construction.
///
/// The depth offset is applied only across the grain: for an end-grain
/// strike `into` is parallel to the grain, and offsetting the centre by
/// `split_width/2` along `into` would slide the patch along its own
/// grain axis by more than its half-reach — detaching it from the hit
/// (review 2 blocker: section at the hit unchanged, repeat blows
/// no-ops). Decomposed into the patch axes, the centre keeps the hit's
/// grain coordinate exactly and extends `split_width` from the hit
/// toward `into`'s across-grain side.
pub(super) fn cleave_extent(
    hit_point: DVec3,
    into: DVec3,
    edge: DVec3,
    grain: DVec3,
    cleave_normal: DVec3,
    reach: f64,
    split_width: f64,
) -> PlaneExtent {
    // `into` is always in the cut plane, so it is the last-resort axis.
    let along = (grain - cleave_normal * grain.dot(cleave_normal))
        .normalize_or_zero()
        .max_or_any(
            (edge - cleave_normal * edge.dot(cleave_normal))
                .normalize_or_zero()
                .max_or_any(into),
        );
    let across = cleave_normal.cross(along);
    PlaneExtent {
        center: hit_point + across * (into.dot(across) * split_width * 0.5),
        along,
        half_along: reach * 0.5,
        across,
        half_across: split_width * 0.5,
    }
}

/// `crack` run on from where the matter is parted already: each way along the grain its reach
/// begins at the end of the open split it lies in (the solid's own shape tells how far that is),
/// as a wedge driven into a split drives the split on. In whole matter it is `crack` itself.
pub(super) fn run_on(solid: &SolidBody, crack: PlaneExtent) -> PlaneExtent {
    let cells = solid.cells();
    let from = crack.center;
    let whole =
        (cells.iter()).any(|c| (c.faces.iter()).all(|f| f.normal.dot(from) <= f.offset + 1e-9));
    if whole {
        return crack;
    }
    let far = solid.bounds().map_or(0.0, |(lo, hi)| (hi - lo).length());
    let open = |way: DVec3| {
        solid
            .raycast(from, way, far)
            .map_or(0.0, |hit| hit.distance)
    };
    let (on, back) = (open(crack.along), open(-crack.along));
    PlaneExtent {
        center: from + crack.along * (0.5 * (on - back)),
        half_along: crack.half_along + 0.5 * (on + back),
        ..crack
    }
}

/// Brittle chip patch: a square of half-side `span` aligned to the edge.
pub(super) fn chip_extent(p: DVec3, edge: DVec3, plane_n: DVec3, span: f64) -> PlaneExtent {
    PlaneExtent {
        center: p,
        along: edge,
        half_along: span,
        across: plane_n.cross(edge),
        half_across: span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{FaceSurface, SolidBase, SolidCut};

    /// A crack begun at the end of an open 5 cm split runs on from the split's end; one in
    /// whole wood is left as it is.
    #[test]
    fn a_crack_begun_in_a_split_runs_on_from_its_end() {
        let half = DVec3::new(0.15, 0.03, 0.06);
        let surface = FaceSurface::CutWood;
        let base = SolidBase::Box { half, surface };
        let mut solid = SolidBody::from_base(base, "spruce_c24", 420.0, Some(DVec3::X));
        let crack = PlaneExtent {
            center: DVec3::new(0.15, 0.0, 0.0),
            along: DVec3::X,
            half_along: 0.05,
            across: DVec3::Z,
            half_across: 0.07,
        };
        assert_eq!(run_on(&solid, crack), crack);
        solid.apply(SolidCut::Plane {
            point: crack.center,
            normal: DVec3::Y,
            kerf: 0.0012,
            extent: Some(crack),
            surface: FaceSurface::Split,
        });
        let on = run_on(&solid, crack);
        let end = |c: &PlaneExtent| c.center.x - c.half_along;
        let further = end(&crack) - end(&on);
        assert!((further - 0.05).abs() < 1e-3, "{further} m on: {on:?}");
    }
}

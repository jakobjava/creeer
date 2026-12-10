//! Oriented kerf/crack patch rectangles for `super::plan_cut` (audit M1,
//! ADR-0052): a bounded patch sized by the plan's own reach and split
//! width along the blade axes, never an infinite plane and never a
//! square rotated arbitrarily in the cut plane.

use super::VecFallback;
use crate::solid::PlaneExtent;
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

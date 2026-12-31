//! The hot-site support geometry (G3.2 S2): a body seated on a solid in
//! the solid's tangent frame — centre over the footprint, bottom on the
//! top within the resting-contact band. Split from
//! `hot_site_discover.rs` for the 400-line limit; the rule itself is
//! stated in that file's module docs.

use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::heat_state::{min_thickness, surface_area};
use creeer_sim::items::Bulk;
use creeer_sim::solid::SolidBody;

/// Resting-contact band (m) for the support rule: solver-settled bodies
/// rest within millimetres; the AABB/heap approximations add centimetres.
/// A stated measurement tolerance at the scale of the shapes modelled.
const CONTACT_BAND_M: f64 = 0.03;

/// A body seated on a solid, in the solid's tangent frame: the solid's
/// projected AABB range and the body's centre/offset range in that frame
/// (x east, y north, z radial up — `frame`'s order), all relative to the
/// solid's centre.
pub(super) struct Seat {
    pub(super) solid_lo: DVec3,
    pub(super) solid_hi: DVec3,
    pub(super) rel_centre: DVec3,
    /// The body's own projected range about its centre (only the bottom
    /// offset, `lo.z`, enters the rule).
    pub(super) lo: DVec3,
}

impl Seat {
    /// The support rule: centre over the footprint, bottom on the top.
    pub(super) fn seated(&self) -> bool {
        let c = self.rel_centre;
        let gap = (c.z + self.lo.z) - self.solid_hi.z;
        c.x >= self.solid_lo.x
            && c.x <= self.solid_hi.x
            && c.y >= self.solid_lo.y
            && c.y <= self.solid_hi.y
            && (-CONTACT_BAND_M..=CONTACT_BAND_M).contains(&gap)
    }
}

/// The tangent frame at `centre`: `(east, north, up)`, up radial (the
/// planet's own plumb, as everywhere in the world).
pub(super) fn frame(centre: DVec3) -> Option<(DVec3, DVec3, DVec3)> {
    let up = centre.normalize();
    if !up.is_finite() || up.length_squared() == 0.0 {
        return None;
    }
    let (east, north) = creeer_terrain::geology::deposits::tangent_frame(up);
    Some((east, north, up))
}

/// A local box's world corners projected on `basis`, relative to `centre`:
/// the lo/hi range of the eight corners (an AABB of the rotated box in the
/// tangent frame — the stated v1 shape approximation).
pub(super) fn projected(
    centre: DVec3,
    turn: DQuat,
    half: DVec3,
    basis: (DVec3, DVec3, DVec3),
) -> (DVec3, DVec3) {
    let rot = DMat3::from_quat(turn);
    let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let p = centre + rot * DVec3::new(sx * half.x, sy * half.y, sz * half.z);
                let rel = p - centre;
                let v = DVec3::new(rel.dot(basis.0), rel.dot(basis.1), rel.dot(basis.2));
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    (lo, hi)
}

/// Dominant constituent of a bulk by mass share (the bed material rule;
/// shares sum to 1, so the max share is the bulk's material).
pub(super) fn dominant(bulk: &Bulk) -> Option<&str> {
    bulk.composition
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name.as_str())
}

/// One support solid's measured geometry in its tangent frame (the
/// S2/S4 discovery inputs, computed once per solid per pass).
pub(super) struct SolidGeom {
    pub(super) slo: DVec3,
    pub(super) shi: DVec3,
    pub(super) top_area_m2: f64,
    pub(super) volume_m3: f64,
    pub(super) surface_area_m2: f64,
    pub(super) thickness_m: f64,
}

/// The solid's projected range and measured sizes (`None` on a
/// degenerate solid: no bounds or a non-positive measure).
pub(super) fn solid_geom(
    solid: &SolidBody,
    scentre: DVec3,
    sturn: DQuat,
    basis: (DVec3, DVec3, DVec3),
) -> Option<SolidGeom> {
    let (blo, bhi) = solid.bounds()?;
    let shalf = (bhi - blo) * 0.5;
    let scentre_local = (blo + bhi) * 0.5;
    let (lo, hi) = projected(scentre, sturn, shalf, basis);
    let off = sturn * scentre_local;
    let o = DVec3::new(off.dot(basis.0), off.dot(basis.1), off.dot(basis.2));
    let (slo, shi) = (lo + o, hi + o);
    let top_area_m2 = (shi.x - slo.x) * (shi.y - slo.y);
    let volume_m3 = top_area_m2 * (shi.z - slo.z);
    let surface_area_m2 = surface_area(solid);
    let thickness_m = min_thickness(solid);
    if !(top_area_m2 > 0.0 && volume_m3 > 0.0 && surface_area_m2 > 0.0 && thickness_m > 0.0) {
        return None;
    }
    Some(SolidGeom {
        slo,
        shi,
        top_area_m2,
        volume_m3,
        surface_area_m2,
        thickness_m,
    })
}

/// Whether the plumb line through `at` (along `up`) meets the box of `solid`, posed at `centre`
/// turned `turn`. (The box about it east and north is half as wide again for a hearth lying
/// askew: a pot tipped beside it was as good as in the coals; ADR-0169.)
pub(super) fn plumb_over(
    solid: &SolidBody,
    (centre, turn): (DVec3, DQuat),
    at: DVec3,
    up: DVec3,
) -> bool {
    let Some((lo, hi)) = solid.bounds() else {
        return false;
    };
    let (p, way) = (turn.inverse() * (at - centre), turn.inverse() * up);
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        if way[k].abs() < 1e-9 {
            if p[k] < lo[k] || p[k] > hi[k] {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo[k] - p[k]) / way[k], (hi[k] - p[k]) / way[k]);
        (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
    }
    from <= to
}

/// Slope of a loose heap's side.
pub(super) fn repose_tan() -> f64 {
    creeer_math::det::tan(creeer_sim::items::bulk::REPOSE)
}

/// Projects the actual physics shapes of `body` onto `basis`, returning the
/// lowest point relative to `body.structure.position[0]` (LAWS 4: seat checks
/// read the real simulated shape, so a cone heap uses its true `-h/4` base).
pub(super) fn projected_body_lo(
    body: &creeer_physics::world::Body,
    basis: (DVec3, DVec3, DVec3),
) -> Option<DVec3> {
    use creeer_physics::world::shape::Shape;
    let origin = body.structure.position[0];
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut any = false;
    let mut push = |p: DVec3| {
        let rel = p - origin;
        let v = DVec3::new(rel.dot(basis.0), rel.dot(basis.1), rel.dot(basis.2));
        lo = lo.min(v);
        any = true;
    };
    for (node, shape) in &body.shapes {
        let pos = body.structure.position[*node];
        let turn = body.structure.orientation[*node];
        match shape {
            Shape::Sphere { radius } => push(pos - basis.2 * *radius),
            Shape::Box { half } => {
                for sx in [-half.x, half.x] {
                    for sy in [-half.y, half.y] {
                        for sz in [-half.z, half.z] {
                            push(pos + turn * DVec3::new(sx, sy, sz));
                        }
                    }
                }
            }
            Shape::Hull(hull) => {
                for v in hull.vertices() {
                    push(pos + turn * *v);
                }
            }
        }
    }
    any.then_some(lo)
}

/// [`Seat`] of `body` on a solid, using the body's real physics shapes.
pub(super) fn body_seat(
    body: &creeer_physics::world::Body,
    scentre: DVec3,
    solid_lo: DVec3,
    solid_hi: DVec3,
    basis: (DVec3, DVec3, DVec3),
) -> Option<Seat> {
    let lo = projected_body_lo(body, basis)?;
    let rel = body.structure.position[0] - scentre;
    let rel_centre = DVec3::new(rel.dot(basis.0), rel.dot(basis.1), rel.dot(basis.2));
    Some(Seat {
        solid_lo,
        solid_hi,
        rel_centre,
        lo,
    })
}

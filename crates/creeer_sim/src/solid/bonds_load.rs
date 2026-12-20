//! Generic bond pricing (GS-7, ADR-0071 addendum): pure functions over a
//! [`CrossSection`], a material law and body-local loads. Nothing here knows
//! a species, a tool or an activity (LAWS 1, 5, 7): a junction is priced by
//! elastic fibre stress, a hinged section by the same plastic block
//! `structural_severances` uses, and a compound's load above a station by
//! gravity plus wind on drag area. The server's compound tick (GS-6/GS-10)
//! supplies piece masses, carried masses and drag areas; these functions
//! price them.

use super::CrossSection;
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::{DVec2, DVec3};

/// Standard gravity (m/s²), as in `trees.rs` (`G`, trees.rs:53).
pub const GRAVITY_M_S2: f64 = 9.806_65;
/// Air density (kg/m³) for wind load, as `AIR` in `trees.rs` (trees.rs:59).
const AIR_DENSITY_KG_M3: f64 = 1.2;
/// Drag coefficient on a reference outline area, as `CROWN_DRAG` in
/// `trees.rs` (trees.rs:57): `wind_on_crown` (trees.rs:142) prices wind as
/// `0.5 · AIR · CROWN_DRAG · outline_area · |wind| · wind`; this module
/// mirrors that algebra with `drag_area` (m²) in place of the species
/// outline area, so no new wind constant appears (LAWS 2).
const WIND_DRAG_COEFF: f64 = 0.35;

/// A point mass in a compound load: a piece at its centre of mass, or a
/// bond's `carried_kg` at that bond's anchor point (body-local, m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedPoint {
    /// Mass (kg).
    pub mass_kg: f64,
    /// Where the mass acts (body-local, m).
    pub centre: DVec3,
}

/// Aerodynamic reference area acting at a point: a bond's `drag_area` at
/// the centre where wind takes hold of what rides the bond (body-local, m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragPoint {
    /// Reference area (m²).
    pub area_m2: f64,
    /// Where the wind force acts (body-local, m).
    pub centre: DVec3,
}

/// Elastic junction utilisation (dimensionless; `>= 1` the junction's
/// fibres are overstressed) under a force `force_n` (N) and a bending
/// moment of magnitude `moment_nm` (N·m) about `anchor` (body-local, m):
/// `σ = |F|/A + |M|/W`, priced against the law's bending strength
/// `f_m_par` (Pa).
///
/// `A` (m²) and the second moments come from `slice`; `I` is transferred
/// to the anchor by the parallel-axis theorem (`I_anchor = I_centroid +
/// A·d²`, `d` the in-plane anchor-to-centroid offset) and `W = I/c` with
/// `c` the farthest vertex distance from the anchor. `moment_nm` carries
/// no bending axis, so the weakest principal direction about the anchor
/// prices the moment — the direction a real moment of that magnitude
/// stresses most. For a disc both principal values agree and
/// `W = πr³/4` (pinned to 1e-9 in tests).
///
/// Guards: no force and no moment price 0 at any slice; a positive load on
/// a zero-area slice (or a non-positive strength) prices `+∞`, mirroring
/// the plastic block (`plastic.rs`), never a division by zero.
pub fn junction_utilisation(
    law: &MatterLaw,
    slice: &CrossSection,
    anchor: DVec3,
    force_n: DVec3,
    moment_nm: f64,
) -> f64 {
    let force = force_n.length();
    let moment = moment_nm.abs();
    if force == 0.0 && moment == 0.0 {
        return 0.0;
    }
    if !force.is_finite() || !moment.is_finite() {
        return f64::INFINITY;
    }
    let area = slice.area;
    if area <= 0.0 || !area.is_finite() {
        return f64::INFINITY;
    }
    let anchor2 = project(anchor, slice);
    // Second-moment tensor about the anchor: Jc + A·d·dᵀ, d = C − anchor2.
    let d = slice.centroid - anchor2;
    let (a, b, c) = (
        slice.i_vv + area * d.x * d.x,
        slice.i_uv + area * d.x * d.y,
        slice.i_uu + area * d.y * d.y,
    );
    let trace_half = 0.5 * (a + c);
    let disc = det::hypot(0.5 * (a - c), b);
    let lambda_min = trace_half - disc;
    let mut stress = force / area;
    if moment > 0.0 {
        if lambda_min <= 0.0 || !lambda_min.is_finite() {
            return f64::INFINITY;
        }
        // Eigenvector for lambda_min (stress-gradient direction), the
        // larger of the two adjugate candidates; isotropic fallback X.
        let cand1 = DVec2::new(b, lambda_min - a);
        let cand2 = DVec2::new(lambda_min - c, b);
        let grad =
            if cand1.length_squared() >= cand2.length_squared() && cand1.length_squared() > 0.0 {
                cand1.normalize()
            } else if cand2.length_squared() > 0.0 {
                cand2.normalize()
            } else {
                DVec2::X
            };
        let mut farthest = 0.0f64;
        for p in slice.vertices.iter().chain(slice.polygons.iter().flatten()) {
            farthest = farthest.max((*p - anchor2).dot(grad).abs());
        }
        if farthest <= 0.0 || !farthest.is_finite() {
            return f64::INFINITY;
        }
        stress += moment * farthest / lambda_min;
    }
    if stress == 0.0 {
        return 0.0;
    }
    if law.f_m_par <= 0.0 || !law.f_m_par.is_finite() {
        return f64::INFINITY;
    }
    stress / law.f_m_par
}

/// Plastic hinge utilisation (`>= 1` the ligament section lets go) under
/// compressive `weight_n` (N) acting along the line through `load_at`
/// (body-local, m, any point on it), with the section's `(pivot, way)`
/// via [`CrossSection::hinge`] in body-local coordinates (m, unit).
///
/// This is the same pricing `structural_severances` applies at a station
/// (the plastic block of `plastic.rs` at tensile `f_m_par`, compressive
/// `f_c_par`), returned for one section instead of a whole bond ring.
/// `anchor` (body-local, m) is the hinge bond's anchor: load projection
/// and pivot reconstruction are measured from it, which by translation
/// invariance in the section plane gives the canonical result for any
/// in-plane anchor (callers slice at the anchor plane, so it is normally
/// the slice origin).
pub fn hinge_utilisation(
    law: &MatterLaw,
    slice: &CrossSection,
    anchor: DVec3,
    weight_n: f64,
    load_at: DVec3,
) -> (f64, (DVec3, DVec3)) {
    let anchor2 = project(anchor, slice);
    let rel = load_at - anchor;
    let load2 = anchor2 + DVec2::new(rel.dot(slice.u), rel.dot(slice.v));
    let util = slice.utilisation(weight_n, load2, law.f_m_par, law.f_c_par);
    let (pivot2, way2) = slice.hinge(load2);
    let pivot = slice.origin + slice.u * pivot2.x + slice.v * pivot2.y;
    let way = slice.u * way2.x + slice.v * way2.y;
    (util, (pivot, way))
}

/// `(weight_n, load_at)` of everything above a station, body-local:
/// `weight_n` (N) is the axial compressive resultant along `axis` and
/// `load_at` (m) a point on its line of action in the station plane.
///
/// Gravity: `weight = Σm·g` over piece masses (`masses`, at their
/// centres) and carried masses (`carried`, at bond anchors); the gravity
/// line passes through the mass centre and meets the station plane along
/// `axis`. Wind: each `drags` entry takes
/// `F = ½·AIR·C_d·drag_area·|wind|²` along the wind's component across
/// `axis` (the flattening `wind_on_crown` applies in the stem frame),
/// acting at its centre; its moment about the station shifts the line of
/// action by `F·h/weight`, `h` the centre's height above the station
/// along `axis` (clamped at zero, as `load_at` in `trees.rs` clamps).
/// Species terms `Tree::load_at` adds (lean, bow, crown asymmetry) are
/// not here: in a compound they are already in the piece geometry.
///
/// Guards: a zero `axis` prices no load; no mass prices weight 0 at the
/// station (wind then has no weight to shift against).
pub fn compound_load(
    masses: &[WeightedPoint],
    carried: &[WeightedPoint],
    drags: &[DragPoint],
    station: DVec3,
    axis: DVec3,
    wind: DVec3,
) -> (f64, DVec3) {
    let axis = axis.normalize_or_zero();
    if axis == DVec3::ZERO {
        return (0.0, station);
    }
    let (mut total, mut moment) = (0.0, DVec3::ZERO);
    for p in masses.iter().chain(carried) {
        if p.mass_kg > 0.0 && p.mass_kg.is_finite() && p.centre.is_finite() {
            total += p.mass_kg;
            moment += p.centre * p.mass_kg;
        }
    }
    let weight = total * GRAVITY_M_S2;
    let centre = if total > 0.0 { moment / total } else { station };
    let on_plane = centre - axis * (centre - station).dot(axis);
    if weight <= 0.0 || !weight.is_finite() {
        return (0.0, on_plane);
    }
    let across = wind - axis * wind.dot(axis);
    let speed = across.length();
    if speed == 0.0 || !speed.is_finite() {
        return (weight, on_plane);
    }
    let mut area_height = 0.0;
    for d in drags {
        if d.area_m2 > 0.0 && d.area_m2.is_finite() && d.centre.is_finite() {
            let h = ((d.centre - station).dot(axis)).max(0.0);
            area_height += d.area_m2 * h;
        }
    }
    let shift = across * (0.5 * AIR_DENSITY_KG_M3 * WIND_DRAG_COEFF * speed * area_height / weight);
    (weight, on_plane + shift)
}

/// A body-local point in the section's `(u, v)` coordinates.
fn project(p: DVec3, slice: &CrossSection) -> DVec2 {
    let rel = p - slice.origin;
    DVec2::new(rel.dot(slice.u), rel.dot(slice.v))
}

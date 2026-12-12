//! Hinge wood strength (the strip of uncut fibres between notch and back
//! cut that a falling stem turns on): the standing solid's horizontal
//! section through the hinge line, measured before the sever parts it —
//! after the sever the strip is in neither solid (the joint stands for
//! it). The hinge tears by load in `trees.rs::release_hinges` when the
//! fibre stress `|M|/W + |F|/A` passes the break stress.

use super::*;
use creeer_math::glam::DVec2;

impl ServerWorld {
    /// Hinge wood strength of `solid` at hinge line point `pivot_local`
    /// (its frame): area (m2), section modulus about the hinge axis
    /// (`across_local`, through the pivot) (m3), and the material law's
    /// bending strength along the grain (Pa) — the same law data the node
    /// bonds break at. The section is the horizontal slice through the
    /// pivot: the uncut wood between notch and back cut at the back cut's
    /// height. `None` where no section or no law: such a hinge is held
    /// only by the angle bound in `release_hinges`, never invented.
    pub(in crate::world) fn hinge_strength(
        &self,
        solid: &SolidBody,
        pivot_local: DVec3,
        across_local: DVec3,
    ) -> Option<(f64, f64, f64)> {
        let law = self.workpiece_law(&solid.material)?;
        if !law.f_m_par.is_finite() || law.f_m_par <= 0.0 {
            return None;
        }
        let sec = solid.slice_section(pivot_local, DVec3::Z)?;
        if sec.polygons.is_empty() {
            return None;
        }
        // Hinge axis direction in the section plane, and the pivot in it.
        let d = DVec2::new(across_local.dot(sec.u), across_local.dot(sec.v));
        let dlen = d.length();
        if dlen < 1e-9 {
            return None;
        }
        let d = d / dlen;
        let pivot_uv = DVec2::new(
            (pivot_local - sec.origin).dot(sec.u),
            (pivot_local - sec.origin).dot(sec.v),
        );
        // Area, centroid and second moments about the centroid (Green).
        let (mut area, mut mu, mut mv) = (0.0, 0.0, 0.0);
        for poly in &sec.polygons {
            let (a, cu, cv) = polygon_moments(poly);
            area += a.abs();
            mu += cu * a.abs();
            mv += cv * a.abs();
        }
        if area <= 0.0 || !area.is_finite() {
            return None;
        }
        let centroid = DVec2::new(mu / area, mv / area);
        let (mut i_uu, mut i_vv, mut i_uv) = (0.0, 0.0, 0.0);
        for poly in &sec.polygons {
            let (pu, pv, p3) = polygon_second(poly, centroid);
            i_uu += pu;
            i_vv += pv;
            i_uv += p3;
        }
        // I about the hinge-parallel axis through the centroid, then shifted
        // to the axis through the pivot (parallel axis): I_pivot = I_c +
        // A * (perp distance centroid to axis)^2. W = I_pivot / c_max with
        // c_max the farthest vertex distance from the pivot axis.
        let i_centroid = d.y * d.y * i_vv - 2.0 * d.x * d.y * i_uv + d.x * d.x * i_uu;
        let rel = centroid - pivot_uv;
        let perp_c = (rel.x * d.y - rel.y * d.x).abs();
        let i_axis = i_centroid + area * perp_c * perp_c;
        let c_max = sec
            .vertices
            .iter()
            .map(|v| {
                let r = *v - pivot_uv;
                (r.x * d.y - r.y * d.x).abs()
            })
            .fold(0.0, f64::max);
        if i_axis <= 0.0 || c_max <= 0.0 {
            return None;
        }
        Some((area, i_axis / c_max, law.f_m_par))
    }
}

/// Signed area and centroid ((u, v)) of a polygon (Green's theorem).
fn polygon_moments(poly: &[DVec2]) -> (f64, f64, f64) {
    let (mut a2, mut cu, mut cv) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let cross = p.x * q.y - q.x * p.y;
        a2 += cross;
        cu += (p.x + q.x) * cross;
        cv += (p.y + q.y) * cross;
    }
    if a2.abs() < 1e-18 {
        return (0.0, 0.0, 0.0);
    }
    let area = 0.5 * a2;
    (area.abs(), cu / (6.0 * area), cv / (6.0 * area))
}

/// Second moments (I_uu = integral of (v-cv)^2, I_vv = integral of (u-cu)^2,
/// I_uv) of a polygon about `centroid`, signed (Green's theorem).
fn polygon_second(poly: &[DVec2], centroid: DVec2) -> (f64, f64, f64) {
    let (mut suu, mut svv, mut suv) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let cross = p.x * q.y - q.x * p.y;
        suu += cross
            * (p.y * p.y + p.y * q.y + q.y * q.y
                - 3.0 * centroid.y * (p.y + q.y)
                + 6.0 * centroid.y * centroid.y);
        svv += cross
            * (p.x * p.x + p.x * q.x + q.x * q.x
                - 3.0 * centroid.x * (p.x + q.x)
                + 6.0 * centroid.x * centroid.x);
        suv += cross
            * (2.0 * p.x * q.y + p.x * p.y + 2.0 * q.x * p.y + q.x * q.y
                - 3.0 * centroid.x * (p.y + q.y)
                - 3.0 * centroid.y * (p.x + q.x)
                + 12.0 * centroid.x * centroid.y);
    }
    (suu / 12.0, svv / 12.0, suv / 24.0)
}

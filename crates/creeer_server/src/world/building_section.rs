//! The FEA section of a sliced part solid (W3-10): a slice's exact
//! geometry written as a physics `Section`, split from
//! `building_part_solid.rs` for the line limit.

use creeer_math::glam::DVec2;
use creeer_physics::structure::Section;
use creeer_sim::solid::CrossSection;

/// The FEA section of a sliced cross-section `cs` (in the part frame:
/// plane `u` along the section's y, `v` along its z), against the virgin
/// section at that station. Area and second moments are the slice's;
/// extents are the outline's farthest reach from its centroid along y
/// and z; the plastic moduli are the equal-area-split first moments of
/// the outline polygons (the sand-heap rule of `Section::rectangle` for
/// any shape); torsion and plastic torsion keep the virgin section's
/// ratio to its polar moment and area, as no closed form exists for an
/// arbitrary polygon (stated approximation, ADR addendum); shear factors
/// are the virgin section's.
pub(super) fn section_from_cross(cs: &CrossSection, virgin: &Section) -> Section {
    let i_y = cs.i_uu;
    let i_z = cs.i_vv;
    let polar = i_y + i_z;
    let virgin_polar = virgin.i_y + virgin.i_z;
    let torsion = if virgin_polar > 0.0 {
        virgin.torsion * polar / virgin_polar
    } else {
        polar
    };
    let extent_of = |pick: fn(DVec2) -> f64, c: f64| {
        cs.vertices
            .iter()
            .map(|v| (pick(*v) - c).abs())
            .fold(0.0, f64::max)
    };
    let perimeter: f64 = cs
        .polygons
        .iter()
        .map(|poly| {
            poly.iter()
                .enumerate()
                .map(|(k, p)| {
                    p.distance(*poly.get(k.wrapping_add(poly.len().max(1) - 1)).unwrap_or(p))
                })
                .sum::<f64>()
        })
        .sum();
    let area_ratio = if virgin.area > 0.0 {
        creeer_math::det::pow(cs.area / virgin.area, 1.5)
    } else {
        1.0
    };
    Section {
        area: cs.area,
        i_y,
        i_z,
        torsion,
        shear_factor: virgin.shear_factor,
        extent: [
            extent_of(|v| v.x, cs.centroid.x),
            extent_of(|v| v.y, cs.centroid.y),
        ],
        plastic_modulus: [
            plastic_axis(&cs.polygons, false),
            plastic_axis(&cs.polygons, true),
        ],
        plastic_torsion: virgin.plastic_torsion * area_ratio,
        perimeter,
    }
}

/// The plastic section modulus of `polygons` for bending whose stress
/// varies along the polygons' `y` (`swap` false: about a horizontal axis)
/// or along their `x` (true). The neutral axis halves the area; the
/// modulus is the first moment of the whole outline about it,
/// `∫|q - c| dA` (m³), the equal-area stress block's resisting moment
/// per unit stress. 48 bisection steps (deterministic, far below any
/// cut's geometry).
fn plastic_axis(polygons: &[Vec<DVec2>], swap: bool) -> f64 {
    let polys: Vec<Vec<DVec2>> = if swap {
        polygons
            .iter()
            .map(|p| p.iter().map(|v| DVec2::new(v.y, v.x)).collect())
            .collect()
    } else {
        polygons.to_vec()
    };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for poly in &polys {
        for v in poly {
            lo = lo.min(v.y);
            hi = hi.max(v.y);
        }
    }
    if hi <= lo {
        return 0.0;
    }
    let area_above = |c: f64| -> f64 {
        polys
            .iter()
            .map(|p| polygon_area(&clip_half(p, DVec2::new(0.0, -1.0), -c)).abs())
            .sum()
    };
    let total: f64 = polys.iter().map(|p| polygon_area(p).abs()).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let (mut a, mut b) = (lo, hi);
    for _ in 0..48 {
        let mid = 0.5 * (a + b);
        if area_above(mid) > 0.5 * total {
            a = mid
        } else {
            b = mid
        }
    }
    let c = 0.5 * (a + b);
    polys
        .iter()
        .map(|p| {
            let above = clip_half(p, DVec2::new(0.0, -1.0), -c);
            let below = clip_half(p, DVec2::new(0.0, 1.0), c);
            (first_moment_y(&above) - c * polygon_area(&above)).abs()
                + (c * polygon_area(&below) - first_moment_y(&below)).abs()
        })
        .sum()
}

/// Signed area of a polygon (shoelace, m²).
fn polygon_area(poly: &[DVec2]) -> f64 {
    let m = poly.len();
    if m < 3 {
        return 0.0;
    }
    (0..m)
        .map(|k| poly[k].x * poly[(k + 1) % m].y - poly[(k + 1) % m].x * poly[k].y)
        .sum::<f64>()
        * 0.5
}

/// `∫ y dA` of a polygon (m³), signed with its area.
fn first_moment_y(poly: &[DVec2]) -> f64 {
    let m = poly.len();
    if m < 3 {
        return 0.0;
    }
    (0..m)
        .map(|k| {
            let (a, b) = (poly[k], poly[(k + 1) % m]);
            (a.x * b.y - b.x * a.y) * (a.y + b.y) / 6.0
        })
        .sum()
}

/// `polygon` clipped to the half-plane `n·q <= d` (Sutherland–Hodgman).
fn clip_half(polygon: &[DVec2], n: DVec2, d: f64) -> Vec<DVec2> {
    let m = polygon.len();
    if m == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(m + 1);
    for k in 0..m {
        let (a, b) = (polygon[k], polygon[(k + 1) % m]);
        let (fa, fb) = (n.dot(a) - d, n.dot(b) - d);
        if fa <= 0.0 {
            out.push(a);
        }
        if (fa < 0.0) != (fb < 0.0) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    out
}

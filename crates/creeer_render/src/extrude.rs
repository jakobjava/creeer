//! 2D-contour → 3D-extruded and revolved solid meshes (`MeshData`) for real mechanical parts
//! (G3.1, ADR-0045) and player-carved 2D paper patterns.
//!
//! Coordinate convention: a 2D contour `(x, y)` in counter-clockwise order maps onto the horizontal
//! XZ plane as `(x, ±half_thick, -y)`, extruded along `±Y`, so counter-clockwise 2D triangles face
//! `+Y` on the top cap and `-Y` on the bottom cap (matching wgpu's CCW front-face convention).

use crate::mesh::{MeshData, MeshVertex};
use creeer_math::glam::Vec3;
use std::f32::consts::TAU;

pub use crate::extrude_shapes::{
    cam_lobe_contour, grooved_pulley, saw_blade_contour, spur_gear_contour,
};

const BORE_SEGMENTS: usize = 24;

/// Extrudes a closed simple 2D polygon (`outer`) along `Y ∈ [-half_thick, +half_thick]`, with an
/// optional central circular axle bore of radius `hole_radius` (set `<= 0.0` for a solid part).
pub fn extrude_polygon(outer: &[[f32; 2]], hole_radius: f32, half_thick: f32) -> MeshData {
    let mut mesh = MeshData::default();
    if outer.len() < 3 || half_thick <= 0.0 {
        return mesh;
    }
    let mut poly = outer.to_vec();
    if signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    let hole = (hole_radius > 1e-4).then(|| circle_cw(hole_radius, BORE_SEGMENTS));
    let combined = match &hole {
        Some(h) => splice_hole(&poly, h),
        None => poly.clone(),
    };
    let tris = ear_clip(&combined);

    // Top (+Y) and bottom (-Y) flat caps.
    for [a, b, c] in &tris {
        let (pa, pb, pc) = (combined[*a], combined[*b], combined[*c]);
        push_tri(
            &mut mesh,
            [
                to_3d(pa, half_thick),
                to_3d(pb, half_thick),
                to_3d(pc, half_thick),
            ],
            Vec3::Y,
        );
        push_tri(
            &mut mesh,
            [
                to_3d(pa, -half_thick),
                to_3d(pc, -half_thick),
                to_3d(pb, -half_thick),
            ],
            Vec3::NEG_Y,
        );
    }

    // Outer perimeter side walls (flat-shaded per edge so gear/saw teeth read crisply).
    push_side_loop(&mut mesh, &poly, half_thick, false);
    // Inner circular bore wall (smooth inward-facing normals).
    if let Some(h) = &hole {
        push_side_loop(&mut mesh, h, half_thick, true);
    }
    mesh
}

/// Revolves a closed CCW 2D cross-section `(radius >= 0, y)` around `+Y`.
pub fn revolve_profile(profile: &[[f32; 2]], segments: u32) -> MeshData {
    let mut mesh = MeshData::default();
    let n = profile.len();
    if n < 3 || segments < 3 {
        return mesh;
    }
    for e in 0..n {
        let [r0, y0] = profile[e];
        let [r1, y1] = profile[(e + 1) % n];
        let (dr, dy) = (r1 - r0, y1 - y0);
        let elen = dr.hypot(dy);
        if elen < 1e-6 {
            continue;
        }
        // Outward normal in (r, y) is (+dy, -dr) / elen for a CCW loop in (r, y).
        let (nr, ny) = (dy / elen, -dr / elen);
        for s in 0..segments {
            #[allow(clippy::cast_precision_loss)]
            let a0 = TAU * (s as f32) / (segments as f32);
            #[allow(clippy::cast_precision_loss)]
            let a1 = TAU * ((s + 1) as f32) / (segments as f32);
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p00 = Vec3::new(r0 * c0, y0, -r0 * s0);
            let p10 = Vec3::new(r0 * c1, y0, -r0 * s1);
            let p11 = Vec3::new(r1 * c1, y1, -r1 * s1);
            let p01 = Vec3::new(r1 * c0, y1, -r1 * s0);
            let n0 = Vec3::new(nr * c0, ny, -nr * s0).normalize_or(Vec3::Y);
            let n1 = Vec3::new(nr * c1, ny, -nr * s1).normalize_or(Vec3::Y);
            let i00 = push_v(&mut mesh, p00, n0);
            let i10 = push_v(&mut mesh, p10, n1);
            let i11 = push_v(&mut mesh, p11, n1);
            let i01 = push_v(&mut mesh, p01, n0);
            mesh.indices
                .extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
        }
    }
    mesh
}

fn to_3d(p: [f32; 2], y: f32) -> Vec3 {
    Vec3::new(p[0], y, -p[1])
}

fn push_v(mesh: &mut MeshData, p: Vec3, n: Vec3) -> u32 {
    let idx = u32::try_from(mesh.vertices.len()).expect("extruded mesh too large");
    mesh.vertices
        .push(MeshVertex::plain(p.to_array(), n.to_array()));
    idx
}

fn push_tri(mesh: &mut MeshData, pts: [Vec3; 3], n: Vec3) {
    let [a, b, c] = pts.map(|p| push_v(mesh, p, n));
    mesh.indices.extend_from_slice(&[a, b, c]);
}

fn push_side_loop(
    mesh: &mut MeshData,
    loop_pts: &[[f32; 2]],
    half_thick: f32,
    smooth_inward: bool,
) {
    let n = loop_pts.len();
    for i in 0..n {
        let a = loop_pts[i];
        let b = loop_pts[(i + 1) % n];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 1e-6 {
            continue;
        }
        let p0 = to_3d(a, -half_thick);
        let p1 = to_3d(b, -half_thick);
        let p2 = to_3d(b, half_thick);
        let p3 = to_3d(a, half_thick);
        let (n0, n1) = if smooth_inward {
            (
                Vec3::new(-a[0], 0.0, a[1]).normalize_or(Vec3::X),
                Vec3::new(-b[0], 0.0, b[1]).normalize_or(Vec3::X),
            )
        } else {
            let fnrm = Vec3::new(dy / len, 0.0, dx / len);
            (fnrm, fnrm)
        };
        let i0 = push_v(mesh, p0, n0);
        let i1 = push_v(mesh, p1, n1);
        let i2 = push_v(mesh, p2, n1);
        let i3 = push_v(mesh, p3, n0);
        mesh.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
    }
}

fn circle_cw(radius: f32, segs: usize) -> Vec<[f32; 2]> {
    (0..segs)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let a = -TAU * (k as f32) / (segs as f32);
            let (s, c) = a.sin_cos();
            [radius * c, radius * s]
        })
        .collect()
}

fn signed_area(poly: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

/// Connects a CW hole `hole` into a CCW outer polygon `outer` via a mutually visible bridge edge.
fn splice_hole(outer: &[[f32; 2]], hole: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let h_idx = (0..hole.len())
        .max_by(|&a, &b| hole[a][0].total_cmp(&hole[b][0]))
        .unwrap_or(0);
    let m = hole[h_idx];

    // Cast ray +X from m = (mx, my) to find closest outer edge intersection.
    let mut best_x = f32::INFINITY;
    let mut hit_edge = 0usize;
    let n = outer.len();
    for i in 0..n {
        let a = outer[i];
        let b = outer[(i + 1) % n];
        let crosses = (a[1] <= m[1] && b[1] > m[1]) || (b[1] <= m[1] && a[1] > m[1]);
        if !crosses {
            continue;
        }
        let t = (m[1] - a[1]) / (b[1] - a[1]);
        let ix = a[0] + t * (b[0] - a[0]);
        if ix >= m[0] && ix < best_x {
            best_x = ix;
            hit_edge = i;
        }
    }
    let a = outer[hit_edge];
    let b = outer[(hit_edge + 1) % n];
    let mut vis = if a[0] >= b[0] {
        hit_edge
    } else {
        (hit_edge + 1) % n
    };
    let p_cand = outer[vis];
    let intersect_pt = [best_x, m[1]];
    // Check if any outer vertex lies inside triangle (m, intersect_pt, p_cand); pick sharpest angle.
    let (mut best_cos, mut best_dist) = (-2.0_f32, f32::INFINITY);
    for (i, &q) in outer.iter().enumerate() {
        if i == vis
            || approx_eq(q, m)
            || approx_eq(q, p_cand)
            || !point_in_tri(q, m, intersect_pt, p_cand)
        {
            continue;
        }
        let (dx, dy) = (q[0] - m[0], q[1] - m[1]);
        let d = dx.hypot(dy);
        if d > 1e-6 {
            let c = dx / d;
            if c > best_cos + 1e-5 || ((c - best_cos).abs() <= 1e-5 && d < best_dist) {
                best_cos = c;
                best_dist = d;
                vis = i;
            }
        }
    }

    let mut out = Vec::with_capacity(outer.len() + hole.len() + 2);
    out.extend_from_slice(&outer[..=vis]);
    for step in 0..=hole.len() {
        out.push(hole[(h_idx + step) % hole.len()]);
    }
    out.push(outer[vis]);
    out.extend_from_slice(&outer[vis + 1..]);
    out
}

fn ear_clip(poly: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut tris = Vec::with_capacity(poly.len().saturating_sub(2));
    let mut guard = poly.len() * poly.len() + 16;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = idx[(i + m - 1) % m];
            let curr = idx[i];
            let next = idx[(i + 1) % m];
            let (a, b, c) = (poly[prev], poly[curr], poly[next]);
            if cross2(a, b, c) <= 1e-9 {
                continue;
            }
            let blocked = idx.iter().any(|&o| {
                if o == prev || o == curr || o == next {
                    return false;
                }
                let p = poly[o];
                !(approx_eq(p, a) || approx_eq(p, b) || approx_eq(p, c)) && point_in_tri(p, a, b, c)
            });
            if !blocked {
                tris.push([prev, curr, next]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 && cross2(poly[idx[0]], poly[idx[1]], poly[idx[2]]).abs() > 1e-10 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

fn cross2(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn approx_eq(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
}

fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let sign = if cross2(a, b, c) >= 0.0 { 1.0 } else { -1.0 };
    cross2(a, b, p) * sign >= -1e-6
        && cross2(b, c, p) * sign >= -1e-6
        && cross2(c, a, p) * sign >= -1e-6
}

#[cfg(test)]
#[path = "extrude_tests.rs"]
mod tests;

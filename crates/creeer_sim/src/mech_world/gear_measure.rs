//! Measuring a made gear solid (research g3-drafting-jig §3.5/§4 step 8):
//! pitch radius, teeth, bore and inertia read off the solid's own cells in
//! its bore frame — never from a part name or an analytic contour. The
//! drivetrain then runs on the measured numbers through the ordinary mesh
//! rule (ADR-0045 §1.2), so a gear made oversize meshes only at its measured
//! centres. All arithmetic is deterministic `f64` on the exact cell geometry;
//! the same derivation runs identically wherever the solid's cells are held.

use super::gear_link::{GearMeasureError, MeasuredGear};
use crate::solid::SolidBody;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Most radial interference a bore may have on its shaft (m): wood crushes a
/// little on a driven fit; past half a millimetre the bore cannot be got on.
pub const BORE_FIT_TIGHT_MAX_M: f64 = 0.0005;
/// Most clearance a bore may have on its shaft (m): past two millimetres a
/// wooden gear on a wooden shaft wobbles and walks off its key.
pub const BORE_FIT_LOOSE_MAX_M: f64 = 0.002;
/// Centre-distance tolerance (m) for a mesh involving a measured gear. A
/// measured pitch radius is known to about a millimetre (the derivation
/// band), so its mesh datum is tighter than the 35 mm by-eye placement
/// tolerance kit gears keep — that looseness is placement knowledge, and a
/// measurement does not have it.
pub const MEASURED_MESH_TOL_M: f64 = 0.002;

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    // The index is bounded by the slice length by construction (q ∈ [0, 1]).
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let i = ((sorted.len() as f64 - 1.0) * q).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

/// Measures `solid` as a gear in the frame of `axis` (the bore axis in
/// solid-local coordinates, supplied by the mount geometry — the shaft axis
/// turned into the solid's frame — never guessed from the solid's name).
///
/// Bore: the inward-facing side faces (bore walls) fit one circle (algebraic
/// Kasa fit); their vertices must cover the circle and fit it to 1 mm RMS.
/// Outline: cell vertices projected into the bore plane give the radius
/// function R(θ); teeth are its tip lobes above the mid radius, pitch is
/// the mean over lobes of (lobe tip + preceding gap root) / 2. Mass and
/// inertia are `mass_properties()` exact.
pub fn measure_gear(solid: &SolidBody, axis_in: DVec3) -> Result<MeasuredGear, GearMeasureError> {
    let axis = axis_in.normalize_or(DVec3::ZERO);
    if axis == DVec3::ZERO || !axis.is_finite() {
        return Err(GearMeasureError::DegenerateAxis);
    }
    let cells = solid.cells();
    if cells.is_empty() {
        return Err(GearMeasureError::EmptySolid);
    }
    let (mass, centroid, inertia) = solid.mass_properties();
    if !(mass > 0.0 && mass.is_finite()) {
        return Err(GearMeasureError::EmptySolid);
    }
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    // Projected vertex radii from the centroid plane, and the radial extent.
    let mut verts_xy: Vec<(f64, f64, f64)> = Vec::new(); // (x, y, axial)
    for cell in cells.iter() {
        for &p in &cell.vertices {
            let rel = p - centroid;
            verts_xy.push((rel.dot(u), rel.dot(v), rel.dot(axis)));
        }
    }
    let r_of = |x: f64, y: f64| (x * x + y * y).sqrt();
    let mut radii: Vec<f64> = verts_xy.iter().map(|&(x, y, _)| r_of(x, y)).collect();
    radii.sort_by(|a, b| a.total_cmp(b));
    let r_min = percentile(&radii, 0.0);
    let r_max = percentile(&radii, 1.0);
    if !(r_max > 0.0 && r_max.is_finite()) {
        return Err(GearMeasureError::EmptySolid);
    }
    // Bore-wall candidates: vertices of side faces facing the axis, in the
    // innermost band of radii (tooth roots sit far outside it).
    let band = r_min + 0.30 * (r_max - r_min);
    let mut bore_xy: Vec<(f64, f64)> = Vec::new();
    for cell in cells.iter() {
        for face in &cell.faces {
            if face.normal.dot(axis).abs() > 0.5 || face.ring.len() < 3 {
                continue;
            }
            let fc: DVec3 = face
                .ring
                .iter()
                .map(|&i| cell.vertices[i] - centroid)
                .sum::<DVec3>()
                / face.ring.len() as f64;
            let (fx, fy) = (fc.dot(u), fc.dot(v));
            let fr = r_of(fx, fy);
            if fr < 1e-9 {
                continue;
            }
            let inward = -(face.normal.dot(u) * fx + face.normal.dot(v) * fy) / fr;
            if inward <= 0.5 {
                continue;
            }
            for &i in &face.ring {
                let rel = cell.vertices[i] - centroid;
                let (x, y) = (rel.dot(u), rel.dot(v));
                if r_of(x, y) <= band {
                    bore_xy.push((x, y));
                }
            }
        }
    }
    if bore_xy.len() < 6 {
        return Err(GearMeasureError::NoBore);
    }
    // Kasa circle fit: [2x 2y 1]·[cx cy c] = x²+y² in least squares.
    let (mut sxx, mut sxy, mut sxz, mut syy, mut syz, mut skk) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &(x, y) in &bore_xy {
        let k = x * x + y * y;
        sxx += 4.0 * x * x;
        sxy += 4.0 * x * y;
        sxz += 2.0 * x * k;
        syy += 4.0 * y * y;
        syz += 2.0 * y * k;
        skk += k;
    }
    let n = bore_xy.len() as f64;
    let m = [
        [sxx, sxy, 2.0 * bore_xy.iter().map(|&(x, _)| x).sum::<f64>()],
        [sxy, syy, 2.0 * bore_xy.iter().map(|&(_, y)| y).sum::<f64>()],
        [
            2.0 * bore_xy.iter().map(|&(x, _)| x).sum::<f64>(),
            2.0 * bore_xy.iter().map(|&(_, y)| y).sum::<f64>(),
            n,
        ],
    ];
    let rhs = [sxz, syz, skk];
    let det3 = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if !(det3.abs() > 1e-18 && det3.is_finite()) {
        return Err(GearMeasureError::NoBore);
    }
    let solve = |skip: usize| {
        // Cramer replacement determinant for column `skip`.
        let a = [
            [rhs[0], m[0][1], m[0][2]],
            [rhs[1], m[1][1], m[1][2]],
            [rhs[2], m[2][1], m[2][2]],
        ];
        let b = [
            [m[0][0], rhs[0], m[0][2]],
            [m[1][0], rhs[1], m[1][2]],
            [m[2][0], rhs[2], m[2][2]],
        ];
        let c = [
            [m[0][0], m[0][1], rhs[0]],
            [m[1][0], m[1][1], rhs[1]],
            [m[2][0], m[2][1], rhs[2]],
        ];
        let d = |x: &[[f64; 3]; 3]| {
            x[0][0] * (x[1][1] * x[2][2] - x[1][2] * x[2][1])
                - x[0][1] * (x[1][0] * x[2][2] - x[1][2] * x[2][0])
                + x[0][2] * (x[1][0] * x[2][1] - x[1][1] * x[2][0])
        };
        match skip {
            0 => d(&a),
            1 => d(&b),
            _ => d(&c),
        }
    };
    let cx = solve(0) / det3;
    let cy = solve(1) / det3;
    let cc = solve(2) / det3;
    let bore_radius_sq = cc + cx * cx + cy * cy;
    if !(bore_radius_sq > 0.0 && bore_radius_sq.is_finite()) {
        return Err(GearMeasureError::NoBore);
    }
    let bore_radius = bore_radius_sq.sqrt();
    let resid_mean: f64 = bore_xy
        .iter()
        .map(|&(x, y)| {
            let d = r_of(x - cx, y - cy) - bore_radius;
            d * d
        })
        .sum::<f64>()
        / n;
    let residual = resid_mean.sqrt();
    if !(residual <= 0.001 && residual.is_finite()) {
        return Err(GearMeasureError::BoreNotRound {
            residual_m: residual,
        });
    }
    // The bore wall must wrap the shaft: the candidates' angles (deduped)
    // may not gap by more than 0.7 rad anywhere (a 9-sided bore is the
    // loosest honest ring; a partial recess is not a bore).
    let mut angles: Vec<f64> = bore_xy
        .iter()
        .map(|&(x, y)| det::atan2(y - cy, x - cx).rem_euclid(std::f64::consts::TAU))
        .collect();
    angles.sort_by(|a, b| a.total_cmp(b));
    angles.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let max_gap = angles
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(0.0f64, f64::max)
        .max(angles.first().map_or(0.0, |f| {
            angles
                .last()
                .map_or(0.0, |l| std::f64::consts::TAU - (l - f))
        }));
    if angles.len() < 6 || max_gap.total_cmp(&0.7) == std::cmp::Ordering::Greater {
        return Err(GearMeasureError::NoBore);
    }
    // Outline radius function R(θ) about the bore centre, sampled by rays
    // against the cells (360 directions, 1° apart): the projected contour
    // the brief defines teeth from. Rays, not vertices, because rim
    // vertices under a tooth are interior matter, not outline.
    let bore_centre = centroid + u * cx + v * cy;
    const DIRS: usize = 360;
    // Broad phase: each cell's angular sector about the bore centre (from
    // its vertices), so a ray tests only the cells it can hit — a 300-cell
    // gear derives in well under a millisecond instead of 360×300 tests.
    let sectors: Vec<(f64, f64)> = cells
        .iter()
        .map(|cell| {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for &p in &cell.vertices {
                let rel = p - bore_centre;
                let a = det::atan2(rel.dot(v), rel.dot(u)).rem_euclid(std::f64::consts::TAU);
                lo = lo.min(a);
                hi = hi.max(a);
            }
            (lo, hi)
        })
        .collect();
    let mut outline: Vec<f64> = Vec::with_capacity(DIRS);
    for k in 0..DIRS {
        #[allow(clippy::cast_precision_loss)]
        let a = std::f64::consts::TAU * (k as f64) / (DIRS as f64);
        let (s, c) = det::sin_cos(a);
        let dir = u * c + v * s;
        let mut best = 0.0f64;
        for (cell, &(lo, hi)) in cells.iter().zip(&sectors) {
            let inside = if hi - lo > std::f64::consts::PI {
                true
            } else if lo <= hi {
                a >= lo && a <= hi
            } else {
                a >= lo || a <= hi
            };
            if !inside {
                continue;
            }
            let mut t_in = 0.0f64;
            let mut t_out = f64::INFINITY;
            let mut through = true;
            for face in &cell.faces {
                let nd = face.normal.dot(dir);
                let gap = face.offset - face.normal.dot(bore_centre);
                if nd > 1e-12 {
                    t_out = t_out.min(gap / nd);
                } else if nd < -1e-12 {
                    t_in = t_in.max(gap / nd);
                } else if gap < -1e-12 {
                    through = false;
                    break;
                }
            }
            if through && t_out >= t_in && t_out > best && t_out.is_finite() {
                best = t_out;
            }
        }
        outline.push(best);
    }
    let mut ors: Vec<f64> = outline.iter().copied().filter(|&r| r > 0.0).collect();
    if ors.len() < DIRS * 9 / 10 {
        return Err(GearMeasureError::NoTeeth { amplitude_m: 0.0 });
    }
    ors.sort_by(|a, b| a.total_cmp(b));
    let root0 = percentile(&ors, 0.05);
    // 99th percentile, not max: one stray ray must not pose as a tip.
    let tip0 = percentile(&ors, 0.99);
    let amplitude = tip0 - root0;
    if !(amplitude > 0.002 && amplitude > 0.03 * tip0) {
        return Err(GearMeasureError::NoTeeth {
            amplitude_m: amplitude,
        });
    }
    if bore_radius > 0.85 * tip0 {
        return Err(GearMeasureError::BoreTooLarge {
            bore_radius,
            tip_radius: tip0,
        });
    }
    // Tip lobes: runs of the sampled outline above the mid radius, walked
    // circularly from a gap; tip and preceding-gap root per lobe.
    let mid = root0 + 0.5 * amplitude;
    let start = outline
        .iter()
        .position(|&r| r <= mid)
        .ok_or(GearMeasureError::NoTeeth {
            amplitude_m: amplitude,
        })?;
    let mut lobes: Vec<(f64, f64)> = Vec::new(); // (tip, preceding root)
    let mut i = 0usize;
    while i < DIRS {
        // Root is read at the gap's angular centre (the root land between
        // teeth), not the gap minimum: a faceted rim's chord sag at the
        // land's edges is the facet, not the root circle.
        let gap_start = i;
        while i < DIRS && outline[(start + i) % DIRS] <= mid {
            i += 1;
        }
        let gap_root = if i > gap_start {
            outline[(start + (gap_start + i - 1) / 2) % DIRS]
        } else {
            root0
        };
        if i >= DIRS {
            break;
        }
        let mut tip = 0.0f64;
        while i < DIRS && outline[(start + i) % DIRS] > mid {
            tip = tip.max(outline[(start + i) % DIRS]);
            i += 1;
        }
        lobes.push((tip, gap_root));
    }
    if lobes.len() < 3 {
        return Err(GearMeasureError::TooFewTeeth {
            teeth: u16::try_from(lobes.len()).unwrap_or(u16::MAX),
        });
    }
    let teeth = u16::try_from(lobes.len())
        .map_err(|_| GearMeasureError::TooFewTeeth { teeth: u16::MAX })?;
    let pitch_radius: f64 =
        lobes.iter().map(|&(t, r)| 0.5 * (t + r)).sum::<f64>() / lobes.len() as f64;
    let root_radius: f64 = lobes.iter().map(|&(_, r)| r).sum::<f64>() / lobes.len() as f64;
    let tip_radius: f64 = lobes.iter().map(|&(t, _)| t).sum::<f64>() / lobes.len() as f64;
    if !(pitch_radius > 0.0 && pitch_radius.is_finite() && bore_radius > 0.003) {
        return Err(GearMeasureError::NoBore);
    }
    let off = centroid - bore_centre;
    let eccentricity = (off - axis * off.dot(axis)).length();
    let inertia_bore = axis.dot(inertia * axis) + mass * eccentricity * eccentricity;
    let z_hi = verts_xy
        .iter()
        .map(|&(_, _, z)| z)
        .fold(f64::NEG_INFINITY, f64::max);
    let z_lo = verts_xy
        .iter()
        .map(|&(_, _, z)| z)
        .fold(f64::INFINITY, f64::min);
    let thickness = (z_hi - z_lo).max(0.0);
    Ok(MeasuredGear {
        pitch_radius,
        root_radius,
        tip_radius,
        teeth,
        bore_radius,
        bore_axis: axis,
        bore_centre,
        mass,
        inertia_bore,
        eccentricity,
        thickness,
    })
}

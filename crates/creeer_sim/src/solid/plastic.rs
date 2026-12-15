//! Plastic stress-block utilisation of a planar wood section under eccentric compression
//! (`docs/adr/0047-felling-plasticity.md`).
//!
//! A section of any shape (the polygons left where a tool cut a stem, a beam, a log) carries a
//! compressive resultant `weight` (N, along the grain) whose line meets the section at
//! `load_at`. Wood along the grain does not stay elastic to failure: the compression side
//! crushes at its compressive strength while the far side still pulls in tension, so the
//! stress block is two plateaus — `-f_c` where the fibres are squeezed, `+f_t` where they are
//! stretched — separated by a neutral axis. Given the resultant, the neutral axis sits where
//! `f_c·A_c − f_t·A_t = weight`; its moment about the centroid is the section's resisting
//! moment at that axial load, and utilisation is the applied moment over that resistance
//! (`>= 1` the section can no longer carry the load and lets go). This one rule serves a
//! standing tree's hinge, a notched stem in the analytic tree model and any loaded solid
//! section: there is no felling special case.
//!
//! Strengths are the species' real green-wood values from the data files: `compression` is the
//! compressive strength parallel to the grain (about half the tension value; Wood Handbook
//! FPL-GTR-282 Table 5-3a, as carried in `data/materials/engineering.ron`), and `tension` is
//! the bending strength (modulus of rupture), the outer-fibre tensile stress at failure in a
//! bending test. With those two plateaus a solid round section's plastic moment, divided by
//! its elastic section modulus, reproduces the measured bending strength within about 10 %
//! (pinned in `trees::tests_cut`), so the same pair that fits an intact stem also fits the
//! thin hinge strip a back cut leaves.

use creeer_math::glam::DVec2;

/// Neutral-axis bisection iterations: each halves the bracket over the section, so 48 puts it
/// far below any cut's geometry (and is a fixed count, hence deterministic).
const BISECT: usize = 48;

/// A section for [`utilisation`]: its outline polygons (each CCW, in the section's `(u, v)`
/// coordinates), its centroid (m) and its second moments `∫(q − C)(q − C)ᵀ dA` (m⁴: `jxx`,
/// `jyy`, `jxy`).
pub(crate) struct PlasticSection<'a> {
    pub polygons: &'a [Vec<DVec2>],
    pub centroid: DVec2,
    pub jxx: f64,
    pub jyy: f64,
    pub jxy: f64,
}

/// Plastic utilisation (`>= 1` fails) of `section` under compressive `weight` (N) acting at
/// `load_at`, with tensile and compressive strengths along the grain (Pa).
pub(crate) fn utilisation(
    section: &PlasticSection,
    weight: f64,
    load_at: DVec2,
    tension: f64,
    compression: f64,
) -> f64 {
    let PlasticSection {
        polygons,
        centroid,
        jxx,
        jyy,
        jxy,
    } = *section;
    if !weight.is_finite() {
        return f64::INFINITY;
    }
    if weight <= 0.0 {
        // No load, no utilisation — at any section size (M8).
        return 0.0;
    }
    let area: f64 = polygons.iter().map(|p| polygon_area(p).abs()).sum();
    if area <= 1e-12 || !area.is_finite() || polygons.is_empty() {
        return f64::INFINITY;
    }
    let (ft, fc) = (tension.max(1.0), compression.max(1.0));
    let ecc = load_at - centroid;
    // Direction from the centroid toward the compression edge: the elastic stress gradient
    // `J⁻¹·ecc` (the neutral axis lies across it). A centred load has no moment to resist.
    // The determinant test is scale-free — `det / tr(J)^2` is dimensionless
    // (<= 1/4, near 0 only for a degenerate line section) — so a
    // millimetre twig section keeps its bending moment instead of
    // falling back to axial-only stress at an absolute 1e-18 m^8 gate (M8).
    let det = jxx * jyy - jxy * jxy;
    let trace = jxx + jyy;
    let grad = if trace > 0.0 && det > trace * trace * 1e-12 && ecc.length_squared() > 1e-24 {
        DVec2::new(jyy * ecc.x - jxy * ecc.y, jxx * ecc.y - jxy * ecc.x) / det
    } else {
        DVec2::ZERO
    };
    if grad.length_squared() <= 1e-24 {
        return weight / (fc * area);
    }
    let u = grad.normalize();
    // Bracket the neutral axis offset `s` (along `u` from the centroid): at `s = lo` the whole
    // section is in compression, at `s = hi` it is all in tension, and the axial resultant
    // `f_c·A_c − f_t·A_t` falls monotonically between them.
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for poly in polygons {
        for &q in poly {
            let s = (q - centroid).dot(u);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    if !lo.is_finite() || hi <= lo {
        return weight / (fc * area);
    }
    if weight >= fc * area {
        // Even the whole section crushed flat cannot carry the weight alone.
        return weight / (fc * area);
    }
    let shifted: Vec<Vec<DVec2>> = polygons
        .iter()
        .map(|poly| poly.iter().map(|&q| q - centroid).collect())
        .collect();
    let zones = |s: f64| {
        let (mut ac, mut qc, mut at, mut qt) = (0.0, 0.0, 0.0, 0.0);
        for shifted in &shifted {
            // Compression: `u·q >= s`; tension: `u·q <= s`.
            let (a, first) = area_and_first_clipped(shifted, -u, -s);
            ac += a;
            qc += first.dot(u);
            let (a, first) = area_and_first_clipped(shifted, u, s);
            at += a;
            qt += first.dot(u);
        }
        (ac, qc, at, qt)
    };
    let (mut a, mut b) = (lo, hi);
    for _ in 0..BISECT {
        let mid = 0.5 * (a + b);
        let (ac, _, at, _) = zones(mid);
        if fc * ac - ft * at > weight {
            a = mid;
        } else {
            b = mid;
        }
    }
    let (_, qc, _, qt) = zones(0.5 * (a + b));
    let resisting = fc * qc - ft * qt;
    if resisting <= 0.0 || !resisting.is_finite() {
        return f64::INFINITY;
    }
    // Applied moment about the centroid, along the axis the stress block resists.
    weight * ecc.dot(u) / resisting
}

/// Area (m², signed) of a polygon by the shoelace formula.
fn polygon_area(poly: &[DVec2]) -> f64 {
    let mut twice = 0.0;
    for k in 0..poly.len() {
        let a = poly[k];
        let b = poly[(k + 1) % poly.len()];
        twice += a.x * b.y - b.x * a.y;
    }
    0.5 * twice
}

/// Area (m²) and first moment `∫q dA` (m³) of `polygon` clipped to the
/// half-plane `n·q <= d`: the Sutherland–Hodgman emission streamed
/// straight into the shoelace sums (same vertices, same order, same
/// arithmetic — bit-identical to clipping then summing) with no
/// allocation per clip. The bisection clips every polygon twice per
/// zone evaluation (49 evaluations), so materialising each clipped
/// polygon cost more than the arithmetic it fed.
fn area_and_first_clipped(polygon: &[DVec2], n: DVec2, d: f64) -> (f64, DVec2) {
    let (mut area, mut moment) = (0.0, DVec2::ZERO);
    let (mut prev, mut first, mut count) = (DVec2::ZERO, DVec2::ZERO, 0usize);
    let emit = |w: DVec2,
                    area: &mut f64,
                    moment: &mut DVec2,
                    prev: &mut DVec2,
                    first: &mut DVec2,
                    count: &mut usize| {
        if *count == 0 {
            *first = w;
        } else {
            let cross = prev.x * w.y - prev.y * w.x;
            *area += 0.5 * cross;
            *moment += (*prev + w) * (cross / 6.0);
        }
        *prev = w;
        *count += 1;
    };
    let len = polygon.len();
    for k in 0..len {
        let a = polygon[k];
        let b = polygon[(k + 1) % len];
        let (fa, fb) = (a.dot(n) - d, b.dot(n) - d);
        if fa <= 0.0 {
            emit(a, &mut area, &mut moment, &mut prev, &mut first, &mut count);
        }
        if (fa < 0.0) != (fb < 0.0) {
            emit(
                a + (b - a) * (fa / (fa - fb)),
                &mut area,
                &mut moment,
                &mut prev,
                &mut first,
                &mut count,
            );
        }
    }
    if count < 3 {
        return (0.0, DVec2::ZERO);
    }
    let cross = prev.x * first.y - prev.y * first.x;
    area += 0.5 * cross;
    moment += (prev + first) * (cross / 6.0);
    if area < 0.0 {
        (-area, -moment)
    } else {
        (area, moment)
    }
}

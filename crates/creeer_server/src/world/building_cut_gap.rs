//! Where a split part solid parts across its grain (W3-10 review
//! blocker 2): a contact that leaves a part solid in pieces severs
//! its member only where the pieces separate along the grain axis,
//! never where they merely separate side by side along it.

use creeer_math::glam::DVec3;
use creeer_sim::solid::SolidBody;

/// The station (m, local grain axis) at which `comps` of `solid` part
/// across the grain, if they do: a sever plane where the left-hand
/// components end and the right-hand ones begin, with no material
/// crossing it. A split along the grain (a turned blade's cleave, a
/// rip saw) leaves components side by side whose station ranges
/// overlap along the whole member: no such plane exists, and the
/// member is not severed across, however many pieces the contact made.
/// Candidates are the blow's own station and the midpoints of gaps
/// between disjoint component ranges (the latter for an end-grain
/// strike, whose apex stands past the hit along the grain); a
/// candidate holds where no component straddles it (touching at the
/// plane is the wedge apex) or where the slice there is already below
/// `sever_area` (a fragment astride a kerf). Closest to the blow wins.
pub(super) fn crosswise_gap(
    solid: &SolidBody,
    comps: &[SolidBody],
    hit_z: f64,
    sever_area: f64,
) -> Option<f64> {
    if comps.len() < 2 {
        return None;
    }
    let mut spans: Vec<(f64, f64, f64)> = Vec::with_capacity(comps.len());
    for c in comps {
        let (lo, hi) = c.bounds()?;
        spans.push((lo.z, hi.z, c.volume()));
    }
    let mut candidates: Vec<f64> = vec![hit_z];
    for (hi, _, _) in &spans {
        for (lo, _, _) in &spans {
            if hi <= lo {
                candidates.push(0.5 * (hi + lo));
            }
        }
    }
    candidates.sort_by(|a, b| {
        (a - hit_z)
            .abs()
            .total_cmp(&(b - hit_z).abs())
            .then(a.total_cmp(b))
    });
    let touch = 1e-9;
    for gap in candidates.into_iter().take(16) {
        let (mut left, mut right, mut straddles) = (0.0, 0.0, false);
        for (lo, hi, vol) in &spans {
            if *hi <= gap + touch {
                left += vol;
            } else if *lo >= gap - touch {
                right += vol;
            } else {
                straddles = true;
            }
        }
        if left <= 0.0 || right <= 0.0 {
            continue;
        }
        if !straddles {
            return Some(gap);
        }
        let area = solid
            .slice_section(DVec3::new(0.0, 0.0, gap), DVec3::Z)
            .map_or(0.0, |cs| cs.area);
        if area < sever_area {
            return Some(gap);
        }
    }
    None
}

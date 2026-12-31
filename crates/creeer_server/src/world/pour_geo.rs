//! What runs out of a tilted open vessel (G3.2, ADR-0168): where it leaves, how fast and which
//! way. One path for any hollow block piece: the cavity's top face is its rim, the lowest corner
//! of that is the lip, and what stands above the lip runs out through the opening there as over
//! a weir. No item names or activity words: the piece's shape, what is in it and the vertical.

use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};

/// A sharp-edged weir's discharge coefficient (measured 0.58 to 0.62; V-notch, ISO 1438).
const DISCHARGE: f64 = 0.6;
/// So little (m) above the lip is held by its own skin (a metal's stands 2 to 3 mm proud).
const SKIN: f64 = 1e-3;
/// Slices the opening is summed in.
const SLICES: u32 = 12;

/// What runs out of a vessel now.
#[derive(Clone, Copy, Debug)]
pub struct Outflow {
    /// Where it leaves: the middle of the opening at the lowest of the rim (m, world).
    pub lip: DVec3,
    /// How it leaves: level, away from the vessel (m/s).
    pub velocity: DVec3,
    /// How much (m³/s).
    pub m3_s: f64,
    /// How high it stands above the lip (m).
    pub head_m: f64,
}

/// The cavity's world corners (m): `centre` turned by `turn`, half `half`,
/// in the order (x, y, z) each low then high.
pub fn box_corners(centre: DVec3, turn: DQuat, half: DVec3) -> [DVec3; 8] {
    let mut out = [DVec3::ZERO; 8];
    let mut k = 0;
    for sx in [-1.0f64, 1.0] {
        for sy in [-1.0f64, 1.0] {
            for sz in [-1.0f64, 1.0] {
                out[k] = centre + turn * (DVec3::new(sx, sy, sz) * half);
                k += 1;
            }
        }
    }
    out
}

/// The six outward faces of that corner order, as index quads.
const FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [4, 6, 7, 5],
    [0, 4, 5, 1],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 5, 7, 3],
];

/// Volume of the box `corners` below the plane `n.p <= s` (m^3): each face
/// clipped to the plane, capped on it, summed by the divergence form. Exact
/// for one plane cut, deterministic f64.
pub fn volume_below_plane(corners: [DVec3; 8], n: DVec3, s: f64) -> f64 {
    let eps = 1e-12;
    let mut total = 0.0;
    let mut cap: Vec<DVec3> = Vec::new();
    for f in FACES {
        let quad = [corners[f[0]], corners[f[1]], corners[f[2]], corners[f[3]]];
        let mut clipped: Vec<DVec3> = Vec::new();
        for i in 0..4 {
            let p = quad[i];
            let q = quad[(i + 1) % 4];
            let dp = n.dot(p) - s;
            let dq = n.dot(q) - s;
            if dp <= eps {
                clipped.push(p);
                if dp.abs() <= eps {
                    cap.push(p);
                }
            }
            if (dp < -eps && dq > eps) || (dp > eps && dq < -eps) {
                let t = dp / (dp - dq);
                let x = p + (q - p) * t;
                clipped.push(x);
                cap.push(x);
            }
        }
        if clipped.len() >= 3 {
            for i in 1..clipped.len() - 1 {
                total += clipped[0].dot(clipped[i].cross(clipped[i + 1])) / 6.0;
            }
        }
    }
    let mut uniq: Vec<DVec3> = Vec::new();
    for p in cap {
        if !uniq.iter().any(|q| (q - p).length() < 1e-9) {
            uniq.push(p);
        }
    }
    if uniq.len() >= 3 {
        let cen = uniq.iter().fold(DVec3::ZERO, |a, b| a + *b) / uniq.len() as f64;
        let refu = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let u = n.cross(refu).normalize();
        let w = n.cross(u);
        let mut order: Vec<usize> = (0..uniq.len()).collect();
        order.sort_by(|a, b| {
            let pa = uniq[*a] - cen;
            let pb = uniq[*b] - cen;
            det::atan2(pa.dot(w), pa.dot(u))
                .partial_cmp(&det::atan2(pb.dot(w), pb.dot(u)))
                .unwrap()
        });
        let m = order.len();
        for i in 0..m {
            let a = cen;
            let mut b = uniq[order[i]];
            let mut c = uniq[order[(i + 1) % m]];
            if (b - a).cross(c - a).dot(n) < 0.0 {
                std::mem::swap(&mut b, &mut c);
            }
            total += a.dot(b.cross(c)) / 6.0;
        }
    }
    total
}

/// The rim's four corners in ring order: the cavity's top face (piece +y).
pub fn rim_ring(corners: [DVec3; 8]) -> [DVec3; 4] {
    [corners[2], corners[3], corners[7], corners[6]]
}

/// The lowest point of the rim along `up`: first in ring order among ties.
pub fn lowest_rim(rim: [DVec3; 4], up: DVec3) -> DVec3 {
    let mut best = rim[0];
    let mut bh = up.dot(best);
    for p in rim.iter().skip(1) {
        let h = up.dot(*p);
        if h < bh - 1e-15 {
            best = *p;
            bh = h;
        }
    }
    best
}

/// The free surface's plane offset `s` (`n.p <= s` holds the liquid) for
/// `volume` m^3 settled in the cavity: bisection between the lowest and
/// highest corner along `n`, 40 halvings, deterministic.
pub fn free_surface(corners: [DVec3; 8], n: DVec3, volume_m3: f64) -> f64 {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in corners {
        let h = n.dot(c);
        lo = lo.min(h);
        hi = hi.max(h);
    }
    let total = volume_below_plane(corners, n, hi);
    if volume_m3 >= total {
        return hi;
    }
    if volume_m3 <= 0.0 {
        return lo;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if volume_below_plane(corners, n, mid) < volume_m3 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// What runs out of a cavity of these `corners` ([`box_corners`]) holding `liquid_m3` with the
/// vertical `up` and gravity `g` (m/s²); none while it stands below the lip.
pub fn outflow(corners: [DVec3; 8], liquid_m3: f64, up: DVec3, g: f64) -> Option<Outflow> {
    // (About its own middle: from the planet's, 6 400 km off, no volume is left of the rounding.)
    let middle = corners.iter().sum::<DVec3>() / 8.0;
    let corners = corners.map(|c| c - middle);
    let rim = rim_ring(corners);
    let lip = lowest_rim(rim, up);
    let edge = up.dot(lip);
    // (Upright, or empty enough: one volume settles it.)
    if liquid_m3 <= 0.0 || volume_below_plane(corners, up, edge) >= liquid_m3 {
        return None;
    }
    let head = free_surface(corners, up, liquid_m3) - edge;
    if head <= SKIN {
        return None;
    }
    let k = rim.iter().position(|c| *c == lip)?;
    let (one, two) = (rim[(k + 1) % 4], rim[(k + 3) % 4]);
    // How far up an edge of the rim the opening reaches at height `z` above the lip.
    let on = |to: DVec3, z: f64| {
        let rise = up.dot(to - lip);
        lip + (to - lip) * if rise > z { z / rise } else { 1.0 }
    };
    let slice = head / f64::from(SLICES);
    let (mut m3_s, mut leaves) = (0.0, DVec3::ZERO);
    for n in 0..SLICES {
        let z = (f64::from(n) + 0.5) * slice;
        let (a, b) = (on(one, z), on(two, z));
        let wide = (a - b).reject_from(up).length();
        let q = DISCHARGE * wide * (2.0 * g * (head - z)).sqrt() * slice;
        m3_s += q;
        leaves += (a + b) * (0.5 * q);
    }
    if m3_s <= 0.0 {
        return None;
    }
    // (Over a corner it leaves there, over a level edge at the middle of that.)
    let leaves = leaves / m3_s;
    let away = leaves.reject_from(up).normalize_or_zero();
    Some(Outflow {
        lip: middle + leaves,
        velocity: away * DISCHARGE * (2.0 * g * head).sqrt(),
        m3_s,
        head_m: head,
    })
}

#[cfg(test)]
#[path = "pour_geo_tests.rs"]
mod pour_geo_tests;

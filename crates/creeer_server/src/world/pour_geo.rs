//! Tilted-vessel pour geometry (G3.2): where the melt leaves a held hollow
//! vessel, how fast, and where it lands. One generic path for any hollow
//! block piece: the cavity's top face is its rim, the lowest point of that
//! rim is the lip, the melt spills when the liquid's free surface stands
//! above it, and the stream falls freely under gravity from there.
//!
//! No vessel IDs, item names or activity words appear here (LAWS 1, 2, 7):
//! everything follows the piece's geometry (`Form::Block` + `wall`), the
//! pool's own bulk density and the local vertical.

use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};

/// One pour pulse's stream, from the held vessel's lip.
#[derive(Clone, Copy, Debug)]
pub struct PourStream {
    /// Where the melt leaves: the lowest point of the rim (m, world).
    pub lip: DVec3,
    /// Which way it leaves, horizontally outward over the rim (unit).
    pub outward: DVec3,
    /// Its initial direction: over the rim and down (unit).
    pub exit_dir: DVec3,
    /// Its exit speed (m/s): `C_d * sqrt(2 g h)` over the lip.
    pub exit_speed_m_s: f64,
    /// Vertical head of liquid above the lip (m).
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
/// highest corner along `n`, 80 halvings, deterministic.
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
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if volume_below_plane(corners, n, mid) < volume_m3 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// One pour pulse's stream from the held vessel: `centre`/`turn` its pose,
/// `inner` its cavity's edges, `liquid_m3` what molten matter sits in it,
/// `up` the local vertical, `discharge` the lip's C_d, `g` gravity (m/s^2).
/// `None` when the liquid's free surface stands below the lowest rim point:
/// the vessel is not tilted enough to spill.
pub fn pour_stream(
    centre: DVec3,
    turn: DQuat,
    inner: DVec3,
    liquid_m3: f64,
    up: DVec3,
    discharge: f64,
    g: f64,
) -> Option<PourStream> {
    let half = inner * 0.5;
    let corners = box_corners(centre, turn, half);
    let rim = rim_ring(corners);
    let lip = lowest_rim(rim, up);
    let s = free_surface(corners, up, liquid_m3);
    let head = s - up.dot(lip);
    if head <= 0.0 {
        return None;
    }
    let outward = (lip - centre).reject_from(up);
    let outward = if outward.length_squared() < 1e-18 {
        DVec3::X.reject_from(up).normalize()
    } else {
        outward.normalize()
    };
    let exit_dir = (outward * 0.135 - up).normalize();
    Some(PourStream {
        lip,
        outward,
        exit_dir,
        exit_speed_m_s: discharge * (2.0 * g * head).sqrt(),
        head_m: head,
    })
}

#[cfg(test)]
#[path = "pour_geo_tests.rs"]
mod pour_geo_tests;

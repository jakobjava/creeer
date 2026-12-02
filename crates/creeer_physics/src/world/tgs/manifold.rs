//! Contact manifold extraction, bottom-up sorting, warm-start seeding, and force write-back.

use super::contact::{Report, TgsContact};
use super::{TgsBody, WarmEntry, WarmKey, WarmMap};
use crate::world::contact::{Contacts, Law, Side};
use creeer_math::glam::DVec3;

fn warm_key(group: &[usize], a: usize, b: Option<usize>, local_a: DVec3) -> WarmKey {
    let ga = group[a];
    let gb = b.map_or(usize::MAX, |bi| group[bi]);
    #[allow(clippy::cast_possible_truncation)]
    let q = [
        (local_a.x * 100.0).round() as i32,
        (local_a.y * 100.0).round() as i32,
        (local_a.z * 100.0).round() as i32,
    ];
    (ga, gb, q)
}

fn side_parts(side: Side) -> (Option<usize>, DVec3) {
    match side {
        Side::Node { member, local, .. } => (Some(member), local),
        Side::Fixed(p) => (None, p),
    }
}

fn bilinear(corners: &[DVec3; 4], w: [f64; 4]) -> DVec3 {
    corners[0] * w[0] + corners[1] * w[1] + corners[2] * w[2] + corners[3] * w[3]
}

fn st_weights([s, t]: [f64; 2]) -> [f64; 4] {
    [(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t]
}

/// Extracts compact TGS contact manifolds (<= 8 points per face), sorted bottom-up (static first),
/// and seeds each contact's initial impulse from the previous tick's warm-start cache.
pub(super) fn build(
    tb: &[TgsBody],
    contacts: &Contacts,
    group: &[usize],
    warm_in: &WarmMap,
    h: f64,
) -> Vec<TgsContact> {
    let mut out = Vec::with_capacity(contacts.list.len());
    for (ci, c) in contacts.list.iter().enumerate() {
        match c.law {
            Law::Hertz(hertz) => {
                let (Some(a), la) = side_parts(c.a) else {
                    continue;
                };
                let (b, lb) = side_parts(c.b);
                let drill = ((c.radius_a > 0.0 || c.radius_b > 0.0) && hertz.k > 0.0)
                    .then_some((hertz.radius, hertz.k));
                out.push(TgsContact::new(
                    a,
                    b,
                    la,
                    lb,
                    c.normal,
                    c.offset,
                    (c.radius_a, c.radius_b),
                    drill,
                    (c.friction, c.restitution),
                    Report::Single(ci),
                ));
            }
            Law::Patch { patch, vertex } => {
                if vertex != 0 {
                    continue;
                }
                let p = &contacts.patches[patch];
                let first = p.first;
                let base = &contacts.list[first];
                let (Some(a), _) = side_parts(base.a) else {
                    continue;
                };
                let (b, _) = side_parts(base.b);
                let la_corners: [DVec3; 4] =
                    std::array::from_fn(|k| side_parts(contacts.list[first + k].a).1);
                let lb_corners: [DVec3; 4] =
                    std::array::from_fn(|k| side_parts(contacts.list[first + k].b).1);

                if let Some(sampled) = p.sampled.as_deref() {
                    let ba = &tb[a];
                    // Keep the 4 closest-to-corner vertices (full support polygon on narrow faces)
                    // plus up to 4 deepest interior/remaining points across 2x2 quadrants (<= 8).
                    const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                    let mut corner_pick: [Option<(f64, usize)>; 4] = [None; 4];
                    let mut quad_pick: [Option<(f64, usize)>; 4] = [None; 4];
                    for (vi, &uv) in sampled.vertices.iter().enumerate() {
                        let w = st_weights(uv);
                        let la = bilinear(&la_corners, w);
                        let pa = ba.pos + ba.rot * la;
                        let (foot, n) = sampled.feet[vi];
                        let gap = n.dot(pa - foot);
                        if gap > 0.05 {
                            continue;
                        }
                        for (ci, &[cu, cv]) in CORNERS.iter().enumerate() {
                            let d2 = (uv[0] - cu) * (uv[0] - cu) + (uv[1] - cv) * (uv[1] - cv);
                            if d2 <= 0.25 && corner_pick[ci].is_none_or(|(b, _)| d2 < b) {
                                corner_pick[ci] = Some((d2, vi));
                            }
                        }
                        let q = usize::from(uv[0] >= 0.5) + 2 * usize::from(uv[1] >= 0.5);
                        if quad_pick[q].is_none_or(|(g, _)| gap < g) {
                            quad_pick[q] = Some((gap, vi));
                        }
                    }
                    let mut chosen = [usize::MAX; 8];
                    let mut count = 0usize;
                    for entry in corner_pick.into_iter().chain(quad_pick).flatten() {
                        let vi = entry.1;
                        if !chosen[..count].contains(&vi) {
                            chosen[count] = vi;
                            count += 1;
                        }
                    }
                    for &vi in &chosen[..count] {
                        let w = st_weights(sampled.vertices[vi]);
                        let la = bilinear(&la_corners, w);
                        let (foot, n) = sampled.feet[vi];
                        out.push(TgsContact::new(
                            a,
                            None,
                            la,
                            foot,
                            n,
                            0.0,
                            (0.0, 0.0),
                            None,
                            (base.friction, base.restitution),
                            Report::PatchCorner(first),
                        ));
                    }
                } else {
                    let mut pts: Vec<[f64; 4]> = p.triangles.iter().map(|t| t.1[1]).collect();
                    if pts.len() > 8 {
                        #[allow(clippy::cast_precision_loss)]
                        let step = pts.len() as f64 / 8.0;
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        {
                            pts = (0..8).map(|k| pts[(k as f64 * step) as usize]).collect();
                        }
                    }
                    for w in pts {
                        let la = bilinear(&la_corners, w);
                        let lb = bilinear(&lb_corners, w);
                        out.push(TgsContact::new(
                            a,
                            b,
                            la,
                            lb,
                            base.normal,
                            base.offset,
                            (base.radius_a, base.radius_b),
                            None,
                            (base.friction, base.restitution),
                            Report::PatchCorner(first),
                        ));
                    }
                }
            }
        }
    }
    // Stable sort: fixed/ground contacts first (bottom-up stack convergence).
    out.sort_by_key(|c| usize::from(c.b.is_some()));
    if !warm_in.is_empty() {
        for c in &mut out {
            let key = warm_key(group, c.a, c.b, c.local_a);
            if let Some(&(fn_prev, ft_world)) = warm_in.get(&key) {
                c.jn = (fn_prev * h).max(0.0);
                c.jt1 = ft_world.dot(c.t1) * h;
                c.jt2 = ft_world.dot(c.t2) * h;
            }
        }
    }
    out
}

/// Writes solved normal forces back onto `contacts.list` and saves warm-start forces for next tick.
pub(super) fn write_back(
    cm: &[TgsContact],
    contacts: &mut Contacts,
    dt: f64,
    h: f64,
    group: &[usize],
    warm_out: &mut Vec<(WarmKey, WarmEntry)>,
) {
    for c in &mut contacts.list {
        c.set_normal_force(0.0);
    }
    let inv_dt = if dt > 0.0 { 1.0 / dt } else { 0.0 };
    let inv_h = if h > 0.0 { 1.0 / h } else { 0.0 };
    for c in cm {
        if c.jn > 0.0 {
            let key = warm_key(group, c.a, c.b, c.local_a);
            let ft = (c.t1 * c.jt1 + c.t2 * c.jt2) * inv_h;
            warm_out.push((key, (c.jn * inv_h, ft)));
        }
        let f = c.jn_total * inv_dt;
        match c.report {
            Report::Single(i) => {
                let prev = contacts.list[i].normal_force();
                contacts.list[i].set_normal_force(prev + f);
            }
            Report::PatchCorner(first) => {
                let share = 0.25 * f;
                for k in 0..4 {
                    let prev = contacts.list[first + k].normal_force();
                    contacts.list[first + k].set_normal_force(prev + share);
                }
            }
        }
    }
}

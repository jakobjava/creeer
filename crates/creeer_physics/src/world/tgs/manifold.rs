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

/// The ground (surface point and outward normal) under face point `uv`, interpolated over
/// the sampled triangle holding it; none outside every triangle (a rectangle corner past a
/// round face's domain).
fn sampled_at(sampled: &super::super::shape::Sampled, uv: [f64; 2]) -> Option<(DVec3, DVec3)> {
    for tri in &sampled.triangles {
        let [a, b, c] = tri.map(|i| sampled.vertices[i]);
        let (e1, e2, p) = (
            [b[0] - a[0], b[1] - a[1]],
            [c[0] - a[0], c[1] - a[1]],
            [uv[0] - a[0], uv[1] - a[1]],
        );
        let det = e1[0] * e2[1] - e1[1] * e2[0];
        if det.abs() < 1e-24 {
            continue;
        }
        let (u, v) = (
            (p[0] * e2[1] - p[1] * e2[0]) / det,
            (e1[0] * p[1] - e1[1] * p[0]) / det,
        );
        if u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9 {
            let (w0, w1, w2) = (1.0 - u - v, u, v);
            let (fa, fb, fc) = (
                sampled.feet[tri[0]],
                sampled.feet[tri[1]],
                sampled.feet[tri[2]],
            );
            let foot = fa.0 * w0 + fb.0 * w1 + fc.0 * w2;
            let normal = (fa.1 * w0 + fb.1 * w1 + fc.1 * w2).normalize_or(fa.1);
            return Some((foot, normal));
        }
    }
    None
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
                    Some((hertz.k, hertz.radius)),
                    0.0,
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
                    // Fixed material points of the face (its corners and edge midpoints in
                    // (s, t)), the ground under each by barycentric interpolation of the
                    // sampled feet over the triangle holding it; none where no triangle of
                    // the domain holds it (a rectangle corner outside a round face).
                    // Choosing sampled vertices instead — deepest per quadrant, nearest each
                    // corner — jumped points between steps as the body micro-moved: warm
                    // starts missed, friction never accumulated stick, and a pole leaning on
                    // a trunk rolled about its own axis and walked off it (the tree-joints
                    // failures; phantom extrapolated arms outside the face, 35 mm out on a
                    // 25 mm radius, drove it further).
                    const GRID: [[f64; 2]; 8] = [
                        [0.0, 0.0],
                        [1.0, 0.0],
                        [0.0, 1.0],
                        [1.0, 1.0],
                        [0.5, 0.0],
                        [0.0, 0.5],
                        [1.0, 0.5],
                        [0.5, 1.0],
                    ];
                    // Rolling resistance lever only on a long patch (a pole's generator
                    // line on the ground): a face patch already resists tipping by its
                    // pressure shifting within it, and a lever there held plates tilted
                    // and froze flakes mid-rock (strut/making tests, 2026-12-10). On
                    // sampled ground the lever reaches 15 mm: soil compaction ahead of a
                    // rolling log (Bekker's lever amplified by the furrow it ploughs; a
                    // felled trunk creeping 2 mm/s downhill on a 4 mm lever comes to rest
                    // on this, `rest_tests`).
                    let long_edge = (la_corners[1] - la_corners[0]).length();
                    let short_edge = (la_corners[3] - la_corners[0]).length();
                    let aspect = long_edge.max(short_edge) / long_edge.min(short_edge).max(1e-12);
                    let roll_patch = if aspect > 20.0 {
                        (p.area / std::f64::consts::PI).sqrt().min(0.015)
                    } else {
                        0.0
                    };
                    let mut picked: Vec<(DVec3, DVec3, DVec3)> = Vec::new();
                    for uv in GRID {
                        let Some((foot, n)) = sampled_at(sampled, uv) else {
                            continue;
                        };
                        let w = st_weights(uv);
                        let la = bilinear(&la_corners, w);
                        let pa = ba.pos + ba.rot * la;
                        if n.dot(pa - foot) > 0.05 {
                            continue;
                        }
                        picked.push((la, foot, n));
                    }
                    // Plus the deepest sampled vertex in each quadrant (the load point:
                    // a pole swinging in its hole damps at its deepest rim point, which
                    // the fixed grid can miss between corners).
                    let mut deepest: [Option<(f64, usize)>; 4] = [None; 4];
                    for (vi, &uv) in sampled.vertices.iter().enumerate() {
                        let uv = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
                        let la = bilinear(&la_corners, st_weights(uv));
                        let pa = ba.pos + ba.rot * la;
                        let (foot, n) = sampled.feet[vi];
                        let gap = n.dot(pa - foot);
                        if gap > 0.05 {
                            continue;
                        }
                        let q = usize::from(uv[0] >= 0.5) + 2 * usize::from(uv[1] >= 0.5);
                        if deepest[q].is_none_or(|(g, _)| gap < g) {
                            deepest[q] = Some((gap, vi));
                        }
                    }
                    for entry in deepest.into_iter().flatten() {
                        let vi = entry.1;
                        let raw_uv = sampled.vertices[vi];
                        let uv = [raw_uv[0].clamp(0.0, 1.0), raw_uv[1].clamp(0.0, 1.0)];
                        let la = bilinear(&la_corners, st_weights(uv));
                        if picked
                            .iter()
                            .any(|(p, _, _)| (*p - la).length_squared() < 1e-12)
                        {
                            continue;
                        }
                        picked.push((la, sampled.feet[vi].0, sampled.feet[vi].1));
                    }
                    for (la, foot, n) in picked {
                        out.push(TgsContact::new(
                            a,
                            None,
                            la,
                            foot,
                            n,
                            0.0,
                            (0.0, 0.0),
                            None,
                            None,
                            roll_patch,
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
                    // Rolling resistance on a long patch only (a pole's generator line on the
                    // ground, aspect ≫ 1): a face patch already resists tipping by its own
                    // pressure shifting within it, and a lever there held a plate tilted
                    // under its load (strut tests, 2026-12-10).
                    let long_edge = (la_corners[1] - la_corners[0]).length();
                    let short_edge = (la_corners[3] - la_corners[0]).length();
                    let aspect = long_edge.max(short_edge) / long_edge.min(short_edge).max(1e-12);
                    let roll_patch = if aspect > 20.0 {
                        (p.area / std::f64::consts::PI).sqrt().min(0.004)
                    } else {
                        0.0
                    };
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
                            None,
                            roll_patch,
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
        // Several manifold points can fall in one 1 cm bucket: the stored force is
        // the bucket's, shared between them, not seeded in full into each.
        let mut occupancy: std::collections::HashMap<WarmKey, usize> =
            std::collections::HashMap::new();
        for c in &out {
            let key = warm_key(group, c.a, c.b, c.local_a);
            if warm_in.contains_key(&key) {
                *occupancy.entry(key).or_insert(0) += 1;
            }
        }
        for c in &mut out {
            let key = warm_key(group, c.a, c.b, c.local_a);
            if let Some(&(fn_prev, ft_world)) = warm_in.get(&key) {
                #[allow(clippy::cast_precision_loss)]
                let share = 1.0 / occupancy[&key] as f64;
                c.jn = (fn_prev * h * share).max(0.0);
                c.jt1 = ft_world.dot(c.t1) * h * share;
                c.jt2 = ft_world.dot(c.t2) * h * share;
            }
        }
    }
    for c in &mut out {
        c.jn_seed = c.jn;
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
    // Warm forces are summed per bucket: points sharing a key carry one force
    // together (last-point-wins would store whichever happened to be last).
    let mut buckets: std::collections::HashMap<WarmKey, WarmEntry> =
        std::collections::HashMap::new();
    for c in cm {
        if c.jn > 0.0 {
            let key = warm_key(group, c.a, c.b, c.local_a);
            let ft = (c.t1 * c.jt1 + c.t2 * c.jt2) * inv_h;
            let entry = buckets.entry(key).or_insert((0.0, DVec3::ZERO));
            entry.0 += c.jn * inv_h;
            entry.1 += ft;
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
    let mut buckets: Vec<_> = buckets.into_iter().collect();
    buckets.sort_by_key(|&(key, _)| key);
    warm_out.extend(buckets);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Body;
    use crate::world::contact::law::Hertz;
    use crate::world::shape::Shape;
    use std::collections::HashMap;

    /// Two manifold points 3 mm apart fall in one 1 cm warm-start bucket: the stored
    /// force is seeded once between them (not in full into each), and write-back sums
    /// what they carry into one bucket entry (not last-point-wins).
    #[test]
    fn warm_start_force_is_seeded_once_per_key_bucket() {
        let contact = |x: f64| {
            crate::world::contact::Contact::new(
                Side::Node {
                    member: 0,
                    node: 0,
                    local: DVec3::new(x, 0.0, 0.0),
                },
                Side::Fixed(DVec3::ZERO),
                DVec3::Y,
                0.0,
                Law::Hertz(Hertz::new(75.0e9, 1.0)),
                0.5,
            )
        };
        let mut contacts = Contacts::new(
            vec![contact(0.001), contact(0.004)],
            Vec::new(),
            Vec::new(),
            (None, Vec::new()),
        );
        let body = Body::rigid(
            Shape::Box {
                half: DVec3::splat(0.5),
            },
            2.0,
            DVec3::ZERO,
            1.0 / 60.0,
        );
        let tb = vec![TgsBody::from_body(&body)];
        let h = 1.0 / 240.0;
        let mut warm_in: WarmMap = HashMap::new();
        warm_in.insert((0, usize::MAX, [0, 0, 0]), (1000.0, DVec3::ZERO));
        let cm = build(&tb, &contacts, &[0], &warm_in, h);
        assert_eq!(cm.len(), 2);
        let seeded: f64 = cm.iter().map(|c| c.jn).sum();
        assert!(
            (seeded - 1000.0 * h).abs() < 1e-9,
            "seeded {seeded} Ns, the bucket force only once is {}",
            1000.0 * h
        );
        // Write-back: each point carrying 100 N writes one summed 200 N bucket entry.
        let mut cm = cm;
        for c in &mut cm {
            c.jn = 100.0 * h;
        }
        let mut warm_out = Vec::new();
        write_back(&cm, &mut contacts, 1.0 / 60.0, h, &[0], &mut warm_out);
        assert_eq!(warm_out.len(), 1, "one entry per bucket: {warm_out:?}");
        assert!(
            (warm_out[0].1.0 - 200.0).abs() < 1e-9,
            "bucket force {}",
            warm_out[0].1.0
        );
    }
}

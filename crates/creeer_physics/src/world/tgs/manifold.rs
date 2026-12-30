//! Contact manifold extraction, bottom-up sorting, warm-start seeding, and force write-back.

use super::contact::{FLAG_JT_NONZERO, Report, TgsContacts};
use super::{TgsBody, WarmEntry, WarmKey, WarmMap};
use crate::world::contact::{Contacts, Law, Side};
use creeer_math::glam::DVec3;

/// Contacts at one place whose normals are nearer than this (cosine) carry their force together.
///
/// Those of two faces that meet at an edge do not: a wedge sawn off a blank lay in its cut with one
/// edge between two faces that all but faced each other, and each was begun with half of what both
/// had carried. No such pair of forces is in balance, the solver added to the one what lacked, and
/// the next step halved the sum again: a piece of 0.7 N was squeezed with 1.3 MN, till one of the
/// two missed its start and it left at 17 m/s.
const ALIKE: f64 = 0.9;

/// Whether what a contact of normal `was` carried is one of normal `now`'s to begin with. (Saves
/// before version 42 do not tell.)
fn alike(was: DVec3, now: DVec3) -> bool {
    was == DVec3::ZERO || was.dot(now) > ALIKE
}

/// The place of contact point `local_a`: the first face's key there.
fn warm_key(group: &[usize], a: usize, b: Option<usize>, local_a: DVec3) -> WarmKey {
    let ga = group[a];
    let gb = b.map_or(usize::MAX, |bi| group[bi]);
    #[allow(clippy::cast_possible_truncation)]
    let q = [
        (local_a.x * 100.0).round() as i32,
        (local_a.y * 100.0).round() as i32,
        (local_a.z * 100.0).round() as i32,
    ];
    (ga, gb, q, 0)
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
) -> TgsContacts {
    let mut out = TgsContacts::with_capacity(contacts.list.len());
    for (ci, c) in contacts.list.iter().enumerate() {
        match c.law {
            Law::Hertz(hertz) => {
                let (Some(a), la) = side_parts(c.a) else {
                    continue;
                };
                let (b, lb) = side_parts(c.b);
                let drill = ((c.radius_a > 0.0 || c.radius_b > 0.0) && hertz.k > 0.0)
                    .then_some((hertz.radius, hertz.k));
                out.push(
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
                    false,
                    (c.friction, c.restitution),
                    Report::Single(ci),
                );
            }
            Law::Patch { patch, vertex } => {
                if vertex != 0 {
                    continue;
                }
                let p = &contacts.rigid_faces[patch];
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
                    let roll_bed = ba.roll_lever > 0.0;
                    let roll_patch = if aspect > 20.0 {
                        (p.area / std::f64::consts::PI).sqrt().min(0.015)
                    } else {
                        0.0
                    }
                    .max(ba.roll_lever);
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
                        out.push(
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
                            roll_bed,
                            (base.friction, base.restitution),
                            Report::PatchCorner(first),
                        );
                    }
                } else {
                    let mut pts = [[0.0; 4]; 8];
                    let count = if p.triangles.len() > 8 {
                        #[allow(clippy::cast_precision_loss)]
                        let step = p.triangles.len() as f64 / 8.0;
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        for (k, slot) in pts.iter_mut().enumerate() {
                            *slot = p.triangles[(k as f64 * step) as usize].1[1];
                        }
                        8
                    } else {
                        for (slot, t) in pts.iter_mut().zip(&p.triangles) {
                            *slot = t.1[1];
                        }
                        p.triangles.len()
                    };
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
                    for &w in &pts[..count] {
                        let la = bilinear(&la_corners, w);
                        let lb = bilinear(&lb_corners, w);
                        out.push(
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
                            false,
                            (base.friction, base.restitution),
                            Report::PatchCorner(first),
                        );
                    }
                }
            }
        }
    }
    // Stable sort: fixed/ground contacts first (bottom-up stack convergence).
    out.sort_fixed_first();
    if !warm_in.is_empty() {
        // Several manifold points can fall in one 1 cm bucket: the stored force is
        // the bucket's, shared between them, not seeded in full into each.
        let mut occupancy: std::collections::HashMap<WarmKey, usize> =
            std::collections::HashMap::new();
        let mut keys: Vec<Option<WarmKey>> = Vec::with_capacity(out.len());
        for (n, c) in out.normal.iter().zip(&out.cold) {
            let mut key = warm_key(group, n.a as usize, n.body_b(), c.local_a);
            let carried = loop {
                match warm_in.get(&key) {
                    Some(was) if alike(was.2, n.normal) => break Some(key),
                    Some(_) => key.3 += 1,
                    None => break None,
                }
            };
            if let Some(key) = carried {
                *occupancy.entry(key).or_insert(0) += 1;
            }
            keys.push(carried);
        }
        for ((n, f), key) in out.normal.iter_mut().zip(&mut out.friction).zip(keys) {
            if let Some(key) = key
                && let Some(&(fn_prev, ft_world, _)) = warm_in.get(&key)
            {
                #[allow(clippy::cast_precision_loss)]
                let share = 1.0 / occupancy[&key] as f64;
                n.jn = (fn_prev * h * share).max(0.0);
                f.jt1 = ft_world.dot(f.t1) * h * share;
                f.jt2 = ft_world.dot(f.t2) * h * share;
                if f.jt1 != 0.0 || f.jt2 != 0.0 {
                    n.flags |= FLAG_JT_NONZERO;
                }
            }
        }
    }
    for (n, c) in out.normal.iter().zip(&mut out.cold) {
        c.jn_seed = n.jn;
    }
    out
}

/// Writes solved normal forces back onto `contacts.list` and saves warm-start forces for next tick.
pub(super) fn write_back(
    cm: &TgsContacts,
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
    for ((n, f_data), c) in cm.normal.iter().zip(&cm.friction).zip(&cm.cold) {
        if n.jn > 0.0 {
            let mut key = warm_key(group, n.a as usize, n.body_b(), c.local_a);
            while (buckets.get(&key)).is_some_and(|was| !alike(was.2, n.normal)) {
                key.3 += 1;
            }
            let ft = (f_data.t1 * f_data.jt1 + f_data.t2 * f_data.jt2) * inv_h;
            let entry = buckets.entry(key).or_insert((0.0, DVec3::ZERO, n.normal));
            entry.0 += n.jn * inv_h;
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
mod tests;

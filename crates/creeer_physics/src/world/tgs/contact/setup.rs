//! Substep setup, sorting, warm-start, and split-impulse position projection for
//! [`TgsContacts`] (split from `contact.rs` for the file-length gate).

use super::super::{
    MAX_POS_CORR, POS_FACTOR, POS_SLOP, RESTITUTION_THRESHOLD, TgsBody, point_inv_mass_mat,
};
use super::{
    FLAG_EXTRA_FRICTION, FLAG_JT_NONZERO, NO_BODY, SLIP_HEAT_MIN, TgsCold, TgsContacts, TgsNormal,
};
use creeer_math::det::cbrt;
use creeer_math::glam::DVec3;

impl TgsContacts {
    /// Reorder all three parallel arrays so fixed/ground contacts come first (stable).
    pub fn sort_fixed_first(&mut self) {
        let len = self.normal.len();
        let mut order: Vec<usize> = (0..len).collect();
        order.sort_by_key(|&i| usize::from(self.normal[i].b != NO_BODY));
        if order.iter().enumerate().all(|(i, &j)| i == j) {
            return;
        }
        let mut placed = vec![false; len];
        for start in 0..len {
            if placed[start] || order[start] == start {
                continue;
            }
            let mut cur = start;
            while !placed[order[cur]] {
                let next = order[cur];
                self.normal.swap(cur, next);
                self.friction.swap(cur, next);
                self.cold.swap(cur, next);
                placed[cur] = true;
                cur = next;
                if order[cur] == start {
                    placed[cur] = true;
                    break;
                }
            }
        }
    }

    pub fn geometry(n: &TgsNormal, c: &TgsCold, tb: &[TgsBody]) -> (DVec3, DVec3, f64) {
        let ba = &tb[n.a as usize];
        let ra = ba.rot * c.local_a;
        let pa = ba.pos + ra;
        let (pb, rb) = match n.body_b() {
            Some(b) => {
                let bb = &tb[b];
                let rb = bb.rot * c.local_b;
                (bb.pos + rb, rb)
            }
            None => (c.local_b, DVec3::ZERO),
        };
        let gap = n.normal.dot(pa - pb) - c.offset;
        let arm_a = ra - n.normal * c.radius_a;
        let arm_b = rb + n.normal * c.radius_b;
        (arm_a, arm_b, gap)
    }

    pub fn prepare_substep(&mut self, i: usize, tb: &[TgsBody], h: f64, last_substep: bool) {
        let n = &mut self.normal[i];
        let f = &mut self.friction[i];
        let c = &mut self.cold[i];
        let (arm_a, arm_b, gap) = Self::geometry(n, c, tb);
        n.arm_a = arm_a;
        n.arm_b = arm_b;
        let a = n.a as usize;
        let b = n.body_b();
        let mut k_mat = point_inv_mass_mat(&tb[a], arm_a);
        if let Some(bi) = b {
            k_mat += point_inv_mass_mat(&tb[bi], arm_b);
        }
        let kn_inv = n.normal.dot(k_mat * n.normal);
        n.kn = if kn_inv > 1e-18 { 1.0 / kn_inv } else { 0.0 };
        let k11 = f.t1.dot(k_mat * f.t1);
        let k12 = f.t1.dot(k_mat * f.t2);
        let k22 = f.t2.dot(k_mat * f.t2);
        let det = k11 * k22 - k12 * k12;
        f.kt_inv = if det > 1e-24 {
            [k22 / det, -k12 / det, k11 / det]
        } else {
            [0.0; 3]
        };
        if c.drill_hertz.is_some() {
            let ka = n.normal.dot(tb[a].inv_inertia_world * n.normal);
            let kb = b.map_or(0.0, |bi| n.normal.dot(tb[bi].inv_inertia_world * n.normal));
            c.k_twist = if ka + kb > 1e-18 {
                1.0 / (ka + kb)
            } else {
                0.0
            };
        }
        c.roll_e = match c.roll_hertz {
            Some((k, r)) if k > 0.0 && r > 0.0 => {
                let force = (n.jn / h).max(0.0);
                let ar = cbrt(force * r * r.sqrt() / k).min(0.002);
                (ar * ar / r).min(0.004)
            }
            _ => c.roll_patch,
        };
        if c.roll_e > 0.0 {
            for (j, u) in [f.t1, f.t2].into_iter().enumerate() {
                let ka = u.dot(tb[a].inv_inertia_world * u);
                let kb = b.map_or(0.0, |bi| u.dot(tb[bi].inv_inertia_world * u));
                c.k_roll[j] = if ka + kb > 1e-18 {
                    1.0 / (ka + kb)
                } else {
                    0.0
                };
            }
        }
        if c.drill_hertz.is_some() || c.roll_e > 0.0 {
            n.flags |= FLAG_EXTRA_FRICTION;
        } else {
            n.flags &= !FLAG_EXTRA_FRICTION;
        }

        let va = tb[a].point_vel(arm_a);
        let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(arm_b));
        let vn = n.normal.dot(va - vb);
        let mut bounce = 0.0;
        if vn >= 0.0 {
            c.pending_bounce = 0.0;
        }
        if !c.bounced && c.restitution > 0.0 {
            if c.pending_bounce > 0.0 && gap <= 2e-3 && vn < 0.0 {
                c.bounced = true;
                bounce = c.restitution * c.pending_bounce;
                c.pending_bounce = 0.0;
            } else if gap <= 1e-3 && vn < -RESTITUTION_THRESHOLD {
                c.bounced = true;
                bounce = -c.restitution * vn;
            } else if gap > 1e-3 && gap + vn * h <= 0.0 && vn < -RESTITUTION_THRESHOLD {
                if last_substep {
                    c.bounced = true;
                    bounce = -c.restitution * vn;
                } else {
                    c.pending_bounce = -vn;
                }
            }
        }
        n.vel_bias = if bounce > 0.0 {
            bounce
        } else if gap > 0.0 {
            -gap / h
        } else {
            0.0
        };
        if gap > 1e-3 || bounce > 0.0 {
            n.jn = 0.0;
            f.jt1 = 0.0;
            f.jt2 = 0.0;
            n.flags &= !FLAG_JT_NONZERO;
            c.j_twist = 0.0;
            c.j_roll = [0.0, 0.0];
            c.jn_seed = 0.0;
        }
    }

    pub fn apply_warm_start(&mut self, i: usize, tb: &mut [TgsBody]) {
        let n = &self.normal[i];
        let f = &mut self.friction[i];
        let c = &self.cold[i];
        let a = n.a as usize;
        let b = n.body_b();
        if n.jn > 0.0 {
            let imp = n.normal * n.jn + f.t1 * f.jt1 + f.t2 * f.jt2;
            let ft = f.t1 * f.jt1 + f.t2 * f.jt2;
            let va = tb[a].point_vel(n.arm_a);
            let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(n.arm_b));
            let vrel = va - vb;
            if (vrel - n.normal * n.normal.dot(vrel)).length() > SLIP_HEAT_MIN {
                let q = (-ft.dot(vrel)).max(0.0);
                debug_assert!(q.is_finite(), "warm-start friction work not finite: {q}");
                f.friction_work_j += q;
            }
            tb[a].apply_impulse(imp, n.arm_a);
            if let Some(bi) = b {
                tb[bi].apply_impulse(-imp, n.arm_b);
            }
        }
        if c.j_twist != 0.0 {
            let ang = n.normal * c.j_twist;
            tb[a].apply_ang_impulse(ang);
            if let Some(bi) = b {
                tb[bi].apply_ang_impulse(-ang);
            }
        }
    }

    #[inline]
    pub fn solve_pos(n: &TgsNormal, c: &TgsCold, tb: &mut [TgsBody]) {
        let (arm_a, arm_b, gap) = Self::geometry(n, c, tb);
        if gap >= -POS_SLOP {
            return;
        }
        let corr = ((-gap - POS_SLOP) * POS_FACTOR).min(MAX_POS_CORR);
        let a = n.a as usize;
        let b = n.body_b();
        let ka = tb[a].inv_mass_along(arm_a, n.normal);
        let kb = b.map_or(0.0, |bi| tb[bi].inv_mass_along(arm_b, n.normal));
        let sum = ka + kb;
        if sum <= 1e-18 {
            return;
        }
        let imp = n.normal * (corr / sum);
        tb[a].apply_pos_impulse(imp, arm_a);
        if let Some(bi) = b {
            tb[bi].apply_pos_impulse(-imp, arm_b);
        }
    }
}

//! Single contact constraint solving for [`super`] (normal, coupled 2D Coulomb friction,
//! Lubkin drilling twist friction, two-stage restitution, and split-impulse position projection).

use super::{
    MAX_POS_CORR, POS_FACTOR, POS_SLOP, RESTITUTION_THRESHOLD, TgsBody, point_inv_mass_mat,
};
use creeer_math::det::cbrt;
use creeer_math::glam::DVec3;

/// Where a solved manifold point writes its normal force back into `Contacts::list`.
#[derive(Clone, Copy)]
pub(super) enum Report {
    Single(usize),
    PatchCorner(usize),
}

/// One point of a TGS contact manifold.
pub(super) struct TgsContact {
    pub a: usize,
    pub b: Option<usize>,
    pub local_a: DVec3,
    pub local_b: DVec3,
    pub normal: DVec3,
    pub t1: DVec3,
    pub t2: DVec3,
    pub offset: f64,
    pub radius_a: f64,
    pub radius_b: f64,
    /// Hertz `(radius, k)` for Lubkin drilling friction on spinning spheres, if active.
    drill_hertz: Option<(f64, f64)>,
    /// Rolling resistance: Hertz `(k, R)` or patch lever, this substep's lever, warm seed, impulses/inertias about `t1`/`t2`.
    roll_hertz: Option<(f64, f64)>,
    roll_patch: f64,
    roll_e: f64,
    pub(super) jn_seed: f64,
    j_roll: [f64; 2],
    k_roll: [f64; 2],
    pub friction: f64,
    pub restitution: f64,
    bounced: bool,
    /// Closing speed saved when a speculative contact hits during a substep, for exact bounce on touch.
    pub(super) pending_bounce: f64,
    pub jn: f64,
    pub jt1: f64,
    pub jt2: f64,
    pub j_twist: f64,
    pub jn_total: f64,
    pub(super) vel_bias: f64,
    arm_a: DVec3,
    arm_b: DVec3,
    kn: f64,
    /// Inverse of the 2x2 coupled tangent effective-mass matrix `[k11, k12, k22]`.
    kt_inv: [f64; 3],
    k_twist: f64,
    pub report: Report,
}

impl TgsContact {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        a: usize,
        b: Option<usize>,
        local_a: DVec3,
        local_b: DVec3,
        normal: DVec3,
        offset: f64,
        (radius_a, radius_b): (f64, f64),
        drill_hertz: Option<(f64, f64)>,
        roll_hertz: Option<(f64, f64)>,
        roll_patch: f64,
        (friction, restitution): (f64, f64),
        report: Report,
    ) -> Self {
        let (t1, t2) = normal.any_orthonormal_pair();
        Self {
            a,
            b,
            local_a,
            local_b,
            normal,
            t1,
            t2,
            offset,
            radius_a,
            radius_b,
            drill_hertz,
            roll_hertz,
            roll_patch,
            roll_e: 0.0,
            jn_seed: 0.0,
            j_roll: [0.0, 0.0],
            k_roll: [0.0, 0.0],
            friction,
            restitution,
            bounced: false,
            pending_bounce: 0.0,
            jn: 0.0,
            jt1: 0.0,
            jt2: 0.0,
            j_twist: 0.0,
            jn_total: 0.0,
            vel_bias: 0.0,
            arm_a: DVec3::ZERO,
            arm_b: DVec3::ZERO,
            kn: 0.0,
            kt_inv: [0.0; 3],
            k_twist: 0.0,
            report,
        }
    }

    pub fn geometry(&self, tb: &[TgsBody]) -> (DVec3, DVec3, f64) {
        let ba = &tb[self.a];
        let ra = ba.rot * self.local_a;
        let pa = ba.pos + ra;
        let (pb, rb) = match self.b {
            Some(b) => {
                let bb = &tb[b];
                let rb = bb.rot * self.local_b;
                (bb.pos + rb, rb)
            }
            None => (self.local_b, DVec3::ZERO),
        };
        let gap = self.normal.dot(pa - pb) - self.offset;
        let arm_a = ra - self.normal * self.radius_a;
        let arm_b = rb + self.normal * self.radius_b;
        (arm_a, arm_b, gap)
    }

    pub fn prepare_substep(&mut self, tb: &[TgsBody], h: f64, last_substep: bool) {
        let (arm_a, arm_b, gap) = self.geometry(tb);
        self.arm_a = arm_a;
        self.arm_b = arm_b;
        let mut k_mat = point_inv_mass_mat(&tb[self.a], arm_a);
        if let Some(b) = self.b {
            k_mat += point_inv_mass_mat(&tb[b], arm_b);
        }
        let kn_inv = self.normal.dot(k_mat * self.normal);
        self.kn = if kn_inv > 1e-18 { 1.0 / kn_inv } else { 0.0 };
        let k11 = self.t1.dot(k_mat * self.t1);
        let k12 = self.t1.dot(k_mat * self.t2);
        let k22 = self.t2.dot(k_mat * self.t2);
        let det = k11 * k22 - k12 * k12;
        self.kt_inv = if det > 1e-24 {
            [k22 / det, -k12 / det, k11 / det]
        } else {
            [0.0; 3]
        };
        if self.drill_hertz.is_some() {
            let ka = self.normal.dot(tb[self.a].inv_inertia_world * self.normal);
            let kb = self.b.map_or(0.0, |b| {
                self.normal.dot(tb[b].inv_inertia_world * self.normal)
            });
            self.k_twist = if ka + kb > 1e-18 {
                1.0 / (ka + kb)
            } else {
                0.0
            };
        }
        // Rolling lever: elastic a²/R (Tabor) of the Hertz patch at the warm force —
        // micrometres on hard ground, millimetres on soil patches (Bekker, per patch).
        self.roll_e = match self.roll_hertz {
            Some((k, r)) if k > 0.0 && r > 0.0 => {
                let f = (self.jn / h).max(0.0);
                let a = cbrt(f * r * r.sqrt() / k).min(0.002);
                (a * a / r).min(0.004)
            }
            _ => self.roll_patch,
        };
        for (j, u) in [self.t1, self.t2].into_iter().enumerate() {
            let ka = u.dot(tb[self.a].inv_inertia_world * u);
            let kb = self.b.map_or(0.0, |b| u.dot(tb[b].inv_inertia_world * u));
            self.k_roll[j] = if ka + kb > 1e-18 {
                1.0 / (ka + kb)
            } else {
                0.0
            };
        }

        // Exact two-stage impact restitution from CLEAN pre-warm-start velocities.
        let va = tb[self.a].point_vel(arm_a);
        let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(arm_b));
        let vrel = va - vb;
        let vn = self.normal.dot(vrel);
        let mut bounce = 0.0;
        // A pending bounce is a closing speed saved for a predicted touch: if another
        // contact has stopped or turned the body since, there is nothing to bounce with.
        if vn >= 0.0 {
            self.pending_bounce = 0.0;
        }
        if !self.bounced && self.restitution > 0.0 {
            if self.pending_bounce > 0.0 && gap <= 2e-3 && vn < 0.0 {
                self.bounced = true;
                bounce = self.restitution * self.pending_bounce;
                self.pending_bounce = 0.0;
            } else if gap <= 1e-3 && vn < -RESTITUTION_THRESHOLD {
                self.bounced = true;
                bounce = -self.restitution * vn;
            } else if gap > 1e-3 && gap + vn * h <= 0.0 && vn < -RESTITUTION_THRESHOLD {
                if last_substep {
                    self.bounced = true;
                    bounce = -self.restitution * vn;
                } else {
                    self.pending_bounce = -vn;
                }
            }
        }
        self.vel_bias = if bounce > 0.0 {
            bounce
        } else if gap > 0.0 {
            -gap / h
        } else {
            0.0
        };

        // Zero warm-start on separated or newly bouncing contacts.
        let _ = (vrel, vn);

        if gap > 1e-3 || bounce > 0.0 {
            self.jn = 0.0;
            self.jt1 = 0.0;
            self.jt2 = 0.0;
            self.j_twist = 0.0;
            self.j_roll = [0.0, 0.0];
            self.jn_seed = 0.0;
        }
    }

    pub fn apply_warm_start(&self, tb: &mut [TgsBody]) {
        if self.jn > 0.0 {
            let imp = self.normal * self.jn + self.t1 * self.jt1 + self.t2 * self.jt2;
            tb[self.a].apply_impulse(imp, self.arm_a);
            if let Some(b) = self.b {
                tb[b].apply_impulse(-imp, self.arm_b);
            }
        }
        if self.j_twist != 0.0 {
            let ang = self.normal * self.j_twist;
            tb[self.a].apply_ang_impulse(ang);
            if let Some(b) = self.b {
                tb[b].apply_ang_impulse(-ang);
            }
        }
    }

    pub fn solve_normal(&mut self, tb: &mut [TgsBody]) {
        if self.kn <= 0.0 {
            return;
        }
        let va = tb[self.a].point_vel(self.arm_a);
        let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(self.arm_b));
        let vn = self.normal.dot(va - vb);
        let djn = self.kn * (self.vel_bias - vn);
        let old_jn = self.jn;
        self.jn = (old_jn + djn).max(0.0);
        let applied_n = self.jn - old_jn;
        if applied_n != 0.0 {
            let imp = self.normal * applied_n;
            tb[self.a].apply_impulse(imp, self.arm_a);
            if let Some(b) = self.b {
                tb[b].apply_impulse(-imp, self.arm_b);
            }
        }
        // Release any warm-started friction immediately if the contact separated.
        if self.jn == 0.0 && (self.jt1 != 0.0 || self.jt2 != 0.0) {
            let undo = -(self.t1 * self.jt1 + self.t2 * self.jt2);
            self.jt1 = 0.0;
            self.jt2 = 0.0;
            tb[self.a].apply_impulse(undo, self.arm_a);
            if let Some(b) = self.b {
                tb[b].apply_impulse(-undo, self.arm_b);
            }
        }
    }

    pub fn solve_friction(&mut self, tb: &mut [TgsBody], h: f64) {
        if self.friction <= 0.0 || self.jn <= 0.0 {
            return;
        }
        let va = tb[self.a].point_vel(self.arm_a);
        let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(self.arm_b));
        let vrel = va - vb;
        let r1 = -self.t1.dot(vrel);
        let r2 = -self.t2.dot(vrel);
        let max_f = self.friction * self.jn;
        let (old1, old2) = (self.jt1, self.jt2);
        let [i11, i12, i22] = self.kt_inv;
        let mut n1 = old1 + i11 * r1 + i12 * r2;
        let mut n2 = old2 + i12 * r1 + i22 * r2;
        let len2 = n1 * n1 + n2 * n2;
        if len2 > max_f * max_f {
            // Kinetic Coulomb friction opposes the actual sliding direction exactly,
            // capped so a single friction step never overshoots v_t = 0 or injects energy.
            let vt = vrel - self.normal * self.normal.dot(vrel);
            let vt_len = vt.length();
            if vt_len > 0.02 {
                let dir = -vt / vt_len;
                let k_dir = tb[self.a].inv_mass_along(self.arm_a, dir)
                    + self
                        .b
                        .map_or(0.0, |b| tb[b].inv_mass_along(self.arm_b, dir));
                let old_along = old1 * dir.dot(self.t1) + old2 * dir.dot(self.t2);
                let stop_cap = if k_dir > 1e-18 {
                    (old_along + vt_len / k_dir).max(0.0)
                } else {
                    max_f
                };
                let mag = max_f.min(stop_cap);
                n1 = mag * dir.dot(self.t1);
                n2 = mag * dir.dot(self.t2);
            } else {
                let scale = max_f / len2.sqrt();
                n1 *= scale;
                n2 *= scale;
            }
        }
        self.jt1 = n1;
        self.jt2 = n2;
        let imp = self.t1 * (n1 - old1) + self.t2 * (n2 - old2);
        if imp.length_squared() > 0.0 {
            tb[self.a].apply_impulse(imp, self.arm_a);
            if let Some(b) = self.b {
                tb[b].apply_impulse(-imp, self.arm_b);
            }
        }

        // Lubkin drilling friction for spheres spinning about the contact normal.
        if let Some((r_eff, k_hertz)) = self.drill_hertz
            && self.k_twist > 0.0
        {
            let fn_now = self.jn / h;
            let lever = 3.0 * std::f64::consts::PI / 16.0 * r_eff.sqrt() * cbrt(fn_now / k_hertz);
            let max_t = self.friction * lever * self.jn;
            let wa = tb[self.a].ang;
            let wb = self.b.map_or(DVec3::ZERO, |b| tb[b].ang);
            let wn = self.normal.dot(wa - wb);
            let old_t = self.j_twist;
            let next_t = (old_t - self.k_twist * wn).clamp(-max_t, max_t);
            let dt_imp = next_t - old_t;
            self.j_twist = next_t;
            if dt_imp != 0.0 {
                let ang = self.normal * dt_imp;
                tb[self.a].apply_ang_impulse(ang);
                if let Some(b) = self.b {
                    tb[b].apply_ang_impulse(-ang);
                }
            }
        }

        // Rolling resistance: torque about each tangent axis, capped at the lever times
        // the resting-scale normal impulse (twice the warm seed), only while rolling
        // near-stick (a point contact: slip < 0.3 m/s and spin < 0.5 rad/s, a rolling
        // pole's inception, not a turning blade's; a patch: slip < 0.1 m/s, as a log
        // settles): sliding already dissipates by friction.
        let slip = (vrel - self.normal * self.normal.dot(vrel)).length();
        let wrel = tb[self.a].ang - self.b.map_or(DVec3::ZERO, |b| tb[b].ang);
        let spin = (wrel - self.normal * self.normal.dot(wrel)).length();
        let slip_ok = if self.roll_hertz.is_some() {
            slip < 0.3 && spin < 0.5
        } else {
            slip < 0.1
        };
        if self.roll_e > 0.0 && self.jn > 0.0 && slip_ok {
            let cap = self.roll_e * self.jn.min(2.0 * self.jn_seed + 1e-9);
            for (j, u) in [self.t1, self.t2].into_iter().enumerate() {
                let k = self.k_roll[j];
                if k <= 0.0 {
                    continue;
                }
                let old = self.j_roll[j];
                let next = (old - k * wrel.dot(u)).clamp(-cap, cap);
                self.j_roll[j] = next;
                let d = next - old;
                if d != 0.0 {
                    let ang = u * d;
                    tb[self.a].apply_ang_impulse(ang);
                    if let Some(b) = self.b {
                        tb[b].apply_ang_impulse(-ang);
                    }
                }
            }
        }
    }

    /// Clamps the friction impulse to the cap of the current normal impulse, applying
    /// the difference: the final normal pass may have lowered `jn` under friction
    /// solved against the old one, which would leave it over its Coulomb cap.
    pub fn clamp_friction(&mut self, tb: &mut [TgsBody]) {
        if self.friction <= 0.0 {
            return;
        }
        let max_f = self.friction * self.jn;
        let len2 = self.jt1 * self.jt1 + self.jt2 * self.jt2;
        if len2 <= max_f * max_f || len2 == 0.0 {
            return;
        }
        let scale = max_f / len2.sqrt();
        let (old1, old2) = (self.jt1, self.jt2);
        self.jt1 *= scale;
        self.jt2 *= scale;
        let imp = self.t1 * (self.jt1 - old1) + self.t2 * (self.jt2 - old2);
        tb[self.a].apply_impulse(imp, self.arm_a);
        if let Some(b) = self.b {
            tb[b].apply_impulse(-imp, self.arm_b);
        }
    }

    pub fn solve_pos(&self, tb: &mut [TgsBody]) {
        let (arm_a, arm_b, gap) = self.geometry(tb);
        if gap >= -POS_SLOP {
            return;
        }
        let corr = ((-gap - POS_SLOP) * POS_FACTOR).min(MAX_POS_CORR);
        let ka = tb[self.a].inv_mass_along(arm_a, self.normal);
        let kb = self
            .b
            .map_or(0.0, |b| tb[b].inv_mass_along(arm_b, self.normal));
        let sum = ka + kb;
        if sum <= 1e-18 {
            return;
        }
        let imp = self.normal * (corr / sum);
        tb[self.a].apply_pos_impulse(imp, arm_a);
        if let Some(b) = self.b {
            tb[b].apply_pos_impulse(-imp, arm_b);
        }
    }
}

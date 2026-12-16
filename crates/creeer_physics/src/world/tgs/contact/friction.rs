//! Friction and rolling/drilled twist solving for TgsContact (split from contact.rs
//! for the file-length gate).

use super::super::TgsBody;
use super::{SLIP_HEAT_MIN, TgsContact};
use creeer_math::det::cbrt;
use creeer_math::glam::DVec3;

impl TgsContact {
    pub fn solve_friction(&mut self, tb: &mut [TgsBody], h: f64) {
        if self.friction <= 0.0 || self.jn <= 0.0 {
            return;
        }
        let va = tb[self.a].point_vel(self.arm_a);
        let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(self.arm_b));
        let vrel = va - vb;
        let vt_slip = (vrel - self.normal * self.normal.dot(vrel)).length();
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
        // Dissipated work of this impulse at the contact point (J). The impulse opposes
        // the slip, so this is friction heat, never negative.
        if vt_slip > SLIP_HEAT_MIN {
            let q = (-imp.dot(vrel)).max(0.0);
            debug_assert!(q.is_finite(), "friction work not finite: {q}");
            self.friction_work_j += q;
        }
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
        // the resting-scale normal impulse (twice the warm seed). Rolling beds (a
        // compound body's ground-culling lever) always resist; otherwise only while
        // rolling near-stick (a point contact: slip < 0.3 m/s and spin < 0.5 rad/s, a
        // rolling pole's inception, not a turning blade's; a patch: slip < 0.1 m/s, as
        // a log settles): sliding already dissipates by friction.
        // Slip and spin are read only under a nonzero lever: contacts with none
        // skip measuring them (same refusal as the gate below always gave).
        let slip_ok = self.roll_e > 0.0
            && self.jn > 0.0
            && (self.roll_bed || {
                let slip = (vrel - self.normal * self.normal.dot(vrel)).length();
                if self.roll_hertz.is_some() {
                    let wrel = tb[self.a].ang - self.b.map_or(DVec3::ZERO, |b| tb[b].ang);
                    let spin = (wrel - self.normal * self.normal.dot(wrel)).length();
                    slip < 0.3 && spin < 0.5
                } else {
                    slip < 0.1
                }
            });
        if slip_ok {
            let wrel = tb[self.a].ang - self.b.map_or(DVec3::ZERO, |b| tb[b].ang);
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
}

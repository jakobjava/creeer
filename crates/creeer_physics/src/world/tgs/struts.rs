//! TGS soft constraints for character leg `Strut` (+ `Walk`) and hand `Grip`.

use super::{TgsBody, point_inv_mass_mat};
use crate::world::grip::Grip;
use crate::world::strut::Strut;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Character leg strut + walk traction constraint inside TGS.
pub(super) struct TgsStrut {
    strut: Strut,
    /// Fixed world lever arm on B from the step's start (so a sole presses a round pole where
    /// it lies under the foot rather than rotating with the pole).
    fixed_arm_b: DVec3,
    jn: f64,
    jw: [f64; 2],
    max_jn: f64,
    gamma: f64,
    bias: f64,
    arm_a: DVec3,
}

pub(super) fn build_struts(
    tb: &[TgsBody],
    list: &[crate::world::joint::strut::GroupStrut],
) -> Vec<TgsStrut> {
    list.iter()
        .map(|gs| {
            let fixed_arm_b = gs
                .strut
                .b
                .map_or(DVec3::ZERO, |(bi, _)| tb[bi].rot * gs.strut.at_b);
            TgsStrut {
                strut: gs.strut,
                fixed_arm_b,
                jn: 0.0,
                jw: [0.0; 2],
                max_jn: 0.0,
                gamma: 0.0,
                bias: 0.0,
                arm_a: DVec3::ZERO,
            }
        })
        .collect()
}

impl TgsStrut {
    pub fn prepare_substep(&mut self, tb: &[TgsBody], h: f64) {
        self.jn = 0.0;
        self.jw = [0.0; 2];
        let s = &self.strut;
        let a = s.a.0;
        let b = s.b.map(|(bi, _)| bi);
        let arm_a = tb[a].rot * s.at_a;
        let pa = tb[a].pos + arm_a;
        let pb = match b {
            Some(bi) => tb[bi].pos + self.fixed_arm_b,
            None => s.at_b,
        };
        self.arm_a = arm_a;
        let d = (pa - pb).dot(s.direction);
        let denom = h * s.stiffness + s.damping;
        self.gamma = if denom > 1e-12 {
            1.0 / (h * denom)
        } else {
            0.0
        };
        self.bias = if denom > 1e-12 {
            s.stiffness * (s.rest - d) / denom
        } else {
            0.0
        };
        let va = tb[a].point_vel(arm_a);
        let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(self.fixed_arm_b));
        let ext = (va - vb).dot(s.direction);
        let cap = if ext > 0.0 && s.fastest.is_finite() {
            (s.most * (1.0 - ext / s.fastest)).max(0.0)
        } else {
            s.most
        };
        self.max_jn = cap * h;
        // Warm-start with static spring load so floor contacts & struts balance at iter 0.
        self.jn = ((s.stiffness * (s.rest - d)).max(0.0) * h).min(self.max_jn);
    }

    pub fn apply_warm_start(&self, tb: &mut [TgsBody]) {
        if self.jn > 0.0 {
            let imp = self.strut.direction * self.jn;
            tb[self.strut.a.0].apply_impulse(imp, self.arm_a);
            if let Some((bi, _)) = self.strut.b {
                tb[bi].apply_impulse(-imp, self.fixed_arm_b);
            }
        }
    }

    pub fn solve_vel(&mut self, tb: &mut [TgsBody], h: f64) {
        let s = &self.strut;
        let a = s.a.0;
        let b = s.b.map(|(bi, _)| bi);
        let n = s.direction;
        if self.max_jn > 0.0 && self.gamma > 0.0 {
            let va = tb[a].point_vel(self.arm_a);
            let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(self.fixed_arm_b));
            let vn = n.dot(va - vb);
            let inv_m = tb[a].inv_mass_along(self.arm_a, n)
                + b.map_or(0.0, |bi| tb[bi].inv_mass_along(self.fixed_arm_b, n));
            let dj = (self.bias - vn - self.gamma * self.jn) / (inv_m + self.gamma);
            let old = self.jn;
            self.jn = (old + dj).clamp(0.0, self.max_jn);
            let imp = n * (self.jn - old);
            if imp.length_squared() > 0.0 {
                tb[a].apply_impulse(imp, self.arm_a);
                if let Some(bi) = b {
                    tb[bi].apply_impulse(-imp, self.fixed_arm_b);
                }
            }
        }
        if let Some(walk) = &s.walk
            && walk.damping > 0.0
        {
            let gamma = 1.0 / (h * walk.damping);
            for k in 0..2 {
                let axis = walk.axes[k];
                let va = tb[a].point_vel(self.arm_a);
                let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(self.fixed_arm_b));
                let over = axis.dot(va - vb);
                let inv_m = tb[a].inv_mass_along(self.arm_a, axis)
                    + b.map_or(0.0, |bi| tb[bi].inv_mass_along(self.fixed_arm_b, axis));
                let dj = (walk.speed[k] - over - gamma * self.jw[k]) / (inv_m + gamma);
                let old = self.jw[k];
                let [lo, hi] = walk.most[k];
                self.jw[k] = (old + dj).clamp(lo * h, hi * h);
                let imp = axis * (self.jw[k] - old);
                if imp.length_squared() > 0.0 {
                    tb[a].apply_impulse(imp, self.arm_a);
                    if let Some(bi) = b {
                        tb[bi].apply_impulse(-imp, self.fixed_arm_b);
                    }
                }
            }
        }
    }
}

/// Hand grip constraint inside TGS (exact 3-arm Huber spring matching `world/joint/grip.rs`).
pub(super) struct TgsGrip {
    grip: Grip,
    sub_target: DVec3,
    sub_turn: DQuat,
    lin_imp: DVec3,
    arm_imp: [DVec3; 3],
}

pub(super) fn build_grips(list: &[crate::world::joint::grip::GroupGrip]) -> Vec<TgsGrip> {
    list.iter()
        .map(|gg| TgsGrip {
            grip: gg.grip,
            sub_target: gg.grip.target,
            sub_turn: gg.grip.turn,
            lin_imp: DVec3::ZERO,
            arm_imp: [DVec3::ZERO; 3],
        })
        .collect()
}

impl TgsGrip {
    pub fn prepare_substep(&mut self, sub: usize, substeps: usize, h: f64) {
        self.lin_imp = DVec3::ZERO;
        self.arm_imp = [DVec3::ZERO; 3];
        // `grip.target` and `grip.turn` are the target at the end of `dt`.
        #[allow(clippy::cast_precision_loss)]
        let rem = (substeps - 1 - sub) as f64 * h;
        self.sub_target = self.grip.target - self.grip.target_velocity * rem;
        let dspin = -self.grip.spin * rem;
        self.sub_turn = if dspin.length_squared() > 1e-30 {
            (DQuat::from_scaled_axis(dspin) * self.grip.turn).normalize()
        } else {
            self.grip.turn
        };
    }

    pub fn solve_vel(&mut self, tb: &mut [TgsBody], h: f64) {
        let g = &self.grip;
        let a = g.a.0;
        let arm = tb[a].rot * g.at_a;
        let p = tb[a].pos + arm;
        let denom = h * g.stiffness + g.damping;
        if denom > 1e-12 && g.most > 0.0 {
            let gamma = 1.0 / (h * denom);
            let k_mat = point_inv_mass_mat(&tb[a], arm) + DMat3::from_diagonal(DVec3::splat(gamma));
            if k_mat.determinant().abs() > 1e-24 {
                let bias =
                    (g.stiffness * (self.sub_target - p) + g.damping * g.target_velocity) / denom;
                let vp = tb[a].point_vel(arm);
                let rhs = bias - vp - self.lin_imp * gamma;
                let dj = k_mat.inverse() * rhs;
                let old = self.lin_imp;
                let next = (old + dj).clamp_length_max(g.most * h);
                self.lin_imp = next;
                tb[a].apply_impulse(next - old, arm);
            }
        }
        // Exact 3-arm vector Huber springs matching `Grip::pull` & `world/joint/grip.rs`.
        if g.most_torque > 0.0 && tb[a].inv_inertia_world != DMat3::ZERO {
            let own_arms = Grip::arms(tb[a].rot);
            let want_arms = Grip::arms(self.sub_turn);
            for i in 0..3 {
                let ks = g.turn_stiffness[i];
                let cs = g.turn_damping[i];
                let denom = h * ks + cs;
                let cap = g.most_arm(i) * h;
                if denom <= 1e-12 || cap <= 0.0 {
                    continue;
                }
                let own = own_arms[i];
                let want = want_arms[i];
                let gamma = 1.0 / (h * denom);
                let ox = super::skew(own);
                let k_mat = -(ox * tb[a].inv_inertia_world * ox)
                    + DMat3::from_diagonal(DVec3::splat(gamma));
                if k_mat.determinant().abs() <= 1e-24 {
                    continue;
                }
                let v_want = g.spin.cross(want);
                let v_own = tb[a].ang.cross(own);
                let mut bias = (ks * (want - own) + cs * v_want) / denom;
                // Keep only the torque-producing tangent component so radial pull never eats `cap`.
                let own_hat = own.normalize();
                bias -= own_hat * own_hat.dot(bias);
                let rhs = bias - v_own - self.arm_imp[i] * gamma;
                let dj = k_mat.inverse() * rhs;
                let old = self.arm_imp[i];
                let mut next = old + dj;
                next -= own_hat * own_hat.dot(next);
                let next = next.clamp_length_max(cap);
                self.arm_imp[i] = next;
                tb[a].apply_ang_impulse(own.cross(next - old));
            }
        }
    }
}

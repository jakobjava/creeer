//! TGS velocity constraints for `Joint` (ball and hinge with limits, damping, friction, drives).

use super::joint_pos::{perp_inv_mass, pivot_ang_axis, pivot_ang_mat};
use super::{TgsBody, point_inv_mass_mat};
use crate::world::joint::{Applied, Joint, Kind};
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Joint constraint state inside a TGS group step.
pub(super) struct TgsJoint {
    pub joint: Joint,
    pub point_imp: DVec3,
    pub point_total: DVec3,
    pub limit_imp: [f64; 3],
    pub limit_total: [f64; 3],
    pub damp_imp: DVec3,
    pub fric_imp: DVec3,
    pub drive_imp: DVec3,
}

/// Whether a group may take the RATTLE fast path (`mod.rs`): only ball and hinge joints
/// (full point, axes turning free); prismatic and fixed joints take the general TGS path
/// for now (recorded in `docs/future-improvements.md`).
pub(super) fn rattle_eligible(jts: &[TgsJoint]) -> bool {
    jts.iter()
        .all(|tj| matches!(tj.joint.kind, Kind::Ball { .. } | Kind::Hinge { .. }))
}

pub(super) fn build_joints(list: &[(usize, Joint)], _h: f64) -> Vec<TgsJoint> {
    list.iter()
        .map(|(_, j)| TgsJoint {
            joint: j.clone(),
            point_imp: DVec3::ZERO,
            point_total: DVec3::ZERO,
            limit_imp: [0.0; 3],
            limit_total: [0.0; 3],
            damp_imp: DVec3::ZERO,
            fric_imp: DVec3::ZERO,
            drive_imp: DVec3::ZERO,
        })
        .collect()
}

pub(super) fn write_back(jts: &[TgsJoint], list: &mut [(usize, Joint)], dt: f64) {
    let inv_dt = if dt > 0.0 { 1.0 / dt } else { 0.0 };
    for (tj, (_, dst)) in jts.iter().zip(list.iter_mut()) {
        // `Joint::force()` returns `-applied.0` (force with which B holds A).
        dst.applied = Applied(-tj.point_total * inv_dt);
        dst.multipliers.point = -tj.point_total * inv_dt;
        for k in 0..3 {
            dst.multipliers.limits[k] = tj.limit_total[k] * inv_dt;
        }
    }
}

pub(super) fn ang_inv_mass(tb: &[TgsBody], a: usize, b: Option<usize>, axis: DVec3) -> f64 {
    let ka = axis.dot(tb[a].inv_inertia_world * axis);
    let kb = b.map_or(0.0, |bi| axis.dot(tb[bi].inv_inertia_world * axis));
    ka + kb
}

pub(super) fn angle_about(axis: DVec3, r_a: DVec3, r_b: DVec3) -> Option<f64> {
    let s = axis.dot(r_a.cross(r_b));
    let c = r_a.dot(r_b);
    (s * s + c * c >= 1e-6).then(|| det::atan2(s, c))
}

impl TgsJoint {
    pub fn prepare_substep(&mut self, tb: &mut [TgsBody], _h: f64) {
        self.damp_imp = DVec3::ZERO;
        self.fric_imp = DVec3::ZERO;
        self.drive_imp = DVec3::ZERO;
        let a = self.joint.a.0;
        let b = self.joint.b.map(|(bi, _)| bi);
        if self.point_imp.length_squared() > 0.0 {
            let arm_a = tb[a].rot * self.joint.at_a;
            tb[a].apply_impulse(self.point_imp, arm_a);
            if let Some(bi) = b {
                let arm_b = tb[bi].rot * self.joint.at_b;
                tb[bi].apply_impulse(-self.point_imp, arm_b);
            }
        }
        // Reset per-substep limit impulse: Schur-complement `pivot_ang_axis` converges in 1 step
        // and never injects phantom kicks into resting ragdoll limbs near their stops.
        self.limit_imp = [0.0; 3];
    }

    pub fn accumulate_totals(&mut self) {
        self.point_total += self.point_imp;
        for k in 0..3 {
            self.limit_total[k] += self.limit_imp[k];
        }
    }

    pub(super) fn frames(&self, tb: &[TgsBody]) -> (DQuat, DQuat) {
        let qa = tb[self.joint.a.0].rot * self.joint.frame_a;
        let qb = match self.joint.b {
            Some((b, _)) => tb[b].rot * self.joint.frame_b,
            None => self.joint.frame_b,
        };
        (qa, qb)
    }

    pub fn solve_vel(&mut self, tb: &mut [TgsBody], h: f64) {
        let a = self.joint.a.0;
        let b = self.joint.b.map(|(bi, _)| bi);
        let arm_a = tb[a].rot * self.joint.at_a;
        let arm_b = b.map_or(DVec3::ZERO, |bi| tb[bi].rot * self.joint.at_b);

        // Exact 3x3 block solve for the 3-DOF point constraint (with centripetal term so curved
        // rotation stays on-circle to O(h^3) and angular momentum is conserved).
        let target_v = tb[a].rot * self.joint.moving[0]
            - b.map_or(self.joint.moving[1], |bi| tb[bi].rot * self.joint.moving[1]);
        let va = tb[a].point_vel(arm_a);
        let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(arm_b));
        // Capped at one radian per substep: past it the correction's gain exceeds one (omega squared).
        let omega = |bi: usize| tb[bi].ang.clamp_length_max(1.0 / h);
        let cent_a = omega(a).cross(omega(a).cross(arm_a));
        let cent_b = b.map_or(DVec3::ZERO, |i| omega(i).cross(omega(i).cross(arm_b)));
        let err = va - vb + target_v + (cent_a - cent_b) * (0.5 * h);
        let mut k_mat = point_inv_mass_mat(&tb[a], arm_a);
        if let Some(bi) = b {
            k_mat += point_inv_mass_mat(&tb[bi], arm_b);
        }
        let (qa, qb) = self.frames(tb);
        let (ax_a, ref_a) = (qa * DVec3::X, qa * DVec3::Y);
        let (ax_b, ref_b) = (qb * DVec3::X, qb * DVec3::Y);
        // A prismatic joint's point holds across A's axis only: its block (and pivot
        // coupling below) is the point inverse mass restricted to that plane.
        let prismatic = matches!(self.joint.kind, Kind::Prismatic { .. });
        let mut k_pp_inv = DMat3::ZERO;
        if prismatic {
            k_pp_inv = perp_inv_mass(k_mat, ax_a);
        } else if k_mat.determinant().abs() > 1e-24 {
            k_pp_inv = k_mat.inverse();
        }
        if k_pp_inv != DMat3::ZERO {
            let imp = -(k_pp_inv * err);
            self.point_imp += imp;
            tb[a].apply_impulse(imp, arm_a);
            if let Some(bi) = b {
                tb[bi].apply_impulse(-imp, arm_b);
            }
        }

        if let Kind::Hinge { range } = self.joint.kind {
            let (u1, u2) = ax_a.any_orthonormal_pair();
            for u in [u1, u2] {
                let wa = tb[a].ang;
                let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
                let (k, jp) = pivot_ang_axis(tb, a, b, arm_a, arm_b, k_pp_inv, u);
                if k > 1e-18 {
                    let j = -u.dot(wa - wb) / k;
                    let pt = jp * j;
                    self.point_total += pt;
                    tb[a].apply_impulse(pt, arm_a);
                    tb[a].apply_ang_impulse(u * j);
                    if let Some(bi) = b {
                        tb[bi].apply_impulse(-pt, arm_b);
                        tb[bi].apply_ang_impulse(-u * j);
                    }
                }
            }
            if let Some((lo, hi)) = range
                && let Some(ang) = angle_about(ax_a, ref_a, ref_b)
            {
                self.solve_ang_limit(
                    tb,
                    a,
                    b,
                    (arm_a, arm_b, k_pp_inv),
                    ax_a,
                    lo - ang,
                    0,
                    true,
                    h,
                );
                self.solve_ang_limit(
                    tb,
                    a,
                    b,
                    (arm_a, arm_b, k_pp_inv),
                    ax_a,
                    ang - hi,
                    1,
                    false,
                    h,
                );
            }
        } else if let Kind::Ball { cone, twist } = self.joint.kind {
            if let Some(limit) = cone {
                let ang = det::acos(ax_a.dot(ax_b).clamp(-1.0, 1.0));
                if ang >= limit - 1e-3
                    && let Some(axis) = ax_a.cross(ax_b).try_normalize()
                {
                    self.solve_ang_limit(
                        tb,
                        a,
                        b,
                        (arm_a, arm_b, k_pp_inv),
                        axis,
                        ang - limit,
                        0,
                        false,
                        h,
                    );
                }
            }
            if let Some((lo, hi)) = twist
                && let Some(ang) = angle_about(ax_a, ref_a, ref_b)
            {
                self.solve_ang_limit(
                    tb,
                    a,
                    b,
                    (arm_a, arm_b, k_pp_inv),
                    ax_a,
                    lo - ang,
                    1,
                    true,
                    h,
                );
                self.solve_ang_limit(
                    tb,
                    a,
                    b,
                    (arm_a, arm_b, k_pp_inv),
                    ax_a,
                    ang - hi,
                    2,
                    false,
                    h,
                );
            }
        } else if matches!(self.joint.kind, Kind::Fixed | Kind::Prismatic { .. }) {
            // The frames may not turn relative to each other: the relative angular
            // velocity to zero, at the pivot (the point impulse that keeps the pivot
            // point's velocity — across the axis, for a prismatic joint — unchanged).
            let (k_piv, c_piv) = pivot_ang_mat(tb, a, b, arm_a, arm_b, k_pp_inv);
            if k_piv.determinant().abs() > 1e-24 {
                let dj = k_piv.inverse() * (-(tb[a].ang - b.map_or(DVec3::ZERO, |bi| tb[bi].ang)));
                self.apply_pivot(tb, c_piv * dj, dj);
            }
            let travel = match self.joint.kind {
                Kind::Prismatic { range: Some(r) } => Some(r),
                _ => None,
            };
            if let Some((lo, hi)) = travel {
                // Travel stops (slots 0 and 1, as a hinge's range stops): s is centre_b
                // less centre_a along the axis (m); within 1 mm of a stop outward motion
                // is taken out with no Baumgarte kick, so energy is only ever taken.
                let pa = tb[a].pos + arm_a;
                let pb = b.map_or(self.joint.at_b, |bi| tb[bi].pos + arm_b);
                let s = ax_a.dot(pb - pa);
                // ds/dt: points along the axis, plus the axis turning with A, less their
                // moved target rate (all from the points' velocities and `moving`).
                let rel = ax_a.dot(
                    b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(arm_b)) - tb[a].point_vel(arm_a),
                ) + tb[a].ang.cross(ax_a).dot(pb - pa)
                    - ax_a.dot(
                        b.map_or(self.joint.moving[1], |bi| tb[bi].rot * self.joint.moving[1])
                            - tb[a].rot * self.joint.moving[0],
                    );
                let k_eff = tb[a].inv_mass_along(arm_a, ax_a)
                    + b.map_or(0.0, |bi| tb[bi].inv_mass_along(arm_b, ax_a));
                if k_eff > 1e-18 {
                    let stops = [(1, s - (hi - 1e-3), rel), (0, (lo + 1e-3) - s, -rel)];
                    for (slot, margin, rate) in stops {
                        if margin > 0.0 && rate > 0.0 {
                            // An impulse σ·axis on A changes ds/dt by −σ·k_eff.
                            let sign = if slot == 1 { 1.0 } else { -1.0 };
                            let step = sign * rate / k_eff;
                            let old = self.limit_imp[slot];
                            let next = ((old + step) * sign).max(0.0) * sign;
                            let imp = ax_a * (next - old);
                            self.limit_imp[slot] = next;
                            if imp != DVec3::ZERO {
                                self.point_total += imp;
                                tb[a].apply_impulse(imp, arm_a);
                                if let Some(bi) = b {
                                    tb[bi].apply_impulse(-imp, arm_b);
                                }
                            }
                        }
                    }
                }
            }
        }

        if self.joint.damping > 0.0 || self.joint.friction > 0.0 || self.joint.drive.is_some() {
            let (k_piv, c_piv) = pivot_ang_mat(tb, a, b, arm_a, arm_b, k_pp_inv);
            if self.joint.damping > 0.0 {
                let gamma = 1.0 / (self.joint.damping * h);
                let k_ang = k_piv + DMat3::from_diagonal(DVec3::splat(gamma));
                if k_ang.determinant().abs() > 1e-24 {
                    let wa = tb[a].ang;
                    let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
                    let rhs = -(wa - wb) - self.damp_imp * gamma;
                    let dj = k_ang.inverse() * rhs;
                    self.damp_imp += dj;
                    self.apply_pivot(tb, c_piv * dj, dj);
                }
            }
            if self.joint.friction > 0.0 && k_piv.determinant().abs() > 1e-24 {
                let max_j = self.joint.friction * h;
                let wa = tb[a].ang;
                let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
                let dj = -(k_piv.inverse() * (wa - wb));
                let old = self.fric_imp;
                let next = (old + dj).clamp_length_max(max_j);
                let applied = next - old;
                self.fric_imp = next;
                self.apply_pivot(tb, c_piv * applied, applied);
            }
            if let Some(drive) = self.joint.drive
                && drive.stiffness > 0.0
                && drive.strength > 0.0
            {
                let want_qb = qa * drive.target;
                let err = crate::so3::log(want_qb * qb.conjugate());
                let max_j = drive.strength * h;
                let gamma = 1.0 / (h * h * drive.stiffness);
                let k_ang = k_piv + DMat3::from_diagonal(DVec3::splat(gamma));
                if k_ang.determinant().abs() > 1e-24 {
                    let wa = tb[a].ang;
                    let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
                    let rhs = err / h - (wb - wa) - self.drive_imp * gamma;
                    let dj = k_ang.inverse() * rhs;
                    let old = self.drive_imp;
                    let next = (old + dj).clamp_length_max(max_j);
                    let applied = next - old;
                    self.drive_imp = next;
                    self.apply_pivot(tb, c_piv * (-applied), -applied);
                }
            }
        }
    }

    /// A pivot angular impulse `dj` on A (against it on B) with its pivot point impulse
    /// `pt`: booked in the point total and applied at both joint points and frames.
    fn apply_pivot(&mut self, tb: &mut [TgsBody], pt: DVec3, dj: DVec3) {
        let a = self.joint.a.0;
        let b = self.joint.b.map(|(bi, _)| bi);
        let arm_a = tb[a].rot * self.joint.at_a;
        let arm_b = b.map_or(DVec3::ZERO, |bi| tb[bi].rot * self.joint.at_b);
        self.point_total += pt;
        tb[a].apply_impulse(pt, arm_a);
        tb[a].apply_ang_impulse(dj);
        if let Some(bi) = b {
            tb[bi].apply_impulse(-pt, arm_b);
            tb[bi].apply_ang_impulse(-dj);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_ang_limit(
        &mut self,
        tb: &mut [TgsBody],
        a: usize,
        b: Option<usize>,
        (arm_a, arm_b, k_pp_inv): (DVec3, DVec3, DMat3),
        axis: DVec3,
        violation: f64,
        slot: usize,
        push_b_pos: bool,
        _h: f64,
    ) {
        // Activate slightly before exact contact with the stop (-1e-3 rad) so `solve_pos`
        // pushing `ang` back to `limit` never lets gravity re-accelerate past the stop.
        if violation < -1e-3 {
            return;
        }
        let sign = if push_b_pos { 1.0 } else { -1.0 };
        let dir = axis * sign;
        let wa = tb[a].ang;
        let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
        let rel = dir.dot(wb - wa);
        let (k, jp) = pivot_ang_axis(tb, a, b, arm_a, arm_b, k_pp_inv, -dir);
        if k <= 1e-18 {
            return;
        }
        // Speculative stop: stops further rotation past `limit` once within 1 mrad, with zero
        // Baumgarte velocity kick so resting ragdolls settle cleanly to sleep.
        let dj = -rel / k;
        let old = self.limit_imp[slot];
        let next = (old + dj).max(0.0);
        let applied = next - old;
        self.limit_imp[slot] = next;
        if applied != 0.0 {
            let pt = jp * applied;
            self.point_total += pt;
            tb[a].apply_impulse(pt, arm_a);
            tb[a].apply_ang_impulse(-dir * applied);
            if let Some(bi) = b {
                tb[bi].apply_impulse(-pt, arm_b);
                tb[bi].apply_ang_impulse(dir * applied);
            }
        }
    }
}

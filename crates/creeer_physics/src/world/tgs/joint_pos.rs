//! Split-impulse position projection and exact coupled multi-joint point solver for
//! [`super::joints::TgsJoint`].

use super::joints::{TgsJoint, ang_inv_mass, angle_about};
use super::{TgsBody, point_inv_mass_mat};
use crate::world::joint::Kind;
use creeer_math::det;
use creeer_math::glam::{DMat3, DVec3};

/// Schur-complement pivot-coupled angular inverse mass along `axis` (`Δv_pivot = 0`).
pub(super) fn pivot_ang_axis(
    tb: &[TgsBody],
    a: usize,
    b: Option<usize>,
    arm_a: DVec3,
    arm_b: DVec3,
    k_pp_inv: DMat3,
    axis: DVec3,
) -> (f64, DVec3) {
    let dv_p = (tb[a].inv_inertia_world * axis).cross(arm_a)
        + b.map_or(DVec3::ZERO, |bi| {
            (tb[bi].inv_inertia_world * axis).cross(arm_b)
        });
    let jp = -(k_pp_inv * dv_p);
    let dw_a = tb[a].inv_inertia_world * (axis + arm_a.cross(jp));
    let dw_b = b.map_or(DVec3::ZERO, |bi| {
        tb[bi].inv_inertia_world * (-axis - arm_b.cross(jp))
    });
    (axis.dot(dw_a - dw_b), jp)
}

/// Exact 3x3 Schur-complement angular inverse mass about the joint pivot (`Δv_pivot = 0`)
/// and linear coupling `C` such that `jp = C * j_ang`.
pub(super) fn pivot_ang_mat(
    tb: &[TgsBody],
    a: usize,
    b: Option<usize>,
    arm_a: DVec3,
    arm_b: DVec3,
    k_pp_inv: DMat3,
) -> (DMat3, DMat3) {
    let mut k_cols = [DVec3::ZERO; 3];
    let mut c_cols = [DVec3::ZERO; 3];
    for (i, axis) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
        let dv_p = (tb[a].inv_inertia_world * axis).cross(arm_a)
            + b.map_or(DVec3::ZERO, |bi| {
                (tb[bi].inv_inertia_world * axis).cross(arm_b)
            });
        let jp = -(k_pp_inv * dv_p);
        let dw_a = tb[a].inv_inertia_world * (axis + arm_a.cross(jp));
        let dw_b = b.map_or(DVec3::ZERO, |bi| {
            tb[bi].inv_inertia_world * (-axis - arm_b.cross(jp))
        });
        k_cols[i] = dw_a - dw_b;
        c_cols[i] = jp;
    }
    (
        DMat3::from_cols_array_2d(&k_cols.map(|v| v.to_array())),
        DMat3::from_cols_array_2d(&c_cols.map(|v| v.to_array())),
    )
}

/// The point inverse mass restricted across unit `axis`: (PKP + aa)⁻¹ − aa with P the
/// across projection and aa = axis⊗axis. Zero where the plane block is singular.
pub(super) fn perp_inv_mass(k_mat: DMat3, axis: DVec3) -> DMat3 {
    let aa = DMat3::from_cols(axis * axis.x, axis * axis.y, axis * axis.z);
    let p = DMat3::IDENTITY - aa;
    let a_mat = p * k_mat * p + aa;
    if a_mat.determinant().abs() <= 1e-24 {
        return DMat3::ZERO;
    }
    a_mat.inverse() - aa
}

/// Exact coupled 3k x 3k Cholesky solve for all `k` joint point constraints simultaneously
/// (eliminates slow Gauss-Seidel convergence on high mass-to-inertia pendulums & ragdolls).
pub(super) fn solve_points_block(
    jts: &mut [TgsJoint],
    tb: &mut [TgsBody],
    h: f64,
    record_imp: bool,
) {
    let k = jts.len();
    if !(2..=24).contains(&k) {
        return;
    }
    // The block would hold a prismatic joint along its axis too; `solve_vel` handles it.
    if jts
        .iter()
        .any(|tj| matches!(tj.joint.kind, Kind::Prismatic { .. }))
    {
        return;
    }
    let n = 3 * k;
    let mut a_mat = vec![0.0; n * n];
    let mut rhs = vec![0.0; n];
    let mut arms = Vec::with_capacity(k);

    for (i, tj) in jts.iter().enumerate() {
        let ai = tj.joint.a.0;
        let bi = tj.joint.b.map(|(idx, _)| idx);
        let arm_a = tb[ai].rot * tj.joint.at_a;
        let arm_b = bi.map_or(DVec3::ZERO, |idx| tb[idx].rot * tj.joint.at_b);
        arms.push((ai, bi, arm_a, arm_b));
        let target_v = tb[ai].rot * tj.joint.moving[0]
            - bi.map_or(tj.joint.moving[1], |idx| tb[idx].rot * tj.joint.moving[1]);
        let va = tb[ai].point_vel(arm_a);
        let vb = bi.map_or(DVec3::ZERO, |idx| tb[idx].point_vel(arm_b));
        let ca = tb[ai].ang.cross(tb[ai].ang.cross(arm_a));
        let cb = bi.map_or(DVec3::ZERO, |idx| {
            tb[idx].ang.cross(tb[idx].ang.cross(arm_b))
        });
        let err = va - vb + target_v + (ca - cb) * (0.5 * h);
        rhs[3 * i] = -err.x;
        rhs[3 * i + 1] = -err.y;
        rhs[3 * i + 2] = -err.z;
    }

    let cross_block = |body: &TgsBody, r_row: DVec3, r_col: DVec3| -> DMat3 {
        let mut m = DMat3::from_diagonal(body.free_t * body.inv_mass);
        if body.inv_inertia_world != DMat3::ZERO {
            m -= super::skew(r_row) * body.inv_inertia_world * super::skew(r_col);
        }
        m
    };

    for i in 0..k {
        let (ai, bi, rai, rbi) = arms[i];
        for j in 0..=i {
            let (aj, bj, raj, rbj) = arms[j];
            let mut blk = DMat3::ZERO;
            if ai == aj {
                blk += cross_block(&tb[ai], rai, raj);
            }
            if let Some(bj_id) = bj
                && ai == bj_id
            {
                blk -= cross_block(&tb[ai], rai, rbj);
            }
            if let Some(bi_id) = bi
                && bi_id == aj
            {
                blk -= cross_block(&tb[bi_id], rbi, raj);
            }
            if let (Some(bi_id), Some(bj_id)) = (bi, bj)
                && bi_id == bj_id
            {
                blk += cross_block(&tb[bi_id], rbi, rbj);
            }
            for r in 0..3 {
                for c in 0..3 {
                    let v = blk.col(c)[r];
                    a_mat[(3 * i + r) * n + (3 * j + c)] = v;
                    a_mat[(3 * j + c) * n + (3 * i + r)] = v;
                }
            }
        }
    }

    // In-place Cholesky factorization L * L^T = A (with tiny diagonal regularization).
    for i in 0..n {
        for j in 0..=i {
            let mut sum = a_mat[i * n + j];
            for p in 0..j {
                sum -= a_mat[i * n + p] * a_mat[j * n + p];
            }
            if i == j {
                if sum <= 1e-18 {
                    return;
                }
                a_mat[i * n + j] = sum.sqrt();
            } else {
                a_mat[i * n + j] = sum / a_mat[j * n + j];
            }
        }
    }
    for i in 0..n {
        let mut sum = rhs[i];
        for p in 0..i {
            sum -= a_mat[i * n + p] * rhs[p];
        }
        rhs[i] = sum / a_mat[i * n + i];
    }
    for i in (0..n).rev() {
        let mut sum = rhs[i];
        for p in (i + 1)..n {
            sum -= a_mat[p * n + i] * rhs[p];
        }
        rhs[i] = sum / a_mat[i * n + i];
    }

    for (i, tj) in jts.iter_mut().enumerate() {
        let imp = DVec3::new(rhs[3 * i], rhs[3 * i + 1], rhs[3 * i + 2]);
        let (ai, bi, arm_a, arm_b) = arms[i];
        if record_imp {
            tj.point_imp += imp;
        } else {
            tj.point_total += imp;
        }
        tb[ai].apply_impulse(imp, arm_a);
        if let Some(idx) = bi {
            tb[idx].apply_impulse(-imp, arm_b);
        }
    }
}

impl TgsJoint {
    /// Post-step RATTLE velocity projection onto the new joint configuration (`va - vb = 0`).
    pub fn project_point_vel(&mut self, tb: &mut [TgsBody]) {
        let a = self.joint.a.0;
        let b = self.joint.b.map(|(bi, _)| bi);
        let arm_a = tb[a].rot * self.joint.at_a;
        let arm_b = b.map_or(DVec3::ZERO, |bi| tb[bi].rot * self.joint.at_b);
        let target_v = tb[a].rot * self.joint.moving[0]
            - b.map_or(self.joint.moving[1], |bi| tb[bi].rot * self.joint.moving[1]);
        let err =
            tb[a].point_vel(arm_a) - b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(arm_b)) + target_v;
        let mut k_mat = point_inv_mass_mat(&tb[a], arm_a);
        if let Some(bi) = b {
            k_mat += point_inv_mass_mat(&tb[bi], arm_b);
        }
        let imp = if matches!(self.joint.kind, Kind::Prismatic { .. }) {
            // Across the axis only: the restricted inverse already ignores the along part.
            -(perp_inv_mass(k_mat, self.frames(tb).0 * DVec3::X) * err)
        } else if k_mat.determinant().abs() > 1e-24 {
            -(k_mat.inverse() * err)
        } else {
            DVec3::ZERO
        };
        if imp != DVec3::ZERO {
            self.point_total += imp;
            tb[a].apply_impulse(imp, arm_a);
            if let Some(bi) = b {
                tb[bi].apply_impulse(-imp, arm_b);
            }
        }
    }
    pub fn solve_pos(&self, tb: &mut [TgsBody]) {
        let a = self.joint.a.0;
        let b = self.joint.b.map(|(bi, _)| bi);
        // The joint points and frames as the bodies stand now; recomputed after the
        // point impulse below, which itself rotates the bodies.
        let locate = |tb: &[TgsBody]| {
            let arm_a = tb[a].rot * self.joint.at_a;
            let arm_b = b.map_or(DVec3::ZERO, |bi| tb[bi].rot * self.joint.at_b);
            let pb = b.map_or(self.joint.at_b, |bi| tb[bi].pos + arm_b);
            (arm_a, arm_b, tb[a].pos + arm_a, pb)
        };
        let (mut arm_a, mut arm_b, mut pa, mut pb) = locate(tb);
        let (mut qa, mut qb) = self.frames(tb);
        let (mut ax_a, mut ref_a) = (qa * DVec3::X, qa * DVec3::Y);
        let (mut ax_b, mut ref_b) = (qb * DVec3::X, qb * DVec3::Y);
        let prismatic = matches!(self.joint.kind, Kind::Prismatic { .. });
        // A prismatic joint's points are held across its axis only (along is free).
        let diff = pa - pb;
        let diff = if prismatic {
            diff - ax_a * diff.dot(ax_a)
        } else {
            diff
        };
        if diff.length_squared() > 1e-16 {
            let mut k_mat = point_inv_mass_mat(&tb[a], arm_a);
            if let Some(bi) = b {
                k_mat += point_inv_mass_mat(&tb[bi], arm_b);
            }
            if k_mat.determinant().abs() > 1e-24 {
                let imp = if prismatic {
                    -(perp_inv_mass(k_mat, ax_a) * diff)
                } else {
                    -(k_mat.inverse() * diff)
                };
                tb[a].apply_pos_impulse(imp, arm_a);
                if let Some(bi) = b {
                    tb[bi].apply_pos_impulse(-imp, arm_b);
                }
            }
        }
        // The point impulse rotated the bodies: every correction below acts on the
        // frames and points as they now stand, not as they stood before it.
        (arm_a, arm_b, pa, pb) = locate(tb);
        (qa, qb) = self.frames(tb);
        (ax_a, ref_a) = (qa * DVec3::X, qa * DVec3::Y);
        (ax_b, ref_b) = (qb * DVec3::X, qb * DVec3::Y);
        if let Kind::Hinge { range } = self.joint.kind {
            let mis = ax_a.cross(ax_b);
            if mis.length_squared() > 1e-12 {
                let axis = mis.normalize();
                let k = ang_inv_mass(tb, a, b, axis);
                if k > 1e-18 {
                    let ang = det::asin(mis.length().clamp(-1.0, 1.0));
                    let imp = axis * (0.9 * ang / k);
                    tb[a].apply_ang_pos_impulse(imp);
                    if let Some(bi) = b {
                        tb[bi].apply_ang_pos_impulse(-imp);
                    }
                }
            }
            if let Some((lo, hi)) = range
                && let Some(ang) = angle_about(ax_a, ref_a, ref_b)
            {
                let corr = if ang < lo {
                    lo - ang
                } else if ang > hi {
                    hi - ang
                } else {
                    0.0
                };
                if corr.abs() > 1e-6 {
                    let k = ang_inv_mass(tb, a, b, ax_a);
                    if k > 1e-18 {
                        let imp = ax_a * (0.9 * corr / k);
                        tb[a].apply_ang_pos_impulse(-imp);
                        if let Some(bi) = b {
                            tb[bi].apply_ang_pos_impulse(imp);
                        }
                    }
                }
            }
        } else if let Kind::Ball { cone, twist } = self.joint.kind {
            if let Some(limit) = cone {
                let ang = det::acos(ax_a.dot(ax_b).clamp(-1.0, 1.0));
                if ang > limit + 1e-6
                    && let Some(axis) = ax_a.cross(ax_b).try_normalize()
                {
                    let k = ang_inv_mass(tb, a, b, axis);
                    if k > 1e-18 {
                        let imp = axis * (0.9 * (ang - limit) / k);
                        tb[a].apply_ang_pos_impulse(imp);
                        if let Some(bi) = b {
                            tb[bi].apply_ang_pos_impulse(-imp);
                        }
                    }
                }
            }
            if let Some((lo, hi)) = twist
                && let Some(ang) = angle_about(ax_a, ref_a, ref_b)
            {
                let corr = if ang < lo {
                    lo - ang
                } else if ang > hi {
                    hi - ang
                } else {
                    0.0
                };
                if corr.abs() > 1e-6 {
                    let k = ang_inv_mass(tb, a, b, ax_a);
                    if k > 1e-18 {
                        let imp = ax_a * (0.9 * corr / k);
                        tb[a].apply_ang_pos_impulse(-imp);
                        if let Some(bi) = b {
                            tb[bi].apply_ang_pos_impulse(imp);
                        }
                    }
                }
            }
        } else if matches!(self.joint.kind, Kind::Fixed | Kind::Prismatic { .. }) {
            // The frames coincide: turn A and B together about the relative rotation's
            // axis (world), split by inverse inertias as the hinge correction splits its.
            let err = crate::so3::log(qb * qa.conjugate());
            let ang = err.length();
            if ang > 1e-9 {
                let axis = err / ang;
                let k = ang_inv_mass(tb, a, b, axis);
                if k > 1e-18 {
                    let imp = axis * (0.9 * ang / k);
                    tb[a].apply_ang_pos_impulse(imp);
                    if let Some(bi) = b {
                        tb[bi].apply_ang_pos_impulse(-imp);
                    }
                }
            }
            if let Kind::Prismatic {
                range: Some((lo, hi)),
            } = self.joint.kind
            {
                // Travel stops: s (centre_b less centre_a along A's axis, m) back in range.
                let s = ax_a.dot(pb - pa);
                let corr = if s < lo {
                    lo - s
                } else if s > hi {
                    hi - s
                } else {
                    0.0
                };
                if corr.abs() > 1e-9 {
                    let k_eff = tb[a].inv_mass_along(arm_a, ax_a)
                        + b.map_or(0.0, |bi| tb[bi].inv_mass_along(arm_b, ax_a));
                    if k_eff > 1e-18 {
                        // An impulse σ·axis on A moves s by −σ·k_eff, hence the sign.
                        let imp = ax_a * (-0.9 * corr / k_eff);
                        tb[a].apply_pos_impulse(imp, arm_a);
                        if let Some(bi) = b {
                            tb[bi].apply_pos_impulse(-imp, arm_b);
                        }
                    }
                }
            }
        }
    }
}

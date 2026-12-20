//! Single contact constraint solving for [`super`] (normal, coupled 2D Coulomb friction,
//! Lubkin drilling twist friction, two-stage restitution, and split-impulse position projection).

use super::{
    MAX_POS_CORR, POS_FACTOR, POS_SLOP, RESTITUTION_THRESHOLD, TgsBody, point_inv_mass_mat,
};
use creeer_math::det::cbrt;
use creeer_math::glam::DVec3;

mod friction;

/// Where a solved manifold point writes its normal force back into `Contacts::list`.
#[derive(Clone, Copy)]
pub(super) enum Report {
    Single(usize),
    PatchCorner(usize),
}

/// One point of a TGS contact manifold.
/// Tangential slip (m/s) below which friction books no heat: the solver's own kinetic
/// slip threshold (`solve_friction`), so creep at rest stays heat-free.
pub(super) const SLIP_HEAT_MIN: f64 = 0.02;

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
    roll_bed: bool,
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
    /// Friction work this step (J) dissipated by sliding at this contact (`friction.rs`).
    /// Zero while resting.
    pub friction_work_j: f64,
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
        roll_bed: bool,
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
            roll_bed,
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
            friction_work_j: 0.0,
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
        // The rolling inertias are read only under a nonzero lever (`solve_friction`):
        // a contact with none never pays for them, and keeps its last values unused.
        if self.roll_e > 0.0 {
            for (j, u) in [self.t1, self.t2].into_iter().enumerate() {
                let ka = u.dot(tb[self.a].inv_inertia_world * u);
                let kb = self.b.map_or(0.0, |b| u.dot(tb[b].inv_inertia_world * u));
                self.k_roll[j] = if ka + kb > 1e-18 {
                    1.0 / (ka + kb)
                } else {
                    0.0
                };
            }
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
        if gap > 1e-3 || bounce > 0.0 {
            self.jn = 0.0;
            self.jt1 = 0.0;
            self.jt2 = 0.0;
            self.j_twist = 0.0;
            self.j_roll = [0.0, 0.0];
            self.jn_seed = 0.0;
        }
    }

    pub fn apply_warm_start(&mut self, tb: &mut [TgsBody]) {
        if self.jn > 0.0 {
            let imp = self.normal * self.jn + self.t1 * self.jt1 + self.t2 * self.jt2;
            // The warm start delivers the friction of the previous substep: its work counts
            // here, as the solve's own increments alone leave most of the slide out.
            let ft = self.t1 * self.jt1 + self.t2 * self.jt2;
            let va = tb[self.a].point_vel(self.arm_a);
            let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(self.arm_b));
            let vrel = va - vb;
            if (vrel - self.normal * self.normal.dot(vrel)).length() > SLIP_HEAT_MIN {
                let q = (-ft.dot(vrel)).max(0.0);
                debug_assert!(q.is_finite(), "warm-start friction work not finite: {q}");
                self.friction_work_j += q;
            }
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

    #[inline]
    pub fn solve_normal(&mut self, tb: &mut [TgsBody]) {
        if self.kn <= 0.0 {
            return;
        }
        let va = tb[self.a].point_vel(self.arm_a);
        let vb = self.b.map_or(DVec3::ZERO, |b| tb[b].point_vel(self.arm_b));
        let vn = self.normal.dot(va - vb);
        // A separating point with no accumulated impulse has nothing to release.
        if vn >= self.vel_bias && self.jn == 0.0 && self.jt1 == 0.0 && self.jt2 == 0.0 {
            return;
        }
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

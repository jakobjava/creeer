//! Single contact constraint solving for [`super`] (normal, coupled 2D Coulomb friction,
//! Lubkin drilling twist friction, two-stage restitution, and split-impulse position projection).
//!
//! Contact state is stored in Structure-of-Arrays form ([`TgsContacts`]) so the hottest
//! velocity sweeps stream only the compact [`TgsNormal`] (112 B) and [`TgsFriction`] (104 B)
//! records instead of the full ~456 B contact state.

use super::TgsBody;
use creeer_math::glam::DVec3;

mod friction;
mod setup;
pub(super) use friction::{clamp_friction, solve_friction};

/// Where a solved manifold point writes its normal force back into `Contacts::list`.
#[derive(Clone, Copy)]
pub(super) enum Report {
    Single(usize),
    PatchCorner(usize),
}

/// Sentinel body index for fixed/static world geometry in [`TgsNormal`].
pub(super) const NO_BODY: u32 = u32::MAX;
/// Tangential slip (m/s) below which friction books no heat: the solver's own kinetic
/// slip threshold (`solve_friction`), so creep at rest stays heat-free.
pub(super) const SLIP_HEAT_MIN: f64 = 0.02;

pub(super) const FLAG_JT_NONZERO: u8 = 1;
pub(super) const FLAG_HAS_FRICTION: u8 = 2;
pub(super) const FLAG_EXTRA_FRICTION: u8 = 4;

/// Hot normal-constraint fields touched every velocity sweep (112 B, < 2 cache lines).
pub(super) struct TgsNormal {
    pub a: u32,
    pub b: u32,
    pub normal: DVec3,
    pub arm_a: DVec3,
    pub arm_b: DVec3,
    pub kn: f64,
    pub vel_bias: f64,
    pub jn: f64,
    pub flags: u8,
}

impl TgsNormal {
    #[inline]
    pub fn body_b(&self) -> Option<usize> {
        (self.b != NO_BODY).then_some(self.b as usize)
    }

    #[inline]
    pub fn solve_normal(&mut self, tb: &mut [TgsBody], fric: &mut TgsFriction) {
        let a = self.a as usize;
        let b = self.body_b();
        let va = tb[a].point_vel(self.arm_a);
        let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(self.arm_b));
        let vn = self.normal.dot(va - vb);
        // A separating point with no accumulated impulse has nothing to release.
        if vn >= self.vel_bias && self.jn == 0.0 && (self.flags & FLAG_JT_NONZERO) == 0 {
            return;
        }
        let djn = self.kn * (self.vel_bias - vn);
        let old_jn = self.jn;
        self.jn = (old_jn + djn).max(0.0);
        let applied_n = self.jn - old_jn;
        if applied_n != 0.0 {
            let imp = self.normal * applied_n;
            tb[a].apply_impulse(imp, self.arm_a);
            if let Some(bi) = b {
                tb[bi].apply_impulse(-imp, self.arm_b);
            }
        }
        // Release any warm-started friction immediately if the contact separated.
        if self.jn == 0.0 && (self.flags & FLAG_JT_NONZERO) != 0 {
            self.release_friction(tb, fric);
        }
    }

    #[cold]
    fn release_friction(&mut self, tb: &mut [TgsBody], fric: &mut TgsFriction) {
        let a = self.a as usize;
        let undo = -(fric.t1 * fric.jt1 + fric.t2 * fric.jt2);
        fric.jt1 = 0.0;
        fric.jt2 = 0.0;
        self.flags &= !FLAG_JT_NONZERO;
        tb[a].apply_impulse(undo, self.arm_a);
        if self.b != NO_BODY {
            tb[self.b as usize].apply_impulse(-undo, self.arm_b);
        }
    }
}

/// Tangent-constraint fields touched when `friction > 0 && jn > 0` (104 B).
pub(super) struct TgsFriction {
    pub t1: DVec3,
    pub t2: DVec3,
    /// Inverse of the 2x2 coupled tangent effective-mass matrix `[k11, k12, k22]`.
    pub kt_inv: [f64; 3],
    pub friction: f64,
    pub jt1: f64,
    pub jt2: f64,
    /// Friction work this step (J) dissipated by sliding at this contact (`friction.rs`).
    /// Zero while resting.
    pub friction_work_j: f64,
}

/// Cold contact fields read only during setup, warm-start, position projection,
/// drilling/rolling friction, and write-back.
pub(super) struct TgsCold {
    pub local_a: DVec3,
    pub local_b: DVec3,
    pub offset: f64,
    pub radius_a: f64,
    pub radius_b: f64,
    /// Hertz `(radius, k)` for Lubkin drilling friction on spinning spheres, if active.
    pub drill_hertz: Option<(f64, f64)>,
    /// Rolling resistance: Hertz `(k, R)` or patch lever, this substep's lever, warm seed, impulses/inertias about `t1`/`t2`.
    pub roll_hertz: Option<(f64, f64)>,
    pub roll_patch: f64,
    pub roll_bed: bool,
    pub roll_e: f64,
    pub jn_seed: f64,
    pub j_roll: [f64; 2],
    pub k_roll: [f64; 2],
    pub restitution: f64,
    pub bounced: bool,
    /// Closing speed saved when a speculative contact hits during a substep, for exact bounce on touch.
    pub pending_bounce: f64,
    pub j_twist: f64,
    pub jn_total: f64,
    pub k_twist: f64,
    pub report: Report,
}

/// SoA storage for a group's TGS contact constraints.
pub(super) struct TgsContacts {
    pub normal: Vec<TgsNormal>,
    pub friction: Vec<TgsFriction>,
    pub cold: Vec<TgsCold>,
}

impl TgsContacts {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            normal: Vec::with_capacity(cap),
            friction: Vec::with_capacity(cap),
            cold: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.normal.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.normal.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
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
    ) {
        let (t1, t2) = normal.any_orthonormal_pair();
        let a_u32 = u32::try_from(a).expect("group body index fits u32");
        let b_u32 = b.map_or(NO_BODY, |bi| {
            u32::try_from(bi).expect("group body index fits u32")
        });
        let flags = if friction > 0.0 { FLAG_HAS_FRICTION } else { 0 };
        self.normal.push(TgsNormal {
            a: a_u32,
            b: b_u32,
            normal,
            arm_a: DVec3::ZERO,
            arm_b: DVec3::ZERO,
            kn: 0.0,
            vel_bias: 0.0,
            jn: 0.0,
            flags,
        });
        self.friction.push(TgsFriction {
            t1,
            t2,
            kt_inv: [0.0; 3],
            friction,
            jt1: 0.0,
            jt2: 0.0,
            friction_work_j: 0.0,
        });
        self.cold.push(TgsCold {
            local_a,
            local_b,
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
            restitution,
            bounced: false,
            pending_bounce: 0.0,
            j_twist: 0.0,
            jn_total: 0.0,
            k_twist: 0.0,
            report,
        });
    }
}

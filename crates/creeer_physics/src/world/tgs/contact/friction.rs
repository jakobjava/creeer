//! Friction and rolling/drilled twist solving for [`TgsContacts`] (split from contact.rs
//! for the file-length gate).

use super::super::TgsBody;
use super::{FLAG_EXTRA_FRICTION, FLAG_JT_NONZERO, SLIP_HEAT_MIN, TgsCold, TgsFriction, TgsNormal};
use creeer_math::det::cbrt;
use creeer_math::glam::DVec3;

const SLIP_HEAT_SQ_GUARD: f64 = SLIP_HEAT_MIN * SLIP_HEAT_MIN * (1.0 - 1e-12);

/// Solves coupled 2D Coulomb friction (and optional drilling/rolling resistance when
/// `FLAG_EXTRA_FRICTION` is set, keeping `TgsCold` untouched for ordinary patch contacts).
#[inline]
pub(in crate::world::tgs) fn solve_friction(
    n: &mut TgsNormal,
    f: &mut TgsFriction,
    cold: &mut [TgsCold],
    index: usize,
    tb: &mut [TgsBody],
    h: f64,
) {
    let a = n.a as usize;
    let b = n.body_b();
    let va = tb[a].point_vel(n.arm_a);
    let vb = b.map_or(DVec3::ZERO, |bi| tb[bi].point_vel(n.arm_b));
    let vrel = va - vb;
    // Compute tangential slip once and defer sqrt until a threshold check needs it.
    let vt = vrel - n.normal * n.normal.dot(vrel);
    let vt_len2 = vt.length_squared();
    let mut vt_len_cache: Option<f64> = None;
    let mut vt_len = || *vt_len_cache.get_or_insert_with(|| vt_len2.sqrt());

    let r1 = -f.t1.dot(vrel);
    let r2 = -f.t2.dot(vrel);
    let max_f = f.friction * n.jn;
    let (old1, old2) = (f.jt1, f.jt2);
    let [i11, i12, i22] = f.kt_inv;
    let mut n1 = old1 + i11 * r1 + i12 * r2;
    let mut n2 = old2 + i12 * r1 + i22 * r2;
    let len2 = n1 * n1 + n2 * n2;
    if len2 > max_f * max_f {
        // Kinetic Coulomb friction opposes the actual sliding direction exactly,
        // capped so a single friction step never overshoots v_t = 0 or injects energy.
        let vl = vt_len();
        if vl > 0.02 {
            let dir = -vt / vl;
            let k_dir = tb[a].inv_mass_along(n.arm_a, dir)
                + b.map_or(0.0, |bi| tb[bi].inv_mass_along(n.arm_b, dir));
            let old_along = old1 * dir.dot(f.t1) + old2 * dir.dot(f.t2);
            let stop_cap = if k_dir > 1e-18 {
                (old_along + vl / k_dir).max(0.0)
            } else {
                max_f
            };
            let mag = max_f.min(stop_cap);
            n1 = mag * dir.dot(f.t1);
            n2 = mag * dir.dot(f.t2);
        } else {
            let scale = max_f / len2.sqrt();
            n1 *= scale;
            n2 *= scale;
        }
    }
    f.jt1 = n1;
    f.jt2 = n2;
    if n1 != 0.0 || n2 != 0.0 {
        n.flags |= FLAG_JT_NONZERO;
    } else {
        n.flags &= !FLAG_JT_NONZERO;
    }
    let imp = f.t1 * (n1 - old1) + f.t2 * (n2 - old2);
    // Dissipated work of this impulse at the contact point (J). The impulse opposes
    // the slip, so this is friction heat, never negative.
    if vt_len2 > SLIP_HEAT_SQ_GUARD && vt_len() > SLIP_HEAT_MIN {
        let q = (-imp.dot(vrel)).max(0.0);
        debug_assert!(q.is_finite(), "friction work not finite: {q}");
        f.friction_work_j += q;
    }
    if imp.length_squared() > 0.0 {
        tb[a].apply_impulse(imp, n.arm_a);
        if let Some(bi) = b {
            tb[bi].apply_impulse(-imp, n.arm_b);
        }
    }

    if (n.flags & FLAG_EXTRA_FRICTION) != 0 {
        solve_extra_friction(n, f, &mut cold[index], tb, h, vt_len);
    }
}

/// Lubkin drilling twist friction and rolling resistance (only for contacts carrying them).
#[cold]
fn solve_extra_friction(
    n: &TgsNormal,
    f: &TgsFriction,
    c: &mut TgsCold,
    tb: &mut [TgsBody],
    h: f64,
    mut vt_len: impl FnMut() -> f64,
) {
    let a = n.a as usize;
    let b = n.body_b();
    // Lubkin drilling friction for spheres spinning about the contact normal.
    if let Some((r_eff, k_hertz)) = c.drill_hertz
        && c.k_twist > 0.0
    {
        let fn_now = n.jn / h;
        let lever = 3.0 * std::f64::consts::PI / 16.0 * r_eff.sqrt() * cbrt(fn_now / k_hertz);
        let max_t = f.friction * lever * n.jn;
        let wa = tb[a].ang;
        let wb = b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
        let wn = n.normal.dot(wa - wb);
        let old_t = c.j_twist;
        let next_t = (old_t - c.k_twist * wn).clamp(-max_t, max_t);
        let dt_imp = next_t - old_t;
        c.j_twist = next_t;
        if dt_imp != 0.0 {
            let ang = n.normal * dt_imp;
            tb[a].apply_ang_impulse(ang);
            if let Some(bi) = b {
                tb[bi].apply_ang_impulse(-ang);
            }
        }
    }

    // Rolling resistance: torque about each tangent axis, capped at the lever times
    // the resting-scale normal impulse (twice the warm seed).
    let mut cached_wrel: Option<DVec3> = None;
    let slip_ok = c.roll_e > 0.0
        && n.jn > 0.0
        && (c.roll_bed || {
            let slip = vt_len();
            if c.roll_hertz.is_some() {
                let wrel = tb[a].ang - b.map_or(DVec3::ZERO, |bi| tb[bi].ang);
                cached_wrel = Some(wrel);
                let spin = (wrel - n.normal * n.normal.dot(wrel)).length();
                slip < 0.3 && spin < 0.5
            } else {
                slip < 0.1
            }
        });
    if slip_ok {
        let wrel =
            cached_wrel.unwrap_or_else(|| tb[a].ang - b.map_or(DVec3::ZERO, |bi| tb[bi].ang));
        let cap = c.roll_e * n.jn.min(2.0 * c.jn_seed + 1e-9);
        for (j, u) in [f.t1, f.t2].into_iter().enumerate() {
            let k = c.k_roll[j];
            if k <= 0.0 {
                continue;
            }
            let old = c.j_roll[j];
            let next = (old - k * wrel.dot(u)).clamp(-cap, cap);
            c.j_roll[j] = next;
            let d = next - old;
            if d != 0.0 {
                let ang = u * d;
                tb[a].apply_ang_impulse(ang);
                if let Some(bi) = b {
                    tb[bi].apply_ang_impulse(-ang);
                }
            }
        }
    }
}

/// Clamps the friction impulse to the cap of the current normal impulse, applying
/// the difference: the final normal pass may have lowered `jn` under friction
/// solved against the old one, which would leave it over its Coulomb cap.
#[inline]
pub(in crate::world::tgs) fn clamp_friction(
    n: &mut TgsNormal,
    f: &mut TgsFriction,
    tb: &mut [TgsBody],
) {
    let max_f = f.friction * n.jn;
    let len2 = f.jt1 * f.jt1 + f.jt2 * f.jt2;
    if len2 <= max_f * max_f || len2 == 0.0 {
        return;
    }
    let scale = max_f / len2.sqrt();
    let (old1, old2) = (f.jt1, f.jt2);
    f.jt1 *= scale;
    f.jt2 *= scale;
    if f.jt1 == 0.0 && f.jt2 == 0.0 {
        n.flags &= !FLAG_JT_NONZERO;
    }
    let imp = f.t1 * (f.jt1 - old1) + f.t2 * (f.jt2 - old2);
    let a = n.a as usize;
    tb[a].apply_impulse(imp, n.arm_a);
    if let Some(bi) = n.body_b() {
        tb[bi].apply_impulse(-imp, n.arm_b);
    }
}

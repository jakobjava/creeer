//! Water rotor laws on a sampled flow (g3-rotor-flow, sawmill research
//! S4/§3.3C): pocket (overshot) wheels book the retained water's weight, float
//! (undershot) wheels book drag on the immersed paddles. Both are pure
//! functions of angle, speed, built geometry and the per-rotor sample — no
//! pocket keeps hidden water state, so a save needs nothing extra and a
//! stepped wheel is bit-reproducible from its parts and samples alone.

use super::types::{MechId, RotorFlow};
use creeer_fluids::pipes::Network as Pipes;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{PI, TAU};

/// In-plane "up" (the component of world up across the wheel, unit) and the
/// direction the top of the wheel moves toward under positive rotation about
/// `axis` (`axis × up`): pockets fill on the designed descending side, the
/// side positive ω carries them down. `None` for a vertical shaft (no
/// gravity arm in the wheel plane) or degenerate axes.
fn wheel_basis(axis: DVec3, gravity: DVec3) -> Option<(DVec3, DVec3, DVec3, f64)> {
    let axis_len2 = axis.length_squared();
    if !axis_len2.is_finite() || axis_len2 < 1e-12 {
        return None;
    }
    let axis = axis / axis_len2.sqrt();
    let g = gravity.length();
    if !g.is_finite() || g < 1e-9 {
        return None;
    }
    let up = -gravity / g;
    let in_plane = up - axis * up.dot(axis);
    let len = in_plane.length();
    if !len.is_finite() || len < 1e-6 {
        return None;
    }
    let e_up = in_plane / len;
    Some((e_up, axis.cross(e_up), axis, g))
}

/// Signed angle difference in (−π, π].
fn wrap_pi(x: f64) -> f64 {
    let x = x.rem_euclid(TAU);
    if x > PI { x - TAU } else { x }
}

/// Overshot pocket-wheel torque (N·m about `axis`) for `pockets` pockets of
/// `pocket_volume` (m³) at `radius` (m) on a wheel `width` (m) wide, each
/// pocket emptying over a `spill_angle` (rad) arc, turning at `omega`
/// (rad/s) at shaft `angle` (rad) under `gravity` (m/s²), fed
/// `discharge` (m³/s) over a `head` (m) fall into water `immersion` (m) deep
/// at the wheel (`density` kg/m³).
///
/// The fill is stateless. A pocket passes the delivery point — where the
/// headrace surface (tailwater surface plus `head`) crosses the rim on the
/// descending side — and fills over the next pocket spacing of arc (its
/// mouth travelling under the lip), capturing the water delivered in one
/// pocket period, `Q·2π/(N·|ω|)`, capped at its volume and falling to
/// zero at Froude 1 (`ω²R = g`, below): at stall the pockets under the lip
/// fill full, run faster than design they fill shallower (`∝1/ω`, so
/// torque falls as `1/ω`), and never more water is carried down than the
/// flume delivers. The pocket keeps its water until
/// its lip reaches the tailwater, then drains over
/// `max(spill_angle, |ω|·t)` with `t = √(2·depth/g_eff)` the free-fall time
/// out of a pocket of that depth under the effective gravity at the bottom,
/// `g − ω²R` (centrifugal pressing the water in against the drain) — spun
/// too fast, the drain arc runs past the bottom and the undrained water
/// rides up the ascending side against the drive, and at `ω²R = g` it
/// never drains at the bottom at all. A pocket below the tailwater surface weighs only its emerged
/// share (the drowned part is buoyed by the water it sits in). The water
/// also leaves at the rim's tangential speed, and that kinetic energy is
/// spent in the tailrace, not the shaft: the captured stream's `½ṁu²`
/// comes off the top. Each carried kilogramme therefore falls at most the
/// head, and the mean shaft power `τ·ω` at any speed is at most `ρgQH` —
/// the test sweeps this.
pub fn pocket_wheel_torque(
    (pockets, pocket_volume, spill_angle, radius, width): (u16, f64, f64, f64, f64),
    (axis, angle, omega, gravity): (DVec3, f64, f64, DVec3),
    (discharge, head, immersion, density): (f64, f64, f64, f64),
) -> f64 {
    if pockets == 0
        || !pocket_volume.is_finite()
        || pocket_volume <= 0.0
        || !radius.is_finite()
        || radius <= 0.0
        || !width.is_finite()
        || width <= 0.0
        || !spill_angle.is_finite()
        || spill_angle <= 0.0
        || !discharge.is_finite()
        || discharge <= 0.0
        || !head.is_finite()
        || head <= 0.0
        || !density.is_finite()
        || density <= 0.0
        || !omega.is_finite()
        || !angle.is_finite()
    {
        return 0.0;
    }
    let Some((e_up, e2, axis, g)) = wheel_basis(axis, gravity) else {
        return 0.0;
    };
    let n = f64::from(pockets);
    let spacing = TAU / n;
    let tail = immersion.clamp(0.0, 2.0 * radius) - radius;
    let delivery = (tail + head).min(radius);
    let s_fill = det::acos((delivery / radius).clamp(-1.0, 1.0));
    let s_dis = det::acos((tail / radius).clamp(-1.0, 1.0)).max(s_fill);
    // Pocket depth scale: volume over pocket floor area (width × pitch arc).
    let depth = (pocket_volume / (width * radius * spacing)).clamp(0.01, radius);
    // Draining at the bottom fights the rim's centrifugal acceleration: the
    // pocket mouth faces the axle there, so `ω²R` presses the water in
    // while gravity `g` draws it out. At `ω²R ≥ g` (Froude 1) the pocket
    // does not drain at the bottom at all and rides up the ascending side
    // full — the wheel's spill-limited runaway.
    let froude = omega * omega * radius / g;
    let drain_arc = if froude >= 1.0 {
        TAU
    } else {
        let drain_time = (2.0 * depth / (g * (1.0 - froude))).sqrt();
        spill_angle.max(omega.abs() * drain_time).min(TAU)
    };
    // Capture at the lip: a pocket whose floor accelerates outward at
    // `ω²R` faster than gravity cannot pool the water delivered to it —
    // the stream is thrown against the mouth and carried past. Capture
    // falls linearly to zero at Froude 1 (`ω²R = g`), the spill-limited
    // runaway. (A linearisation, stated as a limit in ADR-0045's addendum.)
    let capture = (1.0 - froude).clamp(0.0, 1.0);
    let fill = if omega.abs() < 1e-9 {
        capture
    } else {
        (discharge * spacing / omega.abs() / pocket_volume).clamp(0.0, 1.0) * capture
    };
    let a0 = s_dis - spill_angle;
    let mut torque = 0.0;
    for i in 0..pockets {
        let a = (angle + f64::from(i) * spacing).rem_euclid(TAU);
        // Filling over the spacing after the delivery point (the mouth
        // travels under the lip); empty before it on both sides.
        let rel_fill = wrap_pi(a - s_fill);
        let fill_fac = if rel_fill < 0.0 {
            0.0
        } else {
            (rel_fill / spacing).clamp(0.0, 1.0)
        };
        if fill_fac <= 0.0 {
            continue;
        }
        // Retained until the drain arc, then emptying (possibly past the
        // bottom and up the ascending side when overspun).
        let rel_drain = wrap_pi(a - a0);
        let drain_fac = if rel_drain < 0.0 {
            1.0
        } else {
            (1.0 - rel_drain / drain_arc).clamp(0.0, 1.0)
        };
        let frac = fill * fill_fac * drain_fac;
        if frac <= 0.0 {
            continue;
        }
        let (sin, cos) = det::sin_cos(a);
        let height = radius * cos;
        // The pocket's vertical extent is its radial depth foreshortened by
        // the angle: at the sides the pocket stands vertical and hardly
        // spans any height at all.
        let vertical = (depth * cos.abs()).max(1e-4);
        let emerged = ((height - tail) / vertical + 0.5).clamp(0.0, 1.0);
        let mass = density * pocket_volume * frac * emerged;
        if mass <= 0.0 {
            continue;
        }
        let arm_vec = e_up * (radius * cos) + e2 * (radius * sin);
        torque += axis.dot(arm_vec.cross(gravity)) * mass;
    }
    // Exit loss: the captured water leaves at rim speed `|ω|·R` and its
    // kinetic energy dissipates in the tailrace instead of reaching the
    // shaft. Negligible at design speed, ruinous overspun — which is why
    // overshot wheels have a best speed at all.
    if omega.abs() > 1e-9 {
        let captured = density * pocket_volume * n * omega.abs() / TAU * fill;
        let rim = omega.abs() * radius;
        let exit_power = captured * rim * rim / 2.0;
        torque -= omega.signum() * exit_power / omega.abs();
    }
    torque
}

/// Undershot float-wheel torque (N·m about `axis`) for `count` flat radial
/// floats of `length` (m, hub to tip) and `chord` (m of axial width) pitched
/// `pitch` (rad) from radial, turning at `omega` (rad/s) at shaft `angle`
/// (rad), in a stream `flow` (m/s) of `density` (kg/m³) soaking the wheel to
/// `immersion` (m above its lowest point).
///
/// Each immersed float is a drag paddle: the water's speed across the paddle
/// (stream minus the paddle's own motion at its immersed centroid) pushes
/// with `½·ρ·Cd·A·|vₙ|·vₙ` along the paddle normal, `Cd ≈ 1.28` for a flat
/// plate normal to the flow. Power peaks near float speed = stream/3, as
/// Poncelet's undershot theory says, and the immersed arc — only the floats
/// below the surface work — averages it well down.
pub fn float_wheel_torque(
    (count, length, chord, pitch): (u8, f64, f64, f64),
    (axis, angle, omega, gravity): (DVec3, f64, f64, DVec3),
    (flow, density, immersion): (DVec3, f64, f64),
) -> f64 {
    if count == 0
        || !length.is_finite()
        || length <= 0.05
        || !chord.is_finite()
        || chord <= 0.01
        || !density.is_finite()
        || density <= 0.0
        || !immersion.is_finite()
        || immersion <= 0.0
        || !omega.is_finite()
        || !angle.is_finite()
        || pitch.is_nan()
    {
        return 0.0;
    }
    let axis_len2 = axis.length_squared();
    if !axis_len2.is_finite() || axis_len2 < 1e-12 {
        return 0.0;
    }
    // The stream depth fixes the surface height over the shaft centre along
    // the in-plane up: with a tilted shaft the surface is still a gravity
    // level set, approximated by its in-plane projection.
    let Some((e_up, e2, axis, _g)) = wheel_basis(axis, gravity) else {
        return 0.0;
    };
    let surface = immersion.clamp(0.0, 2.0 * length) - length;
    let hub = 0.15 * length;
    let n = f64::from(count);
    let spacing = TAU / n;
    let (sin_pitch, cos_pitch) = det::sin_cos(pitch);
    const CD: f64 = 1.28;
    let mut torque = 0.0;
    for i in 0..count {
        let a = angle + f64::from(i) * spacing;
        let (sin, cos) = det::sin_cos(a);
        let radial_dir = e_up * cos + e2 * sin;
        let (lo, hi) = if cos > 1e-9 {
            (hub, (surface / cos).min(length))
        } else if cos < -1e-9 {
            (hub.max(surface / cos), length)
        } else if surface > 0.0 {
            (hub, length)
        } else {
            (length, hub)
        };
        let span = hi - lo;
        if span <= 0.0 {
            continue;
        }
        let r_c = 0.5 * (lo + hi);
        let tangent = axis.cross(radial_dir);
        let plate_dir = radial_dir * cos_pitch + tangent * sin_pitch;
        let normal = axis.cross(plate_dir);
        let point_vel = tangent * (omega * r_c);
        let v_n = (flow - point_vel).dot(normal);
        if v_n == 0.0 || !v_n.is_finite() {
            continue;
        }
        let area = span * chord;
        let force = normal * (0.5 * density * CD * area * v_n.abs() * v_n);
        torque += axis.dot((radial_dir * r_c).cross(force));
    }
    torque
}

/// The sample a flume (leat/penstock link in the pipe network) delivers to
/// part `part` at a wheel soaking `immersion` (m) deep: the link's stepped
/// flow is the discharge (the same flow `turbine_curve` reads for an enclosed
/// runner), its end nodes' head fall the head, its liquid the density. The
/// water arrives over the top by gravity, so the sample velocity stays zero
/// — the pocket law spends the discharge and the head, not a jet speed.
pub fn flume_flow_sample(pipes: &Pipes, link: usize, part: MechId, immersion: f64) -> RotorFlow {
    let l = &pipes.links[link];
    let head = (pipes.nodes[l.a].head - pipes.nodes[l.b].head).max(0.0);
    RotorFlow {
        part,
        velocity: DVec3::ZERO,
        density: pipes.liquid.density,
        discharge: if l.open { l.flow } else { 0.0 },
        head,
        immersion,
    }
}

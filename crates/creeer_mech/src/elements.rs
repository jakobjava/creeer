//! What each element does, in one place for the assembly, the books and the active set: a
//! rigid element's constraint row and its torques per unit multiplier, a sliding one's
//! torques.

use crate::drivetrain::{Element, Grip, HOUSING, Node};

/// Up to three nodes an element acts on, each with a coefficient (unused: the housing, 0).
pub(crate) type Terms = [(Node, f64); 3];

const NONE: (Node, f64) = (HOUSING, 0.0);

/// Which way power flows through a transmission (its losses applied that way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Forward,
    Backward,
    /// Neither way consistently within a step: what it carries is about nothing, and so is
    /// its loss (lossless for the step: switching its efficiency either way contradicted the
    /// direction it then gave, round after round).
    Neutral,
}

/// A transmission's factor on its output's torque: efficiency forwards, 1/efficiency back.
fn through(efficiency: f64, flow: Flow) -> f64 {
    match flow {
        Flow::Forward => efficiency,
        Flow::Backward => 1.0 / efficiency,
        Flow::Neutral => 1.0,
    }
}

/// The largest torque (N·m) a belt of pretension `tension` (N) carries over a pulley of
/// radius `radius` (m) it wraps by `wrap` rad with friction μ: (T₁ − T₂)·r with
/// T₁/T₂ = e^(μθ) (Euler–Eytelwein) and T₁ + T₂ = 2·T₀.
pub fn belt_capacity(tension: f64, radius: f64, wrap: f64, mu: f64) -> f64 {
    // No pretension, no pulley, or no friction carries nothing — and nothing here may
    // be negative or non-finite, or the "capacity" would push along the slip (mech #2).
    if ![tension, radius, wrap, mu]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
    {
        return 0.0;
    }
    let x = mu * wrap;
    if x > 50.0 {
        // (e^x − 1)/(e^x + 1) saturates at 1 long before exp overflows.
        return 2.0 * tension * radius;
    }
    let e = creeer_math::det::exp(x);
    2.0 * tension * (e - 1.0) / (e + 1.0) * radius
}

/// Refuses an element whose numbers cannot mean what the solver takes them for: a ratio
/// of zero reaches `through/ratio` as an infinity, an efficiency outside (0, 1] makes a
/// transmission amplify the power through it, and a negative capacity, backlash,
/// friction, stiffness or damping pushes along the slip or makes the mass matrix
/// indefinite instead of dissipating. Every number must also be finite; the legitimate
/// zeros (a released clutch or belt, a gear without play, a frictionless bearing, an
/// undamped shaft) stay legal. Units are each field's own (N·m/rad stiffness, rad
/// backlash, N·m capacity, and so on).
///
/// # Panics
/// On any degenerate value above, named in the message.
pub(crate) fn validate(e: &Element) {
    match *e {
        Element::Shaft {
            stiffness, damping, ..
        } => assert!(
            stiffness.is_finite() && stiffness > 0.0 && damping.is_finite() && damping >= 0.0,
            "a shaft needs finite stiffness > 0 (N·m/rad) and finite damping >= 0 (N·m·s/rad)"
        ),
        Element::Gear {
            ratio,
            efficiency,
            backlash,
            ..
        } => assert!(
            ratio.is_finite()
                && ratio.abs() > 0.0
                && efficiency.is_finite()
                && efficiency > 0.0
                && efficiency <= 1.0
                && backlash.is_finite()
                && backlash >= 0.0,
            "a gear needs a finite non-zero ratio, an efficiency in (0, 1] and finite \
             backlash >= 0 (rad)"
        ),
        Element::Planetary {
            teeth, efficiency, ..
        } => assert!(
            teeth.is_finite()
                && teeth >= 1.0
                && efficiency.is_finite()
                && efficiency > 0.0
                && efficiency <= 1.0,
            "a planetary set needs finite teeth >= 1 and an efficiency in (0, 1]"
        ),
        Element::Belt {
            ratio,
            efficiency,
            capacity,
            ..
        } => assert!(
            ratio.is_finite()
                && ratio.abs() > 0.0
                && efficiency.is_finite()
                && efficiency > 0.0
                && efficiency <= 1.0
                && capacity.is_finite()
                && capacity >= 0.0,
            "a belt needs a finite non-zero ratio, an efficiency in (0, 1] and finite \
             capacity >= 0 (N·m)"
        ),
        Element::Clutch { capacity, .. } => assert!(
            capacity.is_finite() && capacity >= 0.0,
            "a clutch needs a finite capacity >= 0 (N·m)"
        ),
        Element::Bearing {
            viscous, coulomb, ..
        } => assert!(
            viscous.is_finite() && viscous >= 0.0 && coulomb.is_finite() && coulomb >= 0.0,
            "a bearing needs finite viscous and Coulomb friction >= 0 (N·m·s/rad, N·m)"
        ),
        Element::CrankSlider {
            crank_radius,
            pitman_len,
            ..
        } => assert!(
            crank_radius.is_finite()
                && crank_radius > 0.0
                && pitman_len.is_finite()
                && pitman_len > crank_radius,
            "a crank-slider needs a pitman longer than its crank radius"
        ),
    }
}

/// Whether element `e` is held rigid by a multiplier in grip state `grip`.
pub(crate) fn is_rigid(e: &Element, grip: Grip) -> bool {
    match *e {
        Element::Gear { backlash, .. } => backlash <= 0.0 || matches!(grip, Grip::Meshed(_)),
        Element::Planetary { .. } | Element::CrankSlider { .. } => true,
        Element::Belt { .. } | Element::Clutch { .. } => grip == Grip::Stuck,
        Element::Bearing { coulomb, .. } => coulomb > 0.0 && grip == Grip::Stuck,
        Element::Shaft { .. } => false,
    }
}

/// A rigid element's constraint, Σ row·ω = 0 (the step may add a right-hand side for a
/// crank-slider, see `step`), and its torques per unit multiplier λ (the torque it
/// carries from its first node: −λ on that node). `jac` is a crank-slider's dx/dθ
/// (m/rad) at its step's midpoint angle, 0 for other elements.
pub(crate) fn rigid(e: &Element, forward: Flow, jac: f64) -> (Terms, Terms) {
    match *e {
        Element::Gear {
            a,
            b,
            ratio,
            efficiency,
            ..
        }
        | Element::Belt {
            a,
            b,
            ratio,
            efficiency,
            ..
        } => (
            [(b, 1.0), (a, -ratio), NONE],
            [(a, -1.0), (b, through(efficiency, forward) / ratio), NONE],
        ),
        Element::Planetary {
            sun,
            ring,
            carrier,
            teeth,
            efficiency,
        } => {
            // In the carrier's frame the sun drives the ring through the planets (forward) or
            // is driven by it; the ring's torque carries the loss.
            let ring_torque = teeth * through(efficiency, forward);
            (
                [(sun, 1.0), (ring, teeth), (carrier, -(1.0 + teeth))],
                [
                    (sun, -1.0),
                    (ring, -ring_torque),
                    (carrier, 1.0 + ring_torque),
                ],
            )
        }
        Element::Clutch { a, b, .. } => ([(a, 1.0), (b, -1.0), NONE], [(a, -1.0), (b, 1.0), NONE]),
        Element::Bearing { a, .. } => ([(a, 1.0), NONE, NONE], [(a, -1.0), NONE, NONE]),
        // −jac·ω_a + v_b: at the step's midpoint speeds (the right-hand side `step`
        // adds) this is v = (dx/dθ)·ω, the derivative of the slider-crank curve.
        // Its torques are the same coefficients: τ_a = −λ·jac, F_b = +λ, by virtual
        // work (λ is the pitman force, N), so the pair does no work at midpoint
        // speeds and the step books no loss for it.
        Element::CrankSlider { a, b, .. } => {
            ([(a, -jac), (b, 1.0), NONE], [(a, -jac), (b, 1.0), NONE])
        }
        Element::Shaft { .. } => unreachable!("a shaft is compliant"),
    }
}

/// The torques of a friction element that slides (or a gear within its play): constant
/// over the step, against the slip.
pub(crate) fn sliding(e: &Element, grip: Grip, forward: Flow) -> Terms {
    let Grip::Slipping(s) = grip else {
        return [NONE; 3];
    };
    let s = f64::from(s);
    match *e {
        Element::Belt {
            a,
            b,
            ratio,
            efficiency,
            capacity,
        } => {
            let lambda = s * capacity;
            [
                (a, -lambda),
                (b, through(efficiency, forward) / ratio * lambda),
                NONE,
            ]
        }
        Element::Clutch { a, b, capacity } => [(a, -s * capacity), (b, s * capacity), NONE],
        Element::Bearing { a, coulomb, .. } => [(a, -s * coulomb), NONE, NONE],
        _ => [NONE; 3],
    }
}

/// A power through a transmission below this share of the drivetrain's torques times its
/// speeds is rounding (`grip::noise`): a differential going straight (its sun and carrier at
/// one speed), an idle alternator's belt, a stalled gear. Its direction is then not evidence:
/// taken as such, it flipped round after round (three a step, F6.4's bench), a stalled
/// motor's gear took a speed's rounding for running backwards, and either way its loss is
/// nothing.
pub(crate) const NOISE: f64 = 1e-10;

/// Where a transmission's power flows: forward when what it carries from its first node
/// (`carried`) drives it (for a planetary set, in its carrier's frame), `None` when that power
/// is at most `noise` (W). `speed` gives a node's speed (the step's midpoint: where its loss
/// is booked, so the loss it books is never negative).
pub(crate) fn flow(
    e: &Element,
    carried: f64,
    speed: impl Fn(Node) -> f64,
    noise: f64,
) -> Option<Flow> {
    let power = match *e {
        Element::Gear { a, .. } | Element::Belt { a, .. } => carried * speed(a),
        Element::Planetary { sun, carrier, .. } => carried * (speed(sun) - speed(carrier)),
        _ => return Some(Flow::Forward),
    };
    if power.abs() <= noise {
        None
    } else if power > 0.0 {
        Some(Flow::Forward)
    } else {
        Some(Flow::Backward)
    }
}

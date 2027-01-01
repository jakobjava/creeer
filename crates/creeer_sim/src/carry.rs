//! Carrying and throwing (G1.4f, ADR-0027 decision 6): how much a person holds up and how fast
//! they throw.
//!
//! Held: the most a man lifts to elbow height, 58.6 kg on average (McDaniel et al., 1,066 U.S.
//! Air Force recruits lifting an increasing weight until they could not; SD 11.2 kg), as
//! Gallagher et al. report it for NIOSH. A load is held in both hands at the elbows' height,
//! the forearms forward.
//!
//! Thrown: an overarm throw gives the object and the forearm and hand that throw it about the
//! same kinetic energy whatever its mass, the object's share m/(m + B), B a third of the forearm
//! and hand's mass (Cross 2004, five men throwing 57 g to 3.4 kg: a factor of 60 in mass, of
//! only 2.4 in speed). Its energy A was 94–179 J, 128 J on average.

use crate::character::{self, bones};
use creeer_math::glam::{DMat3, DQuat, DVec3};

mod directly;
pub use directly::{SteeredOut, SteeredPlan, SupportHit, directly, steered_alpha, steered_torque};

/// Standard gravity (m/s²).
const G: f64 = 9.806_65;
/// The most a man lifts to elbow height (kg), and so the most force his hands hold with (N).
pub const MOST_LIFTED: f64 = 58.6;
pub const STRENGTH: f64 = MOST_LIFTED * G;
/// The most torque one wrist turns a held load with (N·m: radial deviation 11.0, flexion 12.2,
/// Delp et al.), shared by the server's hands and the client's predicted grip (W3-13).
pub const WRIST: f64 = 11.0;
/// A throw's energy, shared by the object and the forearm and hand (J), and the forearm and
/// hand's share of a man's mass (2.52 %: published segment masses, as Cross takes them).
const THROW: f64 = 128.0;
const FOREARM_AND_HAND: f64 = 0.0252;
/// A man's mass (kg): the engineer without his suit and pack.
const BODY: f64 = 80.0;
/// Both arms' mass (kg): upper arm, forearm and hand, 4.94 % of a man's each (de Leva 1996).
/// The hands' strength moves them too, so even a pebble is lifted no faster than an arm moves.
pub const ARMS: f64 = 2.0 * 0.0494 * BODY;

/// The force a hand draws a tool with, stroke after stroke, out and back taken together (N), and
/// the fastest it goes (m/s). Sawing it pushes with 50 to 100 N, and the way back cuts nothing:
/// a board of 12 cm takes some 15 s, as saws are timed at (ADR-0150; 100 N both ways went through
/// it in three, "way too quick"). Far under [`STRENGTH`], which it has for one lift.
pub const DRAWN_FORCE: f64 = 40.0;
pub const HAND_SPEED: f64 = 3.0;
/// The force a hand goes round a crank with (N; ADR-0157): 5 to 15 N·m is what a brace of 13 to
/// 15 cm is turned with for long, 25 for a moment.
pub const CRANKED_FORCE: f64 = 100.0;
/// The force a hand pushes a blade over the work with, the body behind it (N; ADR-0130): what
/// a standing man pushes with one arm at elbow height, of the order of 200 N (an estimate, from
/// the push strengths ergonomics tables give; paring asks 20 to 50 N of it, end grain most).
pub const PUSHED_FORCE: f64 = 200.0;
/// What a hand pushes aside with, the body still (N): some 100 N at elbow height, in and out
/// (Chaffin's and NASA's arm strengths of a standing man, 60 to 150 N); and what of the arm goes
/// with it in a knock from the elbow (kg): the hand and a third of the forearm (a rod's inertia at
/// its end), 0.61 and 1.62 % of a man (de Leva 1996).
pub const ASIDE_FORCE: f64 = 100.0;
pub const KNOCKS_WITH: f64 = (0.0061 + 0.0162 / 3.0) * BODY;
/// What a hand laying a tool down presses or pulls with beyond its weight (N): lightly. (With all
/// of an arm's strength on what lay in its way, a saw broke a bench's batten; ADR-0129.)
pub const LAID_WITH: f64 = 40.0;

/// The least two hands spread on what they hold (m: shoulder width on a short load, each
/// holding at most half the strength; G2.10, ADR-0036): [`hands_span`] widens from here to
/// [`WIDE_HANDS`] as the load lengthens, one span law for the drawn hands and the torque.
pub const HANDS_APART: f64 = 0.4;
/// How wide two hands comfortably spread along a long part (m: a 3 m beam held ~1.1 m apart
/// turns crisply instead of lagging behind at shoulder width).
pub const WIDE_HANDS: f64 = 1.1;
/// A thing reaching this far from its middle (m: 1.5 m overall) or weighing at least
/// [`TWO_HAND_MASS`] (kg) is steered with both hands; lighter sticks and stones stay in one
/// hand. The one rule for one hand or two, shared by the server's hands and the client's
/// predicted grip (each side measuring its own faithful bounding radius of the shape).
pub const LONG: f64 = 0.75;
pub const TWO_HAND_MASS: f64 = 3.0;

/// Whether a load of bounding `radius` (m, about its middle) and `mass` (kg) takes both
/// hands when steered (`creeer_server`'s `hands.rs`; predicted client-side before the
/// server's word arrives).
pub fn two_hands(radius: f64, mass: f64) -> bool {
    radius >= LONG || mass >= TWO_HAND_MASS
}

/// The largest (m, about its middle) and the heaviest (kg: the wrist bears it a hand's breadth
/// off) thing the other hand takes up while one has something in it (ADR-0170).
pub const BESIDE: (f64, f64) = (0.45, 4.0);

/// Whether the other hand takes up a thing of bounding `radius` (m) and `mass` (kg).
pub fn beside(radius: f64, mass: f64) -> bool {
    radius <= BESIDE.0 && mass <= BESIDE.1
}

/// Below this share of its largest moment a load's least is about its own long axis: a pole,
/// held and drawn along that axis (G2.10).
pub const SLENDER: f64 = 0.1;

/// Natural two-hand span along a part of total `length` (m), clamped between shoulder width
/// ([`HANDS_APART`]) and a comfortable wide grip ([`WIDE_HANDS`]).
pub fn hands_span(length: f64) -> f64 {
    (0.5 * length).clamp(HANDS_APART, WIDE_HANDS)
}

/// The most torque two hands exert on a part of total `length` (N·m): each hand up to half of
/// [`STRENGTH`] at half of [`hands_span`].
pub fn two_hand_torque(length: f64) -> f64 {
    0.5 * STRENGTH * 0.5 * hands_span(length)
}

/// The grip's frequency (Hz): as stiff as a hand moving what it means to, critically damped
/// (`creeer_server`'s `hands.rs` grip; 14 Hz for light one-handed loads, whose wrist turns are
/// crisper). The plan's speed caps below are derived from it, not chosen: a plan point led by
/// the most the hands' tether allows (`STEERED_LEAD`) at this frequency is followed at
/// ω·lead, so a cap at ω·lead never binds before the grip's own force/torque caps do — the
/// caps are the physics (strength, wrist torque), the plan speeds are equilibrium speeds.
pub const GRIP_HZ: f64 = 8.0;
pub const GRIP_HZ_LIGHT: f64 = 14.0;
/// How far the steered plan may lead the point held (m, rad): the god-object tether of
/// [`directly`], preventing spring wind-up against obstacles.
pub const STEERED_LEAD: f64 = 0.08;
pub const STEERED_LEAD_TURN: f64 = 0.12;
pub const STEERED_LEAD_LIGHT: f64 = 0.20;
pub const STEERED_LEAD_TURN_LIGHT: f64 = 0.35;

/// How fast steered hands move a heavy held part (m/s): the grip-equilibrium speed
/// ω·lead ≈ 4.0 m/s. (Was a flat 2.0 m/s: a beam flicked across the view lagged metres
/// behind for a second, though the grip spring at its 8 cm tether could follow at twice
/// that; audit F12.) Braking (below) still brings it to rest on the aim.
pub const STEERED_FASTEST: f64 = 2.0 * std::f64::consts::PI * GRIP_HZ * STEERED_LEAD;
/// How fast steered hands turn a heavy held part (rad/s): the grip-equilibrium turn
/// ω·lead_turn ≈ 6.0 rad/s. (Was 2.85 rad/s, set only to stay under the solver's
/// 0.05 rad-per-substep turn check: that check substeps instead (`world::turn`), bounded,
/// while the hands' torque cap still binds most loads' angular acceleration.)
pub const STEERED_TURN: f64 = 2.0 * std::f64::consts::PI * GRIP_HZ * STEERED_LEAD_TURN;
/// Braking deceleration for heavy steered hand translation (m/s²).
pub const STEERED_BRAKE: f64 = 12.0;
/// Crisp wrist/arm speed, turn rate, and braking for light one-handed items (sticks, stones) so
/// turning the view moves the item with the arm rather than dragging the arm behind the item.
pub const LIGHT_FASTEST: f64 = 5.5;
pub const LIGHT_TURN: f64 = 16.0;
pub const LIGHT_BRAKE: f64 = 80.0;

/// The most the hands bring a load of `mass` (kg) with to where it is put down (N): what it weighs
/// under `g` (m/s²), what brings it to speed and to rest as they plan it, and [`LAID_WITH`] beyond
/// that for what it meets. (With all the strength of an arm on a blank of 0.7 kg that hung on a
/// vice's screw it rattled there and threw the bench about; ADR-0149.)
pub fn laid_with(mass: f64, g: f64, one_hand: bool) -> f64 {
    let brake = if one_hand { LIGHT_BRAKE } else { STEERED_BRAKE };
    mass * (g + brake) + LAID_WITH
}

/// One step of `dt` s moving a steered hold from `from` towards `to`, at most `fastest`
/// (m/s) with smooth deceleration at `brake` (m/s²) as it arrives so parts land gently.
pub fn steered_move_step_with(from: DVec3, to: DVec3, dt: f64, fastest: f64, brake: f64) -> DVec3 {
    let delta = to - from;
    let dist = delta.length();
    if dist < 1e-12 {
        return to;
    }
    let most = (2.0 * brake * dist).sqrt().min(fastest);
    from + delta.clamp_length_max(most * dt)
}

/// One step of `dt` s turning from `from` towards `to` with angular acceleration limit `alpha`
/// (rad/s²), capped at `max_turn` (rad/s): exact bang-bang stopping speed `sqrt(2·α·θ)` so
/// long beams turn briskly and stop dead on target with zero overshoot. Shared by server and
/// client (through [`directly`]'s step).
pub fn steered_turn_step_with(
    from: DQuat,
    to: DQuat,
    alpha: f64,
    max_turn: f64,
    dt: f64,
) -> (DQuat, DVec3) {
    let mut delta = (to * from.conjugate()).normalize();
    // Shortest arc: q and -q are the same rotation, and negative w would spin the long way round.
    if delta.w < 0.0 {
        delta = -delta;
    }
    let v = DVec3::new(delta.x, delta.y, delta.z);
    let s = v.length();
    if s < 1e-12 {
        return (to.normalize(), DVec3::ZERO);
    }
    let angle = 2.0 * creeer_math::det::atan2(s, delta.w);
    let ahead = v * (angle / s);
    let most = (2.0 * alpha.max(0.5) * angle).sqrt().min(max_turn);
    let spin = (ahead / dt).clamp_length_max(most);
    let step_angle = spin.length() * dt;
    let step_q = if step_angle < 1e-12 {
        DQuat::IDENTITY
    } else {
        let (sa, ca) = creeer_math::det::sin_cos(0.5 * step_angle);
        let axis = spin / spin.length();
        DQuat::from_xyzw(axis.x * sa, axis.y * sa, axis.z * sa, ca)
    };
    let next = (step_q * from).normalize();
    (next, spin)
}

/// The hands' plan of where they bring what they hold (G2.10, ADR-0036; `creeer_server`'s
/// `hands.rs`, and the client drawing its own load ahead of it): critically damped at this
/// frequency (Hz), at most this fast (m/s: peak hand speeds in reaching, 1.5–2 m/s) and turning
/// it at most this fast (rad/s).
pub const PLAN_HZ: f64 = 3.0;
pub const FASTEST: f64 = 2.0;
pub const TURNING_AT_MOST: f64 = 6.0;
/// The most the hands' plan accelerates a load of `mass` (kg) in one hand or two, under gravity
/// `g` (m/s²): half what their strength leaves over its weight gives it and the arms
/// ([`spare`]'s law), at least 0.5 m/s² (a load too heavy to lift still slides along).
pub fn plan_spare(mass: f64, g: f64, one_hand: bool) -> f64 {
    let strength = if one_hand { 0.5 } else { 1.0 } * STRENGTH;
    (0.5 * (strength - mass * g) / (mass + ARMS)).max(0.5)
}

/// The acceleration the hands lift a load of `mass` (kg) with: half what their strength leaves
/// over its weight gives it and the arms (m/s²; not positive: too heavy to lift).
pub fn spare(mass: f64) -> f64 {
    0.5 * (STRENGTH - mass * G) / (mass + ARMS)
}

/// Where a load is held, from the body's centre at `centre`, upright along `up`, facing
/// `facing` (horizontal): at the elbows' height, a forearm's length ahead of them.
pub fn held(centre: DVec3, up: DVec3, facing: DVec3) -> DVec3 {
    held_out(centre, up, facing, hold().1)
}

/// Where a load is held `ahead` m before the body's axis (farther than a forearm, the arms
/// reaching out round a load that would not otherwise clear the body).
pub fn held_out(centre: DVec3, up: DVec3, facing: DVec3, ahead: f64) -> DVec3 {
    centre + up.normalize() * hold().0 + facing.normalize_or_zero() * ahead
}

/// Where the right hand holds a tool at the body's side (a tool is carried in one hand, as the
/// catalogue's are drawn: the hand hanging as the skeleton stands), from the body's centre at
/// `centre`, upright along `up`, facing `facing` (horizontal).
pub fn at_side(centre: DVec3, up: DVec3, facing: DVec3) -> DVec3 {
    let z = facing
        .reject_from(up)
        .normalize_or(up.any_orthonormal_vector());
    let y = up.normalize();
    let x = y.cross(z);
    // The right hand's centre standing, from the body's centre (the model's frame: y up, z
    // forward).
    let hand = bones::centres()[5] - DVec3::Y * character::heights().0;
    centre + x * hand.x + y * hand.y + z * hand.z
}

/// The frame of a body facing `facing` (horizontal) about `up`: z the way it faces, y up.
pub fn facing_frame(facing: DVec3, up: DVec3) -> DQuat {
    let z = facing
        .reject_from(up)
        .normalize_or(up.any_orthonormal_vector());
    let x = up.cross(z).normalize();
    DQuat::from_mat3(&DMat3::from_cols(x, up.normalize(), z)).normalize()
}

/// How a tool carried at the side is turned from the way the body faces: its haft, its x, ahead.
/// What is `swung` by its haft has its edge, its y, in to the left, as the right arm brings it
/// round: rolled in the hands it is swung so instead.
pub fn tool_ahead(swung: bool) -> DQuat {
    if swung {
        DQuat::from_mat3(&DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y)).normalize()
    } else {
        DQuat::from_rotation_y(-std::f64::consts::FRAC_PI_2)
    }
}

/// How far before the body's axis the hands hold a load at least (m): a forearm.
pub fn forearm() -> f64 {
    hold().1
}

/// How far the forearms are raised from level carrying (rad): things are carried before the
/// chest (the user, 2026-10-29: "things are usually carried in front of the chest and not at
/// some random position close to the body"), held against it, the upper arms hanging.
const FOREARMS_RAISED: f64 = 30.0 * std::f64::consts::PI / 180.0;

/// How far above the body's centre the hands hold what they carry, and how far ahead of the
/// body's axis (m), from the skeleton standing: the elbows at the body's sides, the forearms
/// raised [`FOREARMS_RAISED`] from level.
fn hold() -> (f64, f64) {
    let (elbow, forearm) = elbows();
    let (up, ahead) = creeer_math::det::sin_cos(FOREARMS_RAISED);
    (elbow + forearm * up, forearm * ahead)
}

/// How far above the body's centre the elbows are, and the forearm's length to the hand's
/// centre (m), from the skeleton standing.
fn elbows() -> (f64, f64) {
    let joints = bones::joints();
    let at = |child: usize| {
        joints
            .iter()
            .find(|j| j.0 == child)
            .map_or(DVec3::ZERO, |j| j.2)
    };
    let centres = bones::centres();
    // The elbows (the forearms' joints) and the forearm from the elbow to the hand's centre.
    let elbow = 0.5 * (at(4) + at(10));
    // The elbows at the body's sides, the forearms swung forward level.
    let forearm = (centres[5] - at(4)).length();
    (elbow.y - character::heights().0, forearm)
}

/// How fast a man throws an object of `mass` (kg) overarm (m/s).
pub fn throw_speed(mass: f64) -> f64 {
    let b = FOREARM_AND_HAND * BODY / 3.0;
    (2.0 * THROW / (mass + b)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tennis_ball_and_a_lead_brick_fly_as_cross_measured() {
        // His throwers: the tennis ball at about 20 m/s, the 3.4 kg brick at about 8.5 (Fig. 5:
        // 19.5 and 8.5 m/s), a factor of 2.4 apart over the whole range.
        let (ball, brick) = (throw_speed(0.057), throw_speed(3.4));
        assert!((17.0..23.0).contains(&ball), "{ball} m/s");
        assert!((7.0..10.0).contains(&brick), "{brick} m/s");
        assert!((ball / brick - 2.4).abs() < 0.4, "{} times", ball / brick);
        // A 20 kg box: a toss.
        assert!(throw_speed(20.0) < 4.0);
    }

    #[test]
    fn a_load_is_carried_before_the_chest() {
        let (centre, up) = (DVec3::new(0.0, 1.0, 0.0), DVec3::Y);
        let feet = centre - up * character::heights().0;
        let p = held(centre, up, DVec3::Z);
        // Before the lower chest (the user, 2026-10-29): the breastbone's lower end is about 0.72
        // of the stature up, 1.33 m on the 1.85 m engineer (elbows about 1.1 m); a forearm, raised
        // 30°, ahead of the elbows.
        let (height, ahead) = ((p - feet).y, p.z);
        assert!((1.25..1.4).contains(&height), "{height} m up");
        assert!((0.15..0.35).contains(&ahead), "{ahead} m ahead");
        // The hands hold up what a man lifts to his elbows.
        assert!((STRENGTH - 574.7).abs() < 0.1);
    }
}

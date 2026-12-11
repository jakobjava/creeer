//! Strikes (G1.4e, ADR-0027 decision 5): a tool swung at full effort, how fast its head goes and
//! what its blow does to what it hits.
//!
//! How fast a person swings an implement depends on its moment of inertia about the handle's
//! end, not its mass: speed falls as that inertia to the power 0.27 (Cross and Bower 2006, rods
//! swung standing; softball bats 0.25, golf clubs 0.26). The constant is a person's strength:
//! here a man's of the forensic volunteers who struck down at a target as hard as they could with
//! a 1 kg steel rod 65 cm long, 23.9 m/s on average (Muggenthaler et al. 2018; men 14.0–35.5 m/s
//! over rods of 0.5–1.5 kg and 40–90 cm, Trinh et al. 2018), taken at its end. The blow is a
//! collision of the tool's effective mass at its striking point (Cross: 1/Mₑ = 1/M + b²/I_cm)
//! with the struck body's at the point struck. A swing takes the 2 s of the most efficient rhythm
//! measured for an axe or a hammer, 25–35 strokes a minute (Hannover-Münden's forestry
//! physiology, FAO): that rhythm is the whole cycle, freeing the tool and setting it again
//! included, not the wait for the first blow. The downswing is as long as the spin takes to
//! build through 120° evenly; the raise before it is as long as the hands take to bring the
//! tool overhead against its weight ([`raise_time`]), so a light tool's blow falls sooner
//! than a heavy one's and neither waits out the cycle.

use crate::carry;
use crate::tools::Tool;
use creeer_math::Frame64;
use creeer_math::det;
use creeer_math::glam::DVec3;

/// The volunteers' rod (1 kg, 0.65 m): its moment of inertia about its end (kg·m², a uniform
/// rod's mL²/3) and its spin at impact (rad/s: 23.9 m/s at its end).
const ROD_INERTIA: f64 = 1.0 * 0.65 * 0.65 / 3.0;
const ROD_SPIN: f64 = 23.9 / 0.65;
/// How the spin falls with the moment of inertia about the handle's end.
const LAW: f64 = 0.27;
/// Through how much the tool turns striking (rad): from overhead to before the body.
const DOWNSWING: f64 = 120.0 * std::f64::consts::PI / 180.0;
/// One swing, raised, struck and the tool freed and set again (s): 30 strokes a minute, the
/// sustainable rhythm measured for an axe or a hammer (FAO forestry physiology). Repeated
/// swings are gated by it; the first blow of a swing is not: it falls when this swing's own
/// raise and downswing are done ([`Swing::to_blow`]), and the rest of the cycle is freeing
/// the tool and setting it again.
pub const CYCLE: f64 = 2.0;
/// Standard gravity (m/s²), for the raise against the tool's weight.
const G: f64 = 9.806_65;
/// The least lever the raise turns about (m): a hand gripping at a tool's balance still turns
/// about the wrist a hand's breadth behind the grip, so a tool balanced in the fist does not
/// raise in no time.
const MIN_LEVER: f64 = 0.1;

/// How long the hands take to raise a tool of `mass` (kg), its centre `carry` m out from the
/// grip, overhead through the downswing's arc and stop there (s): the hands accelerate it and
/// the arms tangentially at what their spare strength leaves over its weight
/// ([`carry::plan_spare`]: half of what raising the most a man lifts, less the tool's weight,
/// shared with the arms' own mass — already net of gravity, so no second gravity term), then
/// brake as hard to rest at the top. Accelerating and braking evenly through `DOWNSWING`
/// from rest to rest, the peak turn is half the way through and the rise takes
/// `2·√(θ/α)` with α that acceleration over the lever to its centre.
pub fn raise_time(mass: f64, carry: f64) -> f64 {
    let accel = carry::plan_spare(mass, G, false);
    let alpha = accel / carry.max(MIN_LEVER);
    2.0 * (DOWNSWING / alpha).sqrt()
}

/// A tool's swing at full effort.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// Its spin at impact (rad/s), and its striking point's speed (m/s).
    pub spin: f64,
    pub speed: f64,
    /// Its kinetic energy then (J).
    pub energy: f64,
    /// Its effective mass at the striking point (kg).
    pub mass: f64,
    /// How long it is raised for, and then struck (s).
    pub raise: f64,
    pub strike: f64,
}

impl Swing {
    /// From the swing's start to its blow (s): its own raise and downswing (never half a
    /// cycle by fiat: a bow saw's blow falls sooner than a pickaxe's, by their masses).
    pub fn to_blow(&self) -> f64 {
        self.raise + self.strike
    }

    /// How long the whole swing is drawn, retained and gated (s): the sustainable
    /// [`CYCLE`] for ordinary tools; for a very heavy held thing whose raise alone outlasts
    /// it, the blow plus one downswing to free the tool (`strike` again: freeing is a
    /// pull-out through much the same arc at much the same pace — no freeing time is
    /// measured per tool, ADR-0054 Limits). One span for server and client alike, so a
    /// heavy blow falls after the cycle on both, drawn and heard, never clamped inside it.
    pub fn span(&self) -> f64 {
        CYCLE.max(self.to_blow() + self.strike)
    }

    /// Where in its swing (`animate::upper::swing`) this swing is, `seconds` after it began:
    /// raising until its downswing (−1 to 0), striking (0 to 1, the head's angle as the
    /// square of the time: its spin builds evenly), freeing the tool after the blow
    /// (1 to 2); none outside its [`Swing::span`]. The one mapping the client draws by and
    /// the server gates by.
    pub fn progress(&self, seconds: f64) -> Option<f64> {
        let blow = self.to_blow();
        let span = self.span();
        Some(match seconds {
            t if !(0.0..span).contains(&t) => return None,
            t if t < self.raise => t / self.raise - 1.0,
            t if t < blow => {
                let x = (t - self.raise) / self.strike;
                x * x
            }
            t => 1.0 + (t - blow) / (span - blow),
        })
    }
}

/// Where `point` (m, world) stands when its body has been carried from frame `was` to
/// frame `now`: the point in the body's own frame, as the server judges it (its node
/// frame at the blow) — translation and rotation together, never translation alone.
pub fn carried_to(point: DVec3, was: Frame64, now: Frame64) -> DVec3 {
    now.transform_point(was.inverse().transform_point(point))
}

/// What a client's prediction of its own blow does when the server's report for that
/// swing arrives after the predicted sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlowCorrection {
    /// Prediction and report agree: nothing more sounds.
    Agrees,
    /// Predicted a miss (its whoosh is sounding, and can be stopped), the server landed
    /// it: stop the whoosh and sound the blow on what it struck.
    ReplaceWhoosh,
    /// Predicted landed (its thud has sounded; a struck body's ring cannot be recalled),
    /// the server missed it: no second sound is added.
    AlreadySounded,
    /// Nothing has sounded yet: the report sounds alone.
    SoundAlone,
}

/// The correction for a blow predicted `landed` (none: not yet sounded) whose server
/// report says `missed`: one swing is heard once.
pub fn correction(predicted: Option<bool>, missed: bool) -> BlowCorrection {
    match predicted {
        None => BlowCorrection::SoundAlone,
        Some(true) if missed => BlowCorrection::AlreadySounded,
        Some(false) if !missed => BlowCorrection::ReplaceWhoosh,
        Some(_) => BlowCorrection::Agrees,
    }
}

/// `tool` swung at full effort.
pub fn swing(tool: &Tool) -> Swing {
    swing_of(tool.mass, tool.gyration, tool.carry, tool.strike)
}

/// Anything swung at full effort about its grip (G1.6d: a made tool, a stone in the fist): of
/// `mass` (kg), radius of gyration `gyration` about the grip, its centre of mass `carry` out and
/// striking `reach` out (m).
pub fn swing_of(mass: f64, gyration: f64, carry: f64, reach: f64) -> Swing {
    let inertia = mass * gyration * gyration;
    let spin = ROD_SPIN * det::pow(ROD_INERTIA / inertia, LAW);
    // About its centre of mass, and the striking point's lever there.
    let centre = inertia - mass * carry * carry;
    let lever = reach - carry;
    let strike = 2.0 * DOWNSWING / spin;
    Swing {
        spin,
        speed: spin * reach,
        energy: 0.5 * inertia * spin * spin,
        mass: 1.0 / (1.0 / mass + lever * lever / centre),
        raise: raise_time(mass, carry),
        strike,
    }
}

/// The impulse a blow at `speed` (m/s) of a tool of effective mass `tool` gives a body of
/// effective mass `body` there (N·s), bouncing back by `restitution`.
pub fn impulse(speed: f64, tool: f64, body: f64, restitution: f64) -> f64 {
    (1.0 + restitution) * speed / (1.0 / tool + 1.0 / body)
}

#[cfg(test)]
#[path = "strike_tests.rs"]
mod tests;

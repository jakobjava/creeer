//! Stepping up to what the hand does not reach from here: to take it up (ADR-0140), or to lay down
//! there what is held (ADR-0144).

use creeer_math::glam::{DQuat, DVec3};
use creeer_server::Connection;

/// The hand this short of where it is to be (m), the player steps up to it, so fast (m/s) and for
/// so long at most (s).
pub(super) const SHORT: f64 = 0.02;
pub(super) const STEPS: f64 = 1.6;
const STEPPING: f64 = 1.5;
/// Once under way (s), they stop where stepping on brings the hand no nearer: by less than this
/// (m) from one look to the next.
const UNDER_WAY: f64 = 0.35;
const NEARER: f64 = 0.01;
/// Stepping up, the body keeps this far (m, from its middle) off what is in its way, as wide either
/// side (m), felt for this far under what it goes to (m: what that lies on, and its legs) but no
/// lower over the ground than this (m); goes round it by so many parts of so much (rad), and looks
/// again this often (s).
const CLEAR: f64 = 0.36;
const WIDE: f64 = 0.32;
const UNDER: [f64; 2] = [0.03, 0.35];
const LOWEST: f64 = 0.2;
const ROUND: (u32, f64) = (5, 0.26);
const AGAIN: f64 = 0.1;
/// To what they go down for they step this near (m, level): bent out farther over it, no hand
/// turns there.
const DOWN_BY: f64 = 0.55;
/// And back from what is nearer than this (m, level), gone down for it farther than this (m): it
/// lay under their knees.
const UNDER_KNEES: f64 = 0.25;
pub(super) const LOW: f64 = 0.3;
/// So near where they come to a stand (m) they slow down, to this part of their pace at the least:
/// a body at a walk comes to a stand in 0.4 m. (Told to stop only there, they went on over what
/// they laid down, and stood in the hearth; 2026-12-31.)
const SLOWS: f64 = 0.5;
const SLOWEST: f64 = 0.3;
/// What stands this much over their feet (m), their toes so far before them (m), is trodden on only
/// if the arms do not reach over it.
const STEP: f64 = 0.025;
const TOES: f64 = 0.2;

/// How far the body goes down for what is `above` its feet (m): not at all for what lies as high as
/// a table, on its haunches for what lies on the ground. (With the trunk's bend alone the hand
/// stopped half a metre over a saw on the ground, and that flew up into it; the user, 2026-12-25.)
pub(crate) fn goes_down(above: f64) -> f64 {
    const TABLE: f64 = 0.75;
    const HAUNCHES: f64 = 0.6;
    (0.8 * (TABLE - above)).clamp(0.0, HAUNCHES)
}

/// Where a body at `me` stands once it has stepped up to what is at `at`, if it goes down for it.
pub(crate) fn stands_for(me: DVec3, at: DVec3) -> DVec3 {
    let out = (at - me).reject_from(me.normalize());
    if down_to(me, at) <= LOW {
        return me;
    }
    let level = out.length();
    me + out.normalize_or_zero() * (level - level.clamp(UNDER_KNEES, DOWN_BY))
}

/// How far a body at `me` goes down for what is at `at` (m).
pub(crate) fn down_to(me: DVec3, at: DVec3) -> f64 {
    let feet = me - me.normalize() * creeer_sim::character::heights().0;
    goes_down((at - feet).dot(me.normalize()))
}

/// How the player steps up to something.
#[derive(Clone, Copy, Debug)]
pub(super) struct StepsUp {
    /// How far short the hand was at the last look (m), and for how long they have stepped (s).
    nearest: f64,
    stepped: f64,
    /// Which way they go now; none: they stand.
    pub way: DVec3,
    /// Gone down for it, how near to it they stand at the least and at the most (m, level).
    stands: (f64, f64),
}

impl Default for StepsUp {
    fn default() -> Self {
        Self {
            nearest: f64::INFINITY,
            stepped: 0.0,
            way: DVec3::ZERO,
            stands: (UNDER_KNEES, DOWN_BY),
        }
    }
}

impl StepsUp {
    /// To stand that near to it at the least and at the most (m, level), gone down for it.
    pub fn standing(stands: (f64, f64)) -> Self {
        Self {
            stands,
            ..Self::default()
        }
    }

    /// Whether they are as near to what they go down for as they step to it. (Looked at but ten
    /// times a second, they stopped anywhere up to 17 cm nearer, on their knees over it.)
    pub fn is_near(&self, c: &Connection, at: DVec3) -> bool {
        c.avatar().is_some_and(|a| {
            let out = (at - a.position).reject_from(a.position.normalize());
            let near = self.stands.0 - SHORT..self.stands.1 + SHORT;
            down_to(a.position, at) > LOW && near.contains(&out.length())
        })
    }

    /// They step on for `dt` to what is at `at`, the hand `short` of it from here (m). False: they
    /// are as near as they get.
    pub fn on(&mut self, short: f64, dt: f64, c: &Connection, at: DVec3) -> bool {
        let Some(me) = c.avatar().map(|a| a.position) else {
            return false;
        };
        let up = me.normalize();
        let out = (at - me).reject_from(up);
        let (level, down) = (out.length(), down_to(me, at));
        // (So near it, stepping up brings the hand no nearer; and a place that is always so far
        // before the feet they walked after.)
        let near = level - self.stands.1;
        // (Over what lies before their feet the arms reach out, if they go so far.)
        let over = down > LOW && near > 0.0 && treads_on(c, (me, up), out, near);
        let mut short = if over {
            near.min(short)
        } else if down > LOW {
            near
        } else {
            short
        };
        let mut to = at;
        if down > LOW && level < self.stands.0 - SHORT && level > 0.0 {
            (short, to) = (self.stands.0 - level, at - 2.0 * out);
        }
        if short <= SHORT || self.stepped >= STEPPING {
            self.way = DVec3::ZERO;
            return false;
        }
        if (self.stepped / AGAIN).ceil() < ((self.stepped + dt) / AGAIN).ceil() {
            let nearer = self.nearest - short > NEARER || self.stepped < UNDER_WAY;
            self.way = if nearer {
                free_way(c, (me, up), to)
            } else {
                DVec3::ZERO
            };
            self.nearest = short;
        }
        if down > LOW {
            self.way = self.way.normalize_or_zero() * (short / SLOWS).clamp(SLOWEST, 1.0);
        }
        self.stepped = if self.way == DVec3::ZERO {
            STEPPING // (No nearer from here: as far as the arm goes.)
        } else {
            self.stepped + dt
        };
        true
    }
}

/// Whether a body at `me` comes to tread on some thing, going on `far` along `out` (m).
fn treads_on(c: &Connection, (me, up): (DVec3, DVec3), out: DVec3, far: f64) -> bool {
    let (tall, out) = (creeer_sim::character::heights().0, out.normalize_or_zero());
    [0.0, 0.5, 1.0].iter().any(|part| {
        let from = me + out * (TOES + part * far);
        c.aim(from, -up, tall - STEP)
            .is_some_and(|a| a.body.is_some())
    })
}

/// The way a body at `me` steps nearer to `at`: straight there, or as little beside it as takes it
/// past what is in between; none if nothing does.
fn free_way(c: &Connection, (me, up): (DVec3, DVec3), at: DVec3) -> DVec3 {
    let to = (at - me).reject_from(up).normalize_or_zero();
    let lowest = LOWEST - creeer_sim::character::heights().0;
    let free = |way: &DVec3| {
        let side = up.cross(*way);
        UNDER.iter().all(|under| {
            let from = me + up * ((at - me).dot(up) - under).max(lowest);
            [0.0, WIDE, -WIDE]
                .iter()
                .all(|off| c.aim(from + side * *off, *way, CLEAR).is_none())
        })
    };
    (0..=2 * ROUND.0)
        .map(|k| {
            let round = f64::from(k.div_ceil(2)) * ROUND.1;
            DQuat::from_axis_angle(up, if k % 2 == 0 { round } else { -round }) * to
        })
        .find(free)
        .unwrap_or(DVec3::ZERO)
}

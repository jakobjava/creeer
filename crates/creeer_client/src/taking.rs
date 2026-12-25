//! Picking a tool up (ADR-0140): putting it down backwards. The hand goes to the handle where the
//! tool lies, the fingers open; it is taken hold of when the hand is there, not before; then it
//! goes up, over and to the player's side the way it is laid down (`Laying`), run from its end.
//! (Taken hold of at the click, it was at the side that same moment; the user, 2026-12-25:
//! "picking up does not have an animation".)

use super::Holding;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::{Command, Hold, Target};
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::Laying;
use creeer_sim::{carry, reach};
use std::time::{Duration, Instant};

/// The fastest the hand goes to the handle (m/s), and the least and most it takes (s).
const PACE: f64 = 2.6;
const REACHES: (f64, f64) = (0.35, 0.75);
/// How much longer its way is than a straight one: up and over what the tool lies on.
const CURVED: f64 = 1.35;
/// The most a least-jerk movement's speed is, of its mean.
const PEAK: f64 = 1.875;
/// Lifted, it goes so much faster than it is laid down: nothing has to be met.
const QUICKER: f64 = 1.4;
/// So near the end of its way (`Laying::over`) the arm just hangs again, the tool in its fist.
const HANGS: f64 = 0.6;
/// The hand this short of the handle (m), the player steps up to it, so fast (m/s) and for so
/// long at most (s); it is held out meanwhile, so far on its way (of its time).
const SHORT: f64 = 0.02;
const STEPS: f64 = 1.6;
const STEPPING: f64 = 1.5;
const HELD_OUT: f64 = 0.45;
/// Once under way (s), they stop where stepping on brings the hand no nearer: by less than this
/// (m) from one look to the next.
const UNDER_WAY: f64 = 0.35;
const NEARER: f64 = 0.01;
/// Stepping up, the body keeps this far (m, from its middle) off what is in its way, as wide either
/// side (m), felt for this far under what is taken (m: what it lies on, and its legs); goes round
/// it by so many parts of so much (rad), and looks again this often (s).
const CLEAR: f64 = 0.36;
const WIDE: f64 = 0.32;
const UNDER: [f64; 2] = [0.03, 0.35];
const ROUND: (u32, f64) = (5, 0.26);
const AGAIN: f64 = 0.1;
/// Taken hold of so far into the reach (of its time): the hand is a millimetre or two off it.
const HAS_IT: f64 = 0.92;
/// Farther from it than this past the placing reach (m), the player has gone away.
const GONE: f64 = 0.3;
/// Not in the hands after so long, it was refused.
const REFUSED: Duration = Duration::from_millis(1500);

/// How far it is taken.
#[derive(Clone, Copy, Debug)]
enum Stage {
    /// The hand on its way there.
    Reaches,
    /// Asked for, since then.
    Asked(Instant),
    /// Lifted from where it lay (the world's frame) for so long (s).
    Lifts { lay: (DVec3, DQuat), time: f64 },
}

/// What a player asks for while a tool is on its way up: done once it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    /// To work with it.
    Works,
    /// To put it down, G still held or not.
    Lays { held: bool },
}

/// A taking-up under way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taking {
    id: EntityId,
    /// Where it was aimed at, and its handle (its frame, m), as thick; how far it reaches from
    /// its middle (m).
    aimed: DVec3,
    grip: DVec3,
    radius: f64,
    far: f64,
    stage: Stage,
    /// For how long the hand has been on its way, and how long that takes (s).
    time: f64,
    takes: f64,
    /// How far round the handle the hand comes to it (rad), once that is chosen; how far short of
    /// it the hand is from here (m), and was at the last look, for how long the player has stepped up to it (s) and which way.
    rolled: Option<f64>,
    short: f64,
    nearest: f64,
    stepped: f64,
    way: DVec3,
    /// What was asked for meanwhile.
    then: Option<Then>,
    /// The way the player faces, and when it was last seen to.
    facing: DVec3,
    last: Instant,
}

/// Where a tool carried at the side of the body has its middle (off the body's), and how it is
/// turned: as the server's hands have it.
fn at_side(c: &Connection, facing: DVec3, grip: DVec3) -> Option<(DVec3, DQuat)> {
    let me = c.avatar()?;
    let up = me.position.normalize();
    let hand = carry::at_side(me.position, up, facing) - me.position;
    let turn = (carry::facing_frame(facing, up) * carry::tool_ahead()).normalize();
    Some((hand - turn * grip, turn))
}

/// The way a body at `me` steps nearer to `at`: straight there, or as little beside it as takes it
/// past what is in between; none if nothing does.
fn free_way(c: &Connection, (me, up): (DVec3, DVec3), at: DVec3) -> DVec3 {
    let to = (at - me).reject_from(up).normalize_or_zero();
    let free = |way: &DVec3| {
        let side = up.cross(*way);
        UNDER.iter().all(|under| {
            let from = me + up * ((at - me).dot(up) - under);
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

impl Holding {
    /// Begins to take up the tool `id`, aimed at `point`; false for what has no handle.
    pub(crate) fn begin_taking(&mut self, id: EntityId, point: DVec3, c: &Connection) -> bool {
        let begun = || {
            let (look, pose) = (c.items.get(&id)?, c.poses().get(&id).copied()?);
            let grip = look.grip?;
            let (lo, hi) = crate::take::outline(&look.parts)?;
            let handle = pose.position + pose.orientation * grip;
            let facing = handle - c.avatar()?.position;
            let (side, turn) = at_side(c, facing, grip)?;
            let way = (handle - c.avatar()?.position - side - turn * grip).length();
            Some(Taking {
                id,
                aimed: pose.orientation.inverse() * (point - pose.position),
                grip,
                radius: crate::people_held::haft(&look.parts, grip),
                far: 0.5 * (hi - lo).length(),
                stage: Stage::Reaches,
                time: 0.0,
                takes: (PEAK * CURVED * way / PACE).clamp(REACHES.0, REACHES.1),
                rolled: None,
                short: 0.0,
                nearest: f64::INFINITY,
                stepped: 0.0,
                way: DVec3::ZERO,
                then: None,
                facing,
                last: Instant::now(),
            })
        };
        if self.placing.is_some() || self.load.is_some() {
            return false;
        }
        self.taking = begun();
        self.taking.is_some()
    }

    /// G again: the hand goes back; or what it has already is put down once it is up. Whether that
    /// was what G was for.
    pub(crate) fn takes_g(&mut self) -> bool {
        let Some(t) = &mut self.taking else {
            return false;
        };
        if matches!(t.stage, Stage::Lifts { .. }) {
            t.then = Some(Then::Lays { held: true });
        } else {
            self.taking = None;
        }
        true
    }

    /// G let go while a tool is being taken up.
    pub(super) fn lets_g_go(&mut self) {
        let then = self.taking.as_mut().and_then(|t| t.then.as_mut());
        if let Some(Then::Lays { held }) = then {
            *held = false;
        }
    }

    /// A click while a tool is being taken up: it is for that tool, once it is up.
    pub(crate) fn takes_click(&mut self) -> bool {
        self.taking
            .iter_mut()
            .for_each(|t| t.then = Some(Then::Works));
        self.taking.is_some()
    }

    /// Whether a tool is being taken up.
    #[cfg(test)]
    pub(crate) fn is_taking(&self) -> bool {
        self.taking.is_some()
    }

    /// What was asked for while the tool was on its way up, now that it is.
    pub(crate) fn now_due(&mut self) -> Option<Then> {
        self.due.take()
    }

    /// A frame of taking a tool up: the hold that lifts it, once it is in the hand.
    pub(super) fn take(&mut self, c: &mut Connection, facing: DVec3) -> Option<Hold> {
        let mut t = self.taking.take()?;
        t.facing = facing;
        let now = Instant::now();
        let dt = now.duration_since(std::mem::replace(&mut t.last, now));
        let dt = dt.as_secs_f64();
        let (pose, me) = (c.poses().get(&t.id).copied()?, c.avatar()?.position);
        let up = me.normalize();
        let mine = c.own_load() == Some(t.id);
        let handle = pose.position + pose.orientation * t.grip;
        let mut hold = None;
        match &mut t.stage {
            Stage::Reaches => {
                if (handle - reach::eye(me, up)).length() > reach::PLACING + GONE {
                    return None;
                }
                t.time += dt;
                if t.short <= SHORT || t.stepped >= STEPPING {
                    t.way = DVec3::ZERO;
                } else {
                    t.time = t.time.min(HELD_OUT * t.takes);
                    if (t.stepped / AGAIN).ceil() < ((t.stepped + dt) / AGAIN).ceil() {
                        let nearer = t.nearest - t.short > NEARER || t.stepped < UNDER_WAY;
                        t.way = free_way(c, (me, up), handle) * f64::from(u8::from(nearer));
                        t.nearest = t.short;
                    }
                    t.stepped = if t.way == DVec3::ZERO {
                        STEPPING // (No nearer from here: as far as the arm goes.)
                    } else {
                        t.stepped + dt
                    };
                }
                if t.time > HAS_IT * t.takes {
                    self.predict_grab(Some(t.id), None);
                    c.command(Command::Grab(Target {
                        body: Some(t.id),
                        at: pose.position + pose.orientation * t.aimed,
                        seen: c.drawn_at(),
                    }));
                    t.stage = Stage::Asked(now);
                }
            }
            Stage::Asked(since) => {
                t.time += dt;
                let refused = c.refused.as_ref().is_some_and(|(_, at)| *at >= *since);
                if mine {
                    let lay = (pose.position, pose.orientation);
                    t.stage = Stage::Lifts { lay, time: 0.0 };
                    hold = Some(steers(pose.position - me, pose.orientation));
                } else if refused || now.duration_since(*since) > REFUSED {
                    return None;
                }
            }
            Stage::Lifts { lay, time } => {
                if !mine {
                    return None;
                }
                if c.steers() {
                    *time += QUICKER * dt;
                }
                let (spot, flat) = *lay;
                let (left, laying) = t.laying(c)?;
                if left <= 0.0 {
                    self.due = t.then;
                    return None;
                }
                let (at, turn, _) = laying.now(spot - me, flat, up);
                hold = Some(steers(at, turn));
            }
        }
        self.taking = Some(t);
        hold
    }

    /// Where the hand is on a tool it takes up, for its arm.
    pub(super) fn taking_up(&self, c: &Connection) -> Option<crate::animate::Work> {
        let t = self.taking.as_ref()?;
        let pose = c.poses().get(&t.id).copied()?;
        let on =
            |at: DVec3, turn: DQuat| crate::work_view::gripped(at + turn * t.grip, turn, t.radius);
        let (at, rolled) = (on(pose.position, pose.orientation), t.rolled.unwrap_or(0.0));
        Some(match t.stage {
            Stage::Lifts { lay, .. } => {
                let me = c.avatar()?.position;
                let (_, laying) = t.laying(c)?;
                let gone = laying.over(lay.0 - me, lay.1, me.normalize());
                let side = me + laying.from + laying.hung * t.grip;
                crate::animate::Work {
                    round: rolled * gone,
                    bound: Some((on(lay.0, lay.1).grip, gone)),
                    hangs: Some((side, 1.0 - (gone / HANGS).min(1.0))),
                    ..at
                }
            }
            _ => crate::animate::Work {
                round: rolled,
                bound: Some((at.grip, 1.0)),
                comes: Some((t.time / t.takes).min(1.0)),
                ..at
            },
        })
    }

    /// Where the handle of what is being taken up lay: the eyes stay there.
    pub(crate) fn takes_from(&self, c: &Connection) -> Option<DVec3> {
        let t = self.taking.as_ref()?;
        let (at, turn) = match t.stage {
            Stage::Lifts { lay, .. } => lay,
            _ => (c.poses().get(&t.id)).map(|p| (p.position, p.orientation))?,
        };
        Some(at + turn * t.grip)
    }

    /// The steps (m/s) of a player who means to go `walk`: up to what they take, if they stand.
    pub(crate) fn steps_up(&self, walk: DVec3) -> DVec3 {
        match self.taking {
            Some(t) if walk == DVec3::ZERO => t.way * STEPS,
            _ => walk,
        }
    }

    /// Chooses how far round the handle the hand comes to a tool just begun to be taken up, once;
    /// and sees how far short of it the hand is.
    pub(super) fn take_easily(
        &mut self,
        camera: &Camera,
        c: &Connection,
        animator: &crate::animate::Animator,
    ) {
        let Some(Taking {
            stage: Stage::Reaches,
            rolled,
            ..
        }) = self.taking
        else {
            return;
        };
        let (Some(work), Some(me)) = (self.taking_up(c), c.avatar()) else {
            return;
        };
        let up = me.position.normalize();
        let forward = camera.forward().reject_from(up).normalize_or(DVec3::X);
        let (roll, short) = animator.takes((me.position, up, forward), &work, rolled);
        if let Some(t) = &mut self.taking {
            (t.rolled, t.short) = (Some(roll), short);
        }
    }
}

impl Taking {
    /// The way it goes to the side, as if it were laid down from there: how long is left (s), and
    /// that way as far from its end as it has been lifted.
    fn laying(&self, c: &Connection) -> Option<(f64, Laying)> {
        let Stage::Lifts { lay, time } = self.stage else {
            return None;
        };
        let me = c.avatar()?.position;
        let (from, hung) = at_side(c, self.facing, self.grip)?;
        let mut laying = Laying {
            from,
            hung,
            grip: self.grip,
            reach: self.far,
            time: 0.0,
        };
        let left = laying.lasts(lay.0 - me, lay.1, me.normalize()) - time;
        laying.time = left.max(0.0);
        Some((left, laying))
    }
}

/// A hold that has it at `offset` from the body, turned `turn`.
fn steers(offset: DVec3, turn: DQuat) -> Hold {
    Hold {
        offset,
        turn,
        steady: false,
    }
}

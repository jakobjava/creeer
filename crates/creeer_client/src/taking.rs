//! Picking a tool up (ADR-0140): putting it down backwards. The hand goes to the handle where the
//! tool lies, the fingers open; it is taken hold of when the hand is there, not before; then it
//! goes up, over and to the player's side the way it is laid down (`Laying`), run from its end.
//! (Taken hold of at the click, it was at the side that same moment; the user, 2026-12-25:
//! "picking up does not have an animation".)

use super::Holding;
use super::stepping_up::{STEPS, StepsUp, down_to};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Hold, Target};
use creeer_server::Connection;
use creeer_server::client::Laying;
use creeer_sim::{carry, reach};
use std::time::{Duration, Instant};

#[path = "taking_from.rs"]
mod from;
pub(crate) use from::Of;

/// The fastest the hand goes to the handle (m/s), and the least and most it takes (s).
const PACE: f64 = 2.1;
const REACHES: (f64, f64) = (0.4, 0.95);
/// And for how much longer going down for it all the way (m, s).
const DOWN: f64 = 0.6;
/// How much longer its way is than a straight one: up and over what the tool lies on.
const CURVED: f64 = 1.35;
/// The most a least-jerk movement's speed is, of its mean.
const PEAK: f64 = 1.875;
/// Lifted, it goes so much faster than it is laid down: nothing has to be met.
const QUICKER: f64 = 1.65;
/// It is steered on so much longer (s) once it was to be at the side, for the hands to have it there.
const RESTS: f64 = 0.05;
/// What is lifted goes to the side at so much (m/s) at best, and is there when so near (m); its way
/// is told no sooner than it can follow, but at so much of its time at least.
const FOLLOWS: f64 = 1.6;
const THERE: f64 = 0.1;
const WAITS: f64 = 0.2;
/// So near the end of its way (`Laying::over`) the arm just hangs again, the tool in its fist.
const HANGS: f64 = 0.6;
/// The player stepping up to it, the hand is held out so far on its way (of its time).
const HELD_OUT: f64 = 0.45;
/// Taken hold of so far into the reach (of its time): the hand is a millimetre or two off it. So
/// long before that they tell how they will hold it (`TELLS`, s).
const TELLS: f64 = 0.25;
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
    of: Of,
    /// Where it is, and how turned.
    pose: (DVec3, DQuat),
    /// Where it was aimed at, and its handle (its frame, m), as thick, and whether it lies
    /// slantwise in the fist; how far it reaches from its middle (m).
    aimed: DVec3,
    grip: DVec3,
    radius: f64,
    slant: bool,
    far: f64,
    stage: Stage,
    /// For how long the hand has been on its way, and how long that takes (s).
    time: f64,
    takes: f64,
    /// How far round the handle the hand comes to it (rad), once that is chosen, and how far the
    /// trunk turns with it (rad); how far short of it the hand is from here (m), and how the player
    /// steps up to it.
    rolled: Option<f64>,
    twist: f64,
    short: f64,
    steps: StepsUp,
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

impl Holding {
    /// Begins to take up the tool `of`, aimed at `point`; false for what has no handle.
    pub(crate) fn begin_taking(&mut self, of: Of, point: DVec3, c: &Connection) -> bool {
        let begun = || {
            let (parts, grip) = match of {
                Of::Body(id) => c.items.get(&id).map(|l| (&l.parts, l.grip))?,
                Of::Lying(id) => c.laid.get(&id).map(|l| (&l.parts, l.grip))?,
            };
            let (grip, pose) = (grip?, of.pose(c)?);
            let (lo, hi) = crate::take::outline(parts)?;
            let handle = pose.0 + pose.1 * grip;
            let facing = handle - c.avatar()?.position;
            let (side, turn) = at_side(c, facing, grip)?;
            let way = (handle - c.avatar()?.position - side - turn * grip).length();
            Some(Taking {
                of,
                pose,
                aimed: pose.1.inverse() * (point - pose.0),
                grip,
                radius: crate::people_held::haft(parts, grip),
                slant: matches!(
                    crate::people_held::carried(parts, grip),
                    crate::animate::Hold::Slant(_)
                ),
                far: 0.5 * (hi - lo).length(),
                stage: Stage::Reaches,
                time: 0.0,
                takes: (PEAK * CURVED * way / PACE).clamp(REACHES.0, REACHES.1)
                    + DOWN * down_to(c.avatar()?.position, handle),
                rolled: None,
                twist: 0.0,
                short: 0.0,
                steps: StepsUp::default(),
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
        let me = c.avatar()?.position;
        let up = me.normalize();
        let mine = t.is_mine(c);
        match t.of.pose(c) {
            Some(pose) => t.pose = pose,
            // (Asked for, what lay there is not lying any more, and no body yet.)
            None if matches!((&t.of, &t.stage), (Of::Lying(_), Stage::Asked(_))) => {}
            None => return None,
        }
        let (at, turn) = t.pose;
        let handle = at + turn * t.grip;
        let mut hold = None;
        let follows = t.follows(c);
        match &mut t.stage {
            Stage::Reaches => {
                if (handle - reach::eye(me, up)).length() > reach::PLACING + GONE {
                    return None;
                }
                t.time += dt;
                if t.steps.on(t.short, dt, c, handle) {
                    t.time = t.time.min(HELD_OUT * t.takes);
                }
                // (Told already how it is held, once it is: where it lies. The server hears the
                // asking at once but the inputs in their turn, and hung it at their side till
                // then: up to 12 cm off, without the hand.)
                if t.time > HAS_IT * t.takes - TELLS {
                    hold = Some(steers(at - me, turn));
                }
                if t.time > HAS_IT * t.takes {
                    c.command(match t.of {
                        Of::Body(id) => {
                            self.predict_grab(Some(id), None);
                            Command::Grab(Target {
                                body: Some(id),
                                at: at + turn * t.aimed,
                                seen: c.drawn_at(),
                            })
                        }
                        Of::Lying(loose) => {
                            self.predict_grab(None, Some(loose));
                            Command::Pick {
                                loose,
                                pocket: false,
                            }
                        }
                    });
                    t.stage = Stage::Asked(now);
                }
            }
            Stage::Asked(since) => {
                t.time += dt;
                hold = Some(steers(t.pose.0 - me, t.pose.1));
                let refused = c.refused.as_ref().is_some_and(|(_, at)| *at >= *since);
                if mine {
                    t.stage = Stage::Lifts {
                        lay: t.pose,
                        time: 0.0,
                    };
                } else if refused || now.duration_since(*since) > REFUSED {
                    return None;
                }
            }
            Stage::Lifts { lay, time } => {
                if !mine {
                    return None;
                }
                if c.steers() {
                    *time += QUICKER * follows * dt;
                }
                let (spot, flat) = *lay;
                let (left, laying) = t.laying(c)?;
                if left <= -RESTS {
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
        let pose = t.of.pose(c).unwrap_or(t.pose);
        let me = c.avatar()?.position;
        let on = |at: DVec3, turn: DQuat| {
            let handle = at + turn * t.grip;
            crate::animate::Work {
                slant: t.slant,
                twist: t.twist,
                down: down_to(me, handle),
                ..crate::work_view::gripped(handle, turn, t.radius)
            }
        };
        let (at, rolled) = (on(pose.0, pose.1), t.rolled.unwrap_or(0.0));
        Some(match t.stage {
            Stage::Lifts { lay, .. } => {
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
            _ => t.of.pose(c).unwrap_or(t.pose),
        };
        Some(at + turn * t.grip)
    }

    /// The steps (m/s) of a player who means to go `walk`: up to what they take, or to where they
    /// lay it, if they stand.
    pub(crate) fn steps_up(&mut self, walk: DVec3) -> DVec3 {
        if walk != DVec3::ZERO {
            if let Some(p) = &mut self.placing {
                p.walked();
            }
            return walk;
        }
        let lays = self.placing.as_ref().map(|p| p.steps.way);
        let way = self
            .taking
            .map(|t| t.steps.way)
            .or(self.steps_to_tip())
            .or(lays);
        way.unwrap_or_default() * STEPS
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

    /// How fast its way to the side is told on, of its time, for what is lifted to be there with it.
    /// (Told by the clock alone the arm hung at the side while a saw was 30 cm from there yet;
    /// measured 2026-12-30.)
    fn follows(&self, c: &Connection) -> f64 {
        let (Some((left, laying)), Some(me)) = (self.laying(c), c.avatar()) else {
            return 1.0;
        };
        let far = (self.pose.0 - me.position - laying.from).length();
        if far < THERE {
            return 1.0;
        }
        (left / QUICKER * FOLLOWS / far).clamp(WAITS, 1.0)
    }
}

/// A hold that has it at `offset` from the body, turned `turn`.
fn steers(offset: DVec3, turn: DQuat) -> Hold {
    Hold {
        offset,
        turn,
        steady: false,
        lays: false,
    }
}

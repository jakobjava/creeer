//! Putting down (ADR-0036, amended 2026-12-21): G brings what is held to where the crosshair
//! is and lets it go there. Tapped, it goes to where was aimed then; held, it follows the
//! crosshair until G is let go, a little over its place, and the wheel turns the way it is to lie
//! (`placing_round.rs`, ADR-0143). Farther than the arm goes, the player steps up to there; with
//! nothing within reach where they look, it is laid on the ground before them (ADR-0144).

use super::Holding;
use super::stepping_up::{StepsUp, down_to};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Hold};
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::{InVice, Laying, Rests};
use shaft::Home;
use std::time::{Duration, Instant};

/// So near its place (m) it is let go.
const THERE: f64 = 0.012;
/// How steeply it comes down on its place (rise over run), and the most it is over it (m).
const COMES_DOWN: f64 = 0.5;
const OVER: f64 = 0.15;
/// And so steeply from high over it.
const ACROSS: f64 = 5.0;
/// Moving slower than this (m/s) it has come to rest: there, or against what is in its way.
const STILL: f64 = 0.03;
/// So nearly turned as it is to lie (rad), and turning slower than this (rad/s), likewise.
const SQUARE: f64 = 0.05;
const TURNING: f64 = 0.3;
/// The least time the hands try (s) before what stops them counts, and the most.
const TRY: Duration = Duration::from_millis(350);
const MOST: Duration = Duration::from_millis(1800);

/// The game having stood still, the hand goes on from where it was, this much later (s): caught up
/// at once, a board leapt a quarter second on and struck the hook off the bench (2026-12-25).
const HITCH: f64 = 0.05;

/// Stepping up to its place they hold it out so far on its way there (of its time).
const HELD_OUT: f64 = 0.2;

/// Not let go by the server after this, it is still held.
const REFUSED: Duration = Duration::from_millis(2000);

/// A putting-down under way.
#[derive(Clone, Debug)]
pub(crate) struct Placing {
    /// G still held: the place follows the crosshair.
    aiming: bool,
    /// From where it was aimed there, and along what way.
    aim: (DVec3, DVec3),
    /// Where its centre goes (the world's frame).
    spot: DVec3,
    /// How it is turned there: as it was when G was let go, however the player looks away.
    turn: DQuat,
    /// The flat sides it can rest on.
    sides: Rests,
    /// A tool's way there from where it hangs, or that of anything else hanging lower than it goes.
    laying: Option<Laying>,
    tool: bool,
    /// The places a hand takes a tool by, its own handle first.
    grasps: Vec<round::Grasp>,
    /// How the player steps up to its place, and whether they are to before it is chosen how it lies.
    pub(super) steps: StepsUp,
    far: bool,
    looked: Instant,
    /// Let go of as soon as it is turned as the wheel had it.
    lets_go: bool,
    /// How far a tool's handle is to roll in the hand to lie so (rad), once that is chosen.
    rolled: Option<f64>,
    /// How the player turns it.
    round: round::Round,
    /// Between the jaws of a vice or on a shaft, if it is to go there.
    home: Option<Home>,
    at_vice: vice::AtVice,
    at_shaft: shaft::AtShaft,
    /// Let go there, until the server has it so: the hands stay meanwhile.
    done: bool,
    /// Since when it goes there, and where it was last seen and when.
    since: Instant,
    seen: (DVec3, DQuat, Instant),
    last: Instant,
}

impl Holding {
    /// G pressed with something held: begins putting it down where `camera` aims. False where
    /// there is nothing to put it on within reach, or it is held still (braced, nailed): it is
    /// then let go where it is.
    pub(crate) fn begin_placing(&mut self, camera: &Camera, connection: &Connection) -> bool {
        if self.placing.is_some() {
            return true;
        }
        if !self.initialized || self.braced() {
            return false;
        }
        // As it will be aimed: turned with the view, where it was carried with the trunk.
        if let Some((_, up)) = connection.hold_origin() {
            let way = camera.forward().reject_from(up).normalize_or_zero();
            self.face(way, up);
        }
        let sides = connection.resting_sides();
        let eye = camera.position;
        let so = (self.orientation, self.turned);
        let Some(way) = round::aimed(connection, (eye, camera.forward()), (so.0, &sides))
            .or_else(|| round::before_them(connection, (eye, camera.forward())))
        else {
            return false;
        };
        let Some((spot, turn)) = connection.resting_spot(eye, way, so, &sides) else {
            return false;
        };
        let home = Home::at(connection, (eye, way), so.0, &sides);
        let now = Instant::now();
        self.placing = Some(Placing {
            aiming: true,
            done: false,
            aim: (eye, way),
            spot,
            turn,
            sides,
            laying: None,
            tool: false,
            grasps: Vec::new(),
            steps: StepsUp::default(),
            far: false,
            looked: now,
            lets_go: false,
            rolled: None,
            round: round::Round::new(turn, camera.forward()),
            home,
            at_vice: vice::AtVice::default(),
            at_shaft: shaft::AtShaft::default(),
            since: now,
            seen: (spot, turn, now),
            last: now,
        });
        true
    }

    /// Begins putting down what is no tool: any of it hanging lower than its place, it goes there as
    /// a tool does, lifted clear first. (Straight there a board struck the hook off the bench's
    /// edge, or went in under its top and levered that apart; 2026-12-25.)
    pub(crate) fn begin_placing_load(&mut self, camera: &Camera, connection: &Connection) -> bool {
        let begun = self.placing.is_none();
        if !self.begin_placing(camera, connection) {
            return false;
        }
        let pose = self
            .load
            .and_then(|id| connection.poses().get(&id).copied());
        if let (Some(p), Some(pose), Some(avatar), true) =
            (&mut self.placing, pose, connection.avatar(), begun)
        {
            let up = avatar.position.normalize();
            let (hung, lies) = (
                p.sides.hangs(pose.orientation, up),
                p.sides.hangs(p.turn, up),
            );
            // (An end of it: its middle was level with its place, and that end tore through.)
            let low = (pose.position - p.spot).dot(up) - hung < -lies;
            p.laying = low.then(|| Laying {
                from: pose.position - avatar.position,
                hung: pose.orientation,
                grip: DVec3::ZERO,
                reach: hung,
                time: 0.0,
            });
        }
        true
    }

    /// Puts a tool in hand down where the crosshair is, as anything else is. Whether it can be
    /// there. (Let go instead, it fell from the hip to the ground: the user, 2026-12-23.)
    pub(crate) fn begin_placing_tool(&mut self, camera: &Camera, connection: &Connection) -> bool {
        let Some(id) = connection.own_load().filter(|_| self.load.is_none()) else {
            return false;
        };
        let pose = connection.poses().get(&id).copied();
        let look = connection.items.get(&id);
        let (Some(pose), Some((lo, hi)), Some((_, up))) = (
            pose,
            look.and_then(|l| crate::take::outline(&l.parts)),
            connection.hold_origin(),
        ) else {
            return false;
        };
        // On its flat side, as a hand lays a tool down: its thinnest way up.
        let size = hi - lo;
        let thin = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .min_by(|a, b| a.dot(size).total_cmp(&b.dot(size)))
            .unwrap_or(DVec3::Y);
        let thin = pose.orientation * thin;
        let thin = if thin.dot(up) < 0.0 { -thin } else { thin };
        let flat = (DQuat::from_rotation_arc(thin, up) * pose.orientation).normalize();
        (self.load, self.initialized, self.turned) = (Some(id), true, false);
        (self.orientation, self.last_heading) = (flat, None);
        let begun = self.begin_placing(camera, connection);
        if let (Some(p), Some(avatar)) = (&mut self.placing, connection.avatar()) {
            p.tool = true;
            p.grasps = look
                .and_then(|l| Some(round::Grasp::of(&l.parts, l.grip?)))
                .unwrap_or_default();
            p.laying = Some(Laying {
                from: pose.position - avatar.position,
                hung: pose.orientation,
                grip: look.and_then(|l| l.grip).unwrap_or_default(),
                reach: 0.5 * size.length(),
                time: 0.0,
            });
        }
        if !begun {
            (self.load, self.initialized) = (None, false);
        }
        begun
    }

    /// Where the hand is on a tool it puts down or takes up, for its arm.
    pub(crate) fn putting_down(&self, c: &Connection) -> Option<crate::animate::Work> {
        if self.taking.is_some() {
            return self.taking_up(c);
        }
        let id = self.load.filter(|_| self.placing.is_some())?;
        let pose = c.poses().get(&id).copied()?;
        let p = self.placing.as_ref()?;
        let body = c.avatar()?.position;
        let (r, at) = (&p.round, (pose.position, pose.orientation));
        let by = |k: usize, (spot, turn): (DVec3, DQuat)| Some(p.grasps.get(k)?.on(spot, turn));
        // (Taken by another place: the hand goes from the one to the other.)
        let regrip = r.regrip.filter(|g| g.gone > 0.0);
        let (now, roll) = regrip.map_or((r.grasp, r.rolled), |g| (g.to, g.roll()));
        let there = by(now, (p.spot, r.turn))?;
        let gone = p
            .laying
            .map_or(1.0, |l| l.over(p.spot - body, r.turn, body.normalize()));
        let rolled = |k: usize, roll: f64| {
            let grip = by(k, at)?.grip;
            let turn = DQuat::from_rotation_y(roll);
            Some(Frame64::new(
                grip.position,
                (grip.rotation * turn).normalize(),
            ))
        };
        let shifts = match regrip {
            Some(g) => Some((rolled(r.grasp, r.rolled)?, g.gone)),
            None => None,
        };
        Some(crate::animate::Work {
            round: roll,
            twist: r.twist,
            bound: Some((there.grip, gone)),
            down: down_to(body, p.spot),
            shifts,
            ..by(now, at)?
        })
    }

    /// The outline it is being put down in has drawn it to `spot`, turned `turn`: there.
    pub(super) fn placed_in(&mut self, spot: DVec3, turn: DQuat) {
        if let Some(p) = &mut self.placing
            && !p.done
        {
            (p.spot, p.turn) = (spot, turn);
        }
    }

    /// The hold that brings it to its place, once a frame; lets it go when it is there.
    pub(super) fn place(&mut self, camera: &Camera, connection: &mut Connection) -> Option<Hold> {
        connection.at_vice &= self.placing.is_some();
        let mut p = self.placing.clone()?;
        if p.aiming && !p.lets_go {
            let (eye, way) = (self.aims).unwrap_or((camera.position, camera.forward()));
            p.aims((eye, way), connection);
        }
        connection.at_vice = p.home.is_some_and(|h| h.vice().is_some());
        let avatar = connection.avatar()?.position;
        let pose = *connection.poses().get(&self.load?)?;
        let (at, turned) = (pose.position, pose.orientation);
        let now = Instant::now();
        let over = now.duration_since(p.seen.2).as_secs_f64();
        let still = over > 0.05
            && (at - p.seen.0).length() < STILL * over
            && turned.angle_between(p.seen.1) < TURNING * over;
        if over > 0.05 {
            p.seen = (at, turned, now);
        }
        let tried = now.duration_since(p.since);
        let dt = now
            .duration_since(std::mem::replace(&mut p.last, now))
            .as_secs_f64()
            .min(HITCH);
        let up = avatar.normalize();
        let lies = p.follows(dt, connection, (self.orientation, self.turned), at);
        if lies && !p.tool && p.aiming {
            // (And is turned on from how it lies: carried on its edge, a board has two sides as
            // near to lie on, and was thrown over by a notch of the wheel.)
            self.orientation = p.turn;
        }
        p.turns(dt, avatar, up);
        let there = (at - p.spot).length() < THERE && turned.angle_between(p.turn) < SQUARE;
        let spot = p.over_way();
        // Brought over its place and down on it, never dragged there along the ground.
        let aside = (at - p.spot).reject_from(up).length();
        // (Far down it goes across first, as high as it is: straight from over a vice to the ground
        // beside the bench it was dragged through the bench's corner, and the bench with it.)
        let aside = (aside - THERE).max(0.0);
        let high = (at - p.spot).dot(up).max(0.0);
        let over_it = up
            * (COMES_DOWN * aside)
                .min(OVER)
                .max((ACROSS * aside).min(high));
        // A tool goes by a hand's way there, and lies there when that is done.
        let mut to = (spot + over_it + up * p.round.over - avatar, p.round.turn);
        let on = p.home.and_then(|h| h.shaft());
        p.steps.way = p.at_shaft.steps(on, avatar).unwrap_or(p.steps.way);
        let mut tried = tried;
        let mut arrived = !p.round.moves && !p.is_turning() && p.steps.way == DVec3::ZERO;
        if let Some(laying) = &mut p.laying {
            // (Begun before it was drawn so, it leapt 20 cm when it was; 2026-12-24.)
            if connection.steers() || laying.time > 0.0 || tried > TRY {
                laying.time += dt * p.round.pace;
            }
            if p.far {
                // (Held out a little while they step up to there.)
                let whole = laying.lasts(spot - avatar, p.round.turn, up);
                laying.time = laying.time.min(HELD_OUT * whole);
            }
            let (offset, turn, there) = laying.now(spot - avatar, p.round.turn, up);
            to = (offset, turn);
            arrived &= there > 0.0;
            if !p.done {
                tried = Duration::from_secs_f64(there.max(0.0));
            }
        }
        // (Into a vice, on a shaft, and out of or off that, by a way of its own.)
        let into = p.home.and_then(|h| h.vice()).map(|v| InVice {
            spot: p.spot + up * p.round.over,
            turn: p.turn,
            deep: v.deep - p.round.over,
            ..v
        });
        let held = (p.at_vice).goes(into, &p.sides, (at, turned), (avatar, up), dt);
        let held = held.or_else(|| (p.at_shaft).goes(on, (at, turned), avatar, dt));
        let mut tries = (TRY, MOST);
        if let Some(held) = held {
            (to, p.laying) = (held, None);
            tries = (MOST, 2 * MOST);
        }
        p.round.held = to;
        // The server's own has come there too: drawn ahead of it, let go now it would fall from
        // where the server still has it (10 cm up, on a busy machine).
        let told = || connection.steered_by().0.length() < THERE;
        if p.done {
            // Not let go after all (refused): carried on.
            if tried > REFUSED {
                self.placing = None;
                return None;
            }
        } else if !p.aiming
            && ((still && (there || tried > tries.0) && arrived && told())
                || (tried > tries.1 && p.steps.way == DVec3::ZERO))
        {
            (p.done, p.since) = (true, now);
            self.predict_drop();
            connection.command(Command::Drop);
        }
        let hold = Hold {
            offset: to.0,
            turn: to.1,
            steady: false,
            lays: true,
        };
        self.placing = Some(p);
        Some(hold)
    }

    /// Where its middle is being put, and how turned.
    #[cfg(test)]
    pub(crate) fn puts_at(&self) -> Option<(DVec3, DQuat)> {
        self.placing.as_ref().map(|p| (p.spot, p.turn))
    }

    /// Whether the wheel is not followed yet.
    #[cfg(test)]
    pub(crate) fn still_turns(&self) -> bool {
        self.placing.as_ref().is_some_and(Placing::is_turning)
    }

    /// Whether it is being put down.
    #[cfg(test)]
    pub(crate) fn is_placing(&self) -> bool {
        self.placing.is_some()
    }
}

#[path = "placing_round.rs"]
mod round;
#[path = "placing_shaft.rs"]
pub(super) mod shaft;
#[path = "placing_vice.rs"]
mod vice;

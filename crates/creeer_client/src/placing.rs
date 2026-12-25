//! Putting down (ADR-0036, amended 2026-12-21): G brings what is held to where the crosshair
//! is and lets it go there. Tapped, it goes to where was aimed then; held, it follows the
//! crosshair until G is let go. With nothing to put it on within reach, it is let go at once.

use super::Holding;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Hold};
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::{Laying, Rests};
use std::time::{Duration, Instant};

/// So near its place (m) it is let go.
const THERE: f64 = 0.012;
/// How steeply it comes down on its place (rise over run), and the most it is over it (m).
const COMES_DOWN: f64 = 0.5;
const OVER: f64 = 0.15;
/// Moving slower than this (m/s) it has come to rest: there, or against what is in its way.
const STILL: f64 = 0.03;
/// So nearly turned as it is to lie (rad), and turning slower than this (rad/s), likewise.
const SQUARE: f64 = 0.05;
const TURNING: f64 = 0.3;
/// The least time the hands try (s) before what stops them counts, and the most.
const TRY: Duration = Duration::from_millis(350);
const MOST: Duration = Duration::from_millis(1800);

/// A hand this near a tool's handle (m) has it; and how often its place is brought nearer for it.
const SHORT: f64 = 0.02;
const NEARER: u32 = 3;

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
    /// A tool's way there from where it hangs.
    laying: Option<Laying>,
    /// How far a tool's handle has rolled in the hand to lie so (rad), once that is chosen.
    rolled: Option<f64>,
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
        let Some((spot, turn)) = self.spot(camera, connection, &sides) else {
            return false;
        };
        let now = Instant::now();
        self.placing = Some(Placing {
            aiming: true,
            done: false,
            aim: (camera.position, camera.forward()),
            spot,
            turn,
            sides,
            laying: None,
            rolled: None,
            since: now,
            seen: (spot, turn, now),
            last: now,
        });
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
        let look = c.items.get(&id)?;
        let (pose, grip) = (c.poses().get(&id).copied()?, look.grip?);
        let at = pose.position + pose.orientation * grip;
        let radius = crate::people_held::haft(&look.parts, grip);
        let p = self.placing.as_ref()?;
        let body = c.avatar()?.position;
        let bound = p.laying.map(|l| {
            let there = crate::work_view::gripped(p.spot + p.turn * grip, p.turn, radius);
            (there.grip, l.over(p.spot - body, p.turn, body.normalize()))
        });
        Some(crate::animate::Work {
            round: p.rolled.unwrap_or(0.0),
            bound,
            ..crate::work_view::gripped(at, pose.orientation, radius)
        })
    }

    /// Turns a tool just begun to be put down the way the arm lays it easiest, once; and has the
    /// hand come to one just begun to be taken up as it does easiest.
    pub(crate) fn lay_easily(
        &mut self,
        camera: &Camera,
        c: &Connection,
        animator: &crate::animate::Animator,
    ) {
        self.take_easily(camera, c, animator);
        let begun = (self.placing.as_ref())
            .is_some_and(|p| p.laying.is_some() && p.rolled.is_none() && !p.done);
        let (Some(id), true) = (self.load, begun) else {
            return;
        };
        let (Some(look), Some((_, up)), Some(body)) =
            (c.items.get(&id), c.hold_origin(), c.avatar())
        else {
            return;
        };
        let Some(grip) = look.grip else {
            return;
        };
        let radius = crate::people_held::haft(&look.parts, grip);
        let forward = camera.forward().reject_from(up).normalize_or(DVec3::X);
        let Some(p) = &self.placing else {
            return;
        };
        let (spot, (eye, way), sides) = (p.spot, p.aim, p.sides.clone());
        let flats = sides.lying(p.turn, up);
        let body = (body.position, up, forward);
        let lays = |spot: DVec3, flats: &[DQuat]| {
            let work = |turn: DQuat| crate::work_view::gripped(spot + turn * grip, turn, radius);
            animator.lays(body, flats, &work)
        };
        let rests = |way: DVec3, turn| c.resting_spot(eye, way, (turn, false), &sides);
        // (From where it is aimed: `spot` may be the nearer place found for it a moment ago, and
        // told from there it was laid at the far one again, out of the hand.)
        let spot = rests(way, p.turn).map_or(spot, |(aimed, _)| aimed);
        let mut lain = lays(spot, &flats);
        let mut place = lain.and_then(|l| rests(way, l.turn));
        // As far off as the hand gets with it, if it was aimed farther (on its own it glided the
        // rest of the way; 2026-12-24).
        for _ in 0..NEARER {
            let (Some(l), Some((spot, _))) = (lain, place) else {
                break;
            };
            if l.short < SHORT {
                break;
            }
            let back = (body.0 - spot).reject_from(up).normalize_or_zero();
            let to = spot + back * (l.short + SHORT);
            let nearer = rests((to - eye).normalize_or(way), l.turn);
            let Some((spot, turn)) = nearer else { break };
            (place, lain) = (nearer, lays(spot, &[turn]));
        }
        if let Some(p) = &mut self.placing {
            p.rolled = Some(lain.map_or(0.0, |l| l.roll));
            if let (Some(l), Some((spot, flat))) = (lain, place) {
                self.orientation = l.turn;
                (p.spot, p.turn) = (spot, flat);
            }
        }
    }

    /// G let go: it is put down where it was last aimed.
    pub(crate) fn release_placing(&mut self) {
        self.lets_g_go();
        if let Some(p) = &mut self.placing
            && p.aiming
        {
            (p.aiming, p.since) = (false, Instant::now());
            // (Chosen again for where it is let go: it followed the crosshair till then.)
            p.rolled = None;
        }
    }

    /// The outline it is being put down in has drawn it to `spot`, turned `turn`: there.
    pub(super) fn placed_in(&mut self, spot: DVec3, turn: DQuat) {
        if let Some(p) = &mut self.placing
            && !p.done
        {
            (p.spot, p.turn) = (spot, turn);
        }
    }

    fn spot(
        &self,
        camera: &Camera,
        connection: &Connection,
        sides: &Rests,
    ) -> Option<(DVec3, DQuat)> {
        connection.resting_spot(
            camera.position,
            camera.forward(),
            (self.orientation, self.turned),
            sides,
        )
    }

    /// The hold that brings it to its place, once a frame; lets it go when it is there.
    pub(super) fn place(&mut self, camera: &Camera, connection: &mut Connection) -> Option<Hold> {
        let mut p = self.placing.clone()?;
        if p.aiming
            && let Some(to) = self.spot(camera, connection, &p.sides)
        {
            (p.spot, p.turn) = to;
            p.aim = (camera.position, camera.forward());
        }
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
            .as_secs_f64();
        let there = (at - p.spot).length() < THERE && turned.angle_between(p.turn) < SQUARE;
        // Brought over its place and down on it, never dragged there along the ground.
        let up = avatar.normalize();
        let aside = (at - p.spot).reject_from(up).length();
        let over_it = up * (COMES_DOWN * (aside - THERE).max(0.0)).min(OVER);
        // A tool goes by a hand's way there, and lies there when that is done.
        let mut to = (p.spot + over_it - avatar, p.turn);
        let mut tried = tried;
        let mut arrived = true;
        if let Some(laying) = &mut p.laying {
            // (Begun before it was drawn so, it leapt 20 cm when it was; 2026-12-24.)
            if connection.steers() || laying.time > 0.0 || tried > TRY {
                laying.time += dt;
            }
            let (offset, turn, there) = laying.now(p.spot - avatar, p.turn, up);
            to = (offset, turn);
            arrived = there > 0.0;
            if !p.done {
                tried = Duration::from_secs_f64(there.max(0.0));
            }
        }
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
            && ((still && (there || tried > TRY) && arrived && told()) || tried > MOST)
        {
            (p.done, p.since) = (true, now);
            self.predict_drop();
            connection.command(Command::Drop);
        }
        let hold = Hold {
            offset: to.0,
            turn: to.1,
            steady: false,
        };
        self.placing = Some(p);
        Some(hold)
    }

    /// Where its middle is being put.
    #[cfg(test)]
    pub(crate) fn puts_at(&self) -> Option<DVec3> {
        self.placing.as_ref().map(|p| p.spot)
    }

    /// Whether it is being put down.
    #[cfg(test)]
    pub(crate) fn is_placing(&self) -> bool {
        self.placing.is_some()
    }
}

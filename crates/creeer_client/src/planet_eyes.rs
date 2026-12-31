//! The first-person eyes: where the drawn head's are, and what they stay on as it moves.

use crate::fly_camera::MAX_PITCH;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_render::Camera;

/// The first-person eyes where the drawn head's are (G2.11): the body is drawn stooping and
/// squatting to what the hands hold, its head sunk out of sight, and the eyes go with it. (Left
/// at the standing eyes, the camera looked down on the drawn body's own head, shoulders and
/// back; brought only along the line of sight, it still did when the head went far forward.)
/// Followed over [`EYES_FOLLOW`], so a drawn pose's jump is not the view's; the hips' bob
/// walking is kept (about 5 cm: the head's own, Hirasaki et al. 1999; the view's turn is the
/// mouse's alone, so the far world stays still, as a gaze keeps it).
#[derive(Clone, Copy, Debug, Default)]
pub struct Eyes {
    off: DVec3,
    /// What they stay on as the head goes down to it and back up (`watch`).
    watched: Option<DVec3>,
    /// Where they were with the body upright; and whether it steps up to that by itself to take it
    /// (`taking.rs`, ADR-0140): they stay on it as it goes, too.
    stood: DVec3,
    pub steps: bool,
    /// Whether they stay where the player aims what they put down as the head leans out over it, but
    /// go with the body as it walks (`placing_round.rs`, ADR-0143).
    pub leans: bool,
    /// Whether the body steps up to that by itself meanwhile; and whether they stay as they are,
    /// the player moving nothing but the wheel (ADR-0144).
    pub goes: bool,
    pub pours: bool,
    pub stays: bool,
    /// Whether they are kept short of where the drawn head goes: it bends on past what it works at.
    short: bool,
    /// They stay as they are until the head is back up from what it bends to now.
    bent: bool,
    /// For how long the head has been still by now, nothing there to stay on (s).
    quiet: f64,
    /// Where they were off the standing eyes as it began to be aimed, while it is.
    from: Option<DVec3>,
    /// The same as the head leant, how far the view has tipped since to stay on it (rad), and how
    /// much of that it has still to catch up with (1: all, as the head had gone before).
    leant: Option<(DVec3, f64, f64)>,
}

/// Looking further than this from what the free hand steadies (rad), the eyes do not follow it.
const WATCHES: f64 = 0.6;
/// The head as good as still (m a second): it is up again.
const STILL_HEAD: f64 = 0.01;
/// Still for so long (s), it is up again: what it leant over has just been let go of before. (Taken
/// for up then, the view swung 40 cm off the place as the head rose.)
const QUIET: f64 = 0.6;
/// And no farther aside of where it was than this (m).
const UPRIGHT: f64 = 0.01;

/// How fast the first-person eyes follow the drawn head (s, a time constant).
const EYES_FOLLOW: f64 = 0.08;
/// The farthest a stooping, squatting head goes from the standing eyes (m): 0.7 down, ~0.55 on
/// from the trunk lean and first-person eye offset, clamped smoothly rather than snapped back.
const STOOPS: f64 = 1.35;
/// Drawn-head offsets past this (m) are corrupted-pose glitches (e.g. a 280,000 km jump), not a
/// real stoop, and are ignored back toward the standing eyes.
const MAX_GLITCH_OFF: f64 = 3.0;

/// No farther under where the eyes stayed than this (m) the head is back up.
const BACK: f64 = 0.05;

/// How steeply the eyes look down at what is taken at most (rad: 80 degrees), and how near to it
/// the body still turns to it as it steps (m, level).
const STEEPEST: f64 = 1.4;
const BESIDE: f64 = 0.3;
/// And how far short of what the free hand steadies they stay (m, level).
const BEHIND: f64 = 0.15;
/// How far above it the eyes stay at least (m): a head goes over a bench, never under it. (Where
/// the game stood still for 0.3 s the body stepped too far, and its eyes looked up from below.)
const OVER: f64 = 0.35;

/// The way to what is taken (yaw and pitch, rad), it being `off` the eyes of the body upright and
/// `from` the eyes as they are (the horizon's frame). The head leans out over it: only the
/// body's own steps turn the view to it, the lean but tips it. (Turned after the head, the view
/// spun round as that went over the tool, and the body, which faces the view, after it.)
fn glance(off: DVec3, from: DVec3) -> (Option<f64>, f64) {
    let far = det::hypot(off.x, off.z);
    let yaw = det::atan2(-off.x, -off.z);
    let on = DVec3::new(off.x, 0.0, off.z) / far.max(1e-6);
    let pitch = det::atan2(from.y, from.dot(on).max(1e-3));
    ((far > BESIDE).then_some(yaw), pitch.max(-STEEPEST))
}

/// An angle (rad) the short way round.
fn short_way(angle: f64) -> f64 {
    let turn = std::f64::consts::TAU;
    (angle + 0.5 * turn).rem_euclid(turn) - 0.5 * turn
}

/// How far a head drawn with its eyes at `drawn` is off the standing eyes, if it can be.
fn leaning(standing: DVec3, drawn: Option<DVec3>) -> DVec3 {
    drawn
        .map(|d| d - standing)
        .filter(|o| o.is_finite() && o.length() <= MAX_GLITCH_OFF)
        .map_or(DVec3::ZERO, |o| o.clamp_length_max(STOOPS))
}

impl crate::planet_view::PlanetView {
    /// From where the player aims what they put down, before it is held there this frame.
    pub(crate) fn aims_from(&mut self, camera: &Camera) {
        self.eyes.aiming(self.holding.turning_down() == Some(true));
        self.holding.aims = self.eyes.aims(camera);
    }

    /// What the eyes stay on: what is stepped up to, or where what is put down is aimed.
    pub(crate) fn stays_on(&mut self) -> Option<DVec3> {
        let taken = self.holding.takes_from(&self.session.connection);
        let aimed = self.holding.aims_at();
        let goes = self.holding.steps_to_lay();
        self.eyes.goes = goes.is_some();
        let sinks = self.holding.sinks_in();
        self.eyes.bent |= sinks;
        self.eyes.stays = sinks || self.holding.hovers();
        // (Let go of already, they go to its place as to what they take.)
        let taken = taken.or(goes.filter(|_| aimed.is_none()));
        self.eyes.steps |= taken.is_some();
        // (What they pour over they stay on as on anything they work at, and as they step to it.)
        self.eyes.pours = self.holding.tips_over().is_some();
        self.eyes.leans |= aimed.is_some() && !self.eyes.pours;
        taken.or(aimed)
    }
}

impl Eyes {
    /// The eyes for a body standing with its eyes at `standing`, its head drawn with its eyes at
    /// `drawn` (if it was), `dt` seconds after the last frame. (A drawn head further than a
    /// plausible pose takes it is not believed: in one frame of a post set in its hole the drawn
    /// head was 280,000 km off.)
    pub fn follow(&mut self, standing: DVec3, drawn: Option<DVec3>, dt: f64) -> DVec3 {
        let off = leaning(standing, drawn);
        self.off += (off - self.off) * (1.0 - det::exp(-dt / EYES_FOLLOW));
        standing + self.off
    }

    /// From where and along what way the player aims what they put down with `camera`: as if they
    /// had not leant over it since. (Aimed from the eyes as they went, a thing ran on before the
    /// head that leant after it, off the far side of the bench; 2026-12-25.)
    pub fn aims(&self, camera: &Camera) -> Option<(DVec3, DVec3)> {
        let leant = self.leant.filter(|_| self.leans).map(|l| (l.0, l.1));
        let (off, tipped) = leant.or(self.from.map(|off| (off, 0.0)))?;
        let mut upright = *camera;
        upright.pitch -= tipped;
        Some((camera.position - self.off + off, upright.forward()))
    }

    /// Whether something is being aimed to be put down now: it is from where they are as it begins.
    /// (From where they were a quarter of a second on, the head bent low after a board by then, it
    /// was aimed through between the bench's boards, and pressed the hook off it; 2026-12-25.
    /// And from there each time: put down soon after a sheet laid before the bench, a blank was
    /// aimed from where the eyes had been then, half a metre short of the vice; 2026-12-26.)
    pub fn aiming(&mut self, now: bool) {
        if now && self.from.is_none() {
            self.leant = None;
        }
        self.from = now.then(|| self.from.unwrap_or(self.off));
    }

    /// Whether they are not where the drawn head is: they stay, or are kept short of it.
    pub fn kept(&self) -> bool {
        self.stays || self.short
    }

    /// `camera`, at the standing eyes, moved to where the drawn head's are ([`Self::follow`]);
    /// and turned as it moves so that what the free hand steadies (`thing`) stays where it is in
    /// the view, if the player looks at it: the eyes stay on what a person works at as the head
    /// moves (the vestibulo-ocular reflex), so the crosshair stays on a stone struck from a
    /// crouch, blow after blow (ADR-0128, decision 7). The mouse turns the view as ever.
    pub fn watch(
        &mut self,
        camera: &mut Camera,
        thing: Option<DVec3>,
        drawn: Option<DVec3>,
        dt: f64,
    ) {
        let (standing, was) = (camera.position, self.off);
        self.short = false;
        let stood = std::mem::replace(&mut self.stood, standing);
        // (Setting a piece in a vice the head goes a forearm lower than the piece's top: the view
        // dived to a hand's breadth over the bench and up again, the vice out of it; 2026-12-26.)
        let up = camera.frame * DVec3::Y;
        let back = (leaning(standing, drawn) - self.off).dot(up) > -BACK;
        self.bent &= self.stays || !(back || thing.is_some());
        let follows = if self.stays || self.bent { 0.0 } else { dt };
        camera.position = self.follow(standing, drawn, follows);
        if thing.is_some() {
            self.watched = thing;
        }
        let Some(at) = self.watched else {
            return;
        };
        let mut beside = 0.0;
        if self.leans && !self.steps {
            let frame = camera.frame;
            let level = |eye: DVec3| frame.inverse() * (at - eye);
            let began = (
                self.from.unwrap_or(was),
                0.0,
                f64::from(self.from.is_some()),
            );
            let (off, had, late) = *self.leant.get_or_insert(began);
            let late = late * det::exp(-dt / EYES_FOLLOW);
            if self.goes {
                // (The crosshair stays on it as they step up to it.)
                let look = |eye: DVec3| glance(level(eye), level(eye));
                let (a, b) = (look(stood + off), look(standing + off));
                camera.yaw += b.0.zip(a.0).map_or(0.0, |(b, a)| short_way(b - a));
                camera.pitch += b.1 - a.1;
            }
            // The head goes over towards it, not aside of it: so the view need not turn. (It swung
            // left and right as the trunk turned with what the hand turned.)
            let ahead = camera.forward().reject_from(camera.frame * DVec3::Y);
            let aside = (camera.frame * DVec3::Y).cross(ahead.normalize_or_zero());
            self.off -= aside * (self.off - off).dot(aside) * (1.0 - late);
            beside = (leaning(standing, drawn) - off).dot(aside).abs();
            camera.position = standing + self.off;
            let (a, b) = (level(standing + off), level(camera.position));
            let now = (glance(a, b).1 - glance(a, a).1) * (1.0 - late);
            camera.pitch = (camera.pitch + now - had).clamp(-MAX_PITCH, MAX_PITCH);
            self.leant = Some((off, now, late));
        } else if self.steps {
            let up = camera.frame * DVec3::Y;
            let under = OVER.min((standing - at).dot(up)) - (camera.position - at).dot(up);
            self.off += up * under.max(0.0);
            camera.position = standing + self.off;
            let level = |v: DVec3| camera.frame.inverse() * v;
            let look = |stood: DVec3, eye: DVec3| glance(level(at - stood), level(at - eye));
            let (a, b) = (look(stood, stood + was), look(standing, camera.position));
            camera.yaw += b.0.zip(a.0).map_or(0.0, |(b, a)| short_way(b - a));
            camera.pitch = (camera.pitch + b.1 - a.1).clamp(-MAX_PITCH, MAX_PITCH);
        }
        if self.steps || self.leans {
            // (Not while the trunk is turned still: the view swayed 6 degrees and back as what was
            // turned round was let go; 2026-12-25.)
            let still = (self.off - was).length() < STILL_HEAD * dt && beside < UPRIGHT;
            self.quiet = if thing.is_none() && still {
                self.quiet + dt
            } else {
                0.0
            };
            if self.quiet > if self.steps { 0.0 } else { QUIET } {
                (self.watched, self.steps, self.leans) = (None, false, false);
                self.leant = None;
            }
            return;
        }
        // (No further on than right behind it: with the head past what lay at the feet the view spun
        // round to look back at it, and the next blow fell on a pot behind; 2026-12-31.)
        let up = camera.frame * DVec3::Y;
        let out = (at - standing).reject_from(up);
        let on = out.normalize_or_zero();
        let past = self.off.dot(on) - (out.length() - BEHIND).max(0.0);
        self.short = past > 0.0;
        self.off -= on * past.max(0.0);
        camera.position = standing + self.off;
        let before = if self.pours { stood } else { standing };
        let (from, to) = (at - before - was, at - camera.position);
        if from.angle_between(camera.forward()) < WATCHES && to.length() > 0.1 {
            let angles = |v: DVec3| {
                let v = camera.frame.inverse() * v.normalize();
                (det::atan2(-v.x, -v.z), det::asin(v.y.clamp(-1.0, 1.0)))
            };
            let ((y0, p0), (y1, p1)) = (angles(from), angles(to));
            camera.yaw += short_way(y1 - y0);
            camera.pitch = (camera.pitch + p1 - p0).clamp(-MAX_PITCH, MAX_PITCH);
        }
        if thing.is_none() && (self.off - was).length() < STILL_HEAD * dt {
            self.watched = None;
        }
    }
}

#[cfg(test)]
#[path = "planet_eyes_tests.rs"]
mod tests;

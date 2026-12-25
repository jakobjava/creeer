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
}

/// Looking further than this from what the free hand steadies (rad), the eyes do not follow it.
const WATCHES: f64 = 0.6;
/// The head as good as still (m a second): it is up again.
const STILL_HEAD: f64 = 0.01;

/// How fast the first-person eyes follow the drawn head (s, a time constant).
const EYES_FOLLOW: f64 = 0.08;
/// The farthest a stooping, squatting head goes from the standing eyes (m): 0.7 down, ~0.55 on
/// from the trunk lean and first-person eye offset, clamped smoothly rather than snapped back.
const STOOPS: f64 = 1.35;
/// Drawn-head offsets past this (m) are corrupted-pose glitches (e.g. a 280,000 km jump), not a
/// real stoop, and are ignored back toward the standing eyes.
const MAX_GLITCH_OFF: f64 = 3.0;

/// How steeply the eyes look down at what is taken at most (rad: 80 degrees), and how near to it
/// the body still turns to it as it steps (m, level).
const STEEPEST: f64 = 1.4;
const BESIDE: f64 = 0.3;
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

impl Eyes {
    /// The eyes for a body standing with its eyes at `standing`, its head drawn with its eyes at
    /// `drawn` (if it was), `dt` seconds after the last frame. (A drawn head further than a
    /// plausible pose takes it is not believed: in one frame of a post set in its hole the drawn
    /// head was 280,000 km off.)
    pub fn follow(&mut self, standing: DVec3, drawn: Option<DVec3>, dt: f64) -> DVec3 {
        let off = drawn
            .map(|d| d - standing)
            .filter(|o| o.is_finite() && o.length() <= MAX_GLITCH_OFF)
            .map_or(DVec3::ZERO, |o| o.clamp_length_max(STOOPS));
        self.off += (off - self.off) * (1.0 - det::exp(-dt / EYES_FOLLOW));
        standing + self.off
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
        let stood = std::mem::replace(&mut self.stood, standing);
        camera.position = self.follow(standing, drawn, dt);
        if thing.is_some() {
            self.watched = thing;
        }
        let Some(at) = self.watched else {
            return;
        };
        if self.steps {
            let up = camera.frame * DVec3::Y;
            let under = OVER.min((standing - at).dot(up)) - (camera.position - at).dot(up);
            self.off += up * under.max(0.0);
            camera.position = standing + self.off;
            let level = |v: DVec3| camera.frame.inverse() * v;
            let look = |stood: DVec3, eye: DVec3| glance(level(at - stood), level(at - eye));
            let (a, b) = (look(stood, stood + was), look(standing, camera.position));
            camera.yaw += b.0.zip(a.0).map_or(0.0, |(b, a)| short_way(b - a));
            camera.pitch = (camera.pitch + b.1 - a.1).clamp(-MAX_PITCH, MAX_PITCH);
            if thing.is_none() && (self.off - was).length() < STILL_HEAD * dt {
                (self.watched, self.steps) = (None, false);
            }
            return;
        }
        let (from, to) = (at - standing - was, at - camera.position);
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
mod tests {
    use super::*;

    #[test]
    fn the_eyes_stay_on_what_the_free_hand_steadies() {
        // A stone 0.6 m on, looked at from standing; down to it and up again.
        let standing = DVec3::new(0.0, 1.65, 0.0);
        let stone = DVec3::new(0.0, 0.05, -0.6);
        let crouched = DVec3::new(0.03, 0.75, -0.42);
        let mut eyes = Eyes::default();
        let mut camera = Camera::new(standing);
        let d = (stone - standing).normalize();
        camera.pitch = det::asin(d.y);
        let before = (camera.yaw, camera.pitch);
        let off = |down: bool, eyes: &mut Eyes, camera: &mut Camera| {
            camera.position = standing;
            let drawn = if down { crouched } else { standing };
            eyes.watch(camera, down.then_some(stone), Some(drawn), 1.0 / 144.0);
            camera.forward().angle_between(stone - camera.position)
        };
        for k in 0..288 {
            let o = off(true, &mut eyes, &mut camera);
            assert!(o < 0.01, "frame {k}: {o} rad off the stone");
        }
        assert!((camera.position - crouched).length() < 0.01);
        for _ in 0..288 {
            off(false, &mut eyes, &mut camera);
        }
        assert!((camera.yaw - before.0).abs() < 0.01 && (camera.pitch - before.1).abs() < 0.01);
        assert_eq!(eyes.watched, None, "let go of, standing");
        // Looking elsewhere, the view stays the mouse's.
        camera.pitch = 0.2;
        off(true, &mut eyes, &mut camera);
        assert!((camera.pitch - 0.2).abs() < 1e-12);
    }

    #[test]
    fn the_eyes_stay_on_what_the_player_steps_up_to() {
        let tool = DVec3::new(0.6, 0.9, -0.9);
        let mut eyes = Eyes::default();
        let mut camera = Camera::new(DVec3::new(0.0, 1.65, 0.0));
        let d = (tool - camera.position).normalize();
        (camera.yaw, camera.pitch) = (det::atan2(-d.x, -d.z), det::asin(d.y));
        for k in 0..120 {
            let standing = DVec3::new(0.005 * f64::from(k.min(100)), 1.65, 0.0);
            camera.position = standing;
            eyes.steps = true;
            if k == 0 {
                eyes.stood = standing;
            }
            eyes.watch(&mut camera, Some(tool), Some(standing), 1.0 / 144.0);
            let off = camera.forward().angle_between(tool - camera.position);
            assert!(off < 0.01, "frame {k}: {off} rad off the tool");
        }
    }

    #[test]
    fn a_head_leant_out_over_what_is_taken_tips_the_view_and_never_turns_it() {
        let tool = DVec3::new(0.15, 0.9, -0.5);
        let standing = DVec3::new(0.0, 1.65, 0.0);
        let mut eyes = Eyes::default();
        let mut camera = Camera::new(standing);
        let d = (tool - standing).normalize();
        (camera.yaw, camera.pitch) = (det::atan2(-d.x, -d.z), det::asin(d.y));
        let before = (camera.yaw, camera.pitch);
        eyes.watch(&mut camera, None, Some(standing), 1.0 / 144.0);
        // Out over it, to beside and beyond it, and back.
        for k in 0..400 {
            let out = if k < 200 { 1.0 } else { 0.0 };
            let was = camera.pitch;
            camera.position = standing;
            eyes.steps |= k < 200;
            let drawn = standing + DVec3::new(-0.1, -0.35, -0.7) * out;
            eyes.watch(
                &mut camera,
                (k < 200).then_some(tool),
                Some(drawn),
                1.0 / 144.0,
            );
            assert!((camera.yaw - before.0).abs() < 1e-9, "turned in frame {k}");
            assert!((camera.pitch - was).abs() < 0.1, "whipped in frame {k}");
        }
        assert!((camera.pitch - before.1).abs() < 0.02, "back where it was");
        assert_eq!((eyes.watched, eyes.steps), (None, false));
    }

    #[test]
    fn a_head_bent_too_deep_never_looks_from_under_what_is_taken() {
        let tool = DVec3::new(0.2, 0.9, -0.5);
        let mut eyes = Eyes::default();
        let mut camera = Camera::new(DVec3::new(0.0, 1.65, 0.0));
        camera.pitch = -0.9;
        eyes.stood = camera.position;
        for _ in 0..4 {
            camera.position = DVec3::new(0.0, 1.65, 0.0);
            eyes.steps = true;
            let drawn = DVec3::new(0.1, 0.8, -0.3);
            eyes.watch(&mut camera, Some(tool), Some(drawn), 0.3);
            assert!(camera.position.y > tool.y + OVER - 1e-9);
            assert!(camera.pitch < -0.5, "looks up: {}", camera.pitch);
        }
    }

    /// Stooping, the eyes go to the drawn head's within a few frames, no frame jumping more than
    /// a stoop's speed allows; a drawn head further off than a body stoops is not followed.
    #[test]
    fn the_eyes_follow_the_stooping_head() {
        let standing = DVec3::new(0.0, 1.68, 0.0);
        let drawn = standing + DVec3::new(0.0, -0.6, -0.45);
        let mut eyes = Eyes::default();
        let mut last = standing;
        for _ in 0..72 {
            let at = eyes.follow(standing, Some(drawn), 1.0 / 144.0);
            assert!(
                (at - last).length() < 0.07,
                "a jump of {}",
                (at - last).length()
            );
            last = at;
        }
        assert!((last - drawn).length() < 0.01, "{last}");
        // (Two seconds: at the eyes' 0.08 s the stoop's 0.75 m is under a micrometre by then.)
        for _ in 0..288 {
            last = eyes.follow(standing, Some(standing + DVec3::Y * 3e8), 1.0 / 144.0);
        }
        assert!((last - standing).length() < 1e-6, "{last}");
    }

    /// A full squat-and-stoop with the first-person look-down eye shift can exceed 1.0 m from the
    /// standing eyes: it must follow and clamp smoothly instead of snapping back to standing.
    #[test]
    fn deep_stoop_past_one_metre_never_snaps_back_to_standing() {
        let standing = DVec3::new(0.0, 1.68, 0.0);
        let deep = standing + DVec3::new(0.0, -0.82, -0.78); // 1.13 m from standing
        let mut eyes = Eyes::default();
        let mut last = standing;
        for _ in 0..144 {
            let at = eyes.follow(standing, Some(deep), 1.0 / 144.0);
            assert!(
                (at - last).length() < 0.11,
                "jump of {} while stooping",
                (at - last).length()
            );
            assert!(
                (at - deep).length() <= (last - deep).length() + 1e-12,
                "snapped away from deep stoop"
            );
            last = at;
        }
        assert!((last - deep).length() < 0.01, "expected {deep}, got {last}");
        // Beyond STOOPS (but still finite and plausible): clamps smoothly at STOOPS, never snaps.
        let extreme = standing + DVec3::new(0.0, -1.2, -1.0); // 1.56 m
        for _ in 0..144 {
            let at = eyes.follow(standing, Some(extreme), 1.0 / 144.0);
            assert!(
                (at - last).length() < 0.05,
                "jump of {} while clamping",
                (at - last).length()
            );
            last = at;
        }
        assert!(
            ((last - standing).length() - STOOPS).abs() < 0.01,
            "expected clamped length {STOOPS}, got {}",
            (last - standing).length()
        );
    }
}

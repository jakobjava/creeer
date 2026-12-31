//! Pouring by hand (ADR-0168): while its key is held, the hands bring what they hold over where the
//! crosshair is and tip it, to the left across the view, farther the longer the key is held. Let go
//! of, it is set upright again and carried on.

use super::Holding;
use super::stepping_up::StepsUp;
use creeer_math::glam::DVec3;
use creeer_net::message::Hold;
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_sim::reach;
use std::time::Instant;

/// How fast it is tipped and set upright (rad/s), and how far over at the most: all runs out.
const TIPS: f64 = 0.6;
const RIGHTS: f64 = 2.4;
const MOST: f64 = 2.1;
/// The crosshair farther off what it runs out over than this (rad: 1.4 degrees), the player has
/// turned to something else.
const TURNED: f64 = 0.025;
/// So near its place (m) it begins to be tipped.
const THERE: f64 = 0.08;
/// Over what is on the ground they stand so near to it (m, level): bent down there the head is over
/// it, not past it. (As near as one takes a thing up, it was 30 cm past the pot: nothing of the
/// pouring was seen.)
const STANDS: (f64, f64) = (0.88, 0.98);
/// A longer frame counts as this (s).
const FRAME: f64 = 0.05;

/// How it is being tipped.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tipping {
    /// The key still held.
    on: bool,
    tilt: f64,
    /// What it runs out over, and to which side; none until something within reach was aimed at.
    over: Option<(DVec3, DVec3)>,
    steps: StepsUp,
    last: Instant,
}

impl Holding {
    /// The pour key pressed or let go of.
    pub(crate) fn tips(&mut self, on: bool) {
        if let Some(t) = &mut self.tipping {
            t.on = on;
        } else if on && self.load.is_some() && self.placing.is_none() {
            self.tipping = Some(Tipping {
                on,
                tilt: 0.0,
                over: None,
                steps: StepsUp::standing(STANDS),
                last: Instant::now(),
            });
        }
    }

    /// Whether something hollow is held: it is carried upright, or what is in it runs out.
    pub(super) fn has_vessel(&self, c: &Connection) -> bool {
        let look = self.load.and_then(|id| c.items.get(&id));
        look.is_some_and(|l| l.hollow.is_some())
    }

    /// The key held: over what it is tipped, once that is known.
    pub(crate) fn tips_over(&self) -> Option<Option<DVec3>> {
        let t = self.tipping.filter(|t| t.on)?;
        Some(t.over.map(|over| over.0))
    }

    /// Which way the player steps for it, if at all.
    pub(super) fn steps_to_tip(&self) -> Option<DVec3> {
        (self.tipping.map(|t| t.steps.way)).filter(|w| *w != DVec3::ZERO)
    }

    /// The hold that tips it, once a frame.
    pub(super) fn tip(&mut self, camera: &Camera, c: &Connection) -> Option<Hold> {
        let mut t = self.tipping.take()?;
        let now = Instant::now();
        let dt = (now - std::mem::replace(&mut t.last, now))
            .as_secs_f64()
            .min(FRAME);
        let me = c.avatar()?.position;
        let up = me.normalize();
        let (eye, way) = self.aims.unwrap_or((camera.position, camera.forward()));
        // (Stepping up to it, they take the crosshair along: it is over what it was over. Aimed anew
        // from there at every step, it ran on before them, 70 cm past the mould.)
        // (And only as the player turns the view: aimed anew as the body bent over it, it was poured
        // 10 cm beside the mould the crosshair had been on; 2026-12-31.)
        let turned = |(at, _): (DVec3, DVec3)| (at - eye).angle_between(way) > TURNED;
        let aims = t.on
            && t.over
                .is_none_or(|o| t.steps.way == DVec3::ZERO && turned(o));
        if aims
            && let Some(met) = c.aim_skipping(eye, way, 2.0 * reach::REACH, self.load)
            && reach::within(me, up, met.point)
            && let Some(ahead) = way.reject_from(up).try_normalize()
        {
            t.over = Some((met.point, up.cross(ahead)));
        }
        let Some((place, side)) = t.over else {
            // (Nothing within reach yet: it is carried on.)
            self.tipping = t.on.then_some(t);
            return None;
        };
        let (at, turn) = c.tips(self.orientation, place, side, t.tilt)?;
        let is = c.poses().get(&self.load?)?.position;
        let short = (at - reach::within_arms(me, up, at)).length();
        if t.steps.is_near(c, place) || !t.steps.on(short, dt, c, place) {
            t.steps.way = DVec3::ZERO;
        }
        if !t.on {
            t.tilt -= RIGHTS * dt;
        } else if t.tilt > 0.0 || (is - at).length() < THERE {
            t.tilt = (t.tilt + TIPS * dt).min(MOST);
        }
        if t.on || t.tilt > 0.0 {
            self.tipping = Some(t);
        }
        Some(Hold {
            offset: at - me,
            turn,
            steady: false,
            lays: true,
        })
    }
}

#[cfg(test)]
#[path = "tipping_tests.rs"]
mod tests;

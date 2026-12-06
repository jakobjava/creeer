//! Direct spatial handling of what the hands hold (ADR-0036 redesign):
//!
//! - **Move:** held smoothly along the view ray from upper-chest height; the scroll wheel moves
//!   it closer or farther within reach (`MIN_HOLD_DIST..=reach::PLACING`). Lowering it onto the
//!   ground or onto beams lets the server's contact-compliant hands transfer its weight cleanly
//!   without floating, bouncing, or shoving the player.
//! - **Orient:** picked up in its exact orientation, carried horizontally with your heading; hold
//!   `Ctrl` for 5× finer control and to lock its world angle while adjusting position. Hold `Q`
//!   with the mouse to rotate (yaw/pitch) or with the wheel to roll continuously; `R` toggles
//!   standing upright ↔ lying level; `Z` rolls 90° about its length (flat ↔ on edge).
//! - **Brace & fasten:** `H` holds the part dead still in world space so you can move your
//!   crosshair freely to inspect or aim nails (`J`), and `G` puts it down cleanly.

use crate::bindings::Action;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::MIN_HOLD_DIST;
use creeer_sim::reach;
use std::f64::consts::FRAC_PI_2;
use std::time::Instant;

/// Distance change per scroll notch (m).
const DIST_NOTCH: f64 = 0.12;
/// Continuous roll per scroll notch while Q is held (rad).
const ROLL_NOTCH: f64 = 0.15;
/// Mouse rotation gain while Q is held (rad per pixel).
const PER_PIXEL: f64 = 0.006;
/// Fine-mode multiplier (Ctrl held).
const FINE: f64 = 0.2;

/// The player's direct spatial control of what their hands hold.
#[derive(Debug)]
pub struct Holding {
    /// The entity currently held (from the server).
    load: Option<EntityId>,
    /// Target orientation of the held part in world space.
    orientation: DQuat,
    /// Last horizontal view direction (for carrying yaw with the body unless locked by Ctrl).
    last_heading: Option<DVec3>,
    /// Hold distance along the view ray from the upper-chest hold origin (m).
    distance: f64,
    /// Manually braced still in world space (`H` toggle).
    manual_brace: bool,
    /// Set when `J` starts fastening what is held (auto-braces until `G`/`H` or server refusal,
    /// without clearing a manual `H` brace if `J` is refused).
    nailed: Option<Instant>,
    /// Re-sync pose from the server on the next frame (after unbracing with H).
    resync: bool,
    /// Q held: mouse rotates yaw/pitch, wheel rolls continuously.
    turning: bool,
    /// Ctrl held: 5× finer look/scroll/turn and locks world orientation against body yaw.
    pub fine: bool,
    /// Pending rotation inputs applied in `update()` where planet `up` and `camera` are known.
    pending_yaw: f64,
    pending_pitch: f64,
    pending_roll: f64,
    pending_stand_or_lay: bool,
}

impl Default for Holding {
    fn default() -> Self {
        Self {
            load: None,
            orientation: DQuat::IDENTITY,
            last_heading: None,
            distance: 1.2,
            manual_brace: false,
            nailed: None,
            resync: false,
            turning: false,
            fine: false,
            pending_yaw: 0.0,
            pending_pitch: 0.0,
            pending_roll: 0.0,
            pending_stand_or_lay: false,
        }
    }
}

impl Holding {
    /// Whether anything is currently held.
    pub fn holding(&self) -> bool {
        self.load.is_some()
    }

    /// Whether the held part is currently braced still in world space (`H`, or after `J`).
    pub fn braced(&self) -> bool {
        (self.manual_brace || self.nailed.is_some()) && self.holding()
    }

    /// Whether the held part was braced specifically by fastening (`J`): prompts remind that `G`
    /// lets go while the nails hold it.
    pub fn pinned(&self) -> bool {
        self.nailed.is_some() && self.holding()
    }

    /// Current hold distance along the view ray (m).
    #[cfg(test)]
    pub fn distance(&self) -> f64 {
        self.distance
    }

    /// Sets the hold distance directly (m, clamped within reach; for scripted playthroughs).
    pub fn set_distance(&mut self, distance: f64) {
        self.distance = distance.clamp(MIN_HOLD_DIST, reach::PLACING);
    }

    /// Called when `J` starts fastening what is held: braces it still in place until `G` or `H`
    /// (or automatically unbraces if the server refuses the command and `H` was not set manually).
    pub fn pin(&mut self) {
        if self.holding() {
            self.nailed = Some(Instant::now());
        }
    }

    /// Handles a holding-context key (`bindings.rs`). Returns whether it applied.
    pub fn key(&mut self, action: Action, pressed: bool) -> bool {
        let braced = self.manual_brace || self.nailed.is_some();
        match action {
            Action::StandOrLay if pressed && self.holding() && !braced => {
                self.pending_stand_or_lay = true;
            }
            Action::StandOrLay => return self.holding(),
            Action::Roll if pressed && self.holding() && !braced => {
                self.pending_roll += FRAC_PI_2;
            }
            Action::Roll => return self.holding(),
            Action::Brace if pressed && self.holding() => {
                if braced {
                    self.manual_brace = false;
                    self.nailed = None;
                    self.resync = true;
                } else {
                    self.manual_brace = true;
                }
            }
            Action::Brace => return self.holding(),
            // Track Turn and Fine even when nothing is held so releasing a key after dropping
            // never leaves it stuck on for the next pickup.
            Action::Turn => self.turning = pressed,
            Action::Fine => self.fine = pressed,
            _ => return false,
        }
        self.holding()
    }

    /// Scroll wheel: moves the held part closer or farther (or rolls it smoothly while `Q` is
    /// held). Returns whether it consumed the scroll.
    pub fn wheel(&mut self, notches: f64) -> bool {
        if !self.holding() {
            return false;
        }
        if self.braced() {
            return true;
        }
        let gain = if self.fine { FINE } else { 1.0 };
        if self.turning {
            self.pending_roll += notches * ROLL_NOTCH * gain;
        } else {
            self.distance =
                (self.distance + notches * DIST_NOTCH * gain).clamp(MIN_HOLD_DIST, reach::PLACING);
        }
        true
    }

    /// Mouse movement: with `Q` held rotates the held part (yaw/pitch) instead of the view.
    /// Returns `(consumed_mouse, camera_sensitivity_gain)`.
    pub fn mouse(&mut self, (dx, dy): (f64, f64)) -> (bool, f64) {
        let braced = self.braced();
        let fine = if self.holding() && self.fine && !braced {
            FINE
        } else {
            1.0
        };
        if !(self.holding() && self.turning && !braced) {
            return (false, fine);
        }
        let gain = PER_PIXEL * fine;
        self.pending_yaw += dx * gain;
        self.pending_pitch += dy * gain;
        (true, fine)
    }

    /// Each frame: syncs newly picked-up parts, applies body heading and pending rotations, and
    /// sends the direct spatial hold to `connection`.
    pub fn update(&mut self, camera: &Camera, connection: &mut Connection) {
        self.update_with_draft(camera, connection, None);
    }

    /// Like [`Self::update`], softly snapping to any nearby staked blueprint slot in `draft`.
    pub fn update_with_draft(
        &mut self,
        camera: &Camera,
        connection: &mut Connection,
        draft: Option<&mut crate::draft_site::Drafting>,
    ) {
        let view = camera.rotation();
        let load = connection.own_load();
        let up = connection.hold_origin().map_or(camera.up(), |(_, u)| u);
        let level_forward = (view * DVec3::NEG_Z).reject_from(up).normalize_or_zero();

        if load != self.load {
            self.load = load;
            self.manual_brace = false;
            self.nailed = None;
            self.resync = false;
            self.clear_pending();
            if load.is_some() {
                if let Some((orient, dist)) = connection.initial_hold() {
                    self.orientation = orient;
                    self.distance = dist;
                }
                self.last_heading = (level_forward != DVec3::ZERO).then_some(level_forward);
            } else {
                self.last_heading = None;
                connection.set_hold(None);
                return;
            }
        }
        if self.load.is_none() {
            connection.set_hold(None);
            return;
        }
        // If `J` auto-braced the part and the server refused the fastening, release only the
        // automatic brace (preserving any manual `H` brace the player set).
        if let Some(when) = self.nailed
            && connection.refused.as_ref().is_some_and(|(_, t)| *t >= when)
        {
            self.nailed = None;
            if !self.manual_brace {
                self.resync = true;
            }
        }
        if self.resync {
            self.resync = false;
            if let Some((orient, dist)) = connection.initial_hold() {
                self.orientation = orient;
                self.distance = dist;
            }
            self.last_heading = (level_forward != DVec3::ZERO).then_some(level_forward);
        }
        let braced = self.manual_brace || self.nailed.is_some();
        if !braced {
            // Carry horizontal rotation with the body unless locked by Ctrl (fine placement).
            if !self.fine
                && level_forward != DVec3::ZERO
                && let Some(prev) = self.last_heading
            {
                let angle =
                    prev.angle_between(level_forward) * up.dot(prev.cross(level_forward)).signum();
                if angle.abs() > 1e-9 {
                    self.orientation =
                        (DQuat::from_axis_angle(up, angle) * self.orientation).normalize();
                }
            }
            if level_forward != DVec3::ZERO {
                self.last_heading = Some(level_forward);
            }
            // Apply Q + mouse yaw (about planet up) and pitch (about camera horizontal right).
            if self.pending_yaw != 0.0 {
                self.orientation =
                    (DQuat::from_axis_angle(up, -self.pending_yaw) * self.orientation).normalize();
            }
            if self.pending_pitch != 0.0 {
                let right = (view * DVec3::X)
                    .reject_from(up)
                    .normalize_or(view * DVec3::X);
                self.orientation = (DQuat::from_axis_angle(right, -self.pending_pitch)
                    * self.orientation)
                    .normalize();
            }
            if self.pending_stand_or_lay
                && let Some(q) = connection.hold_stand_or_lay(view, self.orientation)
            {
                self.orientation = q;
            }
            if self.pending_roll != 0.0
                && let Some(q) = connection.hold_roll(self.orientation, self.pending_roll)
            {
                self.orientation = q;
            }
        }
        self.clear_pending();
        let mut hold = connection.direct_hold(view, self.orientation, self.distance, braced);
        if !braced
            && !self.fine
            && let (Some(h), Some(draft), Some(avatar), Some(load)) =
                (&mut hold, draft, connection.avatar(), connection.own_load())
            && let Some(creeer_net::entity::Kind::Body(shape, _)) = connection.kinds.get(&load)
        {
            let corners = crate::builder_draw::shape_corners(shape);
            let (local_long, part_len) = crate::builder_draw::long_axis_and_len(&corners);
            if let Some((sc, st, id)) = draft.snap_hold(
                avatar.position + h.offset,
                h.turn,
                local_long,
                part_len,
                connection,
            ) {
                (h.offset, h.turn, draft.highlighted) = (sc - avatar.position, st, Some(id));
            }
        }
        connection.set_hold(hold);
    }

    fn clear_pending(&mut self) {
        self.pending_yaw = 0.0;
        self.pending_pitch = 0.0;
        self.pending_roll = 0.0;
        self.pending_stand_or_lay = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held() -> Holding {
        Holding {
            load: Some(EntityId(5)),
            ..Holding::default()
        }
    }

    #[test]
    fn nothing_held_takes_no_keys_wheel_or_mouse() {
        let mut h = Holding::default();
        assert!(!h.key(Action::Turn, true) && !h.key(Action::StandOrLay, true));
        assert!(!h.key(Action::Roll, true) && !h.key(Action::Brace, true));
        assert!(!h.wheel(1.0));
        assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
    }

    #[test]
    fn r_queues_stand_or_lay_and_z_rolls_a_quarter_turn() {
        let mut h = held();
        assert!(h.key(Action::StandOrLay, true));
        assert!(h.pending_stand_or_lay);
        assert!(h.key(Action::Roll, true));
        assert!((h.pending_roll - FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn wheel_moves_distance_closer_and_farther_or_rolls_with_q() {
        let mut h = held();
        let start = h.distance();
        assert!(h.wheel(1.0));
        assert!((h.distance() - (start + DIST_NOTCH)).abs() < 1e-12);
        h.key(Action::Fine, true);
        assert!(h.wheel(1.0));
        assert!((h.distance() - (start + DIST_NOTCH * (1.0 + FINE))).abs() < 1e-12);
        assert_eq!(h.mouse((0.0, 0.0)), (false, FINE));
        // Q + wheel rolls smoothly without changing distance.
        let dist_before_roll = h.distance();
        h.key(Action::Turn, true);
        assert!(h.wheel(2.0));
        assert!((h.distance() - dist_before_roll).abs() < 1e-12);
        assert!((h.pending_roll - 2.0 * ROLL_NOTCH * FINE).abs() < 1e-12);
        // Bounds respected.
        h.key(Action::Turn, false);
        h.key(Action::Fine, false);
        for _ in 0..100 {
            h.wheel(-1.0);
        }
        assert!((h.distance() - MIN_HOLD_DIST).abs() < 1e-12);
        for _ in 0..100 {
            h.wheel(1.0);
        }
        assert!((h.distance() - reach::PLACING).abs() < 1e-12);
    }

    #[test]
    fn h_toggles_brace_and_frees_mouse() {
        let mut h = held();
        h.key(Action::Turn, true);
        assert_eq!(h.mouse((50.0, -25.0)), (true, 1.0));
        assert!((h.pending_yaw - 50.0 * PER_PIXEL).abs() < 1e-12);
        assert!((h.pending_pitch + 25.0 * PER_PIXEL).abs() < 1e-12);
        // Braced: mouse is free to aim at crossings, even if Q is pressed.
        assert!(h.key(Action::Brace, true));
        assert!(h.braced());
        assert_eq!(h.mouse((50.0, 0.0)), (false, 1.0));
        assert!(h.key(Action::Brace, true));
        assert!(!h.braced() && h.resync);
    }

    #[test]
    fn q_let_go_of_with_nothing_held_does_not_stick_for_next_part() {
        let mut h = held();
        h.key(Action::Turn, true);
        h.load = None;
        assert!(!h.key(Action::Turn, false));
        h.load = Some(EntityId(6));
        assert_eq!(h.mouse((10.0, 0.0)), (false, 1.0));
    }
}

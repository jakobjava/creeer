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

/// A grab or drop the player just asked for, not yet confirmed by the server: the hands
/// state is predicted from it (the reach begins at the click, audit F6) and reconciled
/// against what the server tells (`Holding::predicted_carrying`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Intent {
    /// Taking a body (its entity), or a loose thing (its loose id), at this instant.
    Grab {
        body: Option<EntityId>,
        loose: Option<u64>,
        at: Instant,
    },
    /// Letting go, at this instant.
    Drop { at: Instant },
}

/// The player's direct spatial control of what their hands hold.
#[derive(Debug)]
pub struct Holding {
    /// The entity currently held (from the server).
    load: Option<EntityId>,
    /// A grab/drop asked for but unconfirmed (`Intent`); in a `Cell` so the predicted
    /// state can be read and reconciled from `&self` (carrying, drawing).
    pub(crate) intent: std::cell::Cell<Option<Intent>>,
    /// True once `initial_hold()` has succeeded for `load` (freshly spawned loose items may arrive
    /// in `kinds` a frame before their pose enters `poses()`).
    initialized: bool,
    /// Target orientation of the held part in world space.
    orientation: DQuat,
    /// Last horizontal view direction (for carrying yaw with the body unless locked by Ctrl).
    last_heading: Option<DVec3>,
    /// Hold distance along the view ray from the upper-chest hold origin (m).
    distance: f64,
    /// Maximum scroll distance for the current load (arm reach for sticks/stones, placing reach
    /// for long timbers).
    max_distance: f64,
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
            intent: std::cell::Cell::new(None),
            initialized: false,
            orientation: DQuat::IDENTITY,
            last_heading: None,
            distance: 0.52,
            max_distance: reach::PLACING,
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
            self.distance = (self.distance + notches * DIST_NOTCH * gain)
                .clamp(MIN_HOLD_DIST, self.max_distance);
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

    /// Like [`Self::update`], guiding the held part into any staked blueprint slot the
    /// aim or the part reaches in `draft` (the outline as a jig; fine/braced override).
    pub fn update_with_draft(
        &mut self,
        camera: &Camera,
        connection: &mut Connection,
        mut draft: Option<&mut crate::draft_site::Drafting>,
    ) {
        let view = camera.rotation();
        let load = connection.own_load();
        let up = connection.hold_origin().map_or(camera.up(), |(_, u)| u);
        let level_forward = (view * DVec3::NEG_Z).reject_from(up).normalize_or_zero();

        if load != self.load {
            self.load = load;
            self.intent.set(None);
            // A new part (or none): any jig engagement was for the old one.
            if let Some(draft) = &mut draft {
                draft.clear_engaged();
            }
            self.initialized = false;
            self.max_distance = reach::PLACING;
            self.manual_brace = false;
            self.nailed = None;
            self.resync = false;
            self.clear_pending();
            if load.is_none() {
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
        if !self.initialized || self.resync {
            let Some((mut orient, dist)) = connection.initial_hold() else {
                // Pose for a freshly spawned loose item hasn't entered `poses()` yet: wait one
                // frame instead of sending an uninitialized identity/fallback hold.
                return;
            };
            let max_dist = connection.hold_max_distance().unwrap_or(reach::PLACING);
            let one_hand = connection.own_carried().is_some_and(|c| c.one_hand);
            if !self.initialized
                && max_dist < reach::PLACING
                && level_forward != DVec3::ZERO
                && let Some(axis) = connection.hold_long_axis(orient)
            {
                if one_hand {
                    // Hold a light stick naturally in the right hand: carried forward-up at a
                    // relaxed diagonal from the right hip/rib side (never across the face).
                    let right = level_forward.cross(up).normalize_or(DVec3::X);
                    let want = (level_forward * 0.72 - right * 0.28 + up * 0.63).normalize();
                    let from = if axis.dot(want) < 0.0 { -axis } else { axis };
                    orient = (DQuat::from_rotation_arc(from, want) * orient).normalize();
                } else if axis.dot(up).abs() < 0.707 && axis.dot(level_forward).abs() > 0.75 {
                    // Two-handed compact part lying end-on: turn across both hands so its near end
                    // stays clear of the chest within arm reach.
                    let across = up.cross(level_forward).normalize_or(axis);
                    let flat = axis.reject_from(up).normalize_or(axis);
                    let target = if flat.dot(across) < 0.0 {
                        -across
                    } else {
                        across
                    };
                    orient = (DQuat::from_rotation_arc(flat, target) * orient).normalize();
                }
            }
            self.orientation = orient;
            self.max_distance = max_dist;
            self.distance = dist.clamp(MIN_HOLD_DIST, max_dist);
            self.initialized = true;
            self.resync = false;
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
        // The staked outline as a jig (LAWS 8: an aid the player put in the world): while
        // carrying unbraced and not fine-placing, a slot the aim or the part reaches
        // guides the hold's target into it (position and orientation), smoothly, until
        // steered away; letting go there settles the part flush. Fine (`Ctrl`) and
        // braced (`H`/`J`) always override the jig.
        if braced || self.fine {
            if let Some(draft) = &mut draft {
                draft.clear_engaged();
            }
        } else if let (Some(h), Some(draft), Some(avatar), Some(load)) =
            (&mut hold, draft, connection.avatar(), connection.own_load())
            && let Some((part_centre, part_half, local_long, part_len)) = connection
                .kinds
                .get(&load)
                .and_then(|kind| draft.guide_shape_for(kind))
        {
            let eye = reach::eye(avatar.position, up);
            if let Some((sc, st, id)) = draft.snap_hold(
                avatar.position + h.offset,
                h.turn,
                local_long,
                part_centre,
                part_len,
                part_half,
                connection,
                eye,
                camera.position,
                camera.forward(),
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

    /// Queues a yaw of the held part about planet up for the next update (rad, signed;
    /// for scripted play that turns a part to its slot as Q + mouse would).
    pub(crate) fn queue_yaw(&mut self, angle: f64) {
        self.pending_yaw = -angle;
    }
}

#[cfg(test)]
#[path = "holding_tests.rs"]
mod tests;

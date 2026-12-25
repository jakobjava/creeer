//! Direct spatial handling of what the hands hold (ADR-0036 redesign):
//!
//! - **Carry:** what is taken goes with the body (`creeer_sim::borne`; ADR-0128): beside the
//!   waist, or low before the belly, wherever the eyes look.
//! - **Hold out:** the scroll wheel away holds it out along the view ray, and moves it closer or
//!   farther within reach (`MIN_HOLD_DIST..=reach::PLACING`); all the way in, it is carried again.
//!   Turned with `Q` it is held out to be seen while turned. Lowering it onto the
//!   ground or onto beams lets the server's contact-compliant hands transfer its weight cleanly
//!   without floating, bouncing, or shoving the player.
//! - **Orient:** picked up in its exact orientation, carried horizontally with your heading; hold
//!   `Ctrl` for 5× finer control and to lock its world angle while adjusting position. Hold `Q`
//!   with the mouse to rotate (yaw/pitch) or with the wheel to roll continuously; `R` toggles
//!   standing upright ↔ lying level; `Z` rolls 90° about its length (flat ↔ on edge).
//! - **Brace & fasten:** `H` holds the part dead still in world space so you can move your
//!   crosshair freely to inspect or aim nails (`J`), and `G` puts it down
//!   where the crosshair is (`placing.rs`).

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::MIN_HOLD_DIST;
use creeer_sim::reach;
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
    /// Held out along the view (the wheel), not carried by the body.
    out: bool,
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
    /// The player leant, rolled or stood it so (Q, wheel, R): it is not laid flat for them.
    turned: bool,
    /// Being put down where it is aimed (`placing.rs`).
    placing: Option<placing::Placing>,
    /// From where, along what way the player aims it, if not as the camera is.
    pub aims: Option<(DVec3, DVec3)>,
    /// A tool being taken up (`taking.rs`), and what was asked for meanwhile, now due.
    taking: Option<taking::Taking>,
    due: Option<taking::Then>,
}

impl Default for Holding {
    fn default() -> Self {
        Self {
            load: None,
            intent: std::cell::Cell::new(None),
            initialized: false,
            orientation: DQuat::IDENTITY,
            last_heading: None,
            out: false,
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
            turned: false,
            placing: None,
            aims: None,
            taking: None,
            due: None,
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

    /// Whether what is held is held out where the player aims, not carried by the body.
    pub fn held_out(&self) -> bool {
        self.out || self.turning || self.braced() || self.placing.is_some()
    }

    /// Holds it out this far (m, clamped within reach; for scripted playthroughs).
    pub fn set_distance(&mut self, distance: f64) {
        self.out = true;
        self.distance = distance.clamp(MIN_HOLD_DIST, reach::PLACING);
    }

    /// Called when `J` starts fastening what is held: braces it still in place until `G` or `H`
    /// (or automatically unbraces if the server refuses the command and `H` was not set manually).
    pub fn pin(&mut self) {
        if self.holding() {
            self.nailed = Some(Instant::now());
        }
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
        let up = connection.hold_origin().map_or(camera.up(), |(_, u)| u);
        let ahead = self.aims.map_or(view * DVec3::NEG_Z, |a| a.1);
        let level_forward = ahead.reject_from(up).normalize_or_zero();
        connection.set_facing(level_forward);
        if let Some(lifted) = self.take(connection, level_forward) {
            connection.set_hold(Some(lifted));
            return;
        }
        // Made tools ride at the right side (`carry::at_side`), steered only as they are put down.
        let tool_word = connection
            .inventory
            .hands
            .as_ref()
            .is_some_and(|h| h.word == "tool");
        let put_down = self.load.filter(|_| self.placing.is_some());
        let load = connection.own_load().filter(|id| {
            put_down == Some(*id)
                || connection
                    .items
                    .get(id)
                    .map_or(!tool_word, |l| l.grip.is_none() && l.parts.is_empty())
        });

        if load != self.load {
            self.load = load;
            self.intent.set(None);
            // A new part (or none): any jig engagement was for the old one.
            if let Some(draft) = &mut draft {
                draft.clear_engaged();
            }
            self.initialized = false;
            (self.out, self.turned, self.placing) = (false, false, None);
            self.max_distance = reach::PLACING;
            self.manual_brace = false;
            self.nailed = None;
            self.resync = false;
            self.clear_pending();
            self.last_heading = None;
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
            // One-hand only (`!hold_two_handed`) and compact (`max_dist`): a light stick rides
            // diagonally from the right hip. Two-hand parts lying end-on are turned across both
            // hands in `Connection::initial_hold` (`place.rs`) and must not be re-tilted here.
            if !self.initialized
                && one_hand
                && !connection.hold_two_handed()
                && max_dist < reach::PLACING
                && level_forward != DVec3::ZERO
                && let Some(axis) = connection.hold_long_axis(orient)
            {
                let right = level_forward.cross(up).normalize_or(DVec3::X);
                // (As a stick lies in a fist held out thumb up, the wrist at ease: ADR-0128.)
                let want = (level_forward * 0.30 - right * 0.42 + up * 0.85).normalize();
                let from = if axis.dot(want) < 0.0 { -axis } else { axis };
                orient = (DQuat::from_rotation_arc(from, want) * orient).normalize();
            }
            // A large thing is turned square to whoever takes it up, not carried cornerwise.
            if !self.initialized && connection.hold_two_handed() {
                orient = connection
                    .hold_squared(orient, level_forward)
                    .unwrap_or(orient);
            }
            self.orientation = orient;
            self.max_distance = max_dist;
            self.distance = dist.clamp(MIN_HOLD_DIST, max_dist);
            self.initialized = true;
            self.resync = false;
            // (Taken with the eyes on it: it turned to the view then.)
            self.last_heading = (level_forward != DVec3::ZERO).then_some(level_forward);
        }
        let braced = self.manual_brace || self.nailed.is_some();
        // Carried, it turns with the trunk; held out, with the view.
        let trunk = (connection.trunk)
            .and_then(|t| t.reject_from(up).try_normalize())
            .unwrap_or(level_forward);
        let out = self.held_out();
        if !braced {
            self.face(if out { level_forward } else { trunk }, up);
            // Apply Q + mouse yaw (about planet up) and pitch (about camera horizontal right).
            if self.pending_yaw != 0.0 {
                self.orientation =
                    (DQuat::from_axis_angle(up, -self.pending_yaw) * self.orientation).normalize();
            }
            self.turned |=
                self.pending_stand_or_lay || self.pending_pitch != 0.0 || self.pending_roll != 0.0;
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
        let mut hold = if out {
            connection.direct_hold(view, self.orientation, self.distance, braced)
        } else {
            connection.borne_hold(trunk, self.orientation, camera.forward())
        };
        // Being put down, it goes where it is aimed instead.
        if let Some(to) = self.place(camera, connection) {
            hold = Some(to);
        }
        // Staked blueprint jig (LAWS 8): fine (`Ctrl`) and braced (`H`/`J`) always override.
        // (Only what the player holds out or puts down: carried past a slot, it stays with them.)
        if braced || self.fine || !out {
            if let Some(draft) = &mut draft {
                draft.clear_engaged();
            }
        } else if let (Some(h), Some(draft), Some(avatar), Some(load)) =
            (&mut hold, draft, connection.avatar(), load)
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
                self.placed_in(sc, st);
            }
        }
        connection.set_hold(hold);
    }

    /// Turns what is held about `up` with whoever holds it, from the way it last went with to
    /// `way` (level; none: left as it is), unless locked by Ctrl (fine placement).
    fn face(&mut self, way: DVec3, up: DVec3) {
        if way == DVec3::ZERO {
            return;
        }
        if !self.fine
            && let Some(prev) = self.last_heading
        {
            let angle = prev.angle_between(way) * up.dot(prev.cross(way)).signum();
            if angle.abs() > 1e-9 {
                self.orientation =
                    (DQuat::from_axis_angle(up, angle) * self.orientation).normalize();
            }
        }
        self.last_heading = Some(way);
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

#[path = "holding_input.rs"]
mod input;
#[path = "placing.rs"]
pub(crate) mod placing;
#[path = "taking.rs"]
pub(crate) mod taking;

#[cfg(test)]
#[path = "placing_tests.rs"]
mod placing_tests;
#[cfg(test)]
#[path = "holding_tests.rs"]
mod tests;

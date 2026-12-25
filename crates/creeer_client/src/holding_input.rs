//! The keys, wheel and mouse that turn and slide what the hands hold (split from `holding.rs`).

use super::{DIST_NOTCH, FINE, Holding, PER_PIXEL, ROLL_NOTCH};
use crate::bindings::Action;
use creeer_server::client::MIN_HOLD_DIST;
use std::f64::consts::FRAC_PI_2;

impl Holding {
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

    /// Every turn key let go (a menu or overlay opened, focus lost): Q and Ctrl
    /// up, and rotation they queued thrown away instead of applied later.
    pub fn release_turn_keys(&mut self) {
        self.turning = false;
        self.fine = false;
        self.clear_pending();
    }

    /// Scroll wheel: holds the part out, moves it closer or farther, and all the way in has the
    /// body carry it again (or rolls it smoothly while `Q` is
    /// held; or, being put down, turned the way it is to lie). Returns whether it consumed the scroll.
    pub fn wheel(&mut self, notches: f64) -> bool {
        if !self.holding() {
            return false;
        }
        if self.braced() {
            return true;
        }
        let gain = if self.fine { FINE } else { 1.0 };
        if self.placing.is_some() {
            self.turns_round(notches * gain);
        } else if self.turning {
            self.pending_roll += notches * ROLL_NOTCH * gain;
        } else if !self.out {
            // Away from the body: held out where the player aims. (In: it is already.)
            self.out = notches > 0.0;
        } else if notches < 0.0 && self.distance <= MIN_HOLD_DIST + 1e-9 {
            // All the way in: carried by the body again.
            self.out = false;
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
}

#[cfg(test)]
#[path = "holding_input_tests.rs"]
mod tests;

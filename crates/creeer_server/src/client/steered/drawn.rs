//! The player's own load as drawn: the server's pose moved on by the shared law's travel
//! the server has not yet shown, tethered at the display where the prediction world has
//! no shapes (structures, other players), and clamped out of the prediction world itself.

use super::super::Connection;
use super::{p_avatar, stepped};
use crate::world::DT;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_sim::carry;
use std::collections::BTreeMap;

impl Connection {
    /// The player's own load in `poses` moved on by how far the hands' law takes it that the
    /// server has not yet shown (`Steered`).
    pub(crate) fn steered_drawn(&self, poses: &mut BTreeMap<EntityId, Pose>) {
        let s = &self.steered;
        let Some(load) = s.load else { return };
        if s.follows.is_empty() {
            return;
        }
        let Some(pose) = poses.get_mut(&load) else {
            return;
        };
        let (mut newest, shown) = (s.newest(), s.at(self.applied_at(self.drawn_at)));
        // Advance smoothly between 60 Hz ticks toward the current frame's live hold so turning the
        // mouse at high refresh rates feels immediate with zero 60 Hz stutter.
        let sub_dt = self.predicted.as_ref().map_or(0.0, |p| p.since_tick());
        if sub_dt > 1e-6 {
            let avatar = p_avatar(self).unwrap_or((DVec3::ZERO, DVec3::ZERO, DVec3::Y));
            let supports = self.lead_supports(newest.offset, newest.turn);
            newest = stepped(
                newest,
                s.live_hold,
                s.grip,
                &s.probe,
                &supports,
                avatar,
                s.one_hand,
                sub_dt,
                self.predicted.as_ref(),
            );
        }
        // God-object tether at the display (Zilles & Salisbury 1995; audit F3): the law
        // stepped above is now blocked by the prediction world's touches, but that world has
        // no structures or other players, so a load pressed onto one of those would still
        // slide in for a round trip, then snap back. The shown law's lead over the server's
        // load (`err`) past the tether
        // (`carry::STEERED_LEAD*`: the server's plan never leads the point held by more)
        // measures that penetration; `free_step` keeps the step newest−shown except the
        // part that only deepens it. In free space the lead is within the tether and the
        // drawn load is exactly as before; blocked, it rests where the server has it.
        let grip = s.grip;
        let held_grip = pose.position + pose.orientation * grip;
        let delta = (newest.offset + newest.turn * grip) - (shown.offset + shown.turn * grip);
        let delta_turn = creeer_physics::so3::log(newest.turn * shown.turn.conjugate());
        let old_orientation = pose.orientation;
        let (lead, lead_turn) = if s.one_hand {
            (carry::STEERED_LEAD_LIGHT, carry::STEERED_LEAD_TURN_LIGHT)
        } else {
            (carry::STEERED_LEAD, carry::STEERED_LEAD_TURN)
        };
        // The shown law leads the server's load by the grip spring's own lag as well as
        // by any block: at the plan's speed the lag is rate/ω (at the cap speed, exactly
        // the tether). The threshold is the tether plus that lag at the step's rate over
        // the round trip, so free motion at speed is never mistaken for a block; at rest
        // (pressed in, stepping nowhere) it falls back to the tether alone.
        let newest_seq = s.follows.back().map_or(0.0, |(q, _)| f64::from(*q));
        let trip = ((newest_seq - self.applied_at(self.drawn_at)) * DT).max(DT);
        let w = 2.0
            * std::f64::consts::PI
            * if s.one_hand {
                carry::GRIP_HZ_LIGHT
            } else {
                carry::GRIP_HZ
            };
        let lag = delta.length() / (w * trip);
        let lag_turn = delta_turn.length() / (w * trip);
        let tethered = self.avatar_at(self.drawn_at).map(|av| {
            let err = (shown.offset + shown.turn * grip) - (held_grip - av.position);
            let err_turn = creeer_physics::so3::log(shown.turn * old_orientation.conjugate());
            let orientation =
                (creeer_physics::so3::exp(free_step(err_turn, delta_turn, lead_turn + lag_turn))
                    * old_orientation)
                    .normalize();
            let grip_at = held_grip + free_step(err, delta, lead + lag);
            Pose {
                position: grip_at - orientation * grip,
                orientation,
            }
        });
        match tethered {
            Some(drawn) => *pose = drawn,
            None => {
                pose.position += newest.offset - shown.offset;
                pose.orientation =
                    (newest.turn * shown.turn.conjugate() * pose.orientation).normalize();
            }
        }
        // The proxy itself never penetrates the prediction world: the step above adds the
        // law's travel to the server's pose, and where the law was blocked that travel
        // still carries the drawn load past the surface by the grip spring's lag (the
        // server's body stops, its plan — and the shown law — led it). Clamp the drawn
        // pose out of any overlap the world reports, deepest first, as in `stepped`.
        if let Some(p) = &self.predicted {
            for _ in 0..4 {
                let touches = p.touching_at(&s.probe.shapes, pose.position, pose.orientation);
                let Some(deep) = touches
                    .iter()
                    .filter(|t| t.gap < -1e-9)
                    .min_by(|a, b| a.gap.total_cmp(&b.gap))
                else {
                    break;
                };
                pose.position += deep.normal * (-deep.gap);
            }
        }
    }

    /// The avatar as the snapshot at or before fractional tick `tick` had it, so the shown
    /// law and the server's load are compared in the frame they were both stated in.
    fn avatar_at(&self, tick: f64) -> Option<Pose> {
        let avatar = self.welcome.as_ref()?.avatar;
        let mut at = None;
        for s in self.receiver().snapshots() {
            if f64::from(s.tick) > tick {
                break;
            }
            at = s.states.get(&avatar).map(|st| Pose {
                position: st.position(),
                orientation: st.orientation(),
            });
        }
        at
    }

    /// How far the player's own load is drawn from where the server has it (m, the world's
    /// frame; rad), as it is drawn now (for tests and diagnostics): the drawn pose less the
    /// server's pose at the same moment, tether included.
    pub fn steered_by(&self) -> (DVec3, f64) {
        let Some(load) = self.steered.load else {
            return (DVec3::ZERO, 0.0);
        };
        let (Some(drawn), Some(server)) = (
            self.poses().get(&load).copied(),
            self.server_poses().get(&load).copied(),
        ) else {
            return (DVec3::ZERO, 0.0);
        };
        (
            drawn.position - server.position,
            drawn.orientation.angle_between(server.orientation),
        )
    }

    /// The newest input made with the load in hand, and the input the server had applied at the
    /// moment drawn (fractional): their difference is the round trip as the player sees it.
    pub fn steered_inputs(&self) -> (u32, f64) {
        let newest = self.steered.follows.back().map_or(0, |s| s.0);
        (newest, self.applied_at(self.drawn_at))
    }
}

/// The step from the shown law to the newest, minus the part that only deepens a block
/// already shown: the drawn load then rests where the server has it while pressed into
/// it, and moves exactly with the step in free space. The evidence of a block is the
/// shown law's lead over the server's load past the threshold `lead` (m or rad, tether
/// plus spring lag): in free flight that lead is only the spring's lag and the step is
/// legitimate travel-to-come (kept whole, however far past the tether the newest law
/// has already run — cap it there and the load waits on the server a round trip, the
/// lag this prediction exists to remove). As the shown penetration grows past the
/// threshold the step's deepening part is removed in proportion (engagement over one
/// tether's worth of penetration, so there is no snap as it engages or lifts).
/// Continuous everywhere: each excess is a hockey-stick of its vector (no direction to
/// flip as a lead crosses zero), and at rest in a block the step is nothing to remove.
fn free_step(err: DVec3, step: DVec3, lead: f64) -> DVec3 {
    let excess = |v: DVec3| v - v.clamp_length_max(lead);
    let engage = if lead > 1e-12 {
        (excess(err).length() / lead).clamp(0.0, 1.0)
    } else {
        1.0
    };
    step - (excess(err + step) - excess(err)) * engage
}

#[cfg(test)]
mod tests {
    use super::free_step;
    use creeer_math::glam::DVec3;
    #[test]
    fn free_space_steps_whole_and_a_block_keeps_the_load_at_the_surface() {
        let down = -DVec3::Y;
        // In free space (the shown law within the tether): the step whole, however far
        // past the tether the newest law has run (legitimate travel-to-come).
        let err = down * 0.04;
        assert!((free_step(err, down * 0.03, 0.08) - down * 0.03).length() < 1e-12);
        assert!((free_step(err, down * 0.30, 0.08) - down * 0.30).length() < 1e-12);
        // Pressed in (shown 15 cm past the server's load, tether 8 cm: engagement
        // 7/8): stepping further in keeps next to nothing (the load rests where the
        // server has it); stepping back out but still in keeps next to nothing too —
        // it lifts as the aim leaves the block, and then at once (stepping clear:
        // the whole exit, less the engaged share of the lead already spent).
        let blocked = down * 0.15;
        assert!(free_step(blocked, down * 0.05, 0.08).length() < 0.01);
        assert!(free_step(blocked, -down * 0.05, 0.08).length() < 0.01);
        let clear = free_step(blocked, -down * 0.20, 0.08);
        assert!((clear + down * 0.14).length() < 0.01, "{clear}");
        // Sideways motion kept while blocked downward, downward next to nothing.
        let side = free_step(blocked, DVec3::X * 0.05 + down * 0.05, 0.08);
        assert!(side.x > 0.01 && side.y.abs() < 0.02, "{side}");
        // No lead at all (just taken, law and load together): the step whole.
        assert!((free_step(DVec3::ZERO, down * 0.05, 0.08) - down * 0.05).length() < 1e-12);
    }
}

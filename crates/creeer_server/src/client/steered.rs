//! The player's own load drawn where the server's hands will bring it (G2.10, ADR-0036). The
//! server draws it at its pose a round trip after the player aimed it; so the client steps the
//! hands' steered law (straight to the hold at the grip-equilibrium speeds, `creeer_sim::carry`)
//! on each input it sends, as the server will when the input arrives, and draws the load moved
//! on by how far that law took it from the input the server had applied at the moment drawn
//! (each snapshot says which: `Snapshot::last_input`) to the newest, tethered at the display
//! (`free_step` below) where the server's load is blocked. Where the server follows the law
//! in free space, the drawn load glides as the server's will, a round trip early, and comes
//! to the server's without a jump.
//!
//! (Drawn at the newest hold at once, the load jumped there and the server's came on behind at
//! the hands' speed, drawn up to 2.5 m apart as the view swept from the ground to the sky; and a
//! model of a damped plan the server no longer followed for aimed holds drew it astray, G2.10.)
//! Held steady (fastening), the server holds a point in the world: the hold's changes then count
//! for nothing. As the god-object of haptics (Zilles and Salisbury 1995) keeps the hand's intent
//! apart from what it holds, a load blocked (it did not follow) is drawn in what blocks it for
//! the round trip and its glide, then where the server has it.

use super::Connection;
use crate::world::DT;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::{AvatarInput, Hold};
use creeer_sim::carry;
use std::collections::{BTreeMap, VecDeque};

/// Where the hands' law has brought the load after an input: its place from the avatar (m) and
/// its turn, in the world's frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Follow {
    offset: DVec3,
    turn: DQuat,
}

/// The steering of the player's own load, as the client draws it.
#[derive(Debug, Default)]
pub(crate) struct Steered {
    /// The load.
    load: Option<EntityId>,
    /// The holds of the inputs made since it was taken that the law has not yet been stepped
    /// on: until the server has shown one applied (`steered_advance`), the law starts there.
    pending: VecDeque<(u32, Option<Hold>)>,
    /// Where the law brought it after each input, oldest first.
    follows: VecDeque<(u32, Follow)>,
    /// Where the hands grip it, in its frame (as the server last told: `Carried::grip`).
    grip: DVec3,
    /// Whether carried in one hand (uses crisp wrist speeds matching server `hands_plan::directly`).
    one_hand: bool,
    /// Angular acceleration limit matching the server's `hands_plan::directly` (rad/s²).
    alpha: f64,
    /// Latest frame-rate hold target from `set_hold` for smooth sub-tick render interpolation.
    pub(super) live_hold: Option<Hold>,
}

/// The law stepped on from `from` towards `hold` (none, or held steady: not moved), at the point
/// the hands grip (`grip`, in the load's frame), using the same translation speed and torque-aware
/// stopping turn curve as the server's `hands_plan::directly` over `dt` s.
fn stepped(
    from: Follow,
    hold: Option<Hold>,
    grip: DVec3,
    alpha: f64,
    one_hand: bool,
    dt: f64,
) -> Follow {
    match hold {
        Some(h) if !h.steady && dt > 1e-9 => {
            let (fastest, brake, max_turn) = if one_hand {
                (carry::LIGHT_FASTEST, carry::LIGHT_BRAKE, carry::LIGHT_TURN)
            } else {
                (
                    carry::STEERED_FASTEST,
                    carry::STEERED_BRAKE,
                    carry::STEERED_TURN,
                )
            };
            let at = from.offset + from.turn * grip;
            let to = h.offset + h.turn * grip;
            let next_at = carry::steered_move_step_with(at, to, dt, fastest, brake);
            let (turn, _) = carry::steered_turn_step_with(from.turn, h.turn, alpha, max_turn, dt);
            Follow {
                offset: next_at - turn * grip,
                turn,
            }
        }
        _ => from,
    }
}

/// Estimates the server's steered angular acceleration limit `alpha` (rad/s²) for entity `kind`.
fn turn_alpha(kind: Option<&creeer_net::entity::Kind>, one_hand: bool) -> f64 {
    use creeer_net::entity::{Kind, Shape};
    let Some(Kind::Body(shape, matter)) = kind else {
        return 60.0;
    };
    let mass = matter.mass.max(0.05);
    let (radius, largest_moment) = match shape {
        Shape::Box(h) => {
            let r = h.length();
            let (sx, sy, sz) = (2.0 * h.x, 2.0 * h.y, 2.0 * h.z);
            let ix = mass * (sy * sy + sz * sz) / 12.0;
            let iy = mass * (sx * sx + sz * sz) / 12.0;
            let iz = mass * (sx * sx + sy * sy) / 12.0;
            (r, ix.max(iy).max(iz))
        }
        Shape::Sphere(r) => (*r, 0.4 * mass * r * r),
        Shape::Hull(pts) => {
            let r = pts.iter().map(|p| p.length()).fold(0.05, f64::max);
            (r, 0.4 * mass * r * r)
        }
    };
    let torque = if one_hand {
        11.0
    } else {
        carry::two_hand_torque(2.0 * radius)
    };
    (0.75 * torque / largest_moment.max(1e-6)).max(4.0)
}

impl Steered {
    /// Where the law had it at input `x` (fractional, between inputs).
    fn at(&self, x: f64) -> Follow {
        let mut below = self.follows.front().map_or(Follow::default(), |s| s.1);
        let mut below_seq = self.follows.front().map_or(0.0, |s| f64::from(s.0));
        for (seq, f) in &self.follows {
            let seq = f64::from(*seq);
            if seq > x {
                let share = ((x - below_seq) / (seq - below_seq)).clamp(0.0, 1.0);
                return Follow {
                    offset: below.offset.lerp(f.offset, share),
                    turn: below.turn.slerp(f.turn, share),
                };
            }
            (below, below_seq) = (*f, seq);
        }
        below
    }

    /// Where the law has it after the newest input.
    fn newest(&self) -> Follow {
        self.follows.back().map_or(Follow::default(), |f| f.1)
    }
}

impl Connection {
    /// An input made: the law stepped on towards its hold (none, or held steady: not moved).
    pub(super) fn steered_input(&mut self, input: &AvatarInput) {
        let load = self.own_load();
        let live = self.steered.live_hold;
        if load != self.steered.load {
            // Taken anew (or let go): the law starts afresh.
            self.steered = Steered {
                load,
                live_hold: live,
                ..Steered::default()
            };
        }
        // (Where the server last told the hands grip it: aimed, at its balance point.)
        let carried = self.own_carried();
        self.steered.grip = carried.map_or(DVec3::ZERO, |c| c.grip);
        self.steered.one_hand = carried.is_some_and(|c| c.one_hand);
        self.steered.alpha = turn_alpha(
            load.and_then(|id| self.kinds.get(&id)),
            self.steered.one_hand,
        );
        let s = &mut self.steered;
        if input.hold.is_none() {
            // Held by the hands themselves (not aimed): the server's, drawn as it is; aimed
            // again, the law starts afresh where the server has it.
            s.follows.clear();
            s.pending.clear();
            return;
        }
        match s.follows.back() {
            Some(&(_, last)) => s.follows.push_back((
                input.seq,
                stepped(last, input.hold, s.grip, s.alpha, s.one_hand, DT),
            )),
            None => s.pending.push_back((input.seq, input.hold)),
        }
    }

    /// The law started where the server had the load when it had applied an input (as drawn
    /// now, before any correction), and stepped on by the newer inputs' holds. (Started where it
    /// was drawn when taken, a round trip before the server's hands had it there, the law glided
    /// 0.2 m behind the server's to the same hold, G2.10.)
    fn steered_start(&mut self) {
        let applied = self.applied_at(self.drawn_at).floor();
        let s = &self.steered;
        let (Some(load), true) = (s.load, s.follows.is_empty()) else {
            return;
        };
        if !s.pending.front().is_some_and(|p| f64::from(p.0) <= applied) {
            return;
        }
        let (Some(me), Some(drawn)) = (self.avatar(), self.poses().get(&load).copied()) else {
            return;
        };
        let start = Follow {
            offset: drawn.position - me.position,
            turn: drawn.orientation,
        };
        let s = &mut self.steered;
        while s.pending.get(1).is_some_and(|p| f64::from(p.0) <= applied) {
            s.pending.pop_front();
        }
        let Some((seq, _)) = s.pending.pop_front() else {
            return;
        };
        s.follows.push_back((seq, start));
        while let Some((seq, hold)) = s.pending.pop_front() {
            let last = s.follows.back().map_or(start, |f| f.1);
            s.follows
                .push_back((seq, stepped(last, hold, s.grip, s.alpha, s.one_hand, DT)));
        }
    }

    /// The input the server had applied at tick `tick` of the timeline drawn (fractional: one a
    /// tick between the snapshots that say).
    fn applied_at(&self, tick: f64) -> f64 {
        let mut before: Option<(f64, f64)> = None;
        for s in self.receiver().snapshots() {
            let (t, l) = (f64::from(s.tick), f64::from(s.last_input));
            if t > tick {
                return match before {
                    Some((t0, l0)) => l0 + (l - l0) * (tick - t0) / (t - t0),
                    None => l,
                };
            }
            before = Some((t, l));
        }
        before.map_or(0.0, |(t, l)| l + (tick - t).max(0.0))
    }

    /// The timeline drawn moved on: what the server has applied for good is forgotten (one
    /// kept to interpolate from).
    pub(super) fn steered_advance(&mut self) {
        self.steered_start();
        let applied = self.applied_at(self.drawn_at).floor() - 1.0;
        let s = &mut self.steered;
        while s.follows.get(1).is_some_and(|n| f64::from(n.0) <= applied) {
            s.follows.pop_front();
        }
    }

    /// The player's own load in `poses` moved on by how far the hands' law takes it that the
    /// server has not yet shown (`Steered`).
    pub(super) fn steered_drawn(&self, poses: &mut BTreeMap<EntityId, Pose>) {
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
            newest = stepped(newest, s.live_hold, s.grip, s.alpha, s.one_hand, sub_dt);
        }
        // God-object tether at the display (Zilles & Salisbury 1995; audit F3): the law
        // stepped above knows nothing of surfaces (the server's plan is blocked by supports
        // and tethered to the point held, `hands_plan::directly`), so drawn by it alone a
        // load pressed onto posts or ground slides into them for a round trip, then snaps
        // back. The shown law's lead over the server's load (`err`) past the tether
        // (`carry::STEERED_LEAD*`: the server's plan never leads the point held by more)
        // measures that penetration; `free_step` keeps the step newest−shown except the
        // part that only deepens it. In free space the lead is within the tether and the
        // drawn load is exactly as before; blocked, it rests where the server has it.
        let grip = s.grip;
        let held_grip = pose.position + pose.orientation * grip;
        let delta = (newest.offset + newest.turn * grip)
            - (shown.offset + shown.turn * grip);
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
        let w = 2.0 * std::f64::consts::PI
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
            let orientation = (creeer_physics::so3::exp(free_step(
                err_turn,
                delta_turn,
                lead_turn + lag_turn,
            )) * old_orientation)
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
            at = s
                .states
                .get(&avatar)
                .map(|st| Pose {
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

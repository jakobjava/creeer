//! The player's own load drawn where the server's hands will bring it (G2.10, ADR-0036). The
//! server draws it at its pose a round trip after the player aimed it; so the client steps the
//! hands' steered law on each input it sends, as the server will when the input arrives, and
//! draws the load moved on by how far that law took it from the input the server had applied
//! at the moment drawn (each snapshot says which: `Snapshot::last_input`) to the newest.
//! Where the server follows the law in free space, the drawn load glides as the server's will,
//! a round trip early, and comes to the server's without a jump.
//!
//! Since W3-13 the law stepped here is the server's own (`creeer_sim::carry::directly`:
//! tether, support blocking, weight share, torque-limited turn), fed with the prediction
//! world's touches at the load (`World::touching_at` on the prediction world) and the
//! replicated shape's own inertia tensor for its turn — so a load aimed into a post or
//! the ground is drawn stopped the frame it is aimed there, and the server's pose, when
//! it arrives, agrees with the drawn one instead of snapping back. What the prediction
//! world does not have (other players, what lies loose on a structure) has no shape there to stop
//! at (see `docs/future-improvements.md`).
//!
//! (Drawn at the newest hold at once, the load jumped there and the server's came on behind at
//! the hands' speed, drawn up to 2.5 m apart as the view swept from the ground to the sky; and a
//! model of a damped plan the server no longer followed for aimed holds drew it astray, G2.10.)
//! Held steady (fastening), the server holds a point in the world: the hold's changes then count
//! for nothing.

use super::Connection;
use crate::world::DT;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::{AvatarInput, Hold};
use creeer_sim::carry;
use std::collections::VecDeque;

/// Where the hands' law has brought the load after an input: its place from the avatar (m) and
/// its turn, in the world's frame, and the share of its weight its supports carry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Follow {
    offset: DVec3,
    turn: DQuat,
    rest_share: f64,
}

mod drawn;
mod probe;
use probe::{Probe, probe_for};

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
    /// Whether carried in one hand (uses crisp wrist speeds matching the server's shared step (`carry::directly`)).
    one_hand: bool,
    /// The load's replicated shapes and turn limit, for the prediction world's touches and the
    /// shared turn curve. Cached against `probe_kind` + `probe_one_hand`: rebuilding per
    /// input would re-decode a solid's spec and re-merge its hulls every tick; a kind
    /// (a solid's spec bytes carry its revision) only changes when the shape does.
    probe: Probe,
    probe_kind: Option<creeer_net::entity::Kind>,
    probe_one_hand: bool,
    /// The steering of what was last let go: drawn on by it until the server's own letting go
    /// is what is shown (`steered/drawn.rs`).
    let_go: Option<Box<Steered>>,
    /// The tick drawn when the law was started ([`Connection::steered_start`]).
    begun: f64,
    /// Latest frame-rate hold target from `set_hold` for smooth sub-tick render interpolation.
    pub(super) live_hold: Option<Hold>,
    /// The tick drawn when the player last reached for something to take (`hold.rs`).
    pub(super) reached: Option<f64>,
}

/// The shared steered law stepped on from `from` towards `hold` (none, or held steady: not
/// moved), at the point the hands grip (`grip`, in the load's frame), against `supports` (the
/// prediction world's touches at the load) with the avatar's `(centre, v, up)`, over `dt` s.
/// This is the server's own step (`carry::directly`): the same tether, blocking and weight
/// share, so the drawn load stops where the server's hands stop it. The held point here is
/// the plan's own last place (the client has no physics body for the load), so the tether
/// holds it exactly as it would against a grip spring that followed the plan.
///
/// What the law cannot do without that body is stop at a movable thing met sideways (on the
/// server the physics stops the body and the tether stops the plan; the law's own blocking
/// is for fixed sides and downward supports). The client has no body for the load, so the
/// drawn proxy is clamped out of any penetration the prediction world reports when it is
/// drawn (`steered/drawn.rs`) — Zilles and Salisbury's proxy: where the world lets the load
/// be, not where the aim means it.
#[allow(clippy::too_many_arguments)]
fn stepped(
    from: Follow,
    hold: Option<Hold>,
    grip: DVec3,
    probe: &Probe,
    supports: &[carry::SupportHit],
    avatar: (DVec3, DVec3, DVec3),
    one_hand: bool,
    dt: f64,
) -> Follow {
    match hold {
        Some(h) if !h.steady && dt > 1e-9 => {
            let (centre, v, up) = avatar;
            let plan = carry::SteeredPlan {
                at: from.offset + from.turn * grip,
                turn: from.turn,
                rest_share: from.rest_share,
            };
            let held = centre + plan.at;
            let target = centre + h.offset + h.turn * grip;
            let out = carry::directly(
                plan,
                (centre, v, up),
                (target, h.turn),
                (held, from.turn),
                supports,
                false,
                probe.alpha,
                one_hand,
                dt,
            );
            Follow {
                offset: out.plan.at - out.plan.turn * grip,
                turn: out.plan.turn,
                rest_share: out.plan.rest_share,
            }
        }
        Some(_) => Follow {
            rest_share: 0.0,
            ..from
        },
        _ => from,
    }
}

/// Touches within this gap count as contact (m): at rest a gap of millimetres is contact.
const TOUCH_MARGIN: f64 = 0.005;

/// Shapes at one pose, as `World::touching_at` probes.
fn probes_of(
    shapes: &[creeer_physics::world::shape::Shape],
    at: DVec3,
    turn: DQuat,
) -> Vec<(
    creeer_physics::world::shape::Pose,
    &creeer_physics::world::shape::Shape,
)> {
    let pose = creeer_physics::world::narrow::pose(at, turn);
    shapes.iter().map(|s| (pose, s)).collect()
}

/// Touches as the shared carry law's supports: a touch carries no measured force (the
/// client knows contact, not its size), so it is fed as a force past the law's threshold
/// — the law blocks only movement aimed into the touch, which is exactly the pressing
/// the server's measured force would block. Fixed where the other side is ground or
/// fixed geometry.
fn supports_of(touches: Vec<creeer_physics::world::Touch>) -> Vec<carry::SupportHit> {
    touches
        .into_iter()
        .map(|t| carry::SupportHit {
            normal: t.normal,
            force: 1.0,
            fixed: t.other.is_none(),
            gap: t.gap,
        })
        .collect()
}

/// A shape at `(at, turn)` pushed out of the prediction world's overlaps (m): out of the
/// deepest overlap, then re-asked (a face's corners report the same overlap several
/// times; the deepest one is the penetration), at most four times.
pub(super) fn push_out(
    p: &crate::predicted::Predicted,
    shapes: &[creeer_physics::world::shape::Shape],
    mut at: DVec3,
    turn: DQuat,
) -> DVec3 {
    for _ in 0..4 {
        let touches = p.touching(&probes_of(shapes, at, turn), TOUCH_MARGIN);
        let Some(deep) = touches
            .iter()
            .filter(|t| t.gap < -1e-9)
            .min_by(|a, b| a.gap.total_cmp(&b.gap))
        else {
            break;
        };
        at += deep.normal * (-deep.gap);
    }
    at
}

/// The predicted avatar's `(centre, velocity, up)` in the world, while it is predicted.
fn p_avatar(s: &Connection) -> Option<(DVec3, DVec3, DVec3)> {
    s.predicted.as_ref().and_then(|p| p.avatar_state())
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
                    rest_share: below.rest_share + (f.rest_share - below.rest_share) * share,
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

    /// A stamp of the steered hold's state (the drawn-poses sample's key, `draw.rs`):
    /// which load, which inputs the law has stepped and queued, its grip and live target.
    pub(super) fn stamp(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |v: u64| {
            h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
        };
        mix(u64::from(self.load.map_or(0, |l| l.0)));
        mix(u64::try_from(self.follows.len()).unwrap_or(u64::MAX));
        mix(u64::from(self.follows.back().map_or(0, |(seq, _)| *seq)));
        mix(u64::try_from(self.pending.len()).unwrap_or(u64::MAX));
        mix(self.grip.x.to_bits());
        mix(self.grip.y.to_bits());
        mix(self.grip.z.to_bits());
        mix(u64::from(self.one_hand as u8));
        match &self.live_hold {
            Some(hold) => {
                mix(hold.offset.x.to_bits());
                mix(hold.offset.y.to_bits());
                mix(hold.offset.z.to_bits());
                mix(hold.turn.x.to_bits());
                mix(hold.turn.y.to_bits());
                mix(hold.turn.z.to_bits());
                mix(hold.turn.w.to_bits());
                mix(u64::from(hold.steady as u8) + 2 * u64::from(hold.lays as u8));
            }
            None => mix(0x9e37_79b9_7f4a_7c15),
        }
        h
    }
}

impl Connection {
    /// What the load at centre offset `offset` from the avatar, turned `turn`, touches in the
    /// prediction world: its supports for the shared law (empty where nothing is predicted).
    fn lead_supports(&self, offset: DVec3, turn: DQuat) -> Vec<carry::SupportHit> {
        let (Some(p), Some((centre, _, _))) = (&self.predicted, p_avatar(self)) else {
            return Vec::new();
        };
        supports_of(p.touching(
            &probes_of(&self.steered.probe.shapes, centre + offset, turn),
            TOUCH_MARGIN,
        ))
    }

    /// An input made: the law stepped on towards its hold (none, or held steady: not moved).
    pub(super) fn steered_input(&mut self, input: &AvatarInput) {
        let load = self.own_load();
        let live = self.steered.live_hold;
        if load != self.steered.load {
            // Taken anew (or let go): the law starts afresh.
            let mut was = std::mem::take(&mut self.steered);
            was.let_go = None;
            self.steered = Steered {
                load,
                live_hold: live,
                let_go: was.load.is_some().then(|| Box::new(was)),
                ..Steered::default()
            };
        }
        // (Where the server last told the hands grip it: aimed, at its balance point.)
        let carried = self.own_carried();
        self.steered.grip = carried.map_or(DVec3::ZERO, |c| c.grip);
        self.steered.one_hand = carried.is_some_and(|c| c.one_hand);
        let one_hand = self.steered.one_hand;
        let kind = load.and_then(|id| self.kinds.get(&id));
        if self.steered.probe_one_hand != one_hand || self.steered.probe_kind.as_ref() != kind {
            self.steered.probe = probe_for(kind, one_hand);
            self.steered.probe_kind = kind.cloned();
            self.steered.probe_one_hand = one_hand;
        }
        if input.hold.is_none() {
            // Held by the hands themselves (not aimed): the server's, drawn as it is; aimed
            // again, the law starts afresh where the server has it.
            self.steered.follows.clear();
            self.steered.pending.clear();
            return;
        }
        // The prediction world has just stepped this input: step the shared law against the
        // touches it has there, as the server will against its supports when the input lands.
        let probe = self.steered.probe.clone();
        let grip = self.steered.grip;
        let avatar = p_avatar(self).unwrap_or((DVec3::ZERO, DVec3::ZERO, DVec3::Y));
        let next = self.steered.follows.back().map(|&(_, last)| {
            let supports = self.lead_supports(last.offset, last.turn);
            (last, supports)
        });
        let s = &mut self.steered;
        match next {
            Some((last, supports)) => s.follows.push_back((
                input.seq,
                stepped(
                    last, input.hold, grip, &probe, &supports, avatar, one_hand, DT,
                ),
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
            rest_share: 0.0,
        };
        // The replay steps against the prediction world's touches now (the world has moved
        // on since those inputs; the touches are where the load is drawn, as they were then).
        let probe = self.steered.probe.clone();
        let grip = self.steered.grip;
        let one_hand = self.steered.one_hand;
        let avatar = p_avatar(self).unwrap_or((DVec3::ZERO, DVec3::ZERO, DVec3::Y));
        let begun = self.drawn_at;
        let s = &mut self.steered;
        while s.pending.get(1).is_some_and(|p| f64::from(p.0) <= applied) {
            s.pending.pop_front();
        }
        let Some((seq, _)) = s.pending.pop_front() else {
            return;
        };
        s.follows.push_back((seq, start));
        s.begun = begun;
        while let Some((seq, hold)) = s.pending.pop_front() {
            let last = s.follows.back().map_or(start, |f| f.1);
            let supports = match self.predicted.as_ref() {
                Some(p) => supports_of(p.touching(
                    &probes_of(&probe.shapes, avatar.0 + last.offset, last.turn),
                    TOUCH_MARGIN,
                )),
                None => Vec::new(),
            };
            let next = stepped(last, hold, grip, &probe, &supports, avatar, one_hand, DT);
            s.follows.push_back((seq, next));
        }
    }

    /// The input the server had applied at tick `tick` of the timeline drawn (fractional: one a
    /// tick between the snapshots that say; past the newest, its).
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
        before.map_or(0.0, |(_, l)| l)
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
}

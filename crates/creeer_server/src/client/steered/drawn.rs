//! The player's own load as drawn: the server's pose moved on by the shared law's travel
//! the server has not yet shown, clamped out of the prediction world itself.

use super::super::Connection;
use super::{Follow, p_avatar, stepped};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use std::collections::BTreeMap;

/// What the player steers is drawn ahead of the server's by all their lead after so many ticks.
const LEADS: f64 = 9.0;

/// How much of what comes over [`LEADS`] ticks has come, `ticks` after it began.
fn come(ticks: f64) -> f64 {
    let part = (ticks / LEADS).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// `pose` (the server's, a little in the past) as it is to the avatar there (`from`), now about
/// the avatar as `predicted`.
fn about(pose: Pose, from: Pose, predicted: Pose) -> Pose {
    let on = predicted.orientation * from.orientation.conjugate();
    Pose {
        position: predicted.position + on * (pose.position - from.position),
        orientation: (on * pose.orientation).normalize(),
    }
}

impl Connection {
    /// What the player's own avatar carries is drawn where it is to the avatar, both as drawn a
    /// little in the past (`interpolated`), from the avatar as predicted (`predicted`), so it moves
    /// with the hands (G1.4f: drawn in the past behind a predicted avatar, it floated behind them).
    ///
    /// Just taken it still lies where it lay, and is drawn there till the hands have it, coming to
    /// them over [`LEADS`] ticks. (Drawn about the avatar at once, what was taken on the run leapt
    /// by as far as they had gone in the round trip, 0.4 m; the hands were told to hold it there,
    /// and it was torn after, against what stood by: a pot leant 32 degrees; ADR-0169.)
    pub(in crate::client) fn in_own_hands(
        &self,
        poses: &mut BTreeMap<EntityId, Pose>,
        interpolated: Option<Pose>,
        predicted: Pose,
    ) {
        let Some(from) = interpolated else {
            return;
        };
        let s = &self.steered;
        let main = (self.own_load()).map(|id| (id, s.came.filter(|_| s.load == Some(id))));
        let beside =
            (self.own_beside()).map(|id| (id, s.beside.filter(|b| b.0 == id).map(|b| b.1)));
        for (load, since) in main.into_iter().chain(beside) {
            let came = since.map_or(0.0, |t| come(self.drawn_at - t));
            if let Some(pose) = poses.get_mut(&load) {
                let borne = about(*pose, from, predicted);
                pose.position = pose.position.lerp(borne.position, came);
                pose.orientation = pose.orientation.slerp(borne.orientation, came).normalize();
            }
        }
    }

    /// Where `load` is about the player's avatar as the server has them, as if it had come to the
    /// hands: what their law starts from.
    pub(super) fn borne_with(&self, load: EntityId) -> Option<Pose> {
        let poses = self.playback.sample(&self.receiver);
        let from = poses.get(&self.welcome.as_ref()?.avatar)?;
        Some(about(
            *poses.get(&load)?,
            *from,
            self.predicted.as_ref()?.pose()?,
        ))
    }

    /// The input the server had applied at tick `tick` of the timeline drawn (fractional: one a
    /// tick between the snapshots that say; past the newest, its).
    pub(super) fn applied_at(&self, tick: f64) -> f64 {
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
            );
        }
        // The server's pose moved on by the law's travel it has not yet shown. Where the
        // law was blocked in the prediction world that travel already stops at the
        // surface; where it was blocked by what the prediction world lacks (structures,
        // other players) the drawn load rides in until the server's pose arrives — the
        // one remaining display-only transient (docs/future-improvements.md).
        self.led(s, pose, (newest, shown));
        // The proxy itself never penetrates the prediction world: the step above adds the
        // law's travel to the server's pose, and where the law was blocked that travel
        // still carries the drawn load past the surface by the grip spring's lag (the
        // server's body stops, its plan — and the shown law — led it). Clamp the drawn
        // pose out of any overlap the world reports, deepest first.
        if let Some(p) = &self.predicted {
            pose.position = super::push_out(p, &s.probe.shapes, pose.position, pose.orientation);
        }
    }

    /// What the hands last let go, in `poses`, still moved on by what the player had steered it
    /// that the server has not yet shown: the server's pose of it is a little in the past, and
    /// drawn there at once it sprang back to where it was carried a moment before (2026-12-21:
    /// a lump set down leapt 23 cm up and fell again). As the past shown reaches the letting
    /// go, the lead is nothing, and it is where the server has it.
    pub(crate) fn let_go_drawn(&self, poses: &mut BTreeMap<EntityId, Pose>) {
        let Some(s) = self.steered.let_go.as_deref() else {
            return;
        };
        let Some(load) = s
            .load
            .filter(|l| Some(*l) != self.steered.load || !self.steers())
        else {
            return;
        };
        if s.follows.is_empty() {
            return;
        }
        if let Some(pose) = poses.get_mut(&load) {
            let (newest, shown) = (s.newest(), s.at(self.applied_at(self.drawn_at)));
            self.led(s, pose, (newest, shown));
        }
    }

    /// Held by the hands themselves from this input on (not aimed): the server's; aimed again, the
    /// law starts afresh where the server has it. Till the server has applied this input what the
    /// player steered it leads on, as with what is let go. (Drawn as the server had it at once, a
    /// saw brought to the side was 15 cm back on its way there for a tenth of a second.)
    pub(super) fn steered_left(&mut self) {
        let s = &mut self.steered;
        s.pending.clear();
        if s.follows.is_empty() {
            return;
        }
        s.let_go = Some(Box::new(super::Steered {
            load: s.load,
            follows: std::mem::take(&mut s.follows),
            begun: s.begun,
            ..super::Steered::default()
        }));
    }

    /// `pose` moved on from what the server has `shown` to the `newest` steered: over its first
    /// moments, not all at once. (A board picked up leapt 17 cm from one frame to the next.)
    fn led(&self, s: &super::Steered, pose: &mut Pose, (newest, shown): (Follow, Follow)) {
        let part = come(self.drawn_at - s.begun);
        pose.position += (newest.offset - shown.offset) * part;
        let turned = DQuat::IDENTITY.slerp(newest.turn * shown.turn.conjugate(), part);
        pose.orientation = (turned * pose.orientation).normalize();
    }

    /// What is drawn from the newest snapshot on by the hands' law alone: the load, the one last
    /// let go, and the avatar they are drawn from. (Run on at the speed it had, as all else is,
    /// a tool laid down went up to 0.8 m off its way on a machine that stuttered; ADR-0139.)
    pub(in crate::client) fn steered_known(&self) -> Vec<EntityId> {
        // (Thrown, it flies on as all else does, once the letting go is shown.)
        let applied = self.applied_at(self.drawn_at);
        let let_go = (self.steered.let_go.as_deref())
            .filter(|s| s.follows.back().is_some_and(|f| f64::from(f.0) > applied))
            .and_then(|s| s.load);
        let mut known: Vec<_> = self.steered.load.into_iter().chain(let_go).collect();
        if !self.fallen && !known.is_empty() {
            known.extend(self.welcome.as_ref().map(|w| w.avatar));
        }
        known
    }

    /// Whether what the hands hold is drawn as the player steers it (told by the server that it
    /// does so: till then it is drawn where it hung).
    pub fn steers(&self) -> bool {
        !self.steered.follows.is_empty()
    }

    /// How far the player's own load is drawn from where the server has it (m, the world's
    /// frame; rad), as it is drawn now (for tests and diagnostics): the drawn pose less the
    /// server's pose at the same moment.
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

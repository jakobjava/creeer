//! Where each entity is drawn now: interpolated, the player's own avatar (and what it holds)
//! as predicted.

use super::Connection;
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError, atomic::AtomicU64};

/// The drawn poses sampled for the current frame stamp, per variant: the player's own load
/// as drawn steered (`poses`) and as the server has it (`server_poses`). One sample per
/// variant per frame serves every caller (the snapshot, the aims, the HUD, the held load):
/// before this memo each `poses()` re-sampled every entity and re-stepped the shared carry
/// law and its prediction-world clamp for the aimed hold. `generation` is bumped by every entry
/// point that can move what is drawn; `taken` counts the samples actually taken.
#[derive(Debug, Default)]
pub(crate) struct PosesState {
    cache: Mutex<PosesCache>,
    generation: AtomicU64,
    taken: AtomicU64,
    /// Shared maps built (one per stamp per variant): tests and benches.
    shared_built: AtomicU64,
}

/// The two sampled variants' poses at their stamps, each behind one `Arc` so
/// every caller in a frame holds the same map (audit-client M3: the owned
/// clone API remains for callers not yet migrated).
#[derive(Debug, Default)]
struct PosesCache {
    steered: Option<(u64, Arc<BTreeMap<EntityId, Pose>>)>,
    server: Option<(u64, Arc<BTreeMap<EntityId, Pose>>)>,
}

impl Connection {
    /// The player's own avatar as drawn, once it has come.
    pub fn avatar(&self) -> Option<Pose> {
        if self.fallen {
            // Down: its pelvis as the server has it.
            let pelvis = self.welcome.as_ref()?.avatar;
            let poses = self.playback.sample(&self.receiver);
            return poses.get(&pelvis).copied();
        }
        self.predicted.as_ref()?.pose()
    }

    /// The server tick drawn at (fractional; a little in the past).
    pub fn drawn_at(&self) -> f64 {
        self.drawn_at
    }

    /// Every entity's pose to draw it at now (the player's own avatar where it is predicted).
    /// An owned clone of the frame's one shared sample ([`Self::poses_shared`]); kept for
    /// callers that need to own the map.
    pub fn poses(&self) -> BTreeMap<EntityId, Pose> {
        self.shown_poses(true)
    }

    /// The same drawn poses, shared: every caller within one sample stamp holds the same
    /// `Arc` (one map built per stamp, not one clone per caller — the snapshot, the
    /// crossings, the ground, the HUD and the aims of one walking frame). Values are
    /// identical to [`Self::poses`]'s.
    pub fn poses_shared(&self) -> Arc<BTreeMap<EntityId, Pose>> {
        self.shown_poses_shared(true)
    }

    /// Shared pose maps built so far (one per stamp per variant; tests and benches).
    pub fn poses_shared_builds(&self) -> u64 {
        self.poses_state.shared_built.load(Ordering::Relaxed)
    }

    /// The same, with the player's own load where the server has it (no steered lead):
    /// what the drawn load is measured from (`steered_by`). Both go through the one
    /// playback clock (`playback.sample`, adaptive interpolation), so the drawn load
    /// and the server's pose it is measured from are always the same moment.
    pub(super) fn server_poses(&self) -> BTreeMap<EntityId, Pose> {
        self.shown_poses(false)
    }

    /// Forgets the sampled poses: every entry point that can move what is drawn (a frame's
    /// update or input, a told message, a new hold or statics) bumps the generation the
    /// sample stamp mixes in, so the next ask samples afresh — and only that ask.
    pub(super) fn bump_poses(&self) {
        self.poses_state.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// The poses sampled so far (one per variant per frame; tests and benches).
    pub fn pose_samples(&self) -> u64 {
        self.poses_state.taken.load(Ordering::Relaxed)
    }

    /// A stamp of everything a sample depends on (cheap O(1) fields only; the client's
    /// per-frame caches key on it too): the generation
    /// above, the drawn tick and newest snapshot, who is in view (count and avatar), the
    /// prediction's tick and time since it, and the steered hold's state (which inputs the
    /// law has stepped, its grip and its live target). Equal stamps take the same sample:
    /// between the frames' updates nothing here moves, and any movement the stamp cannot
    /// see is one of the bumped entry points' doing.
    pub fn poses_stamp(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |v: u64| {
            h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
        };
        mix(self.poses_state.generation.load(Ordering::Relaxed));
        mix(self.drawn_at.to_bits());
        mix(u64::from(self.receiver.newest().map_or(0, |s| s.tick)));
        mix(u64::try_from(self.kinds.len()).unwrap_or(u64::MAX));
        mix(u64::from(self.fallen as u8));
        mix(u64::from(self.welcome.as_ref().map_or(0, |w| w.avatar.0)));
        if let Some(p) = &self.predicted {
            mix(u64::from(p.tick().unwrap_or(0)));
            mix(p.since_tick().to_bits());
        }
        mix(self.steered.stamp());
        h
    }

    fn shown_poses(&self, steered: bool) -> BTreeMap<EntityId, Pose> {
        (*self.shown_poses_shared(steered)).clone()
    }

    /// The one shared sample for `steered` at the current stamp: a hit returns the
    /// cached `Arc` itself; a miss samples once, wraps that map in an `Arc` and
    /// caches it for the stamp's remaining callers.
    fn shown_poses_shared(&self, steered: bool) -> Arc<BTreeMap<EntityId, Pose>> {
        let stamp = self.poses_stamp();
        {
            let cache = (self.poses_state.cache.lock()).unwrap_or_else(PoisonError::into_inner);
            let slot = if steered {
                &cache.steered
            } else {
                &cache.server
            };
            if let Some((seen, poses)) = slot
                && *seen == stamp
            {
                return Arc::clone(poses);
            }
        }
        self.poses_state.taken.fetch_add(1, Ordering::Relaxed);
        let poses = Arc::new(self.sample_poses(steered));
        self.poses_state
            .shared_built
            .fetch_add(1, Ordering::Relaxed);
        let mut cache = (self.poses_state.cache.lock()).unwrap_or_else(PoisonError::into_inner);
        if steered {
            cache.steered = Some((stamp, Arc::clone(&poses)));
        } else {
            cache.server = Some((stamp, Arc::clone(&poses)));
        }
        poses
    }

    fn sample_poses(&self, steered: bool) -> BTreeMap<EntityId, Pose> {
        let mut poses = self.playback.sample(&self.receiver);
        poses.retain(|id, _| self.kinds.contains_key(id));
        if self.fallen {
            return poses;
        }
        let Some(p) = &self.predicted else {
            return poses;
        };
        // Bodies just out of the prediction slide to where they are interpolated; those in it
        // are drawn as predicted (ADR-0025).
        for (id, pose) in &mut poses {
            pose.position += p.released(*id);
        }
        if steered {
            self.let_go_drawn(&mut poses);
        }
        for (id, pose) in p.nearby() {
            if poses.contains_key(&id) {
                poses.insert(id, pose);
            }
        }
        if let (Some(w), Some(pose)) = (&self.welcome, p.pose()) {
            let drawn = poses.insert(w.avatar, pose);
            self.in_own_hands(&mut poses, drawn, pose);
            // Moved on by what the player steered it that the server has not yet shown.
            if steered {
                self.steered_drawn(&mut poses);
            }
        }
        poses
    }
}

/// What the connection tells of itself.
impl Connection {
    /// How far the prediction of the player's avatar was corrected.
    pub fn corrections(&self) -> crate::predicted::Corrections {
        self.predicted
            .as_ref()
            .map(|p| p.corrections)
            .unwrap_or_default()
    }

    /// How the connection fares: round trip, loss, bytes a second each way.
    pub fn network(&self) -> creeer_net::renet::NetworkInfo {
        self.renet.network_info()
    }

    /// The terrain it was given.
    pub fn terrain(&self) -> Option<&std::sync::Arc<creeer_terrain::Terrain>> {
        self.terrain.as_ref()
    }

    /// The snapshots received (for tests and diagnostics).
    pub fn receiver(&self) -> &super::Receiver {
        &self.receiver
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame asks for the drawn poses many times (snapshot, aims, HUD, the held load):
    /// the interpolation sample and the steered-drawn step must be taken once per variant,
    /// not once per caller. Before the memo each `poses()` re-sampled every entity and
    /// re-stepped the aimed hold.
    #[test]
    fn poses_are_sampled_once_until_the_frame_moves_on() {
        let (end, _server) = creeer_net::link::memory();
        let mut conn = Connection::memory(end, "poses", 0);
        for _ in 0..5 {
            let _ = conn.poses();
        }
        assert_eq!(conn.pose_samples(), 1, "five asks, one sample");
        for _ in 0..5 {
            let _ = conn.server_poses();
        }
        assert_eq!(
            conn.pose_samples(),
            2,
            "the server's take is its own one sample"
        );
        // The frame moves on: a new sample is taken (and then reused again).
        conn.update(std::time::Duration::from_millis(16));
        let _ = conn.poses();
        assert_eq!(conn.pose_samples(), 3, "a new frame samples again");
        let _ = conn.poses();
        assert_eq!(conn.pose_samples(), 3, "and reuses it");
    }

    /// What is told as seen is what was drawn: before the first snapshot that one is drawn, and
    /// a player who acts at once upon joining is not refused for a tick it never saw.
    #[test]
    fn nothing_is_seen_before_the_first_snapshot() {
        use crate::server::tests::{Game, still};
        let mut game = Game::new(crate::world::tests::world());
        game.join("ada", None);
        let mut told = 0;
        for _ in 0..30 {
            game.run(1, still);
            let c = &game.clients[0].0;
            if let Some(oldest) = c.receiver().snapshots().next() {
                told += 1;
                let (seen, oldest) = (c.drawn_at(), f64::from(oldest.tick));
                assert!(seen >= oldest, "seen at {seen}, first told at {oldest}");
            }
        }
        assert!(told > 10, "snapshots came");
    }

    /// The same, beside a predicted avatar with a welcome (the bare-connection test above
    /// has neither): the stamp's predicted-tick/since and steered live-hold fields move the
    /// sample exactly when they move, and not between asks.
    #[test]
    fn poses_stay_one_sample_beside_a_predicted_avatar() {
        use crate::server::tests::{Game, still};
        use creeer_math::glam::{DQuat, DVec3};
        use creeer_net::message::Hold;
        let mut game = Game::new(crate::world::tests::world());
        game.join("ada", None);
        game.run(60, still);
        let c = &mut game.clients[0].0;
        assert!(c.avatar().is_some(), "the avatar is predicted");
        let before = c.pose_samples();
        for _ in 0..5 {
            let _ = c.poses();
        }
        assert_eq!(c.pose_samples() - before, 1, "five asks, one sample");
        // A new live hold (the steered stamp's field) resamples once, then reuses.
        c.set_hold(Some(Hold {
            offset: DVec3::new(0.4, 0.0, 0.5),
            turn: DQuat::IDENTITY,
            steady: false,
            lays: false,
        }));
        let before = c.pose_samples();
        for _ in 0..5 {
            let _ = c.poses();
        }
        assert_eq!(c.pose_samples() - before, 1, "the new hold samples once");
        let before = c.pose_samples();
        for _ in 0..5 {
            let _ = c.server_poses();
        }
        assert_eq!(c.pose_samples() - before, 1, "the server's take likewise");
    }

    /// M3 (audit-client): within one sample stamp the shared accessor hands every
    /// caller the same `Arc` (one map built per stamp, not one clone per caller),
    /// its values equal to the owned clone API's; a new stamp builds a new map.
    #[test]
    fn shared_poses_are_one_arc_per_sample_and_match_the_clone_api() {
        let (end, _server) = creeer_net::link::memory();
        let mut conn = Connection::memory(end, "shared", 0);
        let builds0 = conn.poses_shared_builds();
        let first = conn.poses_shared();
        let second = conn.poses_shared();
        assert!(
            std::sync::Arc::ptr_eq(&first, &second),
            "one shared map per stamp"
        );
        assert_eq!(
            conn.poses_shared_builds() - builds0,
            1,
            "one shared build for both asks"
        );
        assert_eq!(
            *first,
            conn.poses(),
            "the shared values are the clone API's values"
        );
        conn.update(std::time::Duration::from_millis(16));
        let third = conn.poses_shared();
        assert!(
            !std::sync::Arc::ptr_eq(&first, &third),
            "a new stamp builds a new shared map (the first is still held)"
        );
        assert_eq!(conn.poses_shared_builds() - builds0, 2, "and counts it");
        assert_eq!(*third, conn.poses());
    }
}

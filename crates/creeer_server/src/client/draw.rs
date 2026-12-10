//! Where each entity is drawn now: interpolated, the player's own avatar (and what it holds)
//! as predicted.

use super::Connection;
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use std::collections::BTreeMap;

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
    pub fn poses(&self) -> BTreeMap<EntityId, Pose> {
        self.shown_poses(true)
    }

    /// The same, with the player's own load where the server has it (no steered lead):
    /// what the drawn load is measured from (`steered_by`). Both go through the one
    /// playback clock (`playback.sample`, adaptive interpolation), so the drawn load
    /// and the server's pose it is measured from are always the same moment.
    pub(super) fn server_poses(&self) -> BTreeMap<EntityId, Pose> {
        self.shown_poses(false)
    }

    fn shown_poses(&self, steered: bool) -> BTreeMap<EntityId, Pose> {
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

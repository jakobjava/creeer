//! What is taken up, from where, and how the hand comes to it easiest (ADR-0140, ADR-0144).

use super::super::Holding;
use super::super::stepping_up::{LOW, down_to, stands_for};
use super::{Stage, Taking};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::Camera;
use creeer_server::Connection;

/// What is taken up: a body, or a small thing that lies on the ground as scenery (G1.6), which is
/// a body once a hand has it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Of {
    Body(EntityId),
    Lying(u64),
}

impl Of {
    /// Where it is, and how turned.
    pub(super) fn pose(self, c: &Connection) -> Option<(DVec3, DQuat)> {
        match self {
            Self::Body(id) => (c.poses().get(&id)).map(|p| (p.position, p.orientation)),
            Self::Lying(id) => c.laid.get(&id).map(|l| (l.centre, l.turn)),
        }
    }
}

impl Taking {
    /// Whether it is in the player's hands by now: a body then, about its own middle.
    pub(super) fn is_mine(&mut self, c: &Connection) -> bool {
        let load = c.own_load();
        match (self.of, load) {
            (Of::Body(id), _) => load == Some(id),
            (Of::Lying(_), Some(id)) if matches!(self.stage, Stage::Asked(_)) => {
                let look = c.items.get(&id).and_then(|l| l.grip);
                let (Some(grip), true) = (look, c.poses().contains_key(&id)) else {
                    return false;
                };
                (self.of, self.grip) = (Of::Body(id), grip);
                true
            }
            _ => false,
        }
    }
}

impl Holding {
    /// Chooses how far round the handle the hand comes to a tool just begun to be taken up, once;
    /// and sees how far short of it the hand is.
    pub(in super::super) fn take_easily(
        &mut self,
        camera: &Camera,
        c: &Connection,
        animator: &crate::animate::Animator,
    ) {
        let Some(Taking {
            stage: Stage::Reaches,
            rolled,
            ..
        }) = self.taking
        else {
            return;
        };
        let (Some(work), Some(me)) = (self.taking_up(c), c.avatar()) else {
            return;
        };
        let up = me.position.normalize();
        let forward = camera.forward().reject_from(up).normalize_or(DVec3::X);
        let handle = work.grip.position;
        let low = |me: DVec3| (me - up * down_to(me, handle), up, forward);
        // (Once, for where they will stand: gone down for it, the trunk turns with the arm. Bent
        // straight over, no hand came to a handle on the ground.)
        let (roll, twist) = rolled.map_or_else(
            || {
                let there = low(stands_for(me.position, handle));
                let so = (work.down > LOW)
                    .then(|| animator.lays_so(there, (DQuat::IDENTITY, &work), None))
                    .flatten();
                so.map_or_else(
                    || (animator.takes(there, &work, None).0, 0.0),
                    |lain| (lain.roll, lain.twist),
                )
            },
            |roll| (roll, work.twist),
        );
        let has = crate::animate::Work {
            round: roll,
            twist,
            ..work
        };
        let short = animator.lacks(low(me.position), &has);
        if let Some(t) = &mut self.taking {
            (t.rolled, t.twist, t.short) = (Some(roll), twist, short);
        }
    }
}

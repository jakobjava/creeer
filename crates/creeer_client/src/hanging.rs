//! How what one hand holds hangs there as it is taken up (split from `holding.rs`).

use super::Holding;
use super::taking::Of;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::Hold;
use creeer_server::Connection;
use creeer_sim::carry;

/// Whether body `id` is a tool that works by being swung (`Assembly::is_swung`).
fn is_swung(c: &Connection, id: EntityId) -> bool {
    (c.items.get(&id)).is_some_and(|l| l.grip.is_some() && l.swing.is_some() && l.edge.is_none())
}

/// Where a tool carried at the side of the body has its middle (off the body's), and how it is
/// turned: as the server's hands have it.
pub(super) fn at_side(
    c: &Connection,
    (of, facing): (Of, DVec3),
    grip: DVec3,
) -> Option<(DVec3, DQuat)> {
    let me = c.avatar()?;
    let up = me.position.normalize();
    let hand = carry::at_side(me.position, up, facing) - me.position;
    let swung = matches!(of, Of::Body(id) if is_swung(c, id));
    let turn = (carry::facing_frame(facing, up) * carry::tool_ahead(swung)).normalize();
    Some((hand - turn * grip, turn))
}

/// How the light stick `load`, turned `turn`, hangs in the one hand that takes it up, its holder
/// facing `forward` (level): as it lies in a fist held out thumb up, the wrist at ease (ADR-0128).
pub(super) fn hangs(c: &Connection, turn: DQuat, (forward, up): (DVec3, DVec3)) -> DQuat {
    let Some(axis) = c.hold_long_axis(turn) else {
        return turn;
    };
    let right = forward.cross(up).normalize_or(DVec3::X);
    let want = (forward * 0.30 - right * 0.42 + up * 0.85).normalize();
    let from = if axis.dot(want) < 0.0 { -axis } else { axis };
    (DQuat::from_rotation_arc(from, want) * turn).normalize()
}

impl Holding {
    /// Whether the hands hold a tool to swing, rolled in them as the player turns it (ADR-0170).
    pub(crate) fn rolls(&self) -> bool {
        self.rolled.is_some()
    }

    /// Where a tool to swing is held, rolled about its haft by what the player turned it: the edge
    /// turns with it, and with that the cut. None: as the server's hands have it by themselves.
    pub(super) fn swung(&mut self, c: &Connection, (forward, up): (DVec3, DVec3)) -> Option<Hold> {
        let held = c.own_load().filter(|id| is_swung(c, *id));
        if held != self.rolled.map(|r| r.0) {
            self.rolled = held.map(|id| (id, 0.0));
        }
        let (id, roll) = self.rolled.as_mut()?;
        *roll += std::mem::take(&mut self.pending_roll);
        if *roll == 0.0 {
            return None;
        }
        let facing = (c.trunk)
            .and_then(|t| t.reject_from(up).try_normalize())
            .unwrap_or(forward);
        let grip = c.items.get(id)?.grip?;
        let (side, turn) = at_side(c, (Of::Body(*id), facing), DVec3::ZERO)?;
        let turn = (turn * DQuat::from_rotation_x(*roll)).normalize();
        Some(Hold {
            offset: side - turn * grip,
            turn,
            steady: false,
            lays: false,
        })
    }
}

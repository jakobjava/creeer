//! Drag-stream decisions (ADR-00XX round 1, review items 1 and 7):
//! pure seams the planet frame calls, tested headless with fake ticks.
//! Whether a held head engages a stroke is the shared sim predicate
//! replicated on the held item (`ItemLook`); whether the aim streams
//! additionally needs a solid target and tick pacing.

use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::Target;

/// Whether to stream: the held head engages a drag (sim predicate,
/// replicated on the item look) aimed at a solid the server can hit.
/// Anything else keeps the ordinary strike path (never suppressed).
pub(crate) fn should_stream_drag(head_engages: bool, on_solid: bool) -> bool {
    head_engages && on_solid
}

/// Tick pacing: at most one aim per server tick, and only when the
/// aim (body + point) changed since the last send (item 7). `seen`
/// is the aim's drawn tick (fractional, as snapshots are numbered).
pub(crate) fn drag_due(last_seen: f64, seen: f64, changed: bool) -> bool {
    changed && seen >= last_seen + 1.0
}

/// The planet frame's pacing state between rendered frames.
#[derive(Default)]
pub(crate) struct DragPacer {
    last_seen: f64,
    last_aim: Option<(Option<EntityId>, DVec3)>,
}

impl DragPacer {
    /// Whether `target` may stream now; records it when it does.
    pub(crate) fn due(&mut self, target: &Target) -> bool {
        let aim = (target.body, target.at);
        let changed = self.last_aim != Some(aim);
        if drag_due(self.last_seen, target.seen, changed) {
            self.last_seen = target.seen;
            self.last_aim = Some(aim);
            true
        } else {
            false
        }
    }

    /// Forgets the last send (Use released): the next press streams fresh.
    pub(crate) fn reset(&mut self) {
        self.last_seen = f64::NEG_INFINITY;
        self.last_aim = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{drag_due, should_stream_drag};

    #[test]
    fn only_engaging_heads_on_solids_stream() {
        // Blunt/auger heads never suppress ordinary strikes (item 1).
        assert!(!should_stream_drag(false, true), "blunt head: no stream");
        assert!(
            should_stream_drag(true, true),
            "saw/wedge/scribe on a solid"
        );
        assert!(
            !should_stream_drag(true, false),
            "built member/container/ground: ordinary strike path"
        );
        assert!(!should_stream_drag(false, false));
    }

    #[test]
    fn pacing_sends_at_most_one_aim_per_server_tick_on_change() {
        // Item 7: many rendered frames in one server tick → ≤1 aim.
        assert!(drag_due(9.0, 10.0, true), "first aim of a new tick goes");
        assert!(!drag_due(10.0, 10.4, true), "same tick again: held back");
        assert!(!drag_due(9.0, 10.0, false), "unchanged aim: held back");
        assert!(drag_due(10.0, 11.0, true), "next tick, changed aim goes");
        assert!(
            !drag_due(11.0, 10.0, true),
            "stale seen never goes backwards"
        );
    }
}

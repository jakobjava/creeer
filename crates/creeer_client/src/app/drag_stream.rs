//! Drag-stream decisions (ADR-00XX round 1, review items 1 and 7):
//! pure seams the planet frame calls, tested headless with fake ticks.
//! Whether a held head engages a stroke is the shared sim predicate
//! replicated on the held item (`ItemLook`); whether the aim streams
//! additionally needs a solid target and tick pacing.

#[cfg(test)]
mod tests {
    use super::{drag_due, should_stream_drag};

    #[test]
    fn only_engaging_heads_on_solids_stream() {
        // Blunt/auger heads never suppress ordinary strikes (item 1).
        assert!(!should_stream_drag(false, true), "blunt head: no stream");
        assert!(should_stream_drag(true, true), "saw/wedge/scribe on a solid");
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
        assert!(!drag_due(11.0, 10.0, true), "stale seen never goes backwards");
    }
}

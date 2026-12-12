//! A blow arriving in a fresh dent (split out for the 400-line limit).

use super::tests::{ada, heaps};
use super::*;

/// Two blows landing on the same aim point (a swing begun before the first dent was cut,
/// as when two players strike the same spot): the second finds the ground under the aim
/// point and digs it, instead of arriving in the dent's air and doing nothing.
#[test]
fn digging_the_same_point_twice_digs_twice() {
    let (mut w, ada, at) = ada(true);
    let swing = {
        let held = w
            .carried(ada)
            .and_then(|c| w.items.bodies.get(&c))
            .and_then(|i| i.swinging())
            .expect("the pick in hand");
        creeer_sim::strike::swing_of(held.mass, held.gyration, held.carry, held.strike)
    };
    let locked = w.lock_head(ada);
    w.dig(ada, at, &swing, locked.as_ref());
    let pit = w.digging.pits.get(&spot(at)).expect("a ledger");
    let (first_volume, first_heap) = (pit.volume, heaps(&w));
    assert!(first_volume > 0.0 && first_heap > 0.0, "the first blow dug");
    w.dig(ada, at, &swing, locked.as_ref());
    let pit = w.digging.pits.get(&spot(at)).expect("the same ledger");
    assert!(
        pit.volume > first_volume,
        "the second blow dug nothing: {} m³ after {} m³",
        pit.volume,
        first_volume
    );
    assert!(heaps(&w) > first_heap, "no heap grew on the second blow");
}

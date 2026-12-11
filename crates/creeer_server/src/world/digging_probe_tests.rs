//! Digging probe (split from `digging_tests.rs` for the line limit): each blow's time.

use super::tests::ada;
use creeer_terrain::geology::deposits::tangent_frame;
use std::time::Instant;

#[test]
#[ignore = "slow: probe: each blow's time"]
fn probe_blow_times() {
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
    let up = at.normalize();
    let (east, north) = tangent_frame(up);
    let (mut most, mut sum) = (0.0f64, 0.0);
    for k in 0..3000u32 {
        let off = if k % 2 == 0 { east } else { north } * if k % 4 < 2 { -0.5 } else { 0.5 };
        let p = w.ground_under(at + off + up * 0.5);
        let t = Instant::now();
        w.dig(ada, p, &swing, locked.as_ref());
        let s = t.elapsed().as_secs_f64() * 1e3;
        (most, sum) = (most.max(s), sum + s);
        if k % 100 == 99 {
            eprintln!(
                "{k}: mean {:.2} ms, worst {most:.1} ms, {} pits, {} edits",
                sum / 100.0,
                w.digging.pits.len(),
                w.terrain.edits().len()
            );
            (most, sum) = (0.0, 0.0);
        }
    }
}

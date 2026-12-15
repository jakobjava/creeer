//! Content carried against its closed forms: a plug's front arriving after the pipe's transit
//! time, unsmeared and coming back intact when the flow turns; streams mixing by mass; a
//! stirred tank's 1 − e^(−ṁt/M); the books of every quantity.

use super::{Holding, Tracer};
use creeer_math::det;

/// A plug of tracer through a pipe of 1000 kg at 2 kg/s: none arrives before 500 s, all after,
/// the front sharp; turned round, the pipe gives back what went in, unmixed.
#[test]
fn a_plug_arrives_after_its_transit_unsmeared() {
    let mut t = Tracer::new(1);
    let (a, b) = (
        t.node(Holding::Source, 0.0, &[1.0]),
        t.node(Holding::Source, 0.0, &[0.0]),
    );
    let pipe = t.link(a, b, 1000.0, &[0.0]);
    let none = [0.0; 2];
    for _ in 0..49 {
        t.step(&[2.0], &none, 10.0);
    }
    assert_eq!(t.delivered(pipe, b), vec![0.0], "not yet at 490 s");
    t.step(&[2.0], &none, 10.0);
    t.step(&[2.0], &none, 10.0);
    assert_eq!(t.delivered(pipe, b), vec![1.0], "there at 510 s");
    // Half filled (500 kg of tracer at a, 500 clear at b), turned round: out at a comes the
    // tracer for 250 s, then the clear water that was ahead of it.
    let mut t = Tracer::new(1);
    let (a, b) = (
        t.node(Holding::Source, 0.0, &[1.0]),
        t.node(Holding::Source, 0.0, &[0.0]),
    );
    let pipe = t.link(a, b, 1000.0, &[0.0]);
    for _ in 0..25 {
        t.step(&[2.0], &none, 10.0);
    }
    t.set(a, &[0.5]);
    t.set(b, &[0.25]);
    for _ in 0..24 {
        t.step(&[-2.0], &none, 10.0);
    }
    assert_eq!(t.delivered(pipe, a), vec![1.0], "the tracer it took in");
    assert_eq!(t.delivered(pipe, b), vec![0.25], "and what followed");
    for _ in 0..25 {
        t.step(&[-2.0], &none, 10.0);
    }
    assert_eq!(
        t.delivered(pipe, a),
        vec![0.0],
        "then the clear water it held"
    );
    let parcels = t.parcels_of(pipe);
    assert!(parcels <= 3, "{parcels} parcels: no smearing");
}

/// Two streams, 3 kg/s of 80 and 1 kg/s of 20, meet at a junction: 4 kg/s of 65 leave.
#[test]
fn streams_mix_by_mass() {
    let mut t = Tracer::new(1);
    let hot = t.node(Holding::Source, 0.0, &[80.0]);
    let cold = t.node(Holding::Source, 0.0, &[20.0]);
    let joint = t.node(Holding::Mix, 0.0, &[0.0]);
    let out = t.node(Holding::Source, 0.0, &[0.0]);
    t.link(hot, joint, 0.0, &[0.0]);
    t.link(cold, joint, 0.0, &[0.0]);
    let pipe = t.link(joint, out, 100.0, &[0.0]);
    for _ in 0..100 {
        t.step(&[3.0, 1.0, 4.0], &[0.0; 4], 1.0);
    }
    assert!((t.content(joint)[0] - 65.0).abs() < 1e-12);
    assert!((t.delivered(pipe, out)[0] - 65.0).abs() < 1e-12);
}

/// A stirred tank of 1000 kg, 1 kg/s of tracer in and out: c = 1 − e^(−ṁt/M) (backward
/// Euler's error, first order, within 10⁻³ at Δt = M/ṁ/1000).
#[test]
fn a_stirred_tank_fills_exponentially() {
    let mut t = Tracer::new(1);
    let src = t.node(Holding::Source, 0.0, &[1.0]);
    let tank = t.node(Holding::Store, 1000.0, &[0.0]);
    let sink = t.node(Holding::Source, 0.0, &[0.0]);
    t.link(src, tank, 0.0, &[0.0]);
    t.link(tank, sink, 0.0, &[0.0]);
    for _ in 0..2000 {
        t.step(&[1.0, 1.0], &[0.0; 3], 1.0);
    }
    let exact = 1.0 - det::exp(-2.0);
    assert!(
        (t.content(tank)[0] / exact - 1.0).abs() < 1e-3,
        "{} against {exact}",
        t.content(tank)[0]
    );
    assert!((t.mass(tank) - 1000.0).abs() < 1e-9);
}

/// A network of every kind of node and link, its flows turning about: every quantity's books
/// close to rounding.
#[test]
fn every_quantity_is_booked() {
    let mut t = Tracer::new(2);
    let src = t.node(Holding::Source, 0.0, &[1.0, 300.0]);
    let joint = t.node(Holding::Mix, 0.0, &[0.0, 0.0]);
    let tank = t.node(Holding::Store, 50.0, &[0.2, 280.0]);
    let tap = t.node(Holding::Mix, 0.0, &[0.0, 0.0]);
    let drain = t.node(Holding::Source, 0.0, &[0.0, 290.0]);
    t.link(src, joint, 0.0, &[0.0, 0.0]);
    t.link(joint, tank, 30.0, &[0.5, 310.0]);
    t.link(tank, tap, 7.0, &[0.1, 290.0]);
    t.link(joint, tap, 13.0, &[0.0, 295.0]);
    t.link(tap, drain, 0.0, &[0.0, 0.0]);
    for k in 0..400 {
        let s = det::sin(f64::from(k) * 0.05);
        t.set(src, &[0.5 + 0.5 * s, 300.0 + 20.0 * s]);
        // In 4 at the joint, x to the tank (x − 1 to the tap from it, 1 kg/s drawn off at the
        // tap), the rest to the tap; the tank gains 1 kg/s.
        let x = 2.0 + 1.5 * s;
        let flows = [4.0, x, x - 1.0, 4.0 - x, 2.0];
        t.step(&flows, &[0.0, 0.0, 0.0, 1.0, 0.0], 1.0);
    }
    let held = t.held();
    for (q, h) in held.iter().enumerate() {
        let off = t.ledger(q).relative_imbalance(*h);
        assert!(off < 1e-12, "quantity {q}: {off}");
    }
    assert!((t.mass(tank) - 450.0).abs() < 1e-9, "{}", t.mass(tank));
}

/// m3: a pipe holding 0.196 kg flushed 10³× and 10⁵× its holdup in one step (in =
/// out): its parcels hold the holdup again at the end, downstream was delivered the
/// full transported amount, at the part cap (4096) — the cap is not the fix.
#[test]
fn a_pipe_flushed_past_the_part_cap_still_conserves() {
    for (flush, want_parts) in [(1e3_f64, 2000usize), (1e5, 4096)] {
        let (holdup, flow) = (0.196, 2.0);
        let dt = flush * holdup / flow;
        let mut t = Tracer::new(1);
        let (a, b) = (
            t.node(Holding::Source, 0.0, &[1.0]),
            t.node(Holding::Source, 0.0, &[0.0]),
        );
        t.link(a, b, holdup, &[0.0]);
        let parts = t.step(&[flow], &[0.0; 2], dt);
        assert_eq!(parts, want_parts, "flush {flush}");
        let held = t.held();
        assert!(
            (held[0] - holdup).abs() < 1e-9,
            "flush {flush}: held {} kg against holdup {holdup}",
            held[0]
        );
        assert!(
            (held[1] - holdup).abs() < 1e-9,
            "flush {flush}: held quantity {} (the pipe ends full of a's fluid)",
            held[1]
        );
        let (_, _, ei, si) = t.ledger(0).totals();
        let transported = flow * dt;
        assert!(
            (ei / transported - 1.0).abs() < 1e-9,
            "flush {flush}: downstream got {ei} kg against {transported}"
        );
        assert!((si / transported - 1.0).abs() < 1e-9, "flush {flush}: {si}");
        for (q, &h) in held.iter().enumerate().take(2) {
            assert!(
                t.ledger(q).relative_imbalance(h) < 1e-9,
                "flush {flush}, quantity {q}"
            );
        }
    }
}

/// Round 1 (review blocker 1): a pipe flushed 10⁵× its holdup into a Mix junction
/// (then on through a zero-holdup link to a sink source): the last slug must be
/// forwarded and booked — dye and mass ledgers both close (red on the round-0
/// tree: dye relative imbalance 2.34e-4, mass closing by a phantom first-part
/// forward), and the sink was delivered the full transported amount.
#[test]
fn a_pipe_flushed_into_a_mix_keeps_its_dye() {
    let (holdup, flow) = (0.196, 2.0);
    let dt = 1e5 * holdup / flow;
    let mut t = Tracer::new(1);
    let (src, mix, sink) = (
        t.node(Holding::Source, 0.0, &[1.0]),
        t.node(Holding::Mix, 0.0, &[0.0]),
        t.node(Holding::Source, 0.0, &[0.0]),
    );
    t.link(src, mix, holdup, &[0.0]);
    t.link(mix, sink, 0.0, &[0.0]);
    let parts = t.step(&[flow, flow], &[0.0; 3], dt);
    assert_eq!(parts, 4096);
    let held = t.held();
    assert!((held[0] - holdup).abs() < 1e-9, "held {} kg", held[0]);
    assert!((held[1] - holdup).abs() < 1e-9, "held dye {}", held[1]);
    for (q, &h) in held.iter().enumerate().take(2) {
        let off = t.ledger(q).relative_imbalance(h);
        assert!(off < 1e-9, "quantity {q}: {off}");
    }
    let (_, _, exported, _) = t.ledger(0).totals();
    assert!(
        (exported / (flow * dt) - 1.0).abs() < 1e-9,
        "sink delivered {exported} kg against {}",
        flow * dt
    );
    assert_eq!(t.content(mix), vec![1.0]);
}

/// Round 1 (review blocker 1): a balanced pump loop (Mix → tank → source → Mix,
/// all zero-holdup, one part) whose deferred slug lands in the Mix: the slug is
/// forwarded to the tank and booked — both ledgers close (red: dye relative
/// imbalance 0.5 on the round-0 tree, mass closing).
#[test]
fn a_pump_loop_deferred_into_a_mix_keeps_its_dye() {
    let mut t = Tracer::new(1);
    let (mix, src, tank) = (
        t.node(Holding::Mix, 0.0, &[0.0]),
        t.node(Holding::Source, 0.0, &[1.0]),
        t.node(Holding::Store, 100.0, &[0.2]),
    );
    t.link(src, mix, 0.0, &[0.0]);
    t.link(mix, tank, 0.0, &[0.0]);
    t.link(tank, src, 0.0, &[0.0]);
    let parts = t.step(&[1.0, 1.0, 1.0], &[0.0; 3], 10.0);
    assert_eq!(parts, 1);
    assert!((t.mass(tank) - 100.0).abs() < 1e-9, "{}", t.mass(tank));
    let held = t.held();
    assert!((held[0] - 100.0).abs() < 1e-9, "held {} kg", held[0]);
    assert!((held[1] - 28.0).abs() < 1e-9, "held dye {}", held[1]);
    for (q, &h) in held.iter().enumerate().take(2) {
        let off = t.ledger(q).relative_imbalance(h);
        assert!(off < 1e-9, "quantity {q}: {off}");
    }
    assert_eq!(t.content(mix), vec![1.0]);
}

/// m4: two zero-holdup links head-to-tail (a pump circulation loop through a node)
/// plus a holdup pipe in the ring in parallel: the step completes and every
/// quantity's books close.
#[test]
fn a_pump_loop_carries_content_around() {
    let mut t = Tracer::new(1);
    let (src, tank) = (
        t.node(Holding::Source, 0.0, &[1.0]),
        t.node(Holding::Store, 100.0, &[0.0]),
    );
    t.link(src, tank, 0.0, &[0.0]);
    t.link(tank, src, 0.0, &[0.0]);
    t.link(tank, src, 50.0, &[0.0]);
    t.step(&[1.0, 1.0, 1.0], &[0.0; 2], 10.0);
    assert!((t.mass(tank) - 90.0).abs() < 1e-9, "{}", t.mass(tank));
    let held = t.held();
    // Tank 90 kg + pipe 50 kg (its draw to the source and its feed from the tank
    // cancel); 10 kg imported from the source, 20 kg exported to it (the pipe's
    // draw and the deferred pump loop).
    assert!((held[0] - 140.0).abs() < 1e-9, "held {} kg", held[0]);
    for (q, &h) in held.iter().enumerate().take(2) {
        let off = t.ledger(q).relative_imbalance(h);
        assert!(off < 1e-9, "quantity {q}: {off}");
    }
}

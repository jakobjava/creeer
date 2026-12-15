//! Audit minors m2-m7 (`docs/audits/audit-electric.md`), ADR-00XX-logic-minors: save writes
//! refuse graph identity they cannot keep, wiring validates at the API boundary, Min/Max
//! propagate NaN under one documented non-finite policy, cycles are diagnosable, script
//! faults are loud (bad outputs, replaced globals, sub-stride budgets, bounded log bytes,
//! no top-level rerun for a loaded halted script), and a tick's total script work is capped.

use super::*;
use crate::block::{Pure, State};

const DT: f64 = 0.125;

fn script_network(source: &str, inputs: usize, outputs: usize) -> (Network, BlockId) {
    let mut net = Network::new();
    let block = net.add_script(Script::new(source, inputs, outputs, Limits::default(), 1));
    (net, block)
}

/// m2: the supported flat subset (scalars and acyclic, unaliased tables) round-trips.
#[test]
fn minors_m2_flat_memory_round_trips_identical() {
    let source = "memory.n = memory.n or 0\nmemory.s = 'keep'\n\
                  memory.t = {1, 2.5, flag = true}\n\
                  function tick(dt) memory.n = memory.n + 1 output[1] = memory.n end";
    let (mut net, block) = script_network(source, 0, 1);
    net.tick(DT);
    let bytes = net.try_to_bytes().expect("flat memory can be kept");
    let mut loaded = Network::from_bytes(&bytes).expect("loads");
    assert_eq!(loaded.try_to_bytes().expect("kept"), bytes);
    net.tick(DT);
    loaded.tick(DT);
    assert_eq!(loaded.value((block, 0)), net.value((block, 0)));
}

/// m2: an aliased table (`memory.b` is `memory.a`) refuses at write, naming aliasing.
#[test]
fn minors_m2_aliased_memory_is_refused_at_write() {
    let source = "memory.a = {}\nmemory.a.x = 1\nmemory.b = memory.a\n\
                  function tick(dt) output[1] = memory.b.x end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let err = net.try_to_bytes().expect_err("aliasing must refuse");
    assert!(err.contains("alias"), "{err}");
}
#[test]
#[should_panic(expected = "alias")]
fn minors_m2_to_bytes_panics_loudly_on_aliased_memory() {
    let source = "memory.a = {}\nmemory.b = memory.a\nfunction tick(dt) output[1] = 1 end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let _ = net.to_bytes();
}

/// m2: a cycle refuses at write, naming the cycle (not unfolded 32 deep).
#[test]
fn minors_m2_cyclic_memory_is_refused_at_write() {
    let source = "memory.self = memory\nfunction tick(dt) output[1] = 1 end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let err = net.try_to_bytes().expect_err("a cycle must refuse");
    assert!(err.contains("cycle"), "{err}");
}

/// m2: function values (as a value or a key) refuse at write, naming the function.
#[test]
fn minors_m2_function_memory_is_refused_at_write() {
    for source in [
        "memory.f = function() return 1 end\nfunction tick(dt) output[1] = 1 end",
        "memory[print] = 1\nfunction tick(dt) output[1] = 1 end",
    ] {
        let (mut net, _) = script_network(source, 0, 1);
        net.tick(DT);
        let err = net
            .try_to_bytes()
            .expect_err("a function must refuse: {source}");
        assert!(err.contains("function"), "{source}: {err}");
    }
}

/// m2: a table with a metatable refuses at write (its defaults would silently vanish).
#[test]
fn minors_m2_metatable_memory_is_refused_at_write() {
    let source = "memory.t = {}\nsetmetatable(memory.t, {__index = {x = 1}})\n\
                  function tick(dt) output[1] = 1 end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let err = net.try_to_bytes().expect_err("a metatable must refuse");
    assert!(err.contains("metatable"), "{err}");
}

/// Round 1 blocker: a script replacing the global `getmetatable` cannot hijack the
/// metatable check — the builtin handle captured before the script ran still refuses.
#[test]
fn a_script_cannot_hijack_the_metatable_check_by_replacing_getmetatable() {
    let source = "memory.t = {}\nsetmetatable(memory.t, {__index = {x = 1}})\n\
                  getmetatable = function() return nil end\n\
                  function tick(dt) output[1] = 1 end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let err = net
        .try_to_bytes()
        .expect_err("a hijacked getmetatable must not save the metatable away");
    assert!(err.contains("metatable"), "{err}");
}

/// m2: an acyclic table nested past the writer's depth cap refuses instead of dropping.
#[test]
fn minors_m2_too_deep_memory_is_refused_at_write() {
    let source = "local t = {}\nlocal cur = t\nfor i = 1, 40 do cur.next = {} cur = cur.next end\n\
                  memory.deep = t\nfunction tick(dt) output[1] = 1 end";
    let (mut net, _) = script_network(source, 0, 1);
    net.tick(DT);
    let err = net
        .try_to_bytes()
        .expect_err("past the depth cap must refuse");
    assert!(err.contains("deep"), "{err}");
}

/// m3: wiring from a block that does not exist pans at wire time, naming the block.
#[test]
#[should_panic(expected = "999")]
fn minors_m3_wire_from_unknown_block_panics() {
    let mut net = Network::new();
    let gate = net.add(Kind::Not);
    net.wire((BlockId(999), 0), gate, 0);
}
#[test]
#[should_panic(expected = "999")]
fn minors_m3_wire_to_unknown_block_panics() {
    let mut net = Network::new();
    let s = net.add(Kind::Sensor);
    net.wire((s, 0), BlockId(999), 0);
}
/// m3: output 1 of a single-output sensor in a 3-block network must not alias block 2.
#[test]
#[should_panic(expected = "output 1")]
fn minors_m3_wire_beyond_source_outputs_panics() {
    let mut net = Network::new();
    let a = net.add(Kind::Sensor);
    let _b = net.add(Kind::Sensor);
    let gate = net.add(Kind::Not);
    net.wire((a, 1), gate, 0);
}
#[test]
#[should_panic(expected = "output 1")]
fn minors_m3_value_beyond_block_outputs_panics() {
    let mut net = Network::new();
    let a = net.add(Kind::Sensor);
    let _ = net.add(Kind::Sensor);
    let _ = net.value((a, 1));
}
#[test]
#[should_panic(expected = "999")]
fn minors_m3_value_of_unknown_block_panics() {
    let net = Network::new();
    let _ = net.value((BlockId(999), 0));
}
#[test]
#[should_panic(expected = "999")]
fn minors_m3_set_sensor_unknown_block_panics() {
    let mut net = Network::new();
    net.set_sensor(BlockId(999), 1.0);
}
#[test]
#[should_panic(expected = "not a sensor")]
fn minors_m3_set_sensor_on_a_gate_panics() {
    let mut net = Network::new();
    let gate = net.add(Kind::Not);
    net.set_sensor(gate, true);
}
/// m3: an absurd input index refuses before it can overflow `input + 1` or allocate.
#[test]
#[should_panic(expected = "input 18446744073709551615")]
fn minors_m3_wire_input_overflow_panics() {
    let mut net = Network::new();
    let s = net.add(Kind::Sensor);
    let gate = net.add(Kind::Not);
    net.wire((s, 0), gate, usize::MAX);
}
#[test]
#[should_panic(expected = "input 10000")]
fn minors_m3_wire_absurd_input_panics() {
    let mut net = Network::new();
    let s = net.add(Kind::Sensor);
    let gate = net.add(Kind::And);
    net.wire((s, 0), gate, 10_000);
}
/// m3: wiring past a script's input pins refuses (the excess input would be dropped).
#[test]
#[should_panic(expected = "input 1")]
fn minors_m3_wire_past_a_scripts_inputs_panics() {
    let mut net = Network::new();
    let s = net.add(Kind::Sensor);
    let script = net.add_script(Script::new(
        "function tick(dt) output[1] = input[1] end",
        1,
        1,
        Limits::default(),
        1,
    ));
    net.wire((s, 0), script, 1);
}
/// m3: the boundaries shipped callers use stay wired (input 2 of a gate, script pin 1).
#[test]
fn minors_m3_shipped_shapes_still_wire() {
    let mut net = Network::new();
    let s = net.add(Kind::Sensor);
    let gate = net.add(Kind::And);
    net.wire((s, 0), gate, 2);
    let script = net.add_script(Script::new(
        "function tick(dt) output[1] = input[2] end",
        2,
        1,
        Limits::default(),
        1,
    ));
    net.wire((s, 0), script, 1);
    net.wire((script, 0), gate, 0);
    net.set_sensor(s, Signal::Number(3.0));
    net.tick(DT);
    assert_eq!(net.value((script, 0)), Signal::Number(3.0));
}

/// m4: one documented non-finite policy, table-driven over {NaN, ±∞, −0.0, no inputs}.
/// NaN propagates through Min/Max (any operand); Div is plain IEEE; Compare is IEEE
/// ordering (every order/equality false, NotEqual true, for a NaN operand); a Schmitt
/// trigger holds its previous output on NaN. Empty-input identities are unchanged.
#[test]
fn minors_m4_non_finite_truth_table() {
    let n = |xs: &[f64]| xs.iter().map(|&x| Signal::Number(x)).collect::<Vec<_>>();
    let nan = f64::NAN;
    // Min: fold identity +∞, any NaN poisons the result.
    for (xs, want) in [
        (&[][..], f64::INFINITY),
        (&[1.0][..], 1.0),
        (&[f64::INFINITY][..], f64::INFINITY),
        (&[f64::INFINITY, 5.0][..], 5.0),
        (&[5.0, f64::NEG_INFINITY][..], f64::NEG_INFINITY),
        (&[2.0, 1.0][..], 1.0),
    ] {
        assert_eq!(
            Pure::Min.evaluate(&n(xs)),
            Signal::Number(want),
            "Min {xs:?}"
        );
    }
    for xs in [
        &[nan][..],
        &[1.0, nan][..],
        &[nan, 1.0][..],
        &[nan, nan][..],
    ] {
        assert!(Pure::Min.evaluate(&n(xs)).number().is_nan(), "Min {xs:?}");
        assert!(Pure::Max.evaluate(&n(xs)).number().is_nan(), "Max {xs:?}");
    }
    // Max: fold identity −∞, any NaN poisons the result.
    for (xs, want) in [
        (&[][..], f64::NEG_INFINITY),
        (&[1.0][..], 1.0),
        (&[f64::NEG_INFINITY][..], f64::NEG_INFINITY),
        (&[f64::NEG_INFINITY, 5.0][..], 5.0),
        (&[5.0, f64::INFINITY][..], f64::INFINITY),
        (&[2.0, 1.0][..], 2.0),
    ] {
        assert_eq!(
            Pure::Max.evaluate(&n(xs)),
            Signal::Number(want),
            "Max {xs:?}"
        );
    }
    // Signed zeros pass through a fold untouched.
    assert_eq!(
        Pure::Min.evaluate(&n(&[-0.0])).number().to_bits(),
        (-0.0f64).to_bits()
    );
    assert_eq!(
        Pure::Max.evaluate(&n(&[-0.0])).number().to_bits(),
        (-0.0f64).to_bits()
    );
    assert_eq!(Pure::Min.evaluate(&n(&[-0.0, 0.0])).number(), 0.0);
    assert_eq!(Pure::Max.evaluate(&n(&[0.0, -0.0])).number(), 0.0);
    // Div: IEEE division, sign of a zero divisor included; no inputs reads 0/0.
    for (xs, want) in [
        (&[1.0, 0.0][..], f64::INFINITY),
        (&[-1.0, 0.0][..], f64::NEG_INFINITY),
        (&[1.0, -0.0][..], f64::NEG_INFINITY),
        (&[-1.0, -0.0][..], f64::INFINITY),
        (&[6.0, 2.0][..], 3.0),
        (&[5.0, f64::INFINITY][..], 0.0),
    ] {
        assert_eq!(
            Pure::Div.evaluate(&n(xs)),
            Signal::Number(want),
            "Div {xs:?}"
        );
    }
    for xs in [
        &[][..],
        &[0.0, 0.0][..],
        &[nan, 1.0][..],
        &[1.0, nan][..],
        &[f64::INFINITY, f64::INFINITY][..],
    ] {
        assert!(Pure::Div.evaluate(&n(xs)).number().is_nan(), "Div {xs:?}");
    }
    assert_eq!(
        Pure::Div
            .evaluate(&n(&[-5.0, f64::INFINITY]))
            .number()
            .to_bits(),
        (-0.0f64).to_bits()
    );
    // Compare: [Greater, Less, AtLeast, AtMost, Equal, NotEqual].
    let ops = [
        Compare::Greater,
        Compare::Less,
        Compare::AtLeast,
        Compare::AtMost,
        Compare::Equal,
        Compare::NotEqual,
    ];
    for (a, b, want) in [
        (nan, 1.0, [false, false, false, false, false, true]),
        (1.0, nan, [false, false, false, false, false, true]),
        (nan, nan, [false, false, false, false, false, true]),
        (f64::INFINITY, 1.0, [true, false, true, false, false, true]),
        (
            f64::NEG_INFINITY,
            1.0,
            [false, true, false, true, false, true],
        ),
        (-0.0, 0.0, [false, false, true, true, true, false]),
        (2.0, 1.0, [true, false, true, false, false, true]),
        (1.0, 1.0, [false, false, true, true, true, false]),
    ] {
        for (op, w) in ops.iter().zip(want) {
            let got = Pure::Compare(*op).evaluate(&n(&[a, b]));
            assert_eq!(got, Signal::Bool(w), "Compare {op:?} {a} {b}");
        }
    }
    // Schmitt: NaN holds the previous output; ±∞ cross the thresholds.
    let schmitt = Kind::Schmitt {
        low: 1.0,
        high: 2.0,
    };
    let mut state = State::default();
    for (x, want) in [
        (nan, false),
        (2.5, true),
        (nan, true),
        (1.5, true),
        (0.5, false),
        (nan, false),
        (f64::INFINITY, true),
        (f64::NEG_INFINITY, false),
        (1.5, false),
    ] {
        let got = schmitt.evaluate(&[Signal::Number(x)], &mut state, DT);
        assert_eq!(got, Signal::Bool(want), "Schmitt at {x}");
    }
}

/// m5: a self-wired Not reports its delayed edge; an acyclic network reports none.
#[test]
fn minors_m5_delayed_edges_are_reported() {
    let mut net = Network::new();
    let not = net.add(Kind::Not);
    net.wire((not, 0), not, 0);
    assert_eq!(net.delayed_edges(), [((not, 0), (not, 0))]);
    let mut acyclic = Network::new();
    let s = acyclic.add(Kind::Sensor);
    let g = acyclic.add(Kind::Not);
    acyclic.wire((s, 0), g, 0);
    assert!(acyclic.delayed_edges().is_empty());
}
#[test]
fn minors_m5_ring_reports_exactly_one_delayed_edge() {
    let mut net = Network::new();
    let blocks: Vec<BlockId> = (0..3).map(|_| net.add(Kind::Not)).collect();
    for k in 0..3 {
        net.wire((blocks[k], 0), blocks[(k + 1) % 3], 0);
    }
    assert_eq!(net.delayed_edges(), [((blocks[2], 0), (blocks[0], 0))]);
}

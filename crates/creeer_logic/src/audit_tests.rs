//! Audit fixes (`docs/audits/audit-electric.md` B2, M4, M5, M6, M7), written red first against
//! the audit base: a bulk C-library call must halt on the instruction budget instead of hanging
//! a tick, a corrupt logic save must be refused at load instead of panicking, hanging or eating
//! RAM, a PID must recover finite output after a NaN measurement tick, and `table.sort` of
//! equal keys must give the same order on every run and machine.

use super::*;
use creeer_math::codec::Writer;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const DT: f64 = 1.0 / 60.0;

/// Runs `f` on its own thread and expects it back within ten seconds: the external timeout the
/// audit's hanging scripts need (on the unfixed code the thread runs ~forever and this panics
/// instead of hanging the suite).
fn promptly<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| panic!("{what} did not finish promptly"))
}

/// Runs one tick of `source` (no inputs) and returns why the script halted and how long it took.
fn halt_reason(source: &str) -> (String, Duration) {
    let mut script = Script::new(source, 0, 1, Limits::default(), 1);
    let started = Instant::now();
    script.run(&[], 0.1);
    (
        script.halted().unwrap_or_default().to_owned(),
        started.elapsed(),
    )
}

#[test]
fn b2_table_move_over_a_billion_entries_halts_on_the_budget() {
    let (why, took) = promptly("table.move over 1e9 entries", || {
        halt_reason("function tick(dt) table.move({}, 1, 1000000000, 1) output[1] = 1 end")
    });
    assert!(why.contains("instruction budget"), "{why:?} after {took:?}");
    assert!(took < Duration::from_secs(5), "halted promptly: {took:?}");
}

#[test]
fn b2_table_move_with_string_numbers_halts_on_the_budget() {
    // Lua converts numeric strings for integer arguments; the charge must see through that too.
    let (why, _) = promptly("table.move with string numbers", || {
        halt_reason("function tick(dt) table.move({}, '1', '1000000000', '1') end")
    });
    assert!(why.contains("instruction budget"), "{why:?}");
}

#[test]
fn b2_backtracking_string_find_halts_on_the_budget() {
    let (why, took) = promptly("backtracking string.find", || {
        halt_reason(
            "function tick(dt) string.find(string.rep('a', 60), '^a*a*a*a*a*a*a*a*a*a*b') end",
        )
    });
    assert!(why.contains("instruction budget"), "{why:?} after {took:?}");
    assert!(took < Duration::from_secs(5), "halted promptly: {took:?}");
}

#[test]
fn b2_a_huge_string_rep_halts_on_the_budget_not_memory() {
    let (why, _) = halt_reason("function tick(dt) output[1] = #string.rep('x', 100000000) end");
    assert!(why.contains("instruction budget"), "{why:?}");
}

/// Repeated finite bulk calls also charge the same budget, so they cannot add up past it.
#[test]
fn b2_repeated_finite_bulk_calls_halt_in_aggregate() {
    let source = "local t = {} for i = 1, 4000 do t[i] = i end\n\
                  function tick(dt) for _ = 1, 100 do table.move(t, 1, 4000, 1) end output[1] = 1 end";
    let (why, _) = halt_reason(source);
    assert!(why.contains("instruction budget"), "{why:?}");
}

/// A save with one script block (script 0), hand-written exactly as `save.rs` writes one.
fn script_save(
    source: &str,
    pins: (usize, usize),
    instructions: u64,
    memory_limit: usize,
    memory: &[u8],
) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(1);
    w.u8(24);
    w.put(&0usize); // Kind::Script(0)
    w.varint(0); // inputs
    w.put(&Signal::Bool(false));
    w.put(&false);
    w.f64(0.0);
    w.f64(0.0);
    w.put(&vec![Signal::Bool(false); pins.1]);
    w.varint(1); // scripts
    w.put(&source.to_owned());
    w.put(&pins.0);
    w.put(&pins.1);
    w.u64(instructions);
    w.put(&memory_limit);
    w.bytes_with_length(memory);
    for _ in 0..4 {
        w.u64(7);
    }
    w.put(&None::<String>);
    w.finish()
}

fn two_script_network() -> Network {
    let mut net = Network::new();
    net.add_script(Script::new(
        "function tick(dt) output[1] = 1 end",
        0,
        1,
        Limits::default(),
        1,
    ));
    net.add_script(Script::new(
        "function tick(dt) output[1] = 2 end",
        0,
        1,
        Limits::default(),
        2,
    ));
    net
}

#[test]
fn m4_a_duplicate_script_reference_is_refused() {
    let mut net = two_script_network();
    net.blocks[1].kind = Kind::Script(0);
    net.scripts.pop();
    assert!(Network::from_bytes(&net.to_bytes()).is_err());
}

#[test]
fn m4_an_orphan_script_is_refused() {
    let mut net = two_script_network();
    net.blocks[1].kind = Kind::Constant(Signal::Bool(false));
    assert!(Network::from_bytes(&net.to_bytes()).is_err());
}

#[test]
fn m4_a_lone_zero_output_script_ticks_and_round_trips() {
    let mut net = Network::new();
    let block = net.add_script(Script::new(
        "function tick(dt) memory.n = (memory.n or 0) + 1 end",
        0,
        0,
        Limits::default(),
        1,
    ));
    net.tick(0.1);
    net.tick(0.1);
    assert_eq!(net.script(block).and_then(Script::halted), None);
    let mut loaded = Network::from_bytes(&net.to_bytes()).expect("loads again");
    loaded.tick(0.1);
    assert_eq!(loaded.script(block).and_then(Script::halted), None);
}

#[test]
fn m4_a_huge_saved_instruction_limit_is_refused_before_anything_runs() {
    let bytes = script_save("while true do end", (0, 1), u64::MAX, 256 * 1024, &[]);
    let refused = promptly("loading a huge-limit save", move || {
        Network::from_bytes(&bytes).is_err()
    });
    assert!(refused, "a u64::MAX instruction limit must not load");
}

#[test]
fn m4_huge_saved_pins_and_an_unlimited_memory_limit_are_refused() {
    let huge_inputs = script_save(
        "function tick(dt) output[1] = 1 end",
        (usize::MAX, 1),
        Limits::default().instructions,
        usize::MAX,
        &[],
    );
    assert!(Network::from_bytes(&huge_inputs).is_err(), "usize::MAX inputs");
    let no_memory_limit = script_save(
        "function tick(dt) output[1] = 1 end",
        (0, 1),
        Limits::default().instructions,
        0,
        &[],
    );
    assert!(
        Network::from_bytes(&no_memory_limit).is_err(),
        "memory 0 means unlimited in mlua and must not load"
    );
}

/// `persist` bytes for tables nested `depth` deep: count 1, key `false`, value the next table.
fn nested_memory(depth: usize) -> Vec<u8> {
    let mut inner = vec![0u8];
    for _ in 0..depth {
        let mut w = Writer::new();
        w.varint(1);
        w.u8(0);
        w.u8(5);
        w.raw(&inner);
        inner = w.finish();
    }
    inner
}

#[test]
fn m5_memory_nested_32_deep_loads_and_100_deep_is_refused() {
    let at_cap = script_save(
        "function tick(dt) output[1] = 1 end",
        (0, 1),
        Limits::default().instructions,
        256 * 1024,
        &nested_memory(32),
    );
    assert!(Network::from_bytes(&at_cap).is_ok(), "depth 32 loads");
    let too_deep = script_save(
        "function tick(dt) output[1] = 1 end",
        (0, 1),
        Limits::default().instructions,
        256 * 1024,
        &nested_memory(100),
    );
    assert!(
        Network::from_bytes(&too_deep).is_err(),
        "depth 100 is refused (no writer emits it)"
    );
}

#[test]
fn m5_memory_10000_deep_is_refused_without_crashing() {
    let bytes = script_save(
        "function tick(dt) output[1] = 1 end",
        (0, 1),
        Limits::default().instructions,
        256 * 1024,
        &nested_memory(10_000),
    );
    let refused = promptly("loading 10000-deep memory", move || {
        Network::from_bytes(&bytes).is_err()
    });
    assert!(refused);
}

/// Setpoint 3, a sensor measuring, a PID, an actuator: `(net, sensor, pid, ...)`.
fn pid_network(pid: Pid) -> (Network, BlockId, BlockId) {
    let mut net = Network::new();
    let setpoint = net.add(Kind::Constant(Signal::Number(3.0)));
    let measured = net.add(Kind::Sensor);
    let pid_block = net.add(Kind::Pid(pid));
    net.wire((setpoint, 0), pid_block, 0);
    net.wire((measured, 0), pid_block, 1);
    (net, measured, pid_block)
}

const PID: Pid = Pid {
    kp: 2.0,
    ki: 1.0,
    kd: 0.5,
    min: 0.0,
    max: 5.0,
};

#[test]
fn m6_a_pid_recovers_finite_output_after_a_nan_measurement() {
    let (mut net, measured, pid) = pid_network(PID);
    let (mut control, c_measured, c_pid) = pid_network(PID);
    let mut previous_net = f64::NAN;
    let mut previous_control = f64::NAN;
    for step in 0..8 {
        // One NaN reading, at step 2; the control network never sees it.
        let reading = if step == 2 {
            Signal::Number(f64::NAN)
        } else {
            Signal::Number(2.5)
        };
        net.set_sensor(measured, reading);
        control.set_sensor(c_measured, Signal::Number(2.5));
        net.tick(DT);
        control.tick(DT);
        let out = net.value((pid, 0)).number();
        let c_out = control.value((c_pid, 0)).number();
        assert!(out.is_finite(), "step {step}: output {out} must be finite");
        match step {
            0 | 1 => assert_eq!(out.to_bits(), c_out.to_bits(), "step {step}"),
            // The NaN tick holds the integral and repeats the last good output.
            2 => assert_eq!(out.to_bits(), previous_net.to_bits(), "last good"),
            // From step 3 the NaN is as if it never happened: this tick is exactly the
            // control's previous tick (same held integral, same last measurement).
            _ => assert_eq!(out.to_bits(), previous_control.to_bits(), "step {step}"),
        }
        (previous_net, previous_control) = (out, c_out);
    }
    // An infinite measurement (kd is not zero here) also holds and stays finite.
    net.set_sensor(measured, Signal::Number(f64::INFINITY));
    net.tick(DT);
    let out = net.value((pid, 0)).number();
    assert!(out.is_finite(), "infinite reading: {out}");
    assert_eq!(out.to_bits(), previous_net.to_bits(), "last good again");
    net.set_sensor(measured, Signal::Number(3.0));
    net.tick(DT);
    assert!(net.value((pid, 0)).number().is_finite(), "recovers again");
}

#[test]
fn m6_an_inverted_or_nan_pid_range_never_panics() {
    for pid in [
        Pid {
            min: 5.0,
            max: -5.0,
            ..PID
        },
        Pid {
            min: f64::NAN,
            max: 5.0,
            ..PID
        },
        Pid {
            min: 0.0,
            max: f64::INFINITY,
            ..PID
        },
    ] {
        let (mut net, measured, block) = pid_network(pid);
        net.set_sensor(measured, Signal::Number(2.5));
        net.tick(DT);
        let out = net.value((block, 0)).number();
        assert!(out.is_finite(), "{pid:?} gave {out}");
    }
}

/// A save with one PID block, hand-written as `save.rs` writes one.
fn pid_save(min: f64, max: f64) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(1);
    w.u8(23);
    for x in [PID.kp, PID.ki, PID.kd, min, max] {
        w.f64(x);
    }
    w.varint(0);
    w.put(&Signal::Bool(false));
    w.put(&false);
    w.f64(0.0);
    w.f64(0.0);
    w.put(&vec![Signal::Bool(false)]);
    w.varint(0); // no scripts
    w.finish()
}

#[test]
fn m6_saved_pid_bounds_are_validated_at_load() {
    assert!(
        Network::from_bytes(&pid_save(5.0, -5.0)).is_err(),
        "min > max"
    );
    assert!(
        Network::from_bytes(&pid_save(f64::NAN, 5.0)).is_err(),
        "NaN bound"
    );
    assert!(
        Network::from_bytes(&pid_save(0.0, f64::INFINITY)).is_err(),
        "infinite bound"
    );
    assert!(Network::from_bytes(&pid_save(0.0, 5.0)).is_ok(), "valid");
}

#[test]
fn m7_sorting_equal_keys_is_the_same_on_every_run() {
    let source = "function tick(dt)\n\
        local t = {}\n\
        for i = 1, 1000 do t[i] = {key = 7, id = i} end\n\
        table.sort(t, function(a, b) return a.key < b.key end)\n\
        local h = 0\n\
        for i = 1, #t do h = h * 1000003 + t[i].id end\n\
        output[1] = h\nend";
    let run = || {
        let mut script = Script::new(
            source,
            0,
            1,
            Limits {
                instructions: 100_000_000,
                memory: 16 * 1024 * 1024,
            },
            1,
        );
        let out = script.run(&[], 0.1);
        assert_eq!(script.halted(), None);
        out[0].expect("set").bits()
    };
    let first = run();
    std::thread::sleep(Duration::from_millis(1100));
    let second = run();
    let third = run();
    assert_eq!(first, second, "same across a one-second boundary");
    assert_eq!(second, third, "same run to run");
}

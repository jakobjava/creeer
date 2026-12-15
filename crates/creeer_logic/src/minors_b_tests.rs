//! Audit minors m6-m7 second half (docs/audits/audit-electric.md, ADR-00XX-logic-minors):
//! script faults are loud (bad outputs, replaced globals, sub-stride budgets, bounded log
//! bytes, no top-level rerun for a loaded halted script) and a tick total script work is
//! capped. Split from minors_tests.rs at the 400-line cap.

use super::*;

const DT: f64 = 0.125;

fn script_network(source: &str, inputs: usize, outputs: usize) -> (Network, BlockId) {
    let mut net = Network::new();
    let block = net.add_script(Script::new(source, inputs, outputs, Limits::default(), 1));
    (net, block)
}

/// m6a: a non-number/bool output is a script fault, never a silent freeze.
#[test]
fn minors_m6a_string_output_halts_the_script() {
    let source = "memory.n = memory.n or 0\n\
                  function tick(dt)\n  memory.n = memory.n + 1\n  if memory.n == 1 then output[1] = 10 else output[1] = 'off' end\nend";
    let mut script = Script::new(source, 0, 1, Limits::default(), 1);
    assert_eq!(script.run(&[], DT), [Some(Signal::Number(10.0))]);
    assert_eq!(script.halted(), None);
    assert_eq!(script.run(&[], DT), [None]);
    let why = script.halted().unwrap_or_default();
    assert!(why.contains("output[1]") && why.contains("string"), "{why}");
    assert_eq!(script.run(&[], DT), [None], "stays faulted");
}

/// m6b: reassigning any of the game's globals inside tick faults the script.
#[test]
fn minors_m6b_reassigning_globals_in_tick_faults() {
    for (source, name) in [
        ("function tick(dt) input = {} output[1] = 1 end", "input"),
        ("function tick(dt) output = {} output[1] = 1 end", "output"),
        ("function tick(dt) memory = {} output[1] = 1 end", "memory"),
    ] {
        // `output = {}` above replaces the global the script then writes.
        let mut script = Script::new(source, 1, 1, Limits::default(), 1);
        assert_eq!(script.run(&[Signal::Number(1.0)], DT), [None], "{name}");
        let why = script.halted().unwrap_or_default();
        assert!(why.contains(name), "{name}: {why}");
    }
}
/// m6b: reassigning a global at the top level faults at start.
#[test]
fn minors_m6b_reassigning_a_global_at_start_faults() {
    let mut script = Script::new(
        "input = {}\nfunction tick(dt) output[1] = 1 end",
        1,
        1,
        Limits::default(),
        1,
    );
    let why = script.halted().unwrap_or_default();
    assert!(why.contains("input"), "{why}");
    assert_eq!(script.run(&[Signal::Number(1.0)], DT), [None]);
}

/// Round 1 minor: reassigning `output` mid-tick and restoring it before returning faults
/// the tick (detected at the instruction hook's stride cadence) instead of silently
/// losing the output written to the fake table. The loop runs hundreds of instructions
/// while the fake global is in place, so hook checks land inside the window; the pcall
/// variant stays faulted even though the script catches the hook error and restores.
#[test]
fn reassigning_the_output_global_mid_tick_faults_instead_of_dropping_output() {
    let sources = [
        "local real = output\n\
         function tick(dt)\n  output = {}\n  local s = 0\n  for i = 1, 200 do s = s + i end\n  output[1] = s\n  output = real\nend",
        "local real = output\n\
         function tick(dt)\n  pcall(function() output = {} local s = 0 for i = 1, 200 do s = s + i end output[1] = s end)\n  output = real\nend",
    ];
    for source in sources {
        let mut script = Script::new(source, 0, 1, Limits::default(), 1);
        assert_eq!(script.run(&[], DT), [None], "{source}");
        let why = script.halted().unwrap_or_default();
        assert!(why.contains("output"), "{source}: {why}");
    }
}

/// m6c: a halted script loaded from a save does not re-execute its top level.
#[test]
fn minors_m6c_loaded_halted_script_does_not_rerun_its_top_level() {
    let source = "memory.ran = (memory.ran or 0) + 1\n\
                  function tick(dt) output[1] = memory.ran error('boom') end";
    let (mut net, block) = script_network(source, 0, 1);
    net.tick(DT);
    assert!(net.script(block).and_then(Script::halted).is_some());
    let bytes = net.to_bytes();
    let mut loaded = Network::from_bytes(&bytes).expect("loads");
    assert_eq!(loaded.to_bytes(), bytes, "top level ran again: ran changed");
    let why = loaded
        .script(block)
        .and_then(Script::halted)
        .unwrap_or_default();
    assert!(why.contains("boom"), "{why}");
    loaded.tick(DT);
    assert_eq!(loaded.value((block, 0)), Signal::Bool(false));
}

/// m6d: a budget below one stride (zero included) cannot complete any work.
#[test]
fn minors_m6d_sub_stride_budgets_do_no_work() {
    for instructions in [0, 1, 49, 99] {
        let limits = Limits {
            instructions,
            ..Limits::default()
        };
        let mut script = Script::new("function tick(dt) output[1] = 1 end", 0, 1, limits, 1);
        assert_eq!(script.run(&[], DT), [None], "budget {instructions}");
        let why = script.halted().unwrap_or_default();
        assert!(
            why.contains("instruction budget"),
            "budget {instructions}: {why}"
        );
    }
    // Exactly one stride is a real budget: a one-assignment tick completes.
    let limits = Limits {
        instructions: 100,
        ..Limits::default()
    };
    let mut script = Script::new("function tick(dt) output[1] = 1 end", 0, 1, limits, 1);
    assert_eq!(script.run(&[], DT), [Some(Signal::Number(1.0))]);
    assert_eq!(script.halted(), None);
}

/// m6e: one huge printed line is retained truncated to the byte cap; `log()` is bounded.
#[test]
fn minors_m6e_log_retains_bounded_bytes() {
    let limits = Limits {
        instructions: 5_000_000,
        memory: 4 * 1024 * 1024,
    };
    let mut script = Script::new(
        "function tick(dt) print(string.rep('x', 200000)) end",
        0,
        0,
        limits,
        1,
    );
    script.run(&[], DT);
    assert_eq!(script.halted(), None);
    let log = script.log();
    let total: usize = log.iter().map(String::len).sum();
    assert!(total <= 64 * 1024, "retained {total} bytes");
    assert_eq!(log.last().map(String::len), Some(64 * 1024));
    // Many lines: at most 64 lines and the same byte cap in total.
    let limits = Limits {
        instructions: 5_000_000,
        memory: 4 * 1024 * 1024,
    };
    let mut script = Script::new(
        "local s = string.rep('y', 1000)\nfunction tick(dt) for _ = 1, 100 do print(s) end end",
        0,
        0,
        limits,
        1,
    );
    script.run(&[], DT);
    let log = script.log();
    assert!(log.len() <= 64, "{} lines", log.len());
    assert!(log.iter().map(String::len).sum::<usize>() <= 64 * 1024);
    assert_eq!(log.last().map(String::len), Some(1000));
}

/// m7: chained near-budget scripts stay within the default tick ceiling; the scripts past
/// it do not run this tick (keeping their previous output) and say so. Raising the ceiling
/// lets them run next tick: a skip is not a halt.
#[test]
fn minors_m7_tick_ceiling_skips_scripts_past_it() {
    let limits = Limits {
        instructions: 1_200,
        ..Limits::default()
    };
    let mut net = Network::new();
    assert_eq!(net.tick_instruction_budget(), 120_000);
    let mut blocks = Vec::new();
    let mut previous: Option<BlockId> = None;
    for _ in 0..130 {
        let block = net.add_script(Script::new(
            "function tick(dt) output[1] = 1 end",
            1,
            1,
            limits,
            1,
        ));
        if let Some(p) = previous {
            net.wire((p, 0), block, 0);
        }
        previous = Some(block);
        blocks.push(block);
    }
    net.tick(DT);
    // 100 scripts x 1200 = the 120,000 ceiling exactly; the rest are skipped.
    assert_eq!(net.value((blocks[99], 0)), Signal::Number(1.0));
    assert_eq!(net.value((blocks[100], 0)), Signal::Bool(false));
    assert!(!net.script(blocks[99]).expect("script").skipped_last_tick());
    assert!(net.script(blocks[100]).expect("script").skipped_last_tick());
    assert_eq!(net.script(blocks[100]).and_then(Script::halted), None);
    assert_eq!(net.skipped_scripts().len(), 30);
    net.set_tick_instruction_budget(130 * 1_200);
    net.tick(DT);
    assert_eq!(net.value((blocks[129], 0)), Signal::Number(1.0));
    assert!(net.skipped_scripts().is_empty());
}

/// m7: a zero ceiling runs no script at all, observably.
#[test]
fn minors_m7_zero_ceiling_skips_everything() {
    let (mut net, block) = script_network("function tick(dt) output[1] = 1 end", 0, 1);
    net.set_tick_instruction_budget(0);
    net.tick(DT);
    assert_eq!(net.value((block, 0)), Signal::Bool(false));
    assert!(net.script(block).expect("script").skipped_last_tick());
    assert_eq!(net.script(block).and_then(Script::halted), None);
}

/// m7 timing probe for ADR-00XX-logic-minors: 130 chained bench-shaped scripts (a 100-step
/// filter loop like `creeer_tools`' logic bench) at the default 120,000 ceiling, so 100 run
/// and 30 are skipped; prints the mean tick cost. Run by hand in release.
#[test]
#[ignore = "slow: timing probe run by hand in release (prints the capped tick cost)"]
fn minors_m7_tick_cost_at_the_default_ceiling() {
    let source = "memory.acc = memory.acc or 0\n\
                  function tick(dt)\n  local x, best, acc = input[1], 0, memory.acc\n\
                  \x20 for i = 1, 100 do acc = acc * 0.99 + x * i if acc > best then best = acc end end\n\
                  \x20 memory.acc = acc * 1e-3 output[1] = best end";
    let limits = Limits {
        instructions: 1_200,
        ..Limits::default()
    };
    let mut net = Network::new();
    let feed = net.add(Kind::Constant(Signal::Number(1.0)));
    let mut previous: Option<BlockId> = None;
    for k in 0..130 {
        let block = net.add_script(Script::new(
            source,
            1,
            1,
            limits,
            u64::try_from(k).unwrap_or(0),
        ));
        net.wire((previous.unwrap_or(feed), 0), block, 0);
        previous = Some(block);
    }
    for _ in 0..20 {
        net.tick(DT);
    }
    let started = std::time::Instant::now();
    for _ in 0..200 {
        net.tick(DT);
    }
    let each = started.elapsed().as_secs_f64() * 1e3 / 200.0;
    eprintln!(
        "M7 capped tick (100 of 130 scripts admitted): {each:.3} ms, skipped {}",
        net.skipped_scripts().len()
    );
}

//! Round 1 of the logic audit fixes (REVIEW.md blockers 1–3): three sibling entry points to
//! the same B2 hang that round 0 charged incorrectly or not at all — `string.match` retries
//! at every start position, plain `string.find` is product work, and `print` copied through
//! the prelude's raw concat uncharged. Written red against round-0 HEAD (`aa5e61ea`).

use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Runs `f` on its own thread and expects it back within ten seconds (round 0's guard style).
fn promptly<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| panic!("{what} did not finish promptly"))
}

/// One tick of `source` under `limits`; returns why it halted, how long it took, and the
/// total bytes in its print log.
fn ticked(source: &str, limits: Limits) -> (String, Duration, usize) {
    let mut script = Script::new(source, 0, 1, limits, 1);
    let started = Instant::now();
    script.run(&[], 0.1);
    let why = script.halted().unwrap_or_default().to_owned();
    let logged = script.log().iter().map(String::len).sum();
    (why, started.elapsed(), logged)
}

#[test]
fn r1_string_match_retries_charge_every_attempt() {
    // Reviewer probe: charged ~120k of a 1,000,000 budget and ticked ~1.98 s without halting
    // (10k subject: 216 ms at ~40k charge). The matcher retries `a*b` at all 30,000 starts.
    let limits = Limits {
        instructions: 1_000_000,
        ..Limits::default()
    };
    let (why, took, _) = promptly("string.match retry probe", move || {
        ticked(
            "function tick(dt) string.match(string.rep('a', 30000), 'a*b') end",
            limits,
        )
    });
    assert!(why.contains("instruction budget"), "{why:?} after {took:?}");
    assert!(took < Duration::from_secs(5), "halted promptly: {took:?}");
}

#[test]
fn r1_plain_find_charges_subject_times_pattern() {
    // Above budget (50k x 25k charged as a product) halts; the reviewer measured 75k charged
    // of 1M and a 10.9 ms unhalted tick on the unfixed code.
    let limits = Limits {
        instructions: 1_000_000,
        ..Limits::default()
    };
    let (why, _, _) = ticked(
        "function tick(dt) string.find(string.rep('a', 50000), string.rep('a', 25000), 1, true) end",
        limits,
    );
    assert!(why.contains("instruction budget"), "{why:?}");
    // At or below budget a plain find still completes and answers correctly.
    let mut script = Script::new(
        "function tick(dt) output[1] = string.find('hello world hello', 'world', 1, true) end",
        0,
        1,
        Limits::default(),
        1,
    );
    let out = script.run(&[], 0.1);
    assert_eq!(script.halted(), None);
    assert_eq!(out, [Some(Signal::Number(7.0))]);
}

#[test]
fn r1_printing_is_charged_by_the_byte() {
    // Reviewer probe: looping print of one 200 KB string at the default 10,000 budget halted
    // only after ~9.8 ms (over the 5 ms Law 11 tick). One such print alone (200,000 bytes)
    // must trip the 10k budget at once.
    let source =
        "local s = string.rep('x', 200000)\nfunction tick(dt) while true do print(s) end end";
    // Default instruction budget; a larger memory limit so the 200 KB string itself fits.
    let limits = Limits {
        memory: 4 * 1024 * 1024,
        ..Limits::default()
    };
    let (why, took, logged) = promptly("print aggregate probe", move || ticked(source, limits));
    assert!(why.contains("instruction budget"), "{why:?} after {took:?}");
    assert!(
        took < Duration::from_millis(5),
        "well under the 9.8 ms baseline: {took:?}"
    );
    assert!(logged < 200_000, "bounded printed bytes, logged {logged}");
}

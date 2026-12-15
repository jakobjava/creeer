# ADR-00XX: Logic audit fixes (audit-electric B2, M4, M5, M6, M7)

- **Status:** Accepted (agent/fix-audit-logic; number assigned at merge)
- **Context:** `docs/audits/audit-electric.md` on g3 (`1b8e8484`), findings B2, M4, M5, M6, M7
  in `crates/creeer_logic`, against LAWS 9 (core works, no bugs), 10 (same result everywhere),
  11 (worst tick in budget). Minors, suspected items and the electric findings are other slices.
  Owning ADR: 0015 (logic sandbox and save format). No save/protocol change: every refusal here
  rejects bytes no conforming writer emits, so the format itself is untouched.

## Prior work

- **B2 — the hook only counts VM instructions** (`script.rs`, vendored `ldebug.c`): a C-library
  callee (`ltablib.c` `tmove`, `lstrlib.c` pattern matcher) never returns to the VM loop, so the
  count hook cannot fire inside it. How other Lua sandboxes answer this: Factorio's modding
  sandbox bounds scripts by instruction counting in its own VM fork; Roblox Luau has no C
  library surface for player code at all; both sidestep C bulk work rather than charging it.
  The audit's open question 4 leaves the choice to this slice: wrap/remove in the Rust layer,
  or patch vendored C. Patching the two C loops would bound single calls but not repeated
  finite ones (each call re-enters C with a fresh, unchecked range), so the Rust-layer charge
  below is the general fix and the vendored tree stays stock except M7.
- **M7 — Lua's own precedent in this tree**: the fixed string hash seed
  (`luaconf.h` `luai_makeseed`, ADR-0015) and the ported `^` (`lcreeer.c`) already removed the
  other run-to-run nondeterminism; `l_randomizePivot` was the one left reading `clock()` and
  `time(NULL)`. Its own comment says a constant is a good choice when randomness is unwanted.
- **M4/M5/M6 strictness**: the audit's open question 5 — reject, do not clamp-and-continue —
  where no conforming writer can emit the value: `device_table.rs` (ADR-0072) already refuses
  rows it cannot step; `persist.rs` already caps writer depth at 32.
- **PID non-finite handling**: standard practice (e.g. ISA-5.9 / IEC 61131 PID guidance) is to
  freeze the integral term on bad input and hold the last good output, never to integrate a
  fault. The shipped powerhouse PI script (`creeer_sim/src/controls.rs`) already holds its
  integral while saturated; this slice applies the same hold to non-finite readings.

## Decision

### B2 — bulk C work charges the instruction budget (`bulk.rs`)

The `table`, `string` and `utf8` library tables (the same tables a script reaches via the
globals or the string metatable) and the global `tonumber` are wrapped in Rust. Each wrapper
charges the call's operand size against the hook's own counters **before** delegating:

- elements moved/inserted/removed/unpacked, per-element plus per-byte for `table.concat`
  (measured after the per-element charge passes, so measuring is bounded too);
- bytes copied or scanned (`string.rep` by `len × count`, `sub`/`upper`/`lower`/`reverse`,
  `utf8.len`/`offset`/`codepoint`/`codes`, `tonumber`);
- `table.sort` by `n·ceil(log2 n)` comparisons (a comparator's own VM instructions are also
  hook-counted, as before);
- `string.format` by format length, string-argument lengths, and every field width/precision
  it asks for (a width of a billion pads a billion bytes);
- patterns (`find`/`match`/`gmatch`/`gsub`) by a branching estimate: `(subject+1)` to the
  power of the pattern's quantifier count (`* + - ?` outside classes, unescaped), times the
  subject length for an unanchored search, plus a balanced-match factor. Backtracking work is
  exponential in that count, so a linear charge would not bound it; a plain (non-pattern)
  search charges linearly.

Integer arguments are read the way Lua's C checks read them — integers, integral floats and
numeric strings — so `table.move(t, "1", "1000000000", "1")` cannot bypass the charge.
Charges accumulate per tick exactly like hook counts, so repeated finite bulk calls halt in
aggregate; running out sets the same `stopped` flag as the hook, so `pcall`/`xpcall`/
`coroutine.resume` cannot catch it (the sandbox prelude re-raises). Arguments the C function
rejects at once charge one unit and delegate, preserving C error messages. The prelude's own
captured originals (used for `print`, the `%p` check) are untouched and uncharged.

Measured (release, this machine): `table.move({}, 1, 1000000000, 1)`, the backtracking
`string.find(string.rep('a', 60), '^a*a*a*a*a*a*a*a*a*a*b')`, 100× a 4000-element move, and
`string.rep('x', 100000000)` each halt on the budget with the whole test process at
11–17 ms. On the base all four either never returned (thread-timeout guarded in the red
tests) or halted on memory instead of budget. The shipped powerhouse PI script uses only
`math.max`/`math.min` and is unaffected; all pre-existing logic tests pass unchanged.

### M7 — fixed `table.sort` pivot (vendored `ltablib.c`, the only vendored change)

`l_randomizePivot` returns the fixed constant `0x2545F491` (the hash-seed value), never
`clock()`/`time(NULL)`. Equal-key order is therefore the same on every run and machine, and
scripts no longer have a wall-clock oracle through sort. Honest red note: the in-process red
run of the M7 test passed on the base — for all-equal keys the partitions come out balanced,
so the randomized pivot is rarely consulted in one process; the mechanism is confirmed by
inspection (the code read the clock) and is now absent by construction.

### M5 — persist depth cap

`persist::read` recurses with an explicit depth and refuses tables nested deeper than 32 —
the writer's existing cap — before descending, so the recursion itself stays shallow.
`persist::check` validates the same bound (and the rest of the byte grammar) without building
Lua values; the save loader runs it before constructing any script. Depth 32 loads; 100 and
10,000 are now decode errors. On the base, 10,000 aborted the process ("thread has
overflowed its stack", reproduced standalone).

### M6 — PID bounds and non-finite policy

- **Load**: a saved PID must have finite gains and finite, ordered bounds (`finite()` decode
  plus `min ≤ max`); anything else is refused at load, not panicked on at the first tick.
- **Step**: bounds are sanitised before `clamp` (NaN bound opens that side to infinity,
  inverted pair swapped), so a hand-built block can never panic `f64::clamp`. The finite
  path's arithmetic is bit-for-bit the old one.
- **Non-finite readings**: hold, do not integrate. A NaN/infinite error, a NaN `dt`, or a
  NaN unclamped sum (overflowing gains) repeats the last finite output clamped into range
  (0 before the first), keeps the integral and the last finite measurement, and poisons
  nothing: the recovery tick is bit-identical to the tick a control without the fault ran.
  An integral found non-finite in stored state is repaired to zero. `kd = 0` with an infinite
  measurement takes the same hold path (no `0 × ∞`).

Measured: sensor→PID→actuator with one NaN tick at step 2 and an infinite reading later
stays finite every tick, repeats the last good output on fault ticks, and from the first
recovery tick matches a NaN-free control network bit for bit.

### M4 — save loading validates before anything runs

`from_bytes` now reads script descriptors (source, pins, limits, memory bytes, rng, halted),
validates them, checks the wiring, and only then constructs scripts — construction runs a
script's top level, so nothing executes before its claims are known sane:

- **Script references exactly once**: `renumber_outputs` takes the saved scripts' output
  counts and requires every script referenced by exactly one block (duplicate reference and
  orphan entry are both refused).
- **Pins**: at most 1024 per side (passing inputs stays a bounded loop).
- **Instructions**: at most 1,000,000 (100× the default). `u64::MAX` is refused instead of
  saturating the start budget into "runs forever at load"; the start budget itself is also
  capped at `MAX_INSTRUCTIONS × START`.
- **Memory**: 0 (mlua's unlimited) refused; at most 16 MiB.
- **Memory bytes**: full `persist` check (M5) before construction.
- **Zero-output scripts**: defined end to end — construction, save/load round-trip and tick
  all work; `compile` no longer indexes a nonexistent output slot. A lone zero-output script
  ticked and round-tripped in the audit test.

All refusals are `DecodeError` from `from_bytes`; valid saves are bit-identical to before
(the saved-network round-trip test passes unchanged).

## Measured and rejected

| Experiment | Outcome |
|---|---|
| Linear charge for patterns (bytes scanned) | Rejected: backtracking is exponential in the quantifier count; the `(subject+1)^quantifiers` estimate is what bounds it. |
| Removing `string.find`/`match`/`gsub` or the `table` bulk entries outright | Rejected: small legitimate uses (and the guest scripts' string work) need them; charging bounds the work without removing the capability. No C entry point had to be removed. |
| Patching vendored `tmove`/pattern matcher | Rejected: bounds single calls only; repeated finite calls would still aggregate past the tick bound, and the audit directs the fix to the Rust layer. |
| Clamping saved limits down instead of refusing | Rejected per the audit's open question 5: a conforming writer cannot emit the refused values, so refusal is format-safe and silent clamping would hide corruption. |
| Pivot constant `~0u` (the C comment's suggestion) | Rejected in favour of the hash seed's `0x2545F491` for consistency with the existing fixed-seed precedent; both are deterministic. |
| PID emits 0 (or the clamped integral alone) on a fault tick | Rejected: repeating the last good output keeps the plant at its previous setting through a one-tick sensor fault, matching the hold-integral practice above. |

## Evidence

- `cargo test -p creeer_logic --release`: 13 passed / 2 ignored on the base →
  29 passed / 2 ignored after (16 new audit tests in `audit_tests.rs`, named by finding).
- Red first: 14 of 15 written tests failed on the base (hangs shown under a thread timeout,
  depth-10000 shown as a standalone stack-overflow abort, M7 in-process pass noted above);
  the 16th (depth-10000 split out) aborted standalone. Fixes then made them pass without
  touching the pre-existing tests or the shipped PI script's behaviour.
- Load validation is O(save size), load-time only; per-tick cost is one charge computation
  per bulk call plus the C work itself, now bounded by the same budget as VM work (LAWS 11).

## Round 1 addendum (REVIEW.md blockers 1–3, 2026-12-14)

The reviewer found three sibling entry points to the same B2 hang that round 0 charged
incorrectly or not at all. All three are now charged; the M7 disclosure above stands as-is
(minor 5: the determinism test plus clock-free construction are the pin, no base red claimed).

1. **`string.match` retries charged as anchored.** Root cause: `find_work(true)` priced one
   anchored attempt, but Lua's matcher retries at every start position — per-attempt
   backtracking work is multiplied by the subject and was never charged. Probe (1M budget):
   `string.match(string.rep('a',30000),'a*b')` charged ~120k and ticked 1.98 s (reviewer;
   2.71 s here) without halting. Fix: `match` charges exactly like unanchored `find` —
   `searched_len` attempts × the per-attempt estimate `(subject+1)^quantifiers` — here
   30000 × 30001 ≈ 9.0e8 charge units, so the call halts on the budget before entering C.
   `gsub` keeps its per-attempt term multiplied by its own match cap, which already covers
   its retry positions to the same order.
2. **Plain `string.find(..., true)` charged subject+pattern.** Root cause: vendored
   `lmemfind` does memchr+memcmp per candidate position — O(subject×pattern), not linear.
   Probe: 50k×25k charged 75k of 1M and ticked 10.9 ms unhalted. Fix: charge
   `searched_len × pattern_len` (1.25e9 for the probe, over the 1M budget → halt before C);
   at/below budget it completes and returns the correct position (test: `'hello world
   hello'`/`'world'` plain → 7, charge 85).
3. **Sandbox `print` aggregated uncharged.** Root cause: the prelude's `print` concatenates
   through its captured raw `table.concat`, bypassing every wrapper; looping one 200 KB
   string at the default 10k budget halted only after ~9.8 ms (15.2 ms here) — past the
   5 ms Law 11 tick. Fix (smallest seam): the Rust `print_line` charges each line's byte
   length against the same per-tick `Budget` before logging it. One 200 KB print alone
   (200,000 > 10,000) trips the budget at once; repeated small prints aggregate in the same
   counter the hook uses, and over-budget raises uncatchably via `stopped`.

Measured after: all three probes halt on the budget with the whole test process at
0.08–0.09 s (startup included; the ticks themselves stop at the charge). Logic suite:
29 passed / 2 ignored → 32 passed / 2 ignored (3 new tests in `audit2_tests.rs`, red first
against `aa5e61ea`). No other entry points rescoped; vendored C untouched in round 1.

# ADR-00XX: Logic audit minors (audit-electric m2–m7)

- **Status:** Accepted (agent/fix-audit-logic-minors; number assigned at merge)
- **Context:** `docs/audits/audit-electric.md` on g3 (`3fd84a25`), minors m2–m7 in
  `crates/creeer_logic`, against LAWS 9 (core works, no bugs), 10 (same result everywhere),
  11 (worst tick in budget) and 12 (one path). Owning ADR: 0015 (logic sandbox and save
  format); follows ADR-0088 (logic audit B2/M4/M5/M6/M7). No save/protocol change: every
  refusal here rejects a graph no conforming flat writer could keep, and the supported
  flat subset writes byte-identical bytes to before.

## Prior work

- **Table-graph persistence with identity.** General serializers preserve shared-table
  identity (Python's `pickle` memoises every object it writes; the Lua ecosystem's
  persistence pattern writes a references table and back-references) — but only by making
  the format carry ids, which is a save-format change with migration. The lead decision
  for this slice takes the other fork ADR-0088 already set for this crate: refuse loudly
  at the boundary (the device-table loader, `crates/creeer_electric`, and the M4/M5 save
  refusals all refuse values no conforming writer emits, rather than clamp-and-continue).
  Identity-preserving format work is held save-net work, explicitly not this slice.
- **NaN in minimum/maximum.** IEEE 754 distinguishes `minimum`/`maximum` (quiet NaN
  propagates) from `minNum`/`maxNum` (a number operand wins over NaN). Rust's
  `f64::min`/`max` are the `minNum` kind, which is why the old fold silently discarded a
  NaN operand. Every other arithmetic gate in this crate already propagates NaN (`Add`
  sums it, `Mul` multiplies it, `Sub`/`Div` compute with it), so propagation is the one
  consistent policy (below).
- **Wiring validation.** The crate's own `replace_script` already panics with a named
  message for a non-script block, and ADR-0088 validates saved wiring at load. This slice
  extends the same named-panic boundary to the live wiring APIs instead of inventing a
  `Result` channel that would ripple into every caller (and save format) at once.
- **Tick budgets.** The bench envelope already in the tree (`creeer_tools` logic bench:
  100 scripts × 1,200 instructions) is the natural derivation for a default ceiling; the
  prior slice's per-script charges (ADR-0088 B2) made a reserved-total bound meaningful,
  because a script's own budget now bounds the C-library work it can do as well as its VM
  instructions.
- **Script fault visibility.** ADR-0088's sandbox already treats budget/memory stops as
  uncatchable faults reported through `halted()`. The m6 edges below extend that one
  fault channel rather than adding a second error path.

## Decision

### m2 — save writes refuse graphs they cannot keep (`persist.rs`)

`persist::write` returns `Err` naming the refused feature. Detection is a depth-first
walk in `pairs` order with table-pointer identity (`Table::to_pointer`); a metatable is
detected through Lua's own `getmetatable` (mlua 0.12 has no table-metatable getter — no
vendored change was needed). The refusal set:

| Graph feature in `memory` | Write answer |
|---|---|
| Same table reached twice, not via itself (aliased) | `Err` — "aliased" |
| Table reachable from itself (cycle, incl. `memory.self = memory`) | `Err` — "cycle" |
| Function / thread / userdata value, or such a key | `Err` — names the type |
| Any table (root included) with a metatable | `Err` — "metatable" |
| Acyclic table nested to depth ≥ 32 (the old writer silently dropped there) | `Err` — "too deep" |
| `memory` itself not a table (reassigned global, m6b) | `Err` — "not a table" |
| Bool/int/number/string scalars; acyclic, unaliased, metatable-free tables, depth < 32 | Bytes identical to the old writer |

Boundaries: `Network::try_to_bytes()` returns the `Err`; the pre-existing
`Network::to_bytes()` keeps its signature for shipped callers and panics with the same
message (loud, at write — never a silently altered save). `Script::restarted` on
unkeepable memory produces a stopped script naming the reason instead of carrying a
silently unfolded copy over. Save-time traversal runs under a fresh host-side charge
(`script_state.rs::saved`): walking `pairs` is save work bounded by the memory table's
size, not tick work, so an exhausted tick budget cannot truncate a save.

**STOP / held items (evidence).** Identity-preserving persistence (pickle-style reference
ids) needs a format change — the held save-net work owns format changes; not attempted.
Migrating the one shipped `to_bytes()` caller (`crates/creeer_sim/src/powerhouse/machine.rs`)
to `try_to_bytes()` is outside this slice's whitelist (other crates forbidden); its PI
script's memory is a flat number, so it is unaffected today, and the migration is
recorded here for the lead. No detection needed vendored Lua C: pointers, `pairs` and
`getmetatable` are all reachable from Rust.

### m3 — wiring validates at the API boundary, with named panics (`network.rs`)

`wire` refuses, before resizing anything: an unknown `to`/`from` block, an output index
at or beyond the source block's outputs (script pins for scripts, 1 otherwise), an input
index at or beyond `MAX_WIRE_INPUT = 1024`, and an input at or beyond a script target's
input pins. `value` refuses unknown blocks and out-of-range outputs the same way;
`set_sensor` refuses unknown blocks and non-sensor blocks; `script`/`replace_script`
name unknown blocks too. Every message names the pin/block/input numbers involved.

The 1024 bound is derived, not guessed: probed shipped callers wire at most input 2
(gate-chain third input in the tools bench; script pin 1 in the sim powerhouse, its
controls tests, and the client panel), all single-output sources except within-pin
script outputs, and sensors that are sensors. No shipped caller trips any new bound
(verified by compiling and by the shipped-shape test); the cap matches the existing
per-side script pin cap and only refuses indices no shipped caller uses.

### m4 — one non-finite policy (`block.rs`, pinned by a truth-table test)

| Gate(s) | NaN | ±∞ | −0.0 | No inputs (unchanged) |
|---|---|---|---|---|
| `Min` / `Max` | **propagates**: any NaN operand → NaN | ordinary min/max | passes through (−0.0 stays −0.0 alone) | `Min` +∞, `Max` −∞ |
| `Div` | IEEE: NaN quotient | IEEE (±∞ results, ∞/∞ = NaN) | divisor sign rules (`1/−0.0` = −∞) | 0/0 = NaN |
| `Compare` (all six) | order/equality false, `NotEqual` true | ordinary ordering | `−0.0 == 0.0` | defaults (0 vs 0) |
| `Schmitt` | holds previous output | crosses high/low thresholds | below `low` when `low > 0` | holds |

Only `Min`/`Max` changed (the `minNum` fold was the bug). Empty-input identities are
deliberately unchanged in this slice; no shipped caller uses `Min`/`Max`/`Div` at all
(probed: the only references are the save tags and tests), so nothing shipped relies on
an unwired `Min` reading +∞. Downstream, a NaN setting is already ignored by
`creeer_sim`'s `Controls::apply` (the plant holds its previous setting) — with NaN now
propagating instead of vanishing at a `Min`, a broken sensor holds the plant visibly
rather than driving it through a silently-absent input.

### m5 — cycle edges are diagnosable, read-only (`network.rs`)

`Network::delayed_edges()` returns the plan's delayed edges as `(from pin, to pin)`
pairs, computed from the current wiring with the same `order::plan` the tick uses. No
evaluation change: cycles still pass through their one-tick register exactly as before.
A self-wired `Not` reports `((not, 0), (not, 0))`; a 3-ring reports exactly its closing
edge; an acyclic network reports none.

### m6 — script-run edges fault loudly (`script.rs`, `script_state.rs`, `sandbox.rs`)

| Edge | Semantics now |
|---|---|
| (a) Output slot holds a non-number/bool (string, table, function, …) | Script faults (`halted()` names `output[k]` and the type), the whole tick's outputs are discarded, previous network outputs stand. `nil` still means "left unset". |
| (b) Script reassigns global `input`/`output`/`memory`, in tick or at top level | Detected by table identity after start and after every tick; fault names the global, tick outputs discarded. |
| (c) `charge()` | Clears the `stopped` flag with the counters (a fresh charge is a fresh start). A halted script loaded via `Script::loaded` is built without executing its top level: sandbox + restored `memory` only, saved memory round-trips byte-identical. |
| (d) Budget `< STRIDE` (100), zero included | Does no work at all — refused at start and in `run()` with the budget message. The hook only checks every 100 instructions, so a sub-stride budget cannot be enforced at its own granularity; zero means zero. Exactly 100 is a real budget. |
| (e) Print log | Bounded in bytes as well as lines: at most 64 lines **and** 64 KiB total retained (outside the Lua memory limit, so it needs its own bound; the panel only shows the last line). An over-long line is truncated to the cap on a char boundary; older lines evict whole. `log()` returns only the bounded form. |

### m7 — a tick-total instruction ceiling (`network.rs`, `run.rs`)

`Network::set_tick_instruction_budget(u64)` / `tick_instruction_budget()`; the default is
**120,000 instructions per tick**, derived from the bench envelope (100 scripts × 1,200)
as a stated engineering bound. At each tick, scripts are admitted in script-index order
(never thread-completion order, so admission is deterministic on every machine); each
admitted script reserves its whole per-script `Limits.instructions` against the ceiling,
and its own budget then bounds what it actually charges (VM hook + ADR-0088 bulk
charges). A script that no longer fits does not run this tick: its outputs keep their
previous values, `Script::skipped_last_tick()` and `Network::skipped_scripts()` say so,
and it is **not** halted — raising the ceiling lets it run next tick. Halted scripts
reserve nothing and are not skips. The ceiling is not saved (no format change; a loaded
network takes the default).

Honest bound: admitted scripts' reserved limits sum to at most the ceiling. Executed VM
instructions can exceed a single script's limit by under one hook stride (the hook
checks every 100), i.e. by under 100 per admitted script in the worst case; no bulk C
call executes past its script's budget at all (charged before delegating). Admission is
first-come by script order, so under a sustained overload later scripts starve every
tick until the ceiling is raised — deterministic, observable, and documented here rather
than hidden; a fair rotation is future work for whoever owns the caller-side policy.

Measured: the ignored probe `minors_m7_tick_cost_at_the_default_ceiling` (130 chained
bench-shaped scripts, 100 admitted at the default ceiling, 30 skipped) ticks in
**0.572 ms mean** over 200 ticks in release on this machine — the ceiling converts an
unbounded tick into a stated, measured one (LAWS 11).

## Measured and rejected

| Experiment | Outcome |
|---|---|
| Identity-preserving persist format (reference ids) | Rejected for this slice per the lead decision: a format change owned by held save-net work. Refuse-loudly instead (above). |
| Dropping/clamping unkeepable memory entries (status quo) | Rejected: silent semantic loss across save/load is the m2 bug itself. |
| Exact sub-stride budgets via a 1-instruction hook | Rejected: the hook's stride is the enforcement granularity by design (ADR-0015); the stated policy is that a sub-stride budget does no work. A variable-stride hook would be a second accounting path for a case no shipped caller uses (smallest shipped budget is the bench's 1,200). |
| Partial tick allowance (run a script on the remaining ceiling) | Rejected: it would turn a ceiling skip into a budget halt (permanent stop) for the marginal script, and make admission depend on charges rather than reservations. Reserve-full-or-skip is deterministic and a skip is recoverable. |
| Round-robin tick admission | Rejected for this slice: script-order admission is the simplest deterministic rule; starvation under overload is observable (`skipped_scripts`) and documented above. |
| `Min`/`Max` holding the last good value on NaN (PID-style) | Rejected: these are pure gates with no state to hold in; ignoring the NaN input (the old `minNum` fold) or inventing a hold would mask a broken sensor and diverge from `Add`/`Mul` NaN propagation. |
| Capping the log by lines only, or truncating to a per-line cap | Rejected: 64 lines × unbounded line length was the audit probe (~12 MB); a total-bytes cap with whole-line eviction bounds host memory regardless of line shape. |

## Evidence

- New tests (`minors_tests.rs`, `minors_b_tests.rs`): 29 passing + 1 ignored timing probe.
  m2: flat round-trip byte-identical; alias/cycle/function/metatable/too-deep each refuse
  naming the feature; `to_bytes()` panics loudly on aliasing. m3: nine `#[should_panic]`
  boundary tests naming pin/block/input, plus shipped shapes still wiring. m4: one
  table-driven truth-table test over {NaN, ±∞, −0.0, no inputs} for
  Min/Max/Div/Compare/Schmitt. m5: self-loop and ring delayed edges. m6: string-output
  fault, global-reassignment faults (tick and top level), loaded-halted no-rerun,
  sub-stride budgets do no work (100 works), log byte cap at 200 KB × 1 and × 100 lines.
  m7: 130 chained near-budget scripts admit exactly 100 at the default ceiling, 30 skip
  observably without halting, raising the ceiling admits them next tick; zero admits none.
- `cargo test -p creeer_logic --release`: green (see the agent report for the count);
  ADR-0088 suites (`audit_tests.rs`, `audit2_tests.rs`) pass unchanged, and no pre-existing
  test was weakened or deleted.
- Downstream compile: `creeer_sim` and `creeer_tools` check clean against the new APIs
  (no signature shipped callers use was changed; `try_to_bytes` is additive).
- Perf: worst tick is now bounded by construction (m7 reservation) plus the measured
  0.572 ms capped tick above. Save-time detection is O(memory entries) with a linear
  pointer-identity scan (save-time only; memory tables are bounded by the script's own
  memory limit). Per-tick added cost is O(scripts) admission arithmetic and, for scripts,
  one identity check of three globals per tick.

## Round 1 addendum (REVIEW.md FIX FIRST, 2026-12-15)

Two review probes against the round-0 slice, both written red first, then fixed:

1. **Blocker — the metatable check was hijackable.** Round 0's `persist::write` resolved
   the script-visible global `getmetatable` on every write, so a script reassigning it
   (`getmetatable = function() return nil end`) saved a metatable with the metatable
   silently dropped. Fix (the reviewer's): `Script::build` captures the *builtin*
   `getmetatable` Function handle from the fresh Lua state, before the sandbox prelude
   or any script code runs — the same capture pattern the prelude uses for its locals —
   and `persist::write` takes that handle, never re-resolving the global. The probe
   `a_script_cannot_hijack_the_metatable_check_by_replacing_getmetatable` failed on
   round 0 (`try_to_bytes()` returned `Ok` bytes) and refuses naming the metatable after
   the fix. Every other m2 refusal is unchanged, and no persisted byte changes for any
   previously-keepable memory (the flat round-trip and saved-network tests pass
   byte-identical; the captured handle is the same builtin the global used to name).
2. **Minor — the m6b identity check was boundary-only.** A script capturing the real
   `output` table in a local, reassigning the global mid-tick and restoring it before
   returning lost that tick's output silently (`[None]`, no fault). Fix: the existing
   instruction hook now piggybacks the check at its existing cadence — **every STRIDE
   (100) instructions**, the same firing that charges the budget, three global pointer
   comparisons per firing, no per-instruction walk. On mismatch the hook records the
   first detached global (an atomic code surviving a `pcall` catch) and errors; `run()`
   faults the tick on that code even when `pcall` caught the hook error and the script
   restored the global. The boundary checks (after start and after each tick) remain as
   backstop for windows the hook cadence cannot see: detection granularity is one stride,
   the same granularity as budget enforcement (m6d) — a replace-and-restore wholly inside
   a single stride window with no hook firing between can still slip past, and that is
   the stated limit of this cadence. The probe
   `reassigning_the_output_global_mid_tick_faults_instead_of_dropping_output` (plain and
   `pcall`-caught shapes, each running hundreds of instructions while the fake global is
   in place) failed on round 0 (silent `[None]`, `halted() == None`) and faults naming
   `output` after the fix. Perf: the m7 capped-tick probe reran at 1.05–1.29 ms under
   compile-queue load (0.77 ms was the reviewer's pre-fix-load number; 0.572 ms quiet
   pre-hook) — same order of magnitude, far inside the 5 ms worst-tick budget; the
   superseded "one identity check per tick" cost line above is replaced by this cadence.

Minors 3–4 verified, no code change: (3) legacy `to_bytes()` still panics on unkeepable
memory — the panic remains until the follow-up slice migrates its one shipped caller
(sim powerhouse `machine.rs`, outside this whitelist) to `try_to_bytes()`. (4) the tick
budget is not persisted (above, m7: a loaded network takes the 120,000 default) and
belongs with the held format work.

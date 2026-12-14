# ADR-00XX: Rates/network boundary guards — non-finite refusal at the boundary (audit m9/m10)

- **Status:** Proposed (fix-audit-rates-net branch; number assigned at merge).
  Fixes `docs/audits/audit-electric.md` m9 and m10 at base `5713d4e1`.
- **Builds on:** ADR-0009 (the network kit: `Ledger`/`Sum`/`Exchange`/`Schedule`),
  ADR-0020 (abstract mode: `creeer_rates` stocks/flows/processes measured from the
  full simulation).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Design by contract (Meyer's precondition assertions) | A routine's preconditions are asserted at its boundary, naming the violated obligation; a violated precondition is a programming error, not a runtime condition to be recovered from. | **Taken.** Named `assert!`s at constructors and edit points. The constructors return `Self`, so a `Result` would force every caller to change; assert is also the mech-guard precedent the lead pinned. |
| Scaling-and-squaring matrix exponential (Higham, "The scaling and squaring method for the matrix exponential revisited", 2005) | The norm is scaled below ½, then the series is squared back up. The method assumes a finite norm; its loop halving an infinite norm never terminates. | **Kept, guarded.** Finite entries/time/norm are preconditions now, and the halving loop carries a hard bound (2048) that no finite `f64` norm can reach (~1024 halvings take `f64::MAX` below ½), so non-termination is structurally impossible. |
| Neumaier compensated summation (the `Sum` in `ledger.rs`) | Error-free transformation per add, assuming finite terms; one NaN or infinite term makes every later total NaN for ever. | **Kept, guarded.** The add refuses a non-finite term (and a total overflowing to infinity) instead of booking poison. |
| `core::num::NonZeroU64` (Rust std) | A value that must not be zero is made unrepresentable at construction. | **Adapted.** `Schedule::new(every, phase)` refuses `every == 0` and normalises `phase`. The public fields stay (shipped callers construct literals), so `due()` also covers a literal zero (below). |

## Root causes (audit m9/m10, confirmed)

- **m9, hang.** `Stock::new`, `Flow::constant` and `Process::constant` validated
  nothing (pre-fix `crates/creeer_rates/src/lib.rs:58-65,86-92,114-120`). An
  infinite rate on a two-state network reaches `Dense::exp`, where
  `norm = ∞` makes `while scaled_norm > 0.5 { scaled_norm *= 0.5 }` halve
  infinity for ever (`expm.rs:71-79` pre-fix): `advance` never returns.
- **m9, poison.** A NaN norm slips past that loop (`NaN > 0.5` is false — and
  the ∞-norm's `f64::max` fold silently drops a NaN row sum), and in the
  trapezoid path a NaN rate books NaN amounts into stocks and into
  `creeer_network::Sum` books (`ledger.rs:14-27` pre-fix: no guard), so amounts
  and `imbalance` go NaN with no error anywhere.
- **m10, panic.** `Schedule::due` computed `tick % every` with public fields
  and no constructor: a literal `every = 0` panics on the next `due()` call
  (modulo by zero, `exchange.rs:48-50` pre-fix). `step()` silently returned a
  0 s step for the same literal — inconsistent.

## Decision: guard placement

Named asserts (each message names the member and the stock/process), at the
boundary where the value enters:

| Boundary | Rule |
|---|---|
| `Stock::new`, `Network::add_stock` | amount finite; bounds NaN-free and `low ≤ high`; amount within `[low, high]` |
| `Flow::constant`, `Process::constant` | every flow rate finite |
| `Network::add_process`, `Network::set_process`, `advance`/`advance_to_event` entry (`check_process`) | every flow rate, slope gradient and slope measured-at amount finite; every trust box NaN-free and ordered |
| `Network::new`, `Network::set_time`, `advance` entry | network time and target time finite; every stock amount finite with ordered, NaN-free bounds |
| `Network::set_amount` | amount finite |
| `Dense::exp` | time finite; every entry finite; scaled norm finite; scaling halvings bounded at 2048 |
| `Path::Scalar::write` | `a`, `c`, `t` finite |
| `Sum::add` | added value finite; running total must not overflow to non-finite |
| `Ledger::new`, `Ledger::joined` | stored/joining energy finite |
| `Schedule::new` | `every ≥ 1`; `phase` normalised to `phase % every` |
| `Schedule::due` | a literal `every == 0` (past `new`, via the public fields) is due every tick — panic-free fallback; `step()` unchanged (0 s for such a literal) |

Two readings of the lead's "every bound finite" were pinned by shipped
semantics, and are recorded here rather than silently widened:

1. **Bounds may be infinite on the unbounded side.** `Stock::unbounded`
   (`low = −∞, high = +∞`) is load-bearing — clocks, sources and sinks — and
   the powerhouse's stock definitions use `high = +∞` (`machine.rs:31-34` in
   `creeer_sim`). The rule is therefore: bounds NaN-free and ordered, amount
   finite and within them. The degenerate infinite pairs still fail: an amount
   cannot lie within `[+∞, +∞]` or `[−∞, −∞]`, and `low > high` is refused.
2. **Amount-within-bounds is a construction contract, not re-asserted at
   `advance` entry.** `advance` re-asserts everything finiteness- and
   ordering-shaped (the hang/poison mechanisms), but `set_amount` writes a
   full machine's state back as it stands — the probe's full-machine amounts
   can sit a tick past a bound at a crossing — and the segment machinery's
   at-a-bound logic is what handles that passage. Construction
   (`Stock::new`/`add_stock`) enforces within-bounds where the contract is made.

The exponential choice (asked for in the brief): finite `t`, finite entries
and finite scaled norm asserted, **and** the halving loop bounded. The entries
scan is O(n²) against the O(n³) Taylor series, and it is necessary: a NaN
entry hides inside a NaN row sum, which `norm`'s `f64::max` fold drops, so a
norm-only check would still let NaN poison through. The 2048 bound is
unreachable for any finite `f64` norm and exists so non-termination is
impossible whatever arrives.

Derived overflow (finite inputs whose products overflow mid-segment, e.g. a
slope times an amount) is refused by the same backstops: the exponential's
scaled-norm assert on the exact path, and `Sum::add` on the trapezoid path's
booked amounts. Panic-named, never poison.

## Shipped-caller verification

Verified by grep over the workspace, then exercised by the gate (below); no
shipped path trips a new assert, and no caller was changed (out of whitelist):

- `Stock::new` callers: `creeer_sim/src/abstraction.rs:136` (powerhouse stock
  definitions: finite amounts, `high = +∞` — the infinite-side rule above),
  the rates bench and tests (all amounts finite and in-bounds).
- Literal `Flow`/`Process` constructions: the abstraction probe
  (`probe.rs:172-194`, rates measured from the full machine, slopes from
  measured trends, trust `(clock, t, t + length)`), the rates bench, and the
  rates tests. All finite; the probe's per-stretch `set_process` is exactly
  the edit point now validated.
- `Schedule`: no shipped construction with `every = 0` (callers use
  `EVERY_TICK` or positive periods; the only literal is `every: 3` in
  `creeer_network`'s own test).
- `Sum`/`Ledger`: every domain (thermal, electric, mech, fluids, chem) books
  physical joules; `Exchange::give` reaches the `Sum` guard through
  `pending.add`.

Evidence: targeted sim abstraction tests pass (5 passed, 3 ignored slow
diagnostics) — that path builds the powerhouse stocks, probes, and advances
abstract stretches through every new guard. The full gate is green (below).

## Before / after

Valid inputs are unchanged: every pre-existing test in both crates passes
unchanged, and the gate's full workspace run is green.

| Input | Before | After |
|---|---|---|
| Infinite rate, 2-state network | `advance` hangs for ever in the scaling loop | `Process::constant` panics at construction: rate "must be finite" |
| NaN rate via literal `Process` | amounts and books NaN, no error | refused at `add_process` (and re-checked at `advance` entry) |
| Infinite/NaN matrix entry to `Dense::exp` | hang (∞) / NaN result (NaN) | panics: entries/time/norm "must be finite"; loop bounded |
| NaN/∞ added to `Sum` | permanent poison of the total | panics at the add |
| `Schedule { every: 0 }.due(0)` | panics (modulo by zero) | due every tick (documented fallback); `Schedule::new(0, _)` panics instead |

## Measured and rejected

| Option | Verdict |
|---|---|
| Clamp an out-of-bounds amount into `[low, high]` at `Stock::new` | **Rejected.** The books count from the construction amount (`Network::start`); clamping would silently falsify that identity and hide the caller's bug. Refuse named (audit allowed "within bounds or documented clamp"; the lead pinned refusal). |
| Require every bound finite, literally | **Rejected.** Abolishes unbounded stocks (clock, sinks, powerhouse `high = +∞`), all load-bearing and shipped. NaN-free + ordered + amount-within instead (above). |
| Return `Result` from the constructors | **Rejected.** They return `Self`; every caller (including the out-of-whitelist sim probe) would change. Named assert is the pinned mech-guard precedent. |
| Bound the scaling loop only, no finite asserts | **Rejected.** A NaN norm still slips past `> 0.5` (the `f64::max` fold drops NaN row sums) and poisons the result; the loop bound alone stops the hang but not the poison. |
| Assert only the scaled norm finite in `exp` | **Rejected.** Same NaN-hiding: one NaN entry can vanish in the norm fold. The O(n²) entries scan closes it. |
| Assert amount-within-bounds at `advance` entry too | **Rejected.** `set_amount` write-back of a full machine's amounts may sit a tick past a bound at a crossing; finiteness and ordering are still asserted there, within-bounds is enforced at construction. |
| `debug_assert` only in `due()` for `every == 0` | **Rejected.** Release builds would still panic on modulo by zero; the audit asks for panic-free documented behaviour. Every-tick fallback in `due`, refusal in `Schedule::new`. |

## Perf

Validation is O(stocks + flows + trust) once per construction/edit and once
per `advance`/`advance_to_event` call — not per segment and not per tick
(abstract advances run per stretch of ≥ 60 s of game time; the bench advances
once per `advance_all`). `Dense::exp` adds an O(n²) finite scan against its
O(n³) series. `Sum`/`Ledger`/`Schedule` add O(1) scalar comparisons on paths
that were already O(1). **No new per-tick work**: the worst server tick budget
(≤ 5 ms) is unchanged in mechanism; the only per-call cost added is at edit
and advance-call granularity.

## Tests (failing-first)

Red commit first (all terminate pre-fix by construction — the inf-rate test
stops at construction, the NaN tests terminate with NaN books, the
infinite-matrix test was added only with the guard since pre-fix it never
returns): rates 7 new failures / 16 passed; network 3 new failures
(including the actual modulo-by-zero panic at `exchange.rs:49` pre-fix) /
5 passed. Green: `creeer_rates` 24 passed, `creeer_network` 10 passed;
`creeer_sim` abstraction subset 5 passed; `cargo xtask fast` — file length,
banned words, fmt/clippy `-D warnings`, release tests in every crate — all
steps passed, exit 0, zero failures (log in `target/agent-tmp/gate.log` on
the branch worktree).

New tests: `infinite_rate_is_refused`, `nan_rate_does_not_poison_books`,
`nan_flow_rate_is_refused`, `a_nan_stock_amount_is_refused`,
`a_stock_with_low_above_high_is_refused`,
`a_stock_amount_outside_its_bounds_is_refused`,
`a_non_finite_matrix_is_refused`, `an_infinite_matrix_is_refused`,
`a_nan_add_is_refused`, `an_infinite_add_is_refused`,
`a_zero_every_schedule_is_due_every_tick`, `a_schedule_new_normalises_its_phase`,
`a_schedule_new_refuses_a_zero_every`.

## Residual

Out of scope here, untouched: the audit's perf-summary observation that
segments per `advance` call are unbounded (one per event; suspected livelock
risk S3). That is a budgeting question for a separate track, not a
finite-input guard; no deferral was added to `docs/future-improvements.md`
(forbidden in this brief — lead to file if wanted). No save/protocol change.

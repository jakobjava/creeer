# Audit: electric, logic, network, rates (READ-ONLY)

Base: `42f80b47` (g3), worktree `creeer-agents/audit-electric`.
Scope: `crates/creeer_electric/**`, `crates/creeer_logic/**`,
`crates/creeer_network/**`, `crates/creeer_rates/**`, plus direct
callers where a bug's cause/effect crosses (named per finding).
No code was changed for this audit. Laws referenced: 2 (data, not
constants), 3 (nothing from nothing), 9 (core works, no bugs),
10 (same result everywhere / deterministic), 11 (worst tick in
budget — 5 ms), 12 (one path, tests play the game).

Prior-audit reconciliation is at the end. Chem/fluids/orbit/thermal/
materials parts of the old hunts are out of scope here.

Findings are ranked blocker > major > minor. "CONFIRMED" means the
failing path was traced in the code on this base and the trigger is
reachable through a public API, shipped data, or a named caller;
"LATENT" means the path is real but no shipped caller/data triggers
it today. Suspicions that could not be confirmed are quarantined in
the "Suspected, unverified" list and are not findings.

---

## BLOCKER

### B1. Battery overcharge is unbounded: a full battery keeps charging and later delivers up to twice its capacity

- **Player sees:** on the solar bench a battery charged all day stays
  at full terminal voltage forever (no taper, no gassing rise), its
  level climbs past 100 %, and on discharge it delivers far more
  charge than its nameplate capacity — free energy (LAWS 3).
- **Root cause:** `crates/creeer_electric/src/finish.rs:59-71`
  (`wells()` integrates KiBaM charge with no bound on either well);
  `finish.rs:163-181` (protection disconnects only on undervoltage
  while discharging; nothing at the top end). The accounting views
  clamp instead of the state: `devices.rs:88-96` (`open_circuit` and
  `energy` clamp level to [0,1]), while `circuit.rs:229-231`
  (`level()`) reports the raw value > 1, contradicting its
  documented 0–1 range.
- **Scenario (exact):** shipped `li_ion_18650` (capacity 11520 C =
  3.2 Ah, available share 0.9, rate 2e-4), starts full
  (`circuit.rs:63-67`). Charge at constant 3.2 A for 3600 s
  (11520 C in). The well equations (`finish.rs:63-70`) give
  available = 2.014, bound = 1.875, `level()` = 2.000. Terminal
  voltage stays pinned at OCV(1.0) ≈ 4.19 V plus drops, so charging
  never tapers; `stored_in` stops growing (clamped `energy()`), so
  ~100 % of the input power is booked as heat. Discharging then
  delivers ≈ 23040 C (6.4 Ah) before available reaches 0 — twice
  the accounted capacity — with negative `take_heat` while the bound
  well unwinds through the clamp. First principles: SOC saturates
  at 1; excess charge must go to gassing/heat with voltage rising
  past the curve end, or protection must disconnect; deliverable
  charge ≤ capacity. Weighted charge itself is conserved by the
  well ODE — the invention is relative to the accounted store.
- **Severity/confidence:** high; confidence high. CONFIRMED and
  live today: the client solar bench (`circuit_bench.rs`) starts
  both batteries full and charges them all day.
- **Failing-first test:** `battery_overcharge_gains_no_charge` —
  full `li_ion_18650` from `DeviceTable`, `CurrentSource` −3.2 A for
  3600 × 1 s steps; assert `level() ≤ 1 + 1e-12` throughout (today
  2.0) and every step's heat ≥ 0; then discharge at 0.64 A to cutoff
  and assert delivered ≤ 3.2 Ah + eps (today ≈ 6.3 Ah).
- **Impact:** no save/protocol change (no serde state in `Circuit`).
  Fix (clamp wells, divert excess explicitly, mirror protection at
  the top) changes only overcharged trajectories. Perf O(1).

### B2. Lua C-library calls bypass the instruction budget: one call can hang a tick forever

- **Player sees:** a microcontroller script calls e.g.
  `table.move(t, 1, 1000000000, 1)` or a backtracking string pattern
  once, and the tick never returns — in the client control panel
  the frame thread freezes; the same hole would freeze a server sim
  thread for any future player-placed microcontroller.
- **Root cause:** only VM instructions are counted
  (`crates/creeer_logic/src/script.rs:159-168`, hook every 100
  instructions; the vendored hook fires only from the VM loop,
  `vendor/lua-src/lua-5.4.9/ldebug.c`). Whole C libraries are
  exposed (`script.rs:95`: COROUTINE | TABLE | STRING | UTF8 |
  MATH); `sandbox.rs` nils dangerous globals but does not wrap bulk
  C operations. `table.move` loops in C over an argument-controlled
  range (`ltablib.c:119-148`); Lua pattern matching is recursive
  backtracking in C whose `matchdepth` guard bounds depth, not
  total branching work (`lstrlib.c:504-667`).
- **Scenario (exact):** script `table.move({}, 1, 1000000000, 1)`
  (moving absent entries between plain tables allocates nothing).
  Expected: instruction-budget halt, output untouched. Actual: the
  C loop runs ~1e9 iterations with the count hook never firing;
  `Network::tick` joins rayon work (`run.rs:248`) and never
  returns. The pattern form: `string.find(string.rep('a',60),
  '^a*a*a*a*a*a*a*a*a*a*a*b')` explores a combinatorial number of
  ways to distribute 60 a's among the stars before failing.
  Repeated finite bulk calls (`table.sort` of thousands, comparing
  ~100 KB strings) have the same shape at smaller scale: the 10k
  instruction budget then corresponds to far more than 5 ms.
- **Severity/confidence:** blocker for the worst-tick guarantee
  (LAWS 11); mechanism CONFIRMED by code inspection. Reachability:
  the client control panel accepts arbitrary local script text
  (`creeer_client/src/control_panel.rs`); the shipped powerhouse
  PI script is fixed and cannot trigger it, and the sim server
  does not run player scripts today — hence blocker-in-design,
  not a live server hang.
- **Failing-first test:** in `script_tests.rs` style, run both
  scripts under an external timeout; assert `halted()` reports the
  instruction budget. Today both time out instead of halting.
- **Impact:** fixing needs more than the count hook (remove/patch
  the dangerous C entry points, charge C calls by operand size, or
  run scripts preemptibly). No save/protocol change. Perf: this
  finding *is* the perf finding — worst tick is currently unbounded.

### B3. Grid books a full demanded constant-power load it cannot supply, from an unconverged iterate

- **Player sees:** an overloaded AC grid silently books the load's
  full demanded power every tick while bus voltages swing to
  absurd values (traced: ~1400 V line-to-line on a 400 V source);
  the energy ledger imbalance grows by megajoules per stepped
  second. No crash, no alarm.
- **Root cause:** `crates/creeer_electric/src/grid_step.rs:44-95`
  fixed-point iteration capped at 100 (`MAX_ITERATIONS`, `:16`);
  `:96-98` commits `self.voltage` and `powers()` unconditionally;
  `:136` reports a `Branch::Load`'s power as the *demanded*
  constant regardless of the solution; `:148+` books energy from
  that iterate and only then returns `converged = false`. The
  bench caller discards the report; only the tools bench asserts it.
- **Scenario (exact):** ideal 400 V (LL) source → 0.5 Ω/phase line
  → 1 MW unity-power-factor load. Per-phase EMF 230.94 V; maximum
  transferable power 3E²/(4R) = 80 kW; the governing quadratic
  V² − EV + PR = 0 has negative discriminant — no solution exists
  (first principles: the load must shed or voltage collapses; it
  cannot draw 1 MW). The iteration oscillates chaotically; after
  100 iterations V ≈ −807 V/phase is committed. Booked for a 1 s
  step: load exported 1.00 MJ, line dissipated ≈ 6.47 MJ, source
  supplied ≈ 1.44 MJ → imbalance ≈ +6.0 MJ per stepped second
  (100 kJ in one 1/60 s tick), and the chaotic voltage seeds the
  next tick.
- **Severity/confidence:** medium-high (energy non-conservation +
  nonsense voltages); confidence high. CONFIRMED via the public
  `Grid` API and the circuit bench. Mitigating: `Grid` is not yet
  in the sim player loop (no `creeer_sim` caller).
- **Failing-first test:** `constant_power_load_beyond_max_transfer_is_not_booked`
  — the circuit above, `step(1/60)`; assert `!report.converged`,
  all ledger totals unchanged, bus LL voltage ≤ 400 V + eps. All
  three fail today.
- **Impact:** fix = on non-convergence do not commit/book (hold and
  report; `GridReport.converged` already exists), or shed the load
  explicitly. No save/protocol impact (Grid state is not
  serialized). Perf: removes the 100-iteration worst case.

---

## MAJOR

### M1. Series-less diode (`series ≤ 0`) diverges: panic at 48 V, ~1e11 J booked at 5 V

- **Player sees:** a circuit with an ideal (series-less) diode
  either crashes the tick with a misleading "matrix is regular"
  panic, or books ~10¹¹ J of diode heat in one tick from a source
  that delivered ~10⁻⁴ J.
- **Root cause:** `solve.rs:328-332` skips junction limiting
  (`Diode::limit`, `devices.rs:39-56`) unless `series > 0`;
  `nonlinear.rs:20` puts the junction directly on the terminals
  for series-less diodes (raw exp law `devices.rs:30-34`); the
  singular-matrix `expect` at `solve.rs:208-213` converts overflow
  into a panic; and the unconverged iterate is finished anyway
  (M2). The new device-table validation had the chance to require
  `series > 0` and instead codified `>= 0`:
  `device_table.rs:104` rejects only `series < 0` — a pack row with
  `series: 0.0` loads fine (LAWS 2's invented-device path).
- **Scenario (exact):** 1N4148 parameters with `series` zeroed
  (nV_T = 0.04638 V at 293.15 K), 48 V → 1 kΩ → diode, `step(1/60)`.
  Iteration 1 linearises near 0 V (g ≈ 5.8e-8 S) → node ≈ 47.997 V;
  iteration 2: exp(47.997/0.04638) = inf, `i − g·v` = NaN (nonlinear.rs
  companion), LU finds no finite pivot → panic at `solve.rs:211`.
  At 5 V Newton crawls ~nV_T per iteration (4.9997 → 4.9533 →
  4.9069 …); at the 60-iteration cap the iterate sits at ≈ 2.26 V
  where the exact diode current is ≈ 4.5e12 A; `finish()` books
  ≈ 1.7e11 J in one tick. First-principles solution is the
  bisection root of V = I·R + nV_T·ln(1 + I/I_s) (~4.3 mA at 5 V).
- **Severity/confidence:** high if triggered (crash + energy
  creation + 60× tick cost every tick); confidence high.
  **LATENT**: every shipped diode row has `series > 0`
  (`data/electric/devices.ron`) and the powerhouse blocking diode
  is 2 mΩ; reachable today only via an invented pack row or the
  public `Diode` struct.
- **Failing-first test:** `ideal_diode_converges` — series-0 1N4148,
  5 V and 48 V through 1 kΩ; assert no panic, `unconverged == 0`,
  current matches the bisection solution to 1e-9 relative, ledger
  imbalance < 1e-9 relative.
- **Impact:** no save/protocol change. Fix options: apply pnjlim to
  the terminal junction for series-less diodes, or reject
  `series ≤ 0` in `device_table.rs:104` and guard `Circuit::diode`.

### M2. An unconverged Newton iterate is finished and booked (Circuit), and callers discard the report

- **Player sees:** whenever Newton hits its iteration cap, the step
  still shifts component histories (BDF2 state), integrates battery
  wells / fuse I²t / breaker state, and books heat and work from a
  point that does not satisfy Kirchhoff's laws — Tellegen fails, so
  the ledger imbalance equals residual power × h, silently.
- **Root cause:** `solve.rs:203-239` (loop ends at
  `MAX_ITERATIONS = 60`, `solve.rs:34`, with `converged = false`);
  `step.rs:105-108` counts unconverged islands but `step.rs:125-154`
  calls `finish()` unconditionally. Every production caller
  discards `StepReport` (`creeer_sim/src/drive.rs:48`,
  `electrochem.rs:47`, `powerhouse/mod.rs:150`,
  `creeer_client/src/circuit_bench.rs:263`); only tests and the
  tools bench assert `unconverged == 0`.
- **Scenario:** M1's 5 V case: the iteration-60 iterate at 2.26 V
  becomes stored history (`finish.rs:99-100`), so the next tick
  starts Newton from the unconverged point and needs ~34 more crawl
  iterations — meanwhile tick 1 already booked 1.7e11 J. With
  shipped `series > 0` devices no >60-iteration case was found
  (limiter + exact-current test, `solve.rs:229,371-376`, is sound;
  scalar traces of diode/solar/electrolyzer cold starts converge in
  ~15 iterations), so today this is an amplifier of M1/M3 rather
  than independently reachable.
- **Severity/confidence:** high when triggered; mechanism
  confidence high, shipped-parameter reachability low (LATENT
  amplifier). B3 is the same shape already CONFIRMED on Grid.
- **Failing-first test:** extend `ideal_diode_converges`: if
  `report.unconverged > 0`, assert ledger totals and component
  states are unchanged by the step. Today both change.
- **Impact:** fix (hold state / substep / reject on non-convergence)
  touches caller expectations only; `StepReport` already exists.
  No protocol change. Removes the 60× worst-case multiplier (M8).

### M3. Device-table validation blesses zeros the stepper divides by

- **Player sees:** a made-up device row (LAWS 2's test case) that
  loads cleanly then panics the tick or silently NaN-poisons the
  circuit forever.
- **Root cause:** `device_table.rs:97-249` checks finiteness and
  signs but permits zeros that are divided by in stepping. Rows:
  - Solar `series = 0` allowed (`device_table.rs:194` rejects only
    `< 0`): `nonlinear.rs:74` stamps `1.0/m.series` = inf at
    iteration 1 → LU singular panic (`solve.rs:213`).
  - Battery `rate = 0` allowed (`device_table.rs:144`): in
    `finish.rs:64-67`, λ = 0, `mu/lambda` = ±inf (NaN at i = 0),
    head = inf − inf = NaN → levels NaN permanently; `stored()`
    NaN thereafter while OCV silently freezes (`Curve::at(NaN)`).
    (Proper limit exists: at λ = 0 the head is constant.)
  - Machine `inertia = 0, friction = 0` allowed
    (`device_table.rs:233-234`): `mna.rs:328-331` mobility ±inf/NaN
    → inf stamp → LU panic. Shipped `GENERATOR`
    (`powerhouse/build.rs:32-38`) has J = b = 0 and is safe only
    because the shaft path bypasses `rotor()` (`mna.rs:325-327`);
    standalone use panics.
  - Electrolyzer `ohmic = 0` (pub struct, `cell.rs:15-25`, no table
    row): `nonlinear.rs:78` / `finish.rs:52` divide by `ohmic`.
  - `Resistor(0)`, `Inductor(0)`, `step(0)` (no guards,
    `circuit.rs:76-88`): conductance 1/0 or C·a₀/h = inf
    (`mna.rs:190,218,223`) → LU panic with the misleading
    "matrix is regular" message.
  - Solar at extreme temperature (`circuit.rs:155-158` unguarded):
    KC200GT V_oc,adj crosses zero at T ≈ 566 K; beyond it
    `sources()` (`devices.rs:131-134`) gives I₀ < 0 (−13 A at
    600 K), the diode slope goes negative and the limiter's
    critical voltage becomes NaN (`solve.rs:341-349`). Near 0 K
    the dual failure: I₀ → 0, limiter never engages, next
    linearisation is 0 × inf = NaN.
- **Severity/confidence:** medium (crash/NaN); confidence high per
  row (algebra traced). No shipped row triggers any of these.
- **Failing-first tests:** `solar_module_with_zero_series_is_refused_at_load`
  (parse `series: 0.0` row → today `Ok`, stepping panics; assert
  `Err`); `battery_with_zero_rate_is_refused_or_steps_finite`;
  `machine_row_with_no_inertia_and_no_friction_is_refused`.
- **Impact:** tightening validation is a load-time `Err` for
  invented rows only; shipped rows are bit-pinned by
  `device_table_tests`. No save/protocol change.

### M4. Logic save loading trusts script indices, limits, and pins — duplicates panic, huge limits hang or OOM

- **Player sees:** a corrupt or hand-edited save loads
  "successfully", then the next tick panics; or loading itself
  hangs/OOMs before any validation runs.
- **Root cause:** `Network::renumber_outputs` (`network.rs:126-145`,
  verified) checks that referenced script indices and wire outputs
  exist and totals match, but never that each script is referenced
  exactly once. `from_bytes` (`save.rs:199-200`) accepts the
  result. Compile then takes each script with
  `expect("one block a script")` (`run.rs:185`, verified) and
  decompile reconstructs with `expect("every script")`
  (`run.rs:231-239`); unreferenced slots default to (0,0)
  (`run.rs:132-137`). Separately, `from_bytes` reads source, pins,
  instruction and memory limits with no validation
  (`save.rs:187-192`) and constructs scripts — running their top
  levels — before topology validation (`save.rs:196-201` order);
  the start budget saturates (`script.rs:171`,
  `saturating_mul(100)`) making a huge saved limit effectively
  unlimited; memory limit 0 means "no limit" in mlua's allocator.
- **Scenarios:** (a) Duplicate: two blocks `Kind::Script(0)`, one
  script entry, values sized for two — load passes, first tick
  panics at `run.rs:185`. Orphan: two entries, one block — tick
  succeeds, the orphan slot aliases script 0 (`script_of(1)`),
  re-saving writes script 0's state into slot 1, and the next
  `wire`/`add` panics in decompile. (b) A lone zero-output script
  as the last block: compile reads `c.value_at[block.first].1`
  (`run.rs:181`) out of bounds — reachable through the public API
  today (`Script::new(..., 0, 0, ...)` is accepted). (c) Saved
  `instructions = u64::MAX` with top-level `while true do end`:
  load never returns. (d) Saved `inputs = usize::MAX` with huge
  memory: first tick's pin-passing loop (`script.rs:218-227`,
  outside the Lua hook) grows RAM until OOM instead of halting.
- **Severity/confidence:** high for corrupt/untrusted saves;
  CONFIRMED paths. Self-generated saves are unaffected.
- **Failing-first tests:** craft saves (in-crate `Writer`) for
  duplicate reference, orphan entry, lone zero-output script,
  huge-instructions loop, huge-inputs+huge-memory — expect
  `from_bytes` `Err`, defined non-panicking zero-output behaviour,
  and clamped limits. Today: `Ok` then panic/hang/OOM.
- **Impact:** save-loading is the safety boundary; fixes are
  load-time validation only, no format change needed (reject, don't
  migrate). Perf: removes unbounded load/tick work.

### M5. `persist::read` recursion is unbounded and runs before any memory limit

- **Player sees:** a crafted/corrupt script-`memory` blob crashes
  the whole process with a stack overflow instead of a decode
  error.
- **Root cause:** writing caps depth at 32 (`persist.rs:9-10`,
  filter `:43-45`) but reading has no depth parameter:
  `read_table`/`read_value` recurse on tag 5 (`persist.rs:82-107`,
  verified signatures at `:82,:94`). `Script::start` restores
  memory (`script.rs:153`) before installing the memory limit
  (`script.rs:170`).
- **Scenario:** memory bytes encoding table(count=1) → key `true` →
  table(count=1) → … ~100,000 deep inside a few hundred KiB
  (each level costs a few bytes, subject to the per-table
  `count(2)` guard). `from_bytes` → `Script::loaded` →
  `persist::read` recurses ~100k frames → abort. Expected:
  `Err` from `from_bytes` (depth > 32 cannot come from a writer
  that caps at 32, so rejecting is format-safe).
- **Severity/confidence:** high for corrupt/untrusted saves;
  CONFIRMED by inspection. Compounded by M4's construct-before-
  validate ordering.
- **Failing-first test:** generate nested-table memory bytes at
  depths 32 / 100 / 10,000; assert load returns `Err`/halted
  script without crashing. Depth 10,000 currently aborts.
- **Impact:** load-time only; no format change. Perf negligible.

### M6. PID integral is permanently poisoned by one non-finite tick; invalid bounds panic in `clamp`

- **Player sees:** a PID-controlled pump/motor stays stuck forever
  after one transient NaN sensor reading, even when the sensor
  recovers — silently (through `Controls::apply` the NaN setting
  is ignored, freezing the plant at its previous setting). A PID
  with inverted/NaN bounds panics the tick instead.
- **Root cause:** `block.rs:247-265` (verified): `out =
  unclamped.clamp(min, max)` at `:256` panics when `min > max` or a
  bound is NaN (Rust `f64::clamp` contract). Save decoding accepts
  any bit pattern via `r.f64()` (`save.rs:87-112`), bypassing the
  finite-only decode used elsewhere. When output is NaN,
  `saturated` is false (NaN equals neither bound, `:258-259`), so
  `:261` integrates `ki * error * dt`; a NaN error makes
  `state.time` NaN forever — there is no reset/repair API.
  Derivative side note: even with `kd = 0`, a measurement jump to
  ∞ makes `rate = ∞` and `-kd * rate` NaN for that tick (output
  NaN, integral not necessarily poisoned).
- **Scenario:** setpoint 3, measurement finite → one tick NaN
  (e.g. from a `Div` 0/0 gate or a Lua output) → integral NaN →
  every later output NaN, including after measurement returns to
  0. Panic case: saved PID `min = 5, max = −5` (or NaN bound):
  `from_bytes` is `Ok`, first tick panics at `block.rs:256`.
- **Severity/confidence:** medium for legitimate NaN sensors
  (stuck controller), high subcase for crafted-save panic.
  CONFIRMED.
- **Failing-first tests:** sensor→PID→actuator: finite, NaN, finite
  measurement ticks; assert output recovers finite (today stays
  NaN). Second: PID `min > max` via save bytes; assert load/tick
  error, today panic.
- **Impact:** fix = validate bounds at load/construction, and
  treat non-finite error/output as "hold integral, emit clamped
  finite or last-good" per documented policy. No save-format
  change (reject invalid bounds). Perf negligible.

### M7. `table.sort` pivot randomization uses wall/CPU clock — nondeterminism in player scripts

- **Player sees:** the same script and inputs sort equal-key
  records in a different order from run to run (or machine to
  machine), breaking LAWS 10 bit-for-bit replay despite the
  crate's fixed string-hash seed and ported `^`.
- **Root cause:** vendored `l_randomizePivot` reads `clock()` and
  `time(NULL)` (`vendor/lua-src/lua-5.4.9/ltablib.c:250-266`,
  verified), invoked on imbalanced partitions (`:402`) for
  intervals ≥ 100 (`RANLIMIT`); `table` is enabled wholesale
  (`script.rs:95`, verified). The crate fixed the hash seed
  (`luaconf.h:803`) and `^` (`lcreeer.c`) but missed this.
- **Scenario:** sort 1000 records with identical keys and distinct
  ids, comparator on key only. Partitions are maximally imbalanced,
  triggering time-based pivots; the result is still sorted by key,
  but the permutation of equal-key records differs between runs
  seconds apart. A checksum over ids differs while every run looks
  correct. Also gives scripts an indirect wall-clock oracle.
- **Severity/confidence:** medium; CONFIRMED mechanism. No shipped
  caller script uses `table.sort` (latent for player scripts).
- **Failing-first test:** run the all-equal-key sort repeatedly,
  including across a one-second boundary; assert identical id
  order/hash every time. Today varies.
- **Impact:** fix in the vendored lib (fixed-seed pivot like the
  hash seed). No save change (but any save whose behaviour depended
  on sort order is already nondeterministic). Perf: none.

---

## MINOR

### m1. Sleeping electric island replays the previous dt's energy when dt changes

- **Player sees:** after a circuit settles and falls asleep,
  stepping it with a different dt books the *old* step's joules
  again — energy throughput at the wrong rate, ledger still
  "closing" so nothing alarms.
- **Root cause:** `step.rs:84-87` skips `solve()` for asleep
  islands; `step.rs:92-103` replays `island.flows` (joules computed
  for the previous dt by `finish()`) verbatim. Nothing compares dt
  to the island's last `h` (`solve.rs:73`); wake happens only via
  setters (`circuit.rs:276-302`), settle threshold `solve.rs:36-37`.
  (Cross-ref: `creeer_network::Sleep` itself carries no dt/input
  fingerprint — `sleep.rs:9-35` — so wake-on-change is entirely
  caller discipline; this is the concrete instance.)
- **Scenario:** 12 V + 6 Ω (24 W): 40 steps of 1/60 s → asleep
  (existing test `tests.rs:233-245` asserts this). Per-step
  supplied = 0.4 J. Now `step(1.0)`: `solved == 0`, supplied grows
  0.4 J instead of 24 J. Stepping *down* to 1 ms over-books 60×.
- **Severity/confidence:** medium-low; mechanism CONFIRMED via the
  public API. Latent in shipped callers — every one uses a single
  fixed dt per circuit.
- **Failing-first test:** `a_sleeping_circuit_steps_correctly_when_dt_changes`
  — after the 40×1/60 steps, `step(1.0)`; assert `solved == 1` and
  Δsupplied ≈ 24 J ± 1e-9 (today 0 and 0.4 J).
- **Impact:** fix = wake islands whose stored h ≠ dt at step entry,
  O(islands). No save impact (islands rebuilt on reconstruction).

### m2. Logic save/load silently drops Lua graph identity (aliasing, cycles, functions, metatables)

- **Player sees:** a script that works before save/load misbehaves
  after it — `memory.b` no longer aliases `memory.a`, stored
  functions vanish (later call halts), `__index` defaults stop
  applying — with no error at load.
- **Root cause:** `persist::write` (`persist.rs:23-45`) keeps only
  bool/int/number/string keys and scalar/string/table values,
  drops table values at depth ≥ 31, and unfolds the graph as a
  tree: no identity preservation, no metatables. Non-table
  `memory` writes as empty (`persist.rs:13-21`).
- **Scenario:** `memory.a = {}; memory.b = memory.a; memory.a.x = 1`
  — before save `memory.b.x == 1`; after load `a` and `b` are
  distinct tables, `b.x` nil. Cycle `memory.self = memory` loads
  as a ~32-deep finite copy. Depth cutoff silently omits entries
  while scalar siblings survive.
- **Severity/confidence:** medium; CONFIRMED. Partly documented
  ("data only, 32 deep", ADR-0015), but aliasing/cycle identity and
  metatable loss are silent semantic changes beyond a depth cap.
  Shipped PI scripts (flat numeric memory) unaffected.
- **Failing-first test:** script creates aliased tables, a cycle, a
  function entry, a metatable default; tick, save/load, tick;
  assert reads match the uninterrupted run. Today diverges.
- **Impact:** any fix preserving identity is a save-format change
  (needs migration/version thought). Perf: identity table at write
  time only.

### m3. Public wiring APIs do not validate ids/pins: panic or silent wrong-output alias

- **Player sees:** (future wiring editor) a crash at tick time, or a
  gate silently wired to a *different block's* output than the one
  shown.
- **Root cause:** `BlockId(pub usize)` freely constructible
  (`network.rs:10`); `wire` (`network.rs:79-87`) indexes
  `blocks[to.0]` and resizes inputs with no validation of `from`,
  its output index, or `input` bound (`usize::MAX` overflows
  `input + 1`; a merely huge input allocates a huge Vec);
  `value` (`network.rs:99-101`) computes `first + k` with no
  per-block output check. `replace_script` panics on a non-script
  block (`network.rs:118`, documented); `set_sensor` accepts any
  id/kind. Compile trusts stored pins (`run.rs:108,177`).
- **Scenario:** blocks [sensorA (1 out), sensorB, gate]:
  `wire((sensorA, 1), gate, 0)` resolves to sensorB's output —
  silent wrong wire. `wire((BlockId(999), 0), …)` then tick →
  panic in compile. `value((sensorA, 1))` returns sensorB's value.
- **Severity/confidence:** medium latent; CONFIRMED paths. All
  current callers wire output 0 of single-output blocks or script
  outputs within pins (sim powerhouse build, client panel, tools
  bench), and the panel checks `script()` before
  `replace_script`. Note there is also no block-removal/unwire API
  at all — a future editor must rebuild whole networks (stale-id
  risk, see S5).
- **Failing-first test:** wire output 1 from a single-output sensor
  in a ≥3-block network → expect wire-time error (today silent
  alias); wire from `BlockId(999)` → expect error (today tick
  panic).
- **Impact:** API hardening only (validate at wire/value/set_sensor,
  or return `Result`). No save/protocol change. Perf: O(1) checks.

### m4. Logic non-finite semantics are inconsistent and silent across gates

- **Player sees:** Inf/NaN values appear, vanish, or freeze
  downstream depending on the gate — e.g. an unwired `Min` reads
  +∞ and drives an actuator fully open through `Controls::apply`
  (which clamps ±∞ to bounds but ignores NaN); a `Max(NaN, 5)`
  quietly behaves as if the NaN input were absent, masking a
  broken sensor.
- **Root cause:** `block.rs:137-149`, `signal.rs:20-34` (traced):
  `Div` by zero yields ±∞/NaN by design (`block.rs:66-67`);
  `Min`/`Max` use `f64::min/max` folds so a NaN operand is silently
  discarded; empty-input identities leak (unwired `Min` = +∞,
  `Max` = −∞, `Div` = NaN, `Mul` = 1); `Compare` with NaN: all
  order/equality false, `NotEqual` true (`block.rs:124-135`);
  `Signal::truth` treats NaN as false, ±∞ as true; Schmitt holds
  previous output on NaN (`block.rs:211-219`); DFF can capture and
  hold NaN (`block.rs:194-201`).
- **Severity/confidence:** low-medium; CONFIRMED semantics. The
  finding is the silent discard/empty-identity behaviour, not
  division by zero itself (documented IEEE behaviour).
- **Failing-first test:** table-drive `Min`/`Max`/`Div`/`Compare`/
  Schmitt with {NaN, ±∞, −0.0} and zero inputs; assert one
  documented policy.
- **Impact:** policy/documentation fix; downstream, decide whether
  unwired-input identity values should exist at all. Perf none.

### m5. Combinational cycles are silently cut at the lowest block; odd rings toggle every tick

- **Player sees:** a `Not` wired to itself buzzes its actuator at
  tick rate (60 Hz full/reverse chatter) instead of settling or
  reporting an invalid loop; no API reports that a cycle exists or
  which edge was delayed.
- **Root cause:** `plan()` (`order.rs:42-77`) breaks cycles by
  running the lowest-numbered remaining block first; backward
  edges are marked delayed and read the previous tick's snapshot
  (`run.rs:266-267`). This is documented intended semantics
  (ADR-0015, asserted `tests.rs:139-162`): every block evaluates
  exactly once per tick — no fixed-point iteration, no in-tick
  infinite loop. Verified sound as an evaluation scheme.
- **Scenario:** `Not` self-wired, initial false: true, false, true…
  forever. A 3-`Not` ring likewise inverts once per tick.
- **Severity/confidence:** low; CONFIRMED behaviour, spec-intended.
  The gap is diagnosability only.
- **Failing-first test:** for a future diagnostics API: assert
  cycle/delayed-edge reporting. None exists today.
- **Impact:** UX/physical plausibility (tick-rate actuator chatter
  in a plant). Perf: none (single pass).

### m6. Script-run edge semantics silently freeze, detach, or over-retain

- **Player sees:** a script still "running" while its actuator is
  frozen at a stale value; log memory growing outside the Lua
  memory limit.
- **Root cause:** (a) Non-number/bool outputs silently ignored:
  `Script::run` maps only Boolean/Integer/Number (`script.rs:207-215`);
  `None` = keep previous output (`run.rs:315-321`). A script that
  starts setting `output[1] = "off"` freezes the actuator with
  status still "running". (b) Rust holds input/output table handles
  (`script.rs:54-55`) while Lua sees globals set once at start
  (`script.rs:151-152`); reassigning global `input`/`output`/
  `memory` silently detaches Rust from Lua. (c) `charge()`
  (`script.rs:189-192`) resets the counter but never clears
  `stopped` (safety only via the halted gate at `:198`); a loaded
  halted script re-executes its top level once during
  `Script::loaded` before being marked halted again. (d) Budget
  granularity: with STRIDE=100, a budget below 100 instructions —
  including `instructions = 0` — can complete without the hook
  firing; zero does not mean zero. (e) Log: ≤64 lines but each line
  unbounded by Rust accounting (`sandbox.rs:99-107`) — a ~200 KB
  line × 64 ≈ 12 MB retained, cloned whole by `Script::log()` on
  each panel status call.
- **Severity/confidence:** low individually; CONFIRMED for
  output/global/log behaviour.
- **Failing-first tests:** string output on tick 2 after numeric
  tick 1 → assert defined error/default; 200 KB log lines × 64 →
  assert retained-bytes cap; `Limits{instructions: 0}` short work →
  assert it cannot set outputs.
- **Impact:** fault visibility + unaccounted host memory per script
  (outside Lua limit and save state). Perf: log clone cost on
  panel status path only.

### m7. No global tick budget in logic: per-script budgets do not bound a tick

- **Player sees:** nothing today (scenes use one script); at scale,
  every script individually within budget while one network tick
  takes far longer than 5 ms.
- **Root cause:** `Limits` is per-script (`script.rs:24-37`, default
  10,000 instructions); `Network::add`/`add_script` impose no caps
  (`network.rs:47-76`); `Network::tick` (`run.rs:242-249`) has no
  global instruction accounting. Parallelism divides wall time by
  cores but total CPU is unbounded as machine count grows; a chain
  of scripts inside one part still runs level-by-level sequentially.
  The bench envelope is 100 scripts × 1200 instructions
  (`logic_bench.rs:70-73`).
- **Scenario:** 1000 chained scripts each using just under 10,000
  VM instructions ≈ 10M instructions in one tick (hook overhead
  every 100), all "within budget".
- **Severity/confidence:** medium architectural; CONFIRMED absence
  of any global cap. Current scenes: one script.
- **Failing-first test:** N chained near-budget scripts; assert a
  global ceiling on tick work. No ceiling exists to assert.
- **Impact:** LAWS 11 cannot be enforced by `creeer_logic` as
  shipped; callers must invent population limits (none inspected
  do). Fix is an accounting/budget design, not a line fix.

### m8. Electric/register constants still in code (LAWS 2 residuals)

- **Player sees:** nothing wrong numerically today; a data pack
  still cannot state an electrolyzer, an induction motor, or switch
  contact resistance — the made-up-device test of LAWS 2 cannot be
  written for those kinds.
- **Root cause/inventory:** `Electrolyzer::ALKALINE_CELL` hard-coded
  parameters (`cell.rs:31-38`, used by the live powerhouse path);
  `InductionMotor::KW7_5` hard-coded (`induction.rs:24-33`,
  benches/tests only today); `CONTACT = 1e-3 Ω` for every
  switch/fuse/breaker (`component.rs:75`, used `mna.rs:197`) with
  no data field; battery reconnect hysteresis `+0.05 V`
  (`finish.rs:178`) not in `Battery` data (cutoff is data,
  hysteresis is not); electrolyzer fallback reversible voltage
  1.229 V/cell (`circuit.rs:122`, "until told otherwise" —
  shipped caller always sets EMF via `electrochem.rs:61-64`, so
  latent). Caller-side: powerhouse `GENERATOR`/`BLOCKING`
  constants (`powerhouse/build.rs:32-47`, outside this crate).
  By contrast `device_table` itself is clean: no defaults or
  fallbacks, missing/unknown field = load error
  (`device_table.rs:27-28`), shipped rows bit-pinned
  (`device_table_tests.rs:13-78`).
- **Severity/confidence:** low (compliance/extensibility);
  confidence high.
- **Failing-first test:** `an_invented_electrolyzer_and_induction_motor_row_load`
  — add `electrolyzers:`/`induction_motors:` table sections; assert
  an invented row parses and steps (today: unknown-field error).
- **Impact:** startup-parse only (ADR-0072 pattern); no tick cost,
  no save/protocol change.

### m9. Rates/network finite-input validation is absent: inf hangs the matrix exponential, NaN poisons books silently

- **Player sees:** (latent) a process with an infinite rate hangs
  the rates advance forever; a NaN rate silently NaN-poisons stock
  amounts and books.
- **Root cause:** public constructors validate nothing
  (`Stock::new` `lib.rs:58-65`, `Flow::constant` `:86-92`,
  `Process::constant` `:114-120` — no finiteness, no `low ≤ high`,
  no amount-in-bounds). In `expm.rs:71-79`, `norm = inf` makes the
  scaling loop `while scaled_norm > 0.5` halve inf forever —
  non-termination. NaN norm slips past the loop (`NaN > 0.5` is
  false) and propagates. In the trapezoid path (`segment.rs`),
  a NaN rate makes the CHANGE measure NaN; the halving loop is
  bounded (40) but then books NaN amounts into stocks and
  `creeer_network::Sum` books (`ledger.rs:14-27` — a NaN/inf add
  permanently poisons the compensated sum; there is no guard).
- **Scenario:** `Process::constant` with rate `f64::INFINITY` on a
  2-state network → `advance` never returns (exact path,
  `expm.rs:75-79`). Rate `NaN` → amounts/books NaN, `imbalance`
  NaN, no error anywhere. Expected: rejection at construction or
  `advance` entry.
- **Severity/confidence:** minor latent; mechanism confidence high
  (traced), reachability low — the sim abstraction probe
  (`creeer_sim/src/abstraction/probe.rs`) builds rates from finite
  full-sim measurements; no shipped path feeds inf/NaN today.
- **Failing-first tests:** `infinite_rate_is_refused` (2-state
  network, inf flow → currently hangs; assert error/skip);
  `nan_rate_does_not_poison_books` (assert amounts stay finite or
  construction errors).
- **Impact:** validation at `add_process`/`add_stock` (finite rates,
  slopes, bounds; `low ≤ high`; amount within bounds or documented
  clamp). No format change. Perf: O(flows) once per edit.

### m10. `Schedule::due` panics on `every = 0`; public fields, no constructor

- **Player sees:** nothing today; a caller constructing
  `Schedule { every: 0, phase: 0 }` panics on the next `due()` call
  (modulo by zero, `exchange.rs:48-50`). `step()` (`:53-57`)
  silently returns 0 step size instead — inconsistent.
- **Severity/confidence:** minor latent; CONFIRMED by inspection.
  No shipped caller sets `every: 0` (grep found no `creeer_network`
  `Schedule` construction with 0 in sim/thermal/fluids/mech —
  callers use `EVERY_TICK` or positive periods).
- **Failing-first test:** `Schedule{every:0}.due(0)` → assert
  documented behaviour (panic-free `debug_assert` + defined
  fallback, or a validating constructor).
- **Impact:** API hardening. No save/protocol/perf impact.

### Perf summary (5 ms worst-tick budget)

- Electric converged steps are fine (ADR-0011 measures the 10k-node
  factory at 0.47 ms for a 1-iteration step). Non-convergence is
  bounded-but-over-budget: 60 iterations × (restamp + LU + possible
  refactorisation) per island per tick, every tick, forever while
  the trigger persists (M1/M2) — projected ≈ 28 ms at factory size.
  Grid analogue: 100 fixed-point iterations, each allocating a
  fresh rhs (`grid_step.rs:46`) and scanning all branches twice.
  Both iteration counts are capped, so this is a large constant
  multiplier, not unbounded growth — fixing M1–M3 removes it.
- Logic: unbounded via B2 (C calls) and m7 (no global budget).
  Pure-Lua runaways *are* bounded by the hook (see Sound).
- Rates: segments per `advance` call are unbounded (one per event;
  no segment budget in `network.rs:167-183`) — an event-dense legit
  network pays O(segments × (throttle solve + expm)) in one call.
  Throttle solve is O(pinned × entries) per round × ≤200 rounds
  (`throttle.rs:110-134`) with sequential scans. Suspected livelock
  risk noted in S3.
- Network: `Islands::new` is near-linear (union-find, `islands.rs:28-58`);
  `Exchange`/`Ledger` O(1). No superlinear issue found.

---

## Checked and found sound

**Electric.** MNA stamps and signs (`mna.rs:205-288`): divider, RC
exponential (½CV² split), fast-transient settling without ringing,
RLC resonance/Q, wire R(T) — test-verified to tight tolerances,
including self-heating wire against bisection of I²R(T).
Series->0 nonlinear devices: pnjlim limiting (`devices.rs:39-56`,
`cell.rs:61-71`, solar synthetic-diode limiter `solve.rs:341-349`)
plus the exact-current convergence criterion (`solve.rs:229,
371-376`) converge robustly for all shipped parameters — diode vs
independent bisection to 1e-9, LED operating point, KC200GT I–V vs
datasheet 1–2 %, electrolyzer polarisation and fuel-cell reversal,
mixed-circuit power balance < 1e-9 over 600 steps with switching.
KiBaM *within* range: weighted total charge conserved by
construction, head decay is the exact constant-current solution.
BDF2 bookkeeping: boundary charge term documented (`solve.rs:13-17`),
tested to ~1e-16 J scale, never accumulates; GMIN leakage (1 TΩ)
booked on DC and AC paths. Undervoltage disconnect, fuse I²t and
breaker trips match closed forms; `drifting()` (`finish.rs:209-217`)
correctly prevents sleep for a closed, carrying battery/fuse/
breaker. Grid converged cases: resonance Q to 1e-6, transformer
ratio/losses vs hand equivalent circuit, induction torque vs IEEE
Thevenin form to 1e-12, feasible constant-power root to 1e-10, full
power balance < 1e-9. Determinism: no `HashMap` in the crate;
island numbering order-fixed by lowest node
(`creeer_network/islands.rs:23-25`); parallel RHS records summed
back in component order (`solve.rs:315-319`); flow totals
chunk-summed in fixed 1024-chunks then merged in order
(`step.rs:158-171`); a 1-thread vs multi-thread bit-equality test
exists (`tests.rs:203-229`); trig/exp via `creeer_math::det`.
ADR-0072 loader: `deny_unknown_fields` everywhere, every field
required (missing = error, never a code default), finiteness
enforced (`device_table.rs:87-95`), duplicate names rejected,
OCV through `Curve::new`, shipped file compiled in via
`include_str!` with a bit-exact pinning test; no per-tick parsing.
Empty `Circuit`/`Grid` step cleanly; open-switch nodes defined by
GMIN; battery RC zero-limit cases (r1 = 0 or c1 = 0 singly) degrade
correctly. No `unsafe`, no wall-clock/RNG.

**Logic.** Gate evaluation terminates: `order.rs` is a single-pass
topological evaluation, every block runs once per tick, waiting
counts balance for duplicate edges, self-loops excluded from
waiting but marked delayed — no fixed-point iteration can fail to
converge in-tick (m5 is the intended cycle semantics). Delayed-edge
snapshot consistency: `before` cloned at tick start when any
delayed edge exists (`run.rs:266-267`). Parallel determinism
(Rust side): parts are wire-disjoint, same-level scripts have no
non-delayed dependency on each other, results collected per part
(`run.rs:302-322`); no `HashMap`/`HashSet`, system time, or
thread-scheduling input in non-test code. Float summation order is
pin-index order over a stable Vec (`block.rs:137-140`). Pure-Lua
runaways — including via `pcall`/`xpcall`/`coroutine.resume` — are
re-raised by the prelude `again()` wrapper (`sandbox.rs:74-84`);
Lua-created coroutines inherit the hook (vendored `lstate.c`
copies hook fields). Fixed string-hash seed and ported `^` verified
in the vendor tree. `math.random` is xoshiro256** seeded only from
explicit seed/saved state (`sandbox.rs:141-163,204-226`); no-arg
`randomseed()` is a no-op. Compile/decompile state transfer is
correct for valid networks (values, latch/timer/PID/script state
round-trip; rewiring preserves state). Budget counter cannot wrap
(saturating start, stride adds). Save count guards bound counts by
remaining bytes (`Reader::count`) — the M4/M5 holes are semantic,
not allocation-amplification. Persist write side: depth capped,
entry filter makes the `unreachable!` at `persist.rs:66` sound,
non-finite numbers preserved bit-for-bit. Sandbox basics: io/os/
debug/package/require/load/collectgarbage/string.dump/next absent
or nilled; text-mode chunks only. LAWS 2: no material constants in
the crate — delays, thresholds, PID gains/bounds, constants are all
`Kind` data; only safety parameters (Limits defaults, STRIDE, DEPTH,
log lines) are code-level, legitimately.

**Network.** `Islands::new` (`islands.rs:28-58`): lower-root-wins
union-find gives order-independent results; members ascending by
construction; islands numbered by lowest node — deterministic under
any edge listing. Documented panic on edges to nonexistent nodes.
`Exchange::take` (`exchange.rs:21-25`) resets the compensated sum —
nothing lost or made between step rates. `Ledger::imbalance`
(`ledger.rs:92-99`) sums in a fixed compensated order;
`relative_imbalance` guards zero scale via `MIN_POSITIVE`.
`Sleep::after_step` (`sleep.rs:17-25`): NaN change compares false
against the threshold → resets the still-counter (wakes) — the safe
direction. No `HashMap`, no clock, no RNG in the crate.

**Rates.** Books are exact by construction in the exact path: each
flow's amount computed once per segment and applied to stock +
inflow/outflow `Sum`s (`exact.rs:296-304`); the trapezoid path
likewise (`segment.rs:241-250`) — conservation vs the *applied*
amounts holds whatever the integration error (errors show up as
wrong amounts, never as book imbalance). Event endings for steady
stocks are closed-form (`exact.rs:178-211`); the one-state path is
handled exactly with turning-point bracketing (`scalar.rs:29-102`);
scalar φ-functions are accurate near 0 via series (`expm.rs:154-168`)
and cross-checked against the matrix exponential in tests.
`set_amount` (`network.rs:105-113`) books external changes as
inflow/outflow — documented and consistent. `advance` stops at
`Stale` (`network.rs:174-179`) — a machine outside its trusted box
never silently extrapolates. Thread-local throttle buffers
(`throttle.rs:73-75`) cannot affect results. Deterministic:
sorted state lists, no HashMap, no clock; `advance_all` collects
rayon results in index order (`lib.rs:124-126`).

## Suspected, unverified (not findings)

- **S1. Tripped battery never reconnects after rest (electric).**
  Mechanism traced: reconnect test `finish.rs:178` requires
  external terminal voltage > OCV + 0.05 V, but with the branch
  open its terminal sits near 0 V via GMIN/load, so it can never
  self-reconnect; compounding, `drifting()` is false for an open
  battery, so the island sleeps and `wells()` stops being called —
  internal recovery freezes near the trip state. Scenario: discharge
  `li_ion_18650` at 3.2 A to trip, remove load, rest — a closed
  battery would recover available → total, but `closed()` stays
  false and a reconnected load draws 0 A forever (until externally
  charged above OCV + 0.05). Whether charger-only reconnection is
  intended is undocumented (`devices.rs:82-83` specifies only
  disconnect), and ADR-0011's "a rested battery recovers" suggests
  otherwise. Would-be test: `a_tripped_battery_recovers_at_rest`.
  Left suspected because bug-vs-design cannot be settled from code
  alone.
- **S2. Twelve-cell powerhouse stack ohmic resistance not scaled by
  cell count (electric caller).** Arithmetic confirmed: `cell.rs:23-24`
  documents `ohmic` as the *stack total*, but the only shipped stack
  construction (`powerhouse/build.rs:208-211`) does
  `Electrolyzer { cells: 12.0, ..ALKALINE_CELL }` — scaling only the
  count of a single-cell preset (per-cell ohmic 0.2e-4/0.03 =
  6.67e-4 Ω, `cell.rs:31-38`). At 90 A / 353.15 K, twelve series cells
  should read 22.814 V; as built, 22.154 V (0.66 V low; ~144 W ohmic
  heat missing at 140 A, booked instead as reaction work — totals
  still close). Which side owns the scaling is ambiguous in the
  docs, so this needs a semantics decision, not just a fix.
  Would-be test: `twelve_cell_stack_polarisation_is_twelve_single_cells`.
- **S3. Rates `advance` has no progress guard or segment budget.**
  `network.rs:167-183` loops `while self.time < until` with no
  minimum-progress check and no segment cap. A segment returning
  h = 0 repeatedly would livelock: candidate shape is a `Release`
  ending at t = 0 (`exact.rs:311-326` maps Release → no event;
  `falsi` returns its right bracket `b`, `exact.rs:375`, which is
  > 0 in the traced paths, so a concrete zero-progress cycle could
  not be constructed by inspection). Separately, an event-dense
  legitimate network legitimately produces many segments per call
  (perf, see Perf summary). Suspected only; a fix branch should
  fuzz `advance` with bound-oscillating stocks before claiming it.
- **S4. Rates throttle fixed point can exit unconverged after 200
  rounds.** `throttle.rs:110-134`: the loop breaks on convergence
  or after `ROUNDS = 200`; on exhaustion the last φ is used with
  no signal. The comment claims each round settles ≥1 stock in a
  chain, i.e. >200-deep dependency chains among pinned stocks
  would exit early with a φ that may push a stock past its bound
  (books still exact — amounts are applied from the rates actually
  used — but the bound is violated until the next segment's event).
  Trigger construction (a 201-deep held chain) was not verified by
  execution. Would-be test: chain of 250 held stocks; assert every
  pinned stock's net at the returned φ keeps it at its bound.
- **S5. Powerhouse fast-restore keeps old `BlockId`s (logic caller).**
  `Powerhouse::set_fast` replaces `controls.logic` wholesale
  (`creeer_sim/src/powerhouse/machine.rs:136-138`) but never
  rebuilds `Controls.sensors`/`actuators` or `Powerhouse.setpoint`,
  which hold `BlockId`s from the originally built network. Today
  fast bytes come from that same network, so indices align; a
  topology/order change would silently feed readings into whatever
  block now has that index (compounded by m3's missing validation).
  Also, when `from_bytes` fails, old logic is kept while shaft
  speeds/valve opening from the new bytes are restored —
  mixed-epoch state with no signal (the mixed-epoch branch itself
  is CONFIRMED by inspection; the permuted-topology trigger is
  latent/future). Would-be test in sim: restore bytes from a
  permuted-but-valid logic network; assert the valve is driven by
  the intended actuator; corrupt only logic bytes; assert
  all-or-nothing restore.
- **S6. Logic compat math functions still use platform C libm.**
  The vendor build defines `LUA_COMPAT_5_3`, enabling compat
  `math.pow/sinh/cosh/tanh/log10` calling C libm
  (`vendor/lua-src/lua-5.4.9/lmathlib.c:674-708`);
  `sandbox.rs:116-140` overrides only
  sin/cos/tan/asin/acos/exp/atan/log/random. On one platform this
  is deterministic; cross-platform / vs `x^y` bit-equality is
  libm-dependent and was not executed here. Would-be test: extend
  `powers_and_maths_are_the_games_own` to the compat names over
  thousands of inputs comparing `to_bits()` against `libm`.
- **S7. Logic persist order / halted-message addresses may be
  run-dependent.** Persist writes entries in Lua `pairs` order and
  reinserts in that order (`persist.rs:24-33,86-90`); original
  table layout/rehash history is not serialized, so
  save→load→save byte-idempotence for large/colliding tables is
  not guaranteed. Stop reasons come from mlua's error string
  (`script.rs:203-205`, saved verbatim `save.rs:151`); if mlua
  stringifies a non-string error object via Lua's default
  `table: 0x…` formatting, saved halted strings contain
  process-specific addresses (the sandbox `tostring` wrapper does
  not govern mlua's internal conversion). Both need execution
  against Lua/mlua internals to confirm frequency; simulation
  behaviour is unaffected in the halted case, but `pairs`-iterating
  scripts over `memory` could observe different orders after load.
  Would-be property test: generated key sets → save/load/save byte
  equality; `error({})` halt in two processes → no `0x` pattern.

---

## Scope covered / not covered

Covered: every non-test source file in the four crates read in
full (`creeer_electric` 14 files incl. `device_table.rs` from
ADR-0072/mat-electric-presets T18, `creeer_logic` 10 files incl.
vendored Lua call sites its guarantees depend on,
`creeer_network` 5 files, `creeer_rates` 9 files); test files
skimmed for coverage claims; direct callers traced for
reachability (`creeer_sim` drive/electrochem/powerhouse/
abstraction/controls, `creeer_client` circuit/control benches,
`creeer_tools` electric/logic benches, `creeer_thermal`/
`creeer_fluids`/`creeer_mech` as `creeer_network` consumers,
`creeer_server` only far enough to confirm it has no direct
`creeer_logic` use). Shipped data read: `data/electric/devices.ron`.

Not covered: `creeer_chem`, `creeer_fluids`, `creeer_thermal`,
`creeer_mech`, `creeer_orbit`, `creeer_materials` internals (named
as callers only); `creeer_net` replication/interp (the old
`network.md` hunt's subject — see reconciliation); client rendering
of electric/logic state; save/net codecs in `creeer_math` except
where logic/rates reach them (`Reader::count`, `r.f64()`); the
vendored Lua VM beyond the budget/sort/compat call sites cited.
No tests were written and no reproducers were run for this audit:
quantitative traces are analytic evaluations of the exact code
paths (scalar Newton/fixed-point/KiBaM recurrences), which is why
nothing above relies on measured timings. Existing test suites
were run (see Verification) to confirm the base is green in scope.

## Reconciliation with prior audits

| Prior finding | Where | Verdict on this base (42f80b47) |
|---|---|---|
| #3 Battery overcharge unbounded (`finish.rs` wells never clamp; protection only undervoltage; `devices.rs` clamps only the accounting view) | `docs/audits/bug-hunt/chem-fluids-electric.md` §3 | **STILL PRESENT, unchanged** — now B1. Same lines verified: `finish.rs:59-71`, `finish.rs:163-181`, `devices.rs:88-96`. One sharpening vs the old hunt: weighted charge is conserved by the well ODE itself; the free energy is relative to the clamped accounted store, and discharge additionally books negative heat. |
| #8 Series-less diode diverges/panics/books astronomic current (`solve.rs` skips limiter for `series ≤ 0`, raw exp, singular `expect`, unconverged finished anyway) | same, §8 | **STILL PRESENT** — now M1 (+M2). The old hunt rated it UNREACHABLE (no shipped series-less diode). That reachability verdict still holds for shipped data, but the new ADR-0072 table (`device_table.rs:104`) explicitly admits `series = 0`, widening the lawful trigger surface to any invented pack row. Numbers re-traced: 48 V panic via exp overflow → NaN companion → singular LU; 5 V books ≈1.7e11 J after the 60-iteration cap. |
| Electric "checked and found sound" (MNA stamps, KiBaM within range, DC machine shaft coupling, grid Y-bus/motor impedance, deterministic island numbering/parallel reductions) | same, closing section | **STANDS** for converged/in-range operation — re-verified in Sound above. The B3/M2 qualification (unconverged iterates still booked) is new in the sense that the old hunt only noted it as M1/#8's amplifier; on Grid it is independently reachable today via B3's beyond-transfer-limit load. |
| #1 reactor phantom energy, #2 gas demand booking, #4 thermal sleep fingerprint, #5 orbit push impulse, #6 fluids tracer, #7 reactor Jacobian, #9 orbit definition hang, #10 equilibrium λ, #11 20 K vs 20 °C, #12 non-finite material data, #13 formula parsing, #14 radial NaN elements, #15 dry-tank cut | same, §§1,2,4–7,9–15 | **Out of scope** per brief (chem/fluids/orbit/thermal/materials). Not re-verified here; no opinion. Note the *shape* recurs in-scope: #12's non-finite-passes-validation also exists in `creeer_rates` constructors (m9) and logic save decode (M6) — rated independently above. |
| Findings 1–8 (pacer starvation, stale avatar reconcile, unpaced mech replication, oversize snapshots, stale predicted mass, interp future-pose, Vec decode amplification, spawn frame mismatch) | `docs/audits/bug-hunt/network.md` | **OBSOLETE for this audit — different crate.** That hunt covers `crates/creeer_net` (replication/prediction/interp), not `crates/creeer_network` (islands/ledger/exchange/sleep). None of its eight findings maps onto `creeer_network`'s API; the only point of contact is indirect (its #3/#5 touch mech/prediction callers that also consume `creeer_network` ledgers, but the defects are in `creeer_net`/`creeer_server`). `creeer_network` itself is audited fresh above (m1 cross-ref, m10, Sound). |

New since the old hunts (no prior finding): B2, B3, M3, M4, M5, M6,
M7, m1–m10, S1–S7.

## Open questions for the lead

1. **Battery top-end policy (B1):** saturate SOC at 1 with excess →
   gassing/heat and voltage past the OCV curve end, or protection
   disconnect mirroring the undervoltage trip? Affects solar-bench
   trajectories either way; pick before the fix branch writes its
   test (the test's voltage assertions depend on it).
2. **Series-less diodes (M1):** keep the API honest (pnjlim on the
   terminal junction) or forbid `series ≤ 0` at load
   (`device_table.rs:104`)? The table schema currently promises
   `R_s >= 0`; an ideal-diode row is a lawful LAWS-2 invention.
3. **Unconverged-step contract (M2/B3):** hold state and book
   nothing, substep, or book-from-previous-solution? Every
   production caller currently discards `StepReport`/`GridReport`,
   so the contract must be decided crate-side, not caller-side.
4. **Logic C-call budget (B2):** remove/patch `table.move` and the
   pattern matcher, charge by operand size, or move scripts to a
   preemptible execution model? This decides whether player
   microcontrollers can ever satisfy the 5 ms worst-tick gate.
5. **Save-validation strictness (M4/M5/M6):** reject invalid
   saves outright, or clamp limits/pins into range? Rejecting is
   format-safe (a conforming writer never emits them) but changes
   what a corrupted-but-mostly-good save does on load.
6. **Battery dead-latch intent (S1):** is charger-only reconnection
   after an undervoltage trip intended BMS behaviour, or should a
   rested battery reconnect on its own recovered OCV?
7. **Stack ohmic ownership (S2):** is `Electrolyzer.ohmic` per-cell
   or stack-total? `cell.rs` docs say stack-total; the powerhouse
   caller builds it as per-cell. One of them changes.
8. **Logic graph-identity saves (m2):** is preserving aliasing/
   cycles/metatables in script `memory` worth a save-format change,
   or is "data-only tree, documented" the accepted contract
   (ADR-0015)?

## Verification

Existing tests only (no new tests, no reproducers kept):
`cargo test -p creeer_electric --release` — 25 passed, 0 failed
(`target/agent-tmp/test-electric.log`); and
`cargo test -p creeer_logic -p creeer_network -p creeer_rates --release`
— logic 13 passed + 2 ignored, network 5 passed, rates 16 passed,
0 failed (`target/agent-tmp/test-rest.log`). `cargo xtask fast` was
also run once on this base with the finished report present
(`target/agent-tmp/xtask-fast.log`): **all steps passed, EXIT=0**
(file length, banned words, clippy `-D warnings`, release unit
tests across the workspace). Note the brief originally said not to
run `cargo xtask fast` for a docs-only diff; it was run at the
user's explicit later instruction and passed, so the docs-only
diff is gate-clean either way.


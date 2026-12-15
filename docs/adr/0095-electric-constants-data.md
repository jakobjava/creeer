# ADR-0095: Electric constants as pack data; sleeping islands wake on a new dt

- **Status:** Accepted (agent/fix-audit-electric-minors, audit-electric m1 + m8)
- **Context:** `docs/audits/audit-electric.md` §m1 (lines 406–431) and §m8 (lines
  597–625), base `88e5171e` (g3). ADR-0072 moved seven device presets to
  `data/electric/devices.ron`; m8 is its residue, and m1 is a bookkeeping bug in the
  sleeping-island replay that ADR-0072 does not touch. ADR-0011 owns the electric
  equations, ADR-0085 the prior audit fixes; this ADR moves no equation.

## Prior work

- **ADR-0072's pattern, extended:** one RON catalogue, bare SI floats with units in
  the file header, `#[serde(deny_unknown_fields)]`, every field required (missing or
  unknown = load error, never a code default), shipped rows bit-pinned in
  `device_table_tests.rs`, presets parsed once at startup. The electrolyzer,
  induction-motor and battery-reconnect rows follow it exactly.
- **The shipped models themselves** (sources restated per row in the data file and
  in `cell.rs`/`induction.rs`): the alkaline cell's Butler–Volmer parameters chosen
  for 1.9 V at 0.3 A/cm² at 80 °C (NIST/standard alkaline-electrolysis polarisation,
  as ADR-0013 records); the 7.5 kW motor's per-phase equivalent circuit (IEEE's
  form, already the grid's model); water's 1.229 V reversible voltage at 298.15 K
  (ΔG/zF, textbook — and on the shipped powerhouse path the chemistry's own
  `electrochem::prepare` recomputes it every step, so the row value is only the
  pre-chemistry rest state).
- **Sleep discipline:** `creeer_network::Sleep` carries no dt fingerprint
  (`sleep.rs:9-35` in the audit's numbering), so wake-on-dt-change is the electric
  step's own discipline — the same caller-side pattern as the existing
  setter-driven wakes (`wake`/`stir`/`restart` in `step.rs`).

## Root cause

- **m1:** `step.rs` skipped `solve()` for asleep islands and replayed
  `island.flows` — joules computed by `finish()` for the *previous* dt — verbatim.
  Nothing compared the new dt with the island's stored `h`, so after 40 steps of
  1/60 s (12 V, 6 Ω, 24 W, asleep), `step(1.0)` booked 0.4 J instead of 24 J, and
  stepping down to 1 ms would have booked the old 0.4 J again (60× over). The
  ledger still closed, so nothing alarmed.
- **m8:** `Electrolyzer::ALKALINE_CELL` (`cell.rs`), `InductionMotor::KW7_5`
  (`induction.rs`), the switch/fuse/breaker contact `CONTACT = 1e-3 Ω`
  (`component.rs`), the battery reconnect hysteresis `+0.05 V` (`finish.rs`) and
  the electrolyzer's 1.229 V/cell fallback (`circuit.rs`) were code constants: a
  data pack could not state an electrolyzer, an induction motor, or switch contact
  resistance, so LAWS law 2's made-up-device test could not be written for those
  kinds. The powerhouse's `GENERATOR`/`BLOCKING` constants (`powerhouse/build.rs`)
  were the same breach on the caller side.

## Decision

### m1 — wake asleep islands whose stored `h` differs from the new dt

At step entry (`step.rs`), every asleep island whose stored step `h`
(`solve.rs`, exposed as `stored_h()`) differs from the new `dt` is woken and
solves normally. Same-dt asleep replay is byte-identical: the flows replayed are
still the joules of the step they were computed for. Cost is the O(islands)
compare the step loop already implies; no `Sleep` fingerprint change, no
`creeer_network` change.

### m8 — electrolyzers, induction motors, battery reconnect, reversible voltage

- `data/electric/devices.ron` gains `electrolyzers:` and `induction_motors:`
  sections (every field required, refused zeros the stepper divides by, duplicate
  names rejected — the ADR-0072 discipline). `DeviceTable::electrolyzer(name)` and
  `DeviceTable::induction_motor(name)` return the rows like the other kinds.
- `Battery` gains `reconnect` (V above open-circuit voltage at which protection
  reconnects it); `finish.rs` reads the row's value instead of the `+0.05` literal.
  Both shipped battery rows state 0.05.
- `Electrolyzer` gains `reversible` (V per cell, the pre-chemistry rest state);
  `Circuit::electrolyzer` seeds it from the row instead of the 1.229 literal in
  `circuit.rs`, which is deleted. The shipped powerhouse path is unaffected
  numerically: `electrochem::prepare` sets the chemistry's EMF (and temperature)
  before every step, and the shipped row's 1.229 is the old fallback's value.
- The powerhouse build (the one conditional caller) now sources its blocking
  rectifier from the shipped `BLOCKING` diode row and its 12-cell stack from the
  shipped `ALKALINE_CELL` row (cells overridden to 12, as before — the stack-ohmic
  scaling question is audit S2, deliberately not changed here), with identical
  numbers.

### Shipped values (bit-identical, pinned in `device_table_tests`)

| Row | Values carried over |
|---|---|
| `ALKALINE_CELL` electrolyzer | cells 1, area 0.03 m², exchange 1.1e-6 A/m², α 0.5, z 2, ohmic `0.2e-4/0.03` Ω (stated evaluated: 0.0006666666666666668), reversible 1.229 V/cell |
| `KW7_5` induction motor | R₁ 0.6 Ω, X₁ 1.2 Ω, Xₘ 40 Ω, R₂ 0.5 Ω, X₂ 1.2 Ω, 4 poles, J 0.05 kg·m², b 0.01 N·m·s/rad |
| `BLOCKING` diode | I_s 1e-7 A, n 1.2, R_s 2e-3 Ω, light 0 |
| `li_ion_18650`, `lead_acid_12v_100ah` | `reconnect: 0.05` V (the old finish.rs literal, now the row's field) |
| Contact (STOPped, below) | `CONTACT` still 1e-3 Ω in code, pinned bit for bit |

Startup-parse only: no per-tick path reads the catalogue, no save or protocol
change (g3 save 31 / protocol 54 stand). The invented-row test steps an invented
3-cell stack on its own Butler–Volmer curve and an invented induction motor on a
400 V grid to its load balance, with no code change.

## STOPped sub-items (recorded residuals, not done)

Per the brief's whitelist discipline (files outside the slice are STOP+reportped,
not edited), three m8 sub-items are deliberately left, each with its exact
blocker:

| Sub-item | Blocker | State today |
|---|---|---|
| Contact resistance as a `Kind::Switch`/`Fuse`/`Breaker` field | Needs a `contact` field on those variants: the conductance stamp in `mna.rs` (outside the whitelist) must read it, and the `Kind::Switch` literals in `creeer_client` (`circuit_bench.rs`, `drive_bench.rs`) and the `Kind::Breaker` literal in `creeer_tools` (`electric_bench.rs`) must state it — all outside the whitelist | `CONTACT = 1e-3 Ω` stays in `component.rs`, its value pinned; the data file's header records that it is not a row yet |
| Deleting `Electrolyzer::ALKALINE_CELL` / `InductionMotor::KW7_5` code constants | Bench/test callers outside the whitelist still build from them: `KW7_5` in `creeer_client/circuit_bench.rs` and `creeer_tools/electric_bench.rs`, `ALKALINE_CELL` in `creeer_sim/electrochem_tests.rs`. ADR-0072 deleted its presets because it owned those callers; this slice does not | Constants kept, documented, and pinned bit-identical to their pack rows; the shipped powerhouse path reads the rows |
| Powerhouse `GENERATOR` as a `machines:` row | The catalogue refuses J = b = 0 machine rows (audit M3: a standalone rotor divides by J·a₀/h + b); the generator's J = b = 0 is lawful only on its drivetrain shaft. A row would need a shaft-only schema flag — a wider schema than this slice may improvise | `GENERATOR` stays a code constant in `powerhouse/build.rs`, unchanged |

## Measured and rejected

| Option | Verdict | Reason |
|---|---|---|
| Wake asleep islands on any dt change via a `creeer_network::Sleep` fingerprint | Rejected | The brief's prescription and the smaller change: the electric step already iterates its islands at entry; a fingerprint in the shared network crate is a wider contract for one caller |
| Magnetic/code default for the new catalogue sections (`#[serde(default)]`) | Rejected | ADR-0072's discipline is no defaults: a missing section or field is a load error. Existing crate test texts were updated to state the sections |
| Contact resistance as a circuit-wide field with a code default in `Circuit::new` | Rejected | Still a code constant wearing a field; the honest shape is per-kind, and that shape is STOPped above rather than faked |
| Deleting the two code presets in this slice | STOPped (above) | Would break `cargo xtask fast` through the client/tools/sim-test callers this slice may not edit; pinned equality keeps one honest source of truth per number meanwhile |
| `GENERATOR` row by relaxing the J = b = 0 refusal | Rejected | That refusal is audit M3's guard; weakening it for one row trades a crash-safety check for catalogue tidiness. A shaft-only flag is a schema decision for its owner |
| Writing ohmic as the expression `0.2e-4/0.03` in RON | Rejected | RON states evaluated floats (the ADR-0072 precedent for capacities); the evaluated literal round-trips to the same bits and the pin test proves it |

## Consequences

- A sleeping circuit stepped at a new dt books the new step's joules (24 J in 1 s
  at 24 W; 24 mJ in 1 ms), and the old same-dt sleeping behaviour — including its
  byte-identical replay — is unchanged (`a_steady_circuit_sleeps_and_still_dissipates`
  passes as before).
- A pack can now state an electrolyzer stack or an induction motor and step it
  with no code change; a battery row states its own reconnect hysteresis; the
  1.229 V fallback literal is gone from `circuit.rs`.
- Every shipped trajectory is bit-identical: all 48 `creeer_electric` tests pass
  with their expected values unchanged, and the powerhouse sources its rectifier
  and stack from rows carrying the old constants' bits.


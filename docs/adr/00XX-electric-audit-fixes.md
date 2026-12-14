# ADR-00XX: Electric audit fixes (B1, B3, M1, M2, M3)

- **Status:** Proposed (branch `fix-audit-electric`; lead assigns the number at
  merge). Implements the CONFIRMED findings B1, B3, M1, M2, M3 of
  `docs/audits/audit-electric.md` (base g3 `1b8e8484`), one failing-first test
  per item in `crates/creeer_electric/src/audit_tests.rs` (red commit
  `a7abe2d2`: 15 of 16 new tests fail on base; the sixteenth, the on-shaft
  machine positive control, already passes there). Minors m1–m10, suspected
  S1–S7 and the logic findings B2, M4–M7 are out of scope and untouched.
  **No save or protocol change** (g3 save 30 / protocol 53 unchanged): nothing
  here alters a persisted format, and the shipped device rows are bit-identical
  (`device_table_tests` pinned expects pass unchanged).
- **Laws served:** 2 (made-up rows load or are refused by name, never a silent
  NaN), 3 (nothing from nothing: no charge past capacity, no power booked
  that was not supplied), 9 (core bugs fixed with reproducing tests),
  10 (the hold-state retry is deterministic), 11 (no new iterations or
  allocations on the converged path), 12 (one contract — hold and book
  nothing — for both solvers' non-convergence).

## Prior work

| Source | What it does | Taken |
|---|---|---|
| Manwell & McGowan (1993), the kinetic battery model this crate already follows | The two well heights are fractions of their own sizes; charge is conserved between wells by construction, so a height past 1 is outside the model, not a state it can report. Real cells saturate: overcharge charge goes to gassing/heat (charge acceptance → 0 at full). | **B1**: saturate the wells state-side in `wells()`; the excess power is heat by the existing residual booking. |
| SPICE pn-junction limiting (Nagel 1973; the `pnjlim` every SPICE diode implementation uses, already our `Diode::limit` for series diodes) | A Newton step that would move a junction voltage by more than ~2·n·V_T past its critical voltage is taken logarithmically, so the exponential is never evaluated volts away and cannot overflow. | **M1**: the same limiting applied to a series-less diode's terminal junction (there is no internal node to move, so the terminal iterate moves). |
| Power-system voltage-collapse (PV/nose) curves, e.g. Kundur, *Power System Stability and Control* | A constant-power load past maximum transfer (3E²/4R for the radial case; the discriminant of V² − EV + PR = 0 goes negative) has no steady solution — the load must shed or voltage collapses. Booking its demand is not a third option. | **B3**: on non-convergence the grid holds its last voltages/powers and books nothing; shed behaviour is the caller's, reported by `converged: false`. |
| Villalva, Gazoli & Filho, IEEE Trans. Power Electronics 24(5), 2009 (the solar model already in `devices.rs`) | I_pv and I₀ follow linear temperature fits that are datasheet-range extrapolations; outside that range V_oc(T) crossing zero or V_T → 0 makes I₀ negative/zero and the diode law undefined. | **M3 (solar)**: clamp the fits where they leave validity (see Decision) so I₀ stays finite and positive-sloped at any temperature. |

## Decision

- **B1 — battery saturation.** Root cause: `finish::wells` integrated the KiBaM
  wells unbounded while `open_circuit`/`energy` clamped their views, so a full
  battery charged to level 2.000 and later delivered ~twice its capacity, with
  negative heat while the clamped views unwound. Fix: each well is clamped to
  [0, 1] in `wells()` itself (a well's level is a fraction of its own size).
  Charge that would overfill is not stored, and because a battery's heat is
  booked as absorbed − Δstored, that excess power is diverted to heat in the
  same step (`take_heat ≥ 0`); `level()`'s documented 0–1 holds by
  construction. The λ = 0 (k = 0) limit of the head equation is also
  implemented there for share < 1 (`head = head₀ − μ·h`); share = 1 is the
  single-well case and needed its own arm, added in round 1 (see Addendum —
  the unqualified claim here originally, that a hand-built k = 0 battery
  steps finite at every admitted share, was wrong for share = 1). Together
  a hand-built k = 0 battery now steps finite for every share the guards
  admit (the catalogue refuses k = 0 rows — see M3). No top-end
  protection disconnect: saturation + heat diversion is the decided policy
  (audit open question 1).
- **B3 + M2 — hold state, book nothing, on either solver.** Root cause: both
  solvers committed and booked from unconverged iterates (Grid: fixed-point
  cap 100, then unconditional `voltage`/`powers()` commit and booking; Circuit:
  `finish()` called regardless, shifting histories and integrating wells/fuses
  from a point that satisfies no Kirchhoff law). The contract, crate-side so
  that callers may discard the report safely:
  - Grid: `solve()` commits `self.voltage`/`self.power` only when converged;
    `step()` returns the report immediately on non-convergence — no ledger
    booking, no motor movement. The next tick retries from the held voltages.
  - Circuit: `IslandSolver::solve` restores the island's unknowns to their
    last converged point and does not advance its step counter on
    non-convergence; `Circuit::step` skips `finish()`, the voltage commit,
    the GMIN leak and all booking for that island (other islands book
    normally). `StepReport.unconverged` still counts it.
- **M1 — series-less diode limiting.** Root cause: `solve.rs` skipped
  `Diode::limit` unless `series > 0`, so a series-less junction was linearised
  raw: at 48 V the exponential overflowed to a NaN companion and the LU
  panicked "matrix is regular"; at 5 V Newton crawled ~n·V_T per iteration to
  the 60-iteration cap and booked ~1e11 J. Fix: the limiter now applies to the
  terminal junction for `series ≤ 0` (moving the shared terminal node's
  iterate; both-ground is impossible by `add`'s terminal check).
  `series = 0` stays lawful at load — an ideal junction is a legitimate
  invented device (decided, audit open question 2); forbidding it was rejected.
- **M3 — refuse the zeros the stepper divides by.**
  Catalogue (`device_table.rs`, named `Err`, shipped rows unchanged):
  solar `series = 0`, battery `rate = 0`, machine `inertia = 0 ∧ friction = 0`
  (either alone is lawful). Hand-built structs (`Circuit::add`, named panic —
  never the misleading LU message): resistor R ≤ 0, inductor L ≤ 0, diode
  I_s ≤ 0 / n ≤ 0 / R_s < 0, solar R_s ≤ 0 / R_p ≤ 0 / cells ≤ 0 / a ≤ 0,
  electrolyser ohmic ≤ 0 / cells ≤ 0, battery capacity ≤ 0 / share ∉ (0, 1] /
  k < 0, machine k ≤ 0 or negative R_a/L_a/J/b. Machine J = b = 0 is *not*
  refused at `add`: on a drivetrain shaft it is lawful and shipped (the
  powerhouse generator, sim drive tests) — instead `mna::rotor` panics by
  name when such a rotor is stepped on its own. `Circuit::step`/`Grid::step`
  panic by name on dt ≤ 0 or non-finite.
  Solar extreme temperatures (`devices.rs`): a 1 K floor on the temperature
  entering the exponential laws, photocurrent/short-circuit brackets clamped
  ≥ 0, V_oc(T) clamped at ≥ one thermal voltage, and the exponent
  V_oc/(a·N_s·V_T) clamped at ≤ 50 — so I₀ is finite and positive and the
  limiter's critical voltage finite at 0 K and past the ~566 K zero-crossing
  alike. Inside the valid range no clamp engages and Villalva's values are
  bit-identical.

## Measured and rejected

| Variant | Measured | Why not taken |
|---|---|---|
| Clamp only the accounting views (`level()`/`energy()`) for B1 | That was the bug: wells at 2.014/1.875, delivered ≈ 6.3 Ah, negative heat on unwind. | State must saturate, not the views (lead prescription). |
| Top-end protection disconnect mirroring undervoltage (B1 alternative) | Not measured — not required. | Saturation + heat diversion decided (audit open question 1); disconnect would also strand the solar bench's full batteries. |
| Reject `series = 0` diodes at load (M1 alternative in the audit) | Would make the failing test pass by refusal. | Rejected by the lead: a series-less ideal diode is lawful invented data; SPICE limiting is the honest fix. |
| Shed a computed partial power on the Grid instead of booking nothing (B3 alternative) | No partial solution exists past the nose point to shed *to*. | Decided contract is hold-and-book-nothing; shedding policy belongs to callers. |
| Refuse battery k = 0 only in the catalogue, panic in the stepper | Pub-struct k = 0 gave NaN levels forever on base (at share < 1; the share = 1 corner, λ = 0·(1 + 1/0) = NaN, was shipped by mistake and repaired in round 1 — see Addendum). | The k → 0 limit is finite and physical (constant head); implemented in `wells()` as defence in depth behind the catalogue refusal. |
| Forbid machine J = b = 0 at `Circuit::add` | Would break the shipped powerhouse generator and every shaft-mounted J = b = 0 machine in sim/client benches (all step via `set_shaft`). | Guard sits in `rotor()` on the standalone path only; the shaft path bypasses it, as shipped. |
| Panic in `SolarModule::sources` outside the valid temperature range | Would pass "named behaviour" but crash a tick for a hot panel. | Clamp instead: the module degrades (low V_oc, tiny I₀) and keeps stepping finite — the LAWS-2 invented-device spirit. |

## Measured numbers (before → after)

- **B1** (`battery_overcharge_gains_no_charge`, full `li_ion_18650`, 3.2 A ×
  3600 s, then 0.64 A to cutoff): level 2.000 (already 1.00028 after the
  first 1 s step on base) → ≤ 1 throughout, 1.000000 at saturation; heat
  ≥ 0 every step both ways; delivered ≈ 6.3 Ah → **3.1888 Ah** (nameplate
  3.2 Ah).
- **B3** (`constant_power_load_beyond_max_transfer_is_not_booked`, 1 MW past
  an 80 kW maximum transfer, step 1/60 s): totals booked (23977 J supplied,
  107794 J dissipated, 16667 J exported) for an imbalance of **+100482 J in
  one tick** (~6.03 MJ per stepped second) from a committed ≈ −807 V/phase
  iterate → `converged = false`, totals unchanged (0, 0, 0, 0), bus voltage
  held at its previous value, and the retry tick likewise books nothing.
- **M1** (`ideal_diode_converges`, series-0 1N4148 through 1 kΩ): 48 V panicked
  at the LU and 5 V hit the 60-iteration cap unconverged (audit: ~1.7e11 J
  booked) → both converge: 5 V current 4.3369388796e-3 A vs bisection
  4.3369388797e-3 A in 8 iterations (ledger relative imbalance 1.8e-11);
  48 V current 4.7226192470e-2 A vs bisection 4.7226192471e-2 A in
  6 iterations (imbalance 0.0). The 60×-iteration crawl on this path is gone.
- **M2** (`unconverged_step_changes_no_state_and_books_no_energy`, ideal
  48 V source directly across a series-less diode — no finite solution):
  base falsely "converged" in 1 iteration with diode current = inf booked →
  after: `unconverged = 1` every step, ledger totals, stored energy, node
  voltage and component currents all unchanged.
- **M3**: catalogue rows above refused by name (solar R_s = 0, battery
  k = 0, machine J = b = 0), each with the lawful neighbours accepted
  (machine inertia-only and friction-only rows load; hand-built k = 0 battery
  at the shipped share steps finite in [0, 1] — every admitted share since
  round 1, see Addendum). Pub guards panic by name for R = 0, L = 0,
  electrolyser ohmic = 0, solar R_s = 0, standalone J = b = 0 rotor, and
  dt = 0 (circuit and grid); the same J = b = 0 machine on a shaft steps
  fine. Solar extremes (`solar_at_extreme_temperatures_stays_finite`):
  KC200GT at 600 K gave I₀ = −13.34 A on base → I₀ ≈ 5.34 A clamped-model,
  generating into a 10 Ω load; at 0 K I₀ = 0 → ≈ 1.4e-21 A, also generating,
  both finite with the ledger closing < 1e-9.

## Validation

- New: 16 tests in `audit_tests.rs`, written failing-first (15 red on base,
  1 positive control green by design), one per audit item plus the pub-struct
  guards and solar extremes.
- `cargo test -p creeer_electric --release`: **41 passed** (25 before this
  slice), 0 failed — including the bit-pinned shipped catalogue and all
  pre-existing diode/battery/solar/DC-machine/grid validations unchanged.
- Dependent callers (read-only check, files untouched):
  `cargo test -p creeer_sim --release drive` 6 passed (shaft-mounted
  J = b = 0 machines still step); `... powerhouse` 4 passed, 1 pre-existing
  slow ignore.

## Cost

Every fix is O(1) per device or step: two clamps in `wells()`, one limiter
branch, a convergence check plus a `clone_from` into the already-allocated
iterate vector on the unconverged path only, construction-time guards in
`add()`, and early returns that *skip* booking work on non-converged steps.
No allocations and no extra iterations on any converged path; the M1 fix
removes the 60×-iteration crawl (measured: 6–8 iterations), and B3/M2 remove
their iterations' booking on the failure path. Worst tick is unchanged or
better.

## Limits

- Top-end battery protection (gassing voltage rise / disconnect at full) is
  not modelled — saturation to heat is the decided policy; a saturated
  battery's terminal voltage stays at OCV(1) plus drops while charging.
- On persistent grid overload every tick books nothing and reports
  `converged = false`; load-shedding behaviour is the caller's to build on
  that report (no sim/client caller changed in this slice).
- The solar clamps distort the module outside its datasheet-fitted range
  (toy voltages below ~150 K and past the V_oc zero-crossing near 566 K for
  the KC200GT, where a real module is destroyed in any case); inside the
  valid range the values are unchanged.
- Suspected S1 (tripped-battery reconnect) and all minors/suspected items
  remain as audited — out of this slice by instruction.

## Addendum — REVIEW round 1 (22:42, FIX FIRST)

Reviewer gate: PASS (full `cargo xtask fast` green in their run; the timing
flake above did not recur), with two blockers and one minor in the corners
above. Round-1 failing tests first (`f2deb912`, in `review_tests.rs`: the
battery corner NaN, the rebuilt-island diode 60/unconverged at 24 V, and the
accepted negative capacitor all fail on `beb182bf` exactly as probed; the
C = 0 control passes there), fixes in `8a8ea183`. Base, save and protocol
unchanged; B1/B3/M2 and the rest of M1/M3 as shipped were confirmed sound
and are not re-scoped here.

- **Blocker 1 — battery share = 1, k = 0 NaN.** Root cause: both guards admit
  share = 1 (lawful single well) and k = 0, but λ = 0·(1/1 + 1/0) = NaN, so
  the λ == 0 limit never fired and levels/stored/ledger poisoned forever.
  Fix in `wells()` (not at `add`, per the lead): an explicit share == 1 arm
  before λ is formed, `level = clamp(level₀ + i·h/Q, 0, 1)` with
  `extra[2] = level`. The bound well has zero size; every other reader of
  `extra[2]` weights it by (1 − share) = 0 (`level()`, `stored_in`'s
  `energy(0, ·)`, the wells total) or does not read it (the MNA stamp and
  `finish` read only the available level and the RC pair), so holding the
  inert well at the clamped level is coherent, not a guess. Excess still
  diverts to heat via `finish` exactly as B1. Measured (3 × 1 s at 0.64 A
  discharge from full): level/stored NaN after step 1 → level **0.9998333**
  after 3 steps (1.92 C of 11520 C delivered, wells' drop = delivered
  charge), stored and all ledger totals finite every step; share = 1 with
  k > 0 steps finite with the same values (previously finite only by
  accidental ∞ arithmetic: exp(−∞) = 0, μ/λ = 0).
- **Blocker 2 — series-less diode on a rebuilt island.** Root cause:
  pnjlim's invariant is "never evaluate the exponential at junction volts no
  limiter has seen", but the limiter ran only post-solve while the first
  stamp linearised at the start iterate — seeded from stored live node
  voltages by `build()` after `add` nulled the islands. At a settled 24 V
  that crawled unconverged forever (now booked as nothing); at ≳ 33 V the
  first linearisation overflowed exp → NaN companion → LU panic. Fix
  (generic, no diode special case): the per-kind limiter moved to
  `nonlinear::limit` with a `zero_reference` mode, and `IslandSolver` gained
  a `fresh` flag — a freshly built island's first solve limits its start
  junctions against a zero reference, in place, before the first stamp
  (internal nodes seed near zero; the terminal arm covers series-less
  diodes, the internal arm the rest, electrolyser seeding unaffected).
  Subsequent solves warm-start from the converged iterate exactly as
  before; the fresh-circuit M1 path is unchanged (its test passes
  unchanged: 8 iterations at 5 V, 6 at 48 V). Measured (diode added to a
  divider settled at the stated mid, Thevenin 500 Ω): 24 V —
  60 iterations, `unconverged = 1`, current held 0 → **5 iterations,
  converged, 0.0464539 A** vs bisection (relative < 1e-9), mid at the diode
  solution; 48 V — LU panic → **5 iterations, 0.0943882 A**, no panic.
  Ledger totals finite, relative imbalance < 1e-9 both.
- **Minor — capacitor guard.** `Kind::Capacitor` fell through the `add`
  guard match: C < 0 stamped as an active element with negative stored
  energy (½·C·v² < 0, minted from nothing). The guard now asserts finite
  C ≥ 0 by name. C = 0 verified lawful before keeping it: no stamp divides
  by C (conductance C·a₀/h = 0, finish current C·(…) = 0, stored ½·C·v² = 0),
  it steps finite with current 0 and stored 0 (positive-control test).

Corrections to the claims above, now true only as scoped: the B1 bullet's
"k = 0 battery steps finite" (share < 1 drift limit, plus the round-1
share = 1 arm — together every admitted share); the Measured-and-rejected
k = 0 row (same scoping); the M3 measured bullet (tested at the shipped
share, now every admitted share).

Cost: fresh-start limiting is O(dynamic devices) once per freshly built
island, in place (no allocation — the zero-reference call passes an empty
old slice), and never on warm solves; the share arm is O(1) per battery
step; the capacitor check is at construction only. The extraction moved the
limiter out of `solve.rs` (400 → 364 lines; `nonlinear.rs` 161, `circuit.rs`
387).
Validation (round 1): `cargo test -p creeer_electric --release` **45 passed**
(41 + the 4 review tests), 0 failed; `cargo test -p creeer_sim --release
powerhouse` rechecked 4 passed + 1 pre-existing slow ignore against the
fresh-start limiting.

# Bug hunt: chem / fluids / electric / orbit / materials-thermal

Read-only code hunt, no compiling (per brief). Scope: `crates/creeer_chem`,
`crates/creeer_fluids`, `crates/creeer_electric`, `crates/creeer_orbit`,
`crates/creeer_thermal` and the thermal/validation parts of
`crates/creeer_materials`. These stay in the target design
(`ARCHITECTURE.md` §6: "the F-domain crates (chem/electric/fluids/orbit/…)
not yet in the player loop"); nothing below is wave-3-deleted code
(§5). Known issues in `docs/audits/*`, `docs/future-improvements.md` and
LAWS.md's breach table were excluded (e.g. idealized VLE, J2, gas
compressors, the oak-as-birch data bug). 15 findings, most severe first.

---

## 1. Reactor commits unconverged steps and books phantom energy

- Severity: wrong physics / leak — Confidence: high
- Where: `crates/creeer_chem/src/reactor.rs:245` (singular solve `break`s
  out of the Newton loop), `:248-257` (positivity damping), `:275-292`
  (state, BDF2 history and ledger committed unconditionally). Caller:
  `crates/creeer_sim/src/electrochem.rs:93` and the lab runners discard
  the `ReactorReport`; only tests assert `converged`.
- Failure scenario: electrolysis driven at extent > 0 with an empty
  reactant (a lab cell run until its water is gone). The driven rate
  (`reactor.rs:138-144`) ignores inventory, Newton's step for the empty
  species is negative, damping gives `lambda = 0` (`:252`) forever,
  40 iterations run unconverged — then `:275-292` still commits moles,
  temperature, `previous`, step count and the ledger, booking
  `power·h` as imported heat (`rest` at `:281`). Correct: no reactant,
  no reaction, no energy booked (or the step rejected and retried
  smaller). Actual: hydrogen keeps being made and joules kept booked
  from nothing (LAWS 3 broken).
- Fix sketch: if the loop ends unconverged or `dense::solve` fails,
  return the report before touching moles/temperature/ledger/history;
  clamp driven extent by available reactant inventory.
- Test: `driven_step_with_no_reactant_does_not_book_energy` — step the
  reactor above; assert `!report.converged`, moles unchanged and ledger
  totals unchanged (the ledger assertion fails today).

## 2. Gas demand beyond supply is booked in full — mass from nothing

- Severity: leak — Confidence: high
- Where: `crates/creeer_fluids/src/pipes/gas.rs:219` (demand always in
  the residual), `:259` (pressure clamped ≥ 0.1·p per iteration),
  `:294` (`drawn += demand * dt` unconditionally). Caller:
  `crates/creeer_client/src/water_bench.rs:233-241` (demand slider
  0–60 kg/s, `step` result discarded).
- Failure scenario: the bench gas line (60 bar supply, 50 km) with
  demand above line capacity. As the gate store empties, Newton clamps
  pressure at ~0 and never converges, but `:294` books the full
  `demand·dt` exported every step while inflow is capacity-limited.
  The ledger imbalance grows without bound (the bench's own status
  shows it as "unaccounted"). Correct: only mass actually drawn is
  booked; unmet demand is reported. Actual: exported mass exceeds
  supplied + initial line pack indefinitely.
- Fix sketch: book each store's actual draw from its balance
  (`inflow·dt − c·V·Δp`, clamped ≥ 0), mirroring the liquid network;
  return non-converged when actual < demand.
- Test: `unmet_gas_demand_is_not_booked` — demand above capacity for
  many steps; assert pressures ≥ 0 and
  `ledger().relative_imbalance(stored()) < 1e-9`.

## 3. Battery charge is unbounded: overcharge past full delivers free energy

- Severity: leak / wrong physics — Confidence: high
- Where: `crates/creeer_electric/src/finish.rs:59-71` (`wells()` never
  clamps levels), `:163-181` (protection only on undervoltage while
  discharging), `devices.rs:167-175` (`open_circuit`/`energy` clamp
  the level to [0,1] for voltage/accounting). Caller:
  `crates/creeer_client/src/circuit_bench.rs:125-145` (solar bench
  starts both batteries full — `battery()` is full,
  `circuit.rs:101-103` — and charges them all day).
- Failure scenario: charge a full battery. Well levels keep rising
  past 1.0, `level()` returns > 1 (violating its documented 0–1 range,
  `circuit.rs:225-234`), terminal voltage stays pinned at the clamped
  OCV so charging never tapers, and `stored_in` stops growing while
  wells keep filling — charging books 100 % heat, discharging the
  over-full part books negative heat and delivers charge at full OCV.
  Correct: SOC saturates at 1 (excess → gassing/heat, voltage rising
  past the curve end, or protection disconnect); total deliverable
  charge ≤ capacity. Actual: charge/energy created relative to the
  accounted store.
- Fix sketch: clamp well levels in `wells()` and divert excess charge
  explicitly (exported gassing work + heat); mirror the undervoltage
  protection at the top end.
- Test: `battery_overcharge_gains_no_charge` — charge a full cell at
  3.2 A for one capacity-hour, discharge to cutoff; assert
  `level() ≤ 1 + 1e-12` throughout, every `take_heat ≥ 0`, discharged
  Ah ≤ capacity + eps.

## 4. Sleeping thermal islands ignore changed `dt`, gravity and `set_stored`

- Severity: wrong physics / desync — Confidence: high (mechanism),
  medium (live trigger frequency)
- Where: `crates/creeer_thermal/src/island.rs:220-234` (`sleeping()`
  fingerprint is only fixed-node temperatures + sources; `dt` and
  `c.gravity` absent), `:242-245` (asleep ⇒ step skipped, `None`),
  `network.rs:192-208` (`set_stored` rewrites temperature/enthalpy
  without waking or invalidating solvers). Live caller:
  `crates/creeer_sim/src/powerhouse/machine.rs:84` (`set_stored` on
  abstract→detailed restore).
- Failure scenario: an island asleep at equilibrium (ΔT/step < 1e-6
  for 30 steps, `island.rs:38`) is restored via `set_stored` to a
  non-equilibrium temperature — the powerhouse abstract→detailed
  transition after the masses warmed abstractly. Fingerprint
  unchanged, `received` zero: the island stays asleep forever at the
  restored temperature instead of relaxing to the air node. Same shape
  with a `dt` jump on a slow island: a constant source's energy during
  skipped steps is neither applied nor booked. Correct: wake on any
  state/input change. Actual: frozen temperatures, vanished joules.
- Fix sketch: include `dt` and `gravity` in the sleep fingerprint;
  make `set_stored` wake/invalidate affected islands.
- Test: `set_stored_wakes_a_sleeping_island` — sleep an island,
  `set_stored` to a non-equilibrium value, step with zero source;
  assert temperature relaxes toward the fixed node. Companion:
  `sleeping_island_wakes_when_the_step_changes`.

## 5. A push starting exactly "now" loses impulse through the cached acceleration

- Severity: wrong physics / desync — Confidence: medium
- Where: `crates/creeer_orbit/src/ephemeris/mod.rs:176-177`
  (`truncate` early-returns for `start >= end()` without resetting the
  integrator), `crates/creeer_orbit/src/rails.rs:117-120`
  (`Group::push` never resets Radau), `crates/creeer_orbit/src/radau/mod.rs:205-211,241-243`
  (cached `a0` with `fresh = true` reused as the fit endpoint).
  Live caller: `crates/creeer_sim/src/universe/bodies.rs:113-118`
  (pushes on minor bodies at the group's current time).
- Failure scenario: a minor body receives a push starting at its
  group's current time for one tick. The next Radau step's fit still
  starts from the pre-push cached acceleration (substeps see the new
  force), so a clipped constant-force step delivers 63/64 of
  `F·Δt/m` (the left-Radau endpoint weight) instead of the full
  impulse. Majors usually mask this (a push inside the lookahead span
  goes through truncate/restore/reset); minor/rails pushes at "now"
  do not. Correct: full impulse (LAWS 3 momentum). Actual: systematic
  Δv shortfall on every push that starts at the current time.
- Fix sketch: reset the integrator when a push starts at the current
  integrator time (`Group::push` → `radau.reset()`; don't early-return
  `truncate` at `start == end()`).
- Test: `push_at_current_time_delivers_full_impulse` — force one
  clipped tick, push at span end for one tick, assert
  `(v − comp) − v0 == F/m·tick` within 1e-9 relative.

## 6. `carry()` after a dry cut moves tracer by only the final substep's flows

- Severity: desync / leak — Confidence: high
- Where: `crates/creeer_fluids/src/pipes/dry.rs:88-124` (step cut at
  the dry moment, remainder stepped dry; only final flows exposed),
  `crates/creeer_fluids/src/pipes/carry.rs:41-58` (`carry` applies the
  last flows for the whole `dt`). Callers:
  `crates/creeer_client/src/water_bench.rs:220-221`,
  `crates/creeer_tools/src/fluids_bench.rs:146-147` (`tick` then
  `carry(tracer, h)`).
- Failure scenario: the waterworks tank (pump off, valve open) runs
  dry mid-step. Outflow stops at the floor in the remainder substep,
  final flow ≈ 0, so `carry(dt)` moves no dye at all for that
  interval: the tracer's tank mass stays a step's worth of water
  heavy while the liquid tank is empty — permanently desynced (the
  tracer ledger still "closes", so it is silent). Correct: carry in
  the two segments `(partial_dt, flows₁)`, `(rest_dt, flows₂)`.
- Fix sketch: record substep segments `(links snapshot, dt)` in
  `Network` during dry stepping (including the schedule worker path)
  and replay them in `carry()`.
- Test: `carry_after_a_dry_cut_moves_only_the_water_that_left` —
  assert `tracer.mass(tank) ≈ ρ·A·(head − floor)` after the dry step.

## 7. Constant-pressure reactor Jacobian omits the volume derivative

- Severity: wrong physics (solver) — Confidence: high (algebra)
- Where: `crates/creeer_chem/src/reactor.rs:121-136` (Jacobian from
  `kinetics.rs:115-130`, which holds volume fixed), volume at constant
  pressure from `reactor.rs:94-98`.
- Failure scenario: irreversible `2H2 + O2 → 2H2O` at constant
  pressure, `n = (2,1,0)`, Δν_gas = −1. The molar rate
  `F ∝ n_H2²·n_O2/V²` with `V ∝ n_gas` has
  `∂F/∂n_H2 = F·(2/n_H2 − 2/n_gas) = F·(1 − 0.667)`; the code uses only
  the fixed-volume term `F·(2/n_H2) = F` — a 3× overestimate. The
  omitted term is `R_net·∂V/∂n_j = R_net·RT/P` for gases. Newton can
  still converge (the residual sets the root), but convergence
  behaviour is wrong wherever Δν ≠ 0 in the form used side-by-side —
  which then meets finding 1.
- Fix sketch: add `R_net·∂V/∂n_j` (`RT/P` for gases at constant
  pressure, 0 at constant volume) to every Jacobian column, or
  finite-difference the mole columns recomputing volume at constant
  pressure (as already done for the temperature column, `:220`).
- Test: `pressure_jacobian_matches_finite_difference` — compare
  `change()`'s Jacobian against central finite differences of
  `change()` at constant pressure; assert relative error < 1e-6.

## 8. Series-less diode (`series ≤ 0`) diverges, then panics or books astronomic current

- Severity: crash — Confidence: high (code path)
- Where: `crates/creeer_electric/src/solve.rs:324-332` (junction
  limiter skipped for series-less diodes), `nonlinear.rs:20,70` +
  `devices.rs:51-55` (raw exp law), `solve.rs:208-213` (singular
  `expect`), `step.rs:105-132` (unconverged iterate finished anyway).
  `Circuit::diode` (`circuit.rs:96-98`) has no `series > 0` guard and
  the configuration is built out in `mna.rs`/`nonlinear.rs`/`finish.rs`.
- Failure scenario: 48 V → 1 kΩ → diode with `series = 0`, `step(1/60)`.
  Iteration 1 lands near 48 V (near-zero linearised conductance at
  0 V); un-limited iteration 2 linearises at ≈48 V:
  `exp(48/(n·V_T)) = inf`, `i − g·v = NaN`, LU reports singular →
  panic `"a circuit's matrix is regular…"`. At 5 V it instead crawls
  ~n·V_T per iteration and books a ~10¹³ A Shockley current from the
  unconverged iterate.
- Fix sketch: apply junction limiting for series-less diodes too
  (damp the terminal-voltage step, SPICE-style), and never `finish()`
  an unconverged iterate (see also finding 1's shape in chem).
- Test: `ideal_diode_converges` — series-0 diode, 5 V and 48 V through
  1 kΩ; assert `unconverged == 0`, current matches the bisection
  solution of `V = I·R + nV_T·ln(1+I/I_s)` to 1e-9, ledger closes, no
  panic.

## 9. System-definition load validates almost nothing; degenerate defs hang generation

- Severity: crash (hang) — Confidence: high
- Where: `crates/creeer_orbit/src/generate/def.rs:24-30` (`from_def`
  checks only that paired ranges are not reversed),
  `generate/build.rs:103-123` (outward/inward semi-major-axis loops).
  Entry: `generate/mod.rs:94-97` (`generate_file`), reached from
  `crates/creeer_client/src/app/system.rs:13` (shipped default) and
  data-pack content reload (`crates/creeer_sim/src/content.rs:283`).
- Failure scenario: a definition (e.g. a data pack's
  `systems/default.ron`, lawful under LAWS 2) with
  `planets.spacing = (1.0, 1.0)`: `rng.range` always returns 1.0, the
  axis loops never progress (`a *= 1.0` forever, pushing the same axis
  each pass) — generation hangs forever on the loading thread.
  Related: `home.eccentricity = 1.0` yields `p = 0` and NaN states
  instead of a definition error. Correct: `Err` at load.
- Fix sketch: validate in `from_def` (and re-validate in `generate()`
  for programmatic params): spacing lower bound > 1, eccentricities in
  [0,1), inclinations in [0,π], positive finite radii/densities,
  `inner < outer`, `hill_fraction ∈ (0,1)`.
- Test: `definition_rejects_degenerate_ranges` — mutated params with
  `spacing = (1.0, 1.0)` and separately `home_e = 1.0`; assert
  `generate()` returns `Err(Definition(..))` and completes.

## 10. Equilibrium "emptied phase" step keeps the largest crossing ratio, not the smallest

- Severity: wrong physics — Confidence: medium-high (mechanism certain)
- Where: `crates/creeer_chem/src/equilibrium.rs:213-222` (comment at
  `:209-211` says the step must stop at the first phase to empty;
  `lambda = self.moles[j] / -d` at `:220` assigns, never `min`s).
- Failure scenario: two condensed phases present (e.g. hematite +
  magnetite with excess CO at 1100 K — the lab furnace / chem bench
  regime) whose Newton deltas both cross zero after `PATIENCE`. The
  qualification test uses the updated λ, so qualifying ratios are
  strictly increasing and the final λ is the **maximum**: earlier
  phases are driven to negative moles, the removed phase is the last
  in list order rather than the first to empty, and λ can exceed the
  CEA step limits (`:206-208`) it was meant to respect. Downstream:
  negative-moles element residuals and possible "condensed phases not
  settled" failures (the later `phases::revise` loop often rescues the
  final answer, which is why existing tests pass).
- Fix sketch: `lambda = lambda.min(moles[j] / -d)` and record the
  argmin as `emptied`.
- Test: `step_stops_at_first_condensed_phase_to_empty` — after one
  `iterate()` on a two-phase depletion state, assert all condensed
  moles ≥ 0 and the removed phase is the minimum-ratio one.

## 11. Room-temperature lookups pass 20.0 (kelvin) where 20 °C is meant

- Severity: wrong physics (latent on shipped data) — Confidence: high
- Where: `crates/creeer_materials/src/curve.rs:39-51` (`at(t)` takes
  kelvin, clamps below the first point at `:43-44`),
  `crates/creeer_sim/src/items/kit.rs:110-112` (doc: "at 20 °C", code
  `at(20.0)`), `crates/creeer_sim/src/trees/species.rs:209,246,249`.
- Failure scenario: a made-up material (LAWS 2's test) with
  `ultimate_strength: [("-50 °C","100 MPa"), ("20 °C","80 MPa")]`
  passes validation. `Densities::strength()` promises the 20 °C
  value: expected 80 MPa, actual 100 MPa (evaluates at 20 K → clamped
  to the first point). Masked on shipped data only because shipped
  strength curves are scalar constants or start exactly at 20 °C
  (clamping then accidentally returns the right value).
- Fix sketch: `at(293.15)` at the three call sites, ideally a named
  `ROOM` constant from `creeer_materials`; fix the masking tests that
  also use `at(20.0)` on constant curves.
- Test: `strength_is_at_20_celsius_not_20_kelvin` — build the invented
  material above via `MaterialTable::parse`, assert
  `densities.strength(id) == Some(80e6)` within 1 Pa (currently
  returns 100e6).

## 12. Non-finite and impossible scalar/melting data passes material validation

- Severity: crash — Confidence: high
- Where: `crates/creeer_materials/src/curve.rs:16-20`
  (`Curve::constant` has no finite check), `:104-107` (scalar
  `CurveDef::Value` branch), `engineering.rs:216-282` (`build`),
  `:286-318` (`check`: positivity is only `v <= 0.0`, so `inf`
  passes; melting check at `:313-317` allows negative-kelvin
  solidus; `expansion`/`decomposes` never finite-checked). Table
  curves are properly finite-checked via `Curve::new` (`curve.rs:26-37`)
  — the hole is scalars and unchecked fields. Rust `f64` parsing
  saturates `"1e999"` to `inf` with `Ok`.
- Failure scenario: a pack sets steel `conductivity: "1e999 W/(m·K)"`.
  `MaterialTable::parse` returns `Ok`, the validator is clean, pack
  reload adopts it. In a thermal network `g = inf·A/L`; at equal node
  temperatures flow `inf·0 = NaN` → NaN residuals → panic in the
  Cholesky `expect` (`creeer_thermal/src/island/iterate.rs`) with a
  misleading "positive definite" message. Melting at `"-300 °C"`
  (−26.85 K) and infinite latent heat likewise pass. Correct:
  load-time rejection naming the field. Actual: accepted, then a deep
  panic far from the cause.
- Fix sketch: in `check()` require finite density and finite points
  for every curve (including `expansion`), solidus/liquidus finite
  and ≥ 0 K, finite latent heat; reject non-finite in the
  `CurveDef::Value` branch. (Do not put a ≥0 K rule in generic
  `Curve::new` — electric OCV curves use a 0..1 axis.)
- Test: `nonfinite_thermal_data_is_refused` — replace conductivity
  scalar with `"1e999 W/(m·K)"`, assert `parse(...).unwrap_err()`
  contains "finite"; second case melting solidus `"-300 °C"` errors.
  Both currently parse `Ok`.

## 13. Malformed formula counts silently parse as 1; zero counts give NaN fractions

- Severity: wrong physics (minor) — Confidence: high
- Where: `crates/creeer_materials/src/formula.rs:88-101` (`number()`
  consumes digits/dots, then `.parse().ok()` → `None` on malformed
  input with the cursor already advanced), `:42` and `:128`
  (`unwrap_or(1.0)`), `:47-49` (zero counts stored), `:55-67`
  (`molar_mass`, `mass_fraction` divides by it unchecked). Caller:
  `crates/creeer_terrain/src/geology/rocks.rs:145` parses mineral
  formulas expecting malformed data to be rejected.
- Failure scenario: `"Fe2.2.2S"` — the scanner consumes `2.2.2`, parse
  fails, count treated as **1**: the formula parses as FeS (≈87.9
  g/mol) instead of `Err`. `"H0"`/`"0H2O"` parse with zero atoms →
  `molar_mass() == 0`, `mass_fraction(1) == NaN` propagating into rock
  element fractions. Correct: `Err(FormulaError)` for malformed or
  zero counts, finite fractions otherwise.
- Fix sketch: `number()` returns `Result<Option<f64>, FormulaError>`
  distinguishing "no number" from "malformed number"; reject
  non-finite or ≤ 0 counts (coefficients too); guard `mass_fraction`
  against non-positive molar mass.
- Test: extend `malformed_formulas_are_rejected` with `"H2.2.2"`,
  `"H."`, `"0H2O"`, `"H0"` asserting `Err`; assert
  `Formula::parse("H2O").mass_fraction(8)` stays finite.

## 14. Radial (`h = 0`) states produce NaN orbital elements

- Severity: minor (wrong physics / NaN display) — Confidence: high
- Where: `crates/creeer_orbit/src/kepler/elements.rs:58-82`
  (`h_hat = h / hn` at `:62` divides by |h| = 0), `:86-98`
  (`to_state` with `p = 0` and NaN angles). Callers:
  `crates/creeer_client/src/system_sim.rs:264` (focus snapshot),
  `system_ui.rs:278`, `system_map.rs:93` — computed from live relative
  state every frame the system view is up.
- Failure scenario: relative state `(r, v) = (7e6·X, 0)` — a ship at
  rest relative to its primary, the canonical radial-drop start.
  Actual: `h/hn = NaN`, `p = 0`, `e ≈ 1`, inclination/angles NaN,
  `to_state()` returns NaN, the UI prints `i NaN°`. The module doc
  promises "every state has elements, and turning the elements back
  gives the same state" (`:4-7`) — fallbacks exist for node/periapsis
  at nonzero h, none for h = 0. Correct: finite documented degenerate
  elements (fallback plane ⊥ r), periapsis ≈ 0.
- Fix sketch: when |h| is zero relative to |r||v|, choose a fallback
  `h_hat ⊥ r_hat`; set the radial anomaly by infall/outfall sign;
  special-case the `p → 0` limit in `to_state`, or document/panic as
  unsupported — but do not silently emit NaN.
- Test: `radial_fall_has_finite_elements` — `from_state(mu, X*7e6, ZERO)`:
  assert every field `is_finite()` and `periapsis() ≈ 0`.

## 15. Dry-tank step cutting handles only the first tank that runs dry

- Severity: wrong physics / leak — Confidence: high (mechanism)
- Where: `crates/creeer_fluids/src/pipes/dry.rs:68-81` (one tank
  picked per step — the furthest below its floor), `:88-124` (secant
  cut for that tank, then a single unchecked remainder step with the
  dry set frozen at the cut). `dry_tests.rs` covers one tank only.
- Failure scenario: two tanks draining to below their floors in one
  large step, crossing at 30 % and 70 % of the step. The cut is made
  at the first tank's floor; the remainder step still lets the second
  tank drain, ending below its floor (negative water volume; later
  tracer mass `ρ·A·(H−floor)` goes negative). It then stays below the
  floor because dry links only admit inflow. Correct: both tanks stop
  at their floors within the step.
- Fix sketch: loop the cut+rest segmentation until no tank is below
  its floor; bracket the secant (regula falsi on [0,1] — the current
  extrapolation has no denominator-zero guard beyond the clamp).
- Test: `two_tanks_running_dry_in_one_step_stop_at_their_floors` —
  two independently draining tanks, one large step; assert both heads
  ≥ floor − 1e-9 and ledger imbalance < 1e-9.

---

## Checked and found sound (no finding)

- Chem equilibrium (gas-present regimes), kinetics detailed balance,
  electrolysis voltages/Nernst signs, VLE/virial signs, transport
  Chapman–Enskog units: verified against tests and references; the
  `second_virial` `Tc/T` form is the inverse reduced temperature, so
  the polar terms are correct as written.
- Fluids friction (Colebrook + implicit slope), liquid GGA signs,
  gas `p_a²−p_b²` law and Jacobian, atmosphere hydrostatic signs,
  aero coeffs/eigen: check out. Schedule rates derive only from
  structure (deterministic, no wall clock); no `HashMap` in the crate.
- Electric MNA stamps, KiBaM well ODE (within range), DC machine
  shaft coupling, grid Y-bus/motor impedance: consistent; island
  numbering and parallel reductions are order-fixed (deterministic).
- Orbit universal-variable Kepler propagation, elliptic anomaly,
  Radau coefficients/dense output, ephemeris inside-span mechanics,
  Hohmann/Hill/SOI analysis: verified; no `HashMap`/`f32`/wall-clock
  seeding in the crate.
- Thermal enthalpy/phase-change bookkeeping, link maths
  (conduction/convection/radiation), Stefan-problem validation:
  verified; shipped material thermal data matches EN references.
  Deterministic in both single- and multi-thread pools.

## Verification

Each finding was independently re-traced: caller chain, upstream
guards/invariants, shipped-data/topology reachability, and coverage in
existing tests. "Could happen if someone later calls it wrong" is
UNREACHABLE, not CONFIRMED.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | CONFIRMED | `reactor.rs:252,275-292` commits regardless of `converged`; `electrochem.rs:93` discards the report and driven extent (`:86-89`) ignores water inventory — a lab cell run dry books power as heat and keeps reacting. |
| 2 | CONFIRMED | `gas.rs:294` books `demand·dt` unconditionally while `:259` clamps pressure; bench slider reaches 60 kg/s (`water_bench.rs:274`) and `step`'s bool is discarded (`:241`). |
| 3 | CONFIRMED | `finish.rs:59-71` never clamps wells; `devices.rs:167-175` clamps only the accounting view; solar bench batteries start full (`circuit_bench.rs:130-131`, full per `circuit.rs:101`) and are charged all day. |
| 4 | CONFIRMED | `island.rs:222-228` fingerprint excludes `dt`, gravity and the nodes' own temperatures; `network.rs:192-208` `set_stored` doesn't wake solvers; live restore path `powerhouse/machine.rs:84` after abstract warming (future-improvements:359) leaves the island frozen. |
| 5 | CONFIRMED | `rails.rs:117-120` + `ephemeris/mod.rs:176-177` never reset Radau on a push at current time; `radau/mod.rs:205-211,241-243` reuses stale `a0`; minor pushes at now are live (`universe/bodies.rs:113-118`). Majors are masked by truncate/reset inside the lookahead span. |
| 6 | CONFIRMED | `dry.rs:118-124` exposes only final flows; `carry.rs:45-55` applies them for the whole `dt`; waterworks tank can run dry with pump off (`water_bench.rs:86-93,220-221`). |
| 7 | CONFIRMED | Algebra checked: `reactor.rs:133` uses fixed-volume `d` from `kinetics.rs:115` while volume at constant pressure varies with gas moles (`reactor.rs:94-98`); omitted term `R_net·RT/P`. Root unaffected when Newton converges; convergence is the harm. |
| 8 | UNREACHABLE | Code path real (`solve.rs:328-331` skips the limiter; `devices.rs:51-55` overflows), but every shipped diode model has `series > 0` (`devices.rs:30,37,45`; powerhouse `BLOCKING` 2 mΩ at `powerhouse/build.rs:45`) and no caller constructs a series-less diode. Latent API bug only. |
| 9 | CONFIRMED | `def.rs:24-30` checks only range reversal; `build.rs:103-123` loops forever at spacing 1.0. Shipped `systems/default.ron` is valid, but a data pack's definition reaches the same loader (`content.rs:283`) — lawful mod surface under LAWS 2. |
| 10 | CONFIRMED | `equilibrium.rs:220` assigns instead of `min`, contradicting its own comment (`:209-211`); qualification uses updated λ so ratios strictly increase — earlier phases go negative in intermediate state. Final answers are often rescued by `phases::revise`, so player-visible failures are intermittent, not daily. |
| 11 | CONFIRMED | `curve.rs:40-44` is kelvin with below-range clamp; `kit.rs:112`/`species.rs:209,246,249` pass 20.0 against a "20 °C" doc. Masked on shipped data (scalar curves / first point at 293.15 K); exposed by any lawful made-up material tabulated from below 20 °C (LAWS 2 test). |
| 12 | CONFIRMED | `engineering.rs:296` positivity admits `inf` (`inf <= 0` is false); `curve.rs:16-20,107` never finite-check scalars; melting `≥ 0` check absent at `engineering.rs:313-317`. Pack reload adopts any `Ok` parse (`creeer_client/src/content.rs` reload path), so bad data is reachable, then panics deep in the thermal solver. |
| 13 | CONFIRMED | `formula.rs:89-101,128`: malformed number consumed then `unwrap_or(1.0)`; zero counts stored (`:47-49`) making `mass_fraction` NaN (`:64-67`). Geology parses formulas from data (`rocks.rs:145`); shipped formulas are well-formed — pack data reaches it. |
| 14 | CONFIRMED | `elements.rs:62` divides by |h| = 0 for radial states; system-view callers compute elements from live relative state (`system_sim.rs:264`, `system_ui.rs:278`), and a ship at rest relative to its primary is a reachable state. Display/round-trip NaN, no crash. |
| 15 | UNREACHABLE | Mechanism real (`dry.rs:68-81,118-124` handles one crossing, remainder step unchecked), but no shipped topology drains two tanks in one step: powerhouse lower basin only fills (`powerhouse/build.rs:53-97`), waterworks/fluids benches have a single tank. Needs a future multi-tank network. |

### CONFIRMED findings, ranked by what a player would notice first

1. **#2 Gas mass creation** — the bench's own "unaccounted" ledger grows visibly the moment demand exceeds capacity; the same booking would corrupt any future gas network in the player loop.
2. **#9 Definition hang** — loading a pack with a degenerate system definition freezes the loading thread forever instead of erroring (when triggered, the most total failure here).
3. **#1 Reactor phantom energy** — run a lab electrolysis cell dry and hydrogen/joules keep appearing from nothing; visible in the lab/powerhouse books.
4. **#3 Battery overcharge** — the solar bench's battery level climbs past 100 % and the extra charge is later delivered free; visible on the bench plot.
5. **#6 Tracer desync after a dry cut** — dye/warmth stops matching the water level in the tank after it first runs dry (bench-visible, silent in the ledger).
6. **#4 Frozen thermal islands** — powerhouse machines restored from abstract mode keep their restored temperature forever instead of relaxing; subtle wrong temperatures, energy vanishing on skipped steps.
7. **#5 Push impulse shortfall** — every thruster burn starting "now" on a minor body under-delivers Δv (63/64 on the first clipped tick); navigation drifts, no visible glitch.
8. **#12 Non-finite pack data** — a bad pack value loads cleanly, then panics deep in the thermal Cholesky with a misleading message (crash, but requires a broken pack).
9. **#10 Equilibrium λ** — intermediate negative moles in two-solid equilibria; usually rescued by phase revision, occasionally a failed solve in the furnace/bench.
10. **#7 Constant-pressure Jacobian** — wrong Newton steps only; invisible unless convergence fails (then see #1).
11. **#14 Radial NaN elements** — system view shows NaN orbit angles for a ship at rest relative to its primary.
12. **#11 20 K vs 20 °C** — wrong strength/modulus for made-up materials tabulated below 20 °C; shipped data unaffected.
13. **#13 Formula parsing** — malformed mineral formulas from pack data silently become different minerals; zero counts poison element fractions with NaN.

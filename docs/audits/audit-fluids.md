# Audit: fluids (creeer_fluids) and its sim/server use — read-only bug hunt

Scope base: g3 `cbde6ae7` (worktree `creeer-agents/audit-fluids`). This audit fixes
nothing; every finding ends with the failing-first test a `fix-audit-fluids` branch
should write. Laws referenced are `LAWS.md` (2 data-not-constants, 3 conservation,
4 seen = simulated, 9 core bugs, 10 determinism, 11 worst-tick budget, 12 one path /
tests play the game). Worst server tick budget: 5 ms.

**Headline: 0 blockers, 5 major, 9 minor, plus a suspected list.** No confirmed
defect fires in the shipped survival loop today (the powerhouse's three-link pipe
plant, and `Surroundings` air/sea on every body) — each major needs a bench slider,
a constructible-but-not-shipped topology, a crafted data pack, or directed API use.
That is precisely why they matter now: pipe/tracer/gas use is about to enter the
player loop (player-built networks, G3.2 metal/water handling, rotor-flow), where
these paths stop being bench-only.

Confirmed by scratch reproductions (temporary in-crate tests, deleted before
commit; logs in `target/agent-tmp/`: `fluids-test.log`, `fluids-scratch.log`,
`fluids-scratch2.log`, `fluids-s5.log`; existing suites `sim-aero.log`,
`sim-hydro.log`).

---

## Major

### M1. Gas demand beyond supply is still booked in full — mass from nothing (old audit #2, still present)

1. **Player sees:** on the gas-line bench, push “city demand” past the line’s
   capacity: the gate pressure collapses to 0, yet the status line keeps counting
   the full demand as “drawn” and the unaccounted mass grows ~35 kg every second
   of bench time. The same booking would corrupt any player gas network.
2. **Root cause:** `crates/creeer_fluids/src/pipes/gas.rs:294` books
   `drawn += demand * dt` unconditionally for every `Store`; `:259` clamps Newton
   pressures to stay ≥ 10 % of themselves per iteration so an unsatisfiable demand
   never reaches a root; `step` returns `converged = false` (`:181, :265`) but the
   books are written anyway (`:270-298`). Caller discards the flag:
   `crates/creeer_client/src/water_bench.rs:241` (`l.net.step(TICK);`, demand
   slider 0–60 kg/s at `:274`).
3. **Failing scenario:** bench line (60 bar supply, 10 stores × 353 m³, 0.3 m ×
   50 km, demand 60 kg/s, dt = 60 s × 200 steps). First principles: Weymouth
   capacity at gate pressure → 0 is ≈ 23–25 kg/s (analytic 22.7 kg/s at
   f = 0.014; measured first-pipe flow 25.2 kg/s), so ≥ 35 kg/s of the demand
   cannot be met once the gate store empties. Expected: drawn ≤ supplied +
   initial pack; unmet demand reported, `converged = false` with no booking.
   Actual (measured): gate pressure 0 Pa, 194/200 steps unconverged, booked
   drawn = 720,000 kg (60 kg/s × 12,000 s in full), stored still 86,692 kg,
   `relative_imbalance = 0.549` — ≈ 3.9×10⁵ kg of phantom exported mass.
   `GasNetwork::carry` (`carry.rs:85-91`) compounds it: it hands the tracer the
   full `demand` as draws regardless of what was actually drawn, so tracer store
   masses drift below the real line pack (eventually negative).
4. **Severity/frequency:** major. Bench-reachable today by slider; no sim/server
   caller of `GasNetwork` exists on this base (grep: only benches/tests), so
   player-loop impact is future. Confidence: high (measured).
5. **Failing-first test:** `unmet_gas_demand_is_not_booked` — the scenario above;
   assert per step: pressures ≥ 0, `ledger().relative_imbalance(stored()) < 1e-9`,
   and booked drawn ≤ supplied + initial pack; assert `step()` reports
   non-convergence without booking the shortfall.
6. **Save/protocol/perf:** none saved (gas networks are bench-built, never
   persisted). Perf: see minor m8 (gas step’s fixed 50 × 40 iteration budget).

### M2. A demand junction cut off from every reservoir/tank gets head −demand/10⁻¹²

1. **Player sees:** shut both valves around a tap that is drawing water: the tap’s
   head (and any gauge/probe reading it) plunges to −2×10⁹ m (−2×10¹³ Pa) in one
   step and stays there; the energy books record −3.9×10¹⁰ J exported. A
   controller reading that head (logic `Probe::Head`, `controls.rs:94`) sees
   nonsense forever.
2. **Root cause:** ungrounded junctions are regularised with a 10⁻¹² diagonal
   touch (`liquid.rs:182`, `grounded()` at `:308-333`), but a junction’s balance
   still forces its full `demand` out (`liquid.rs:176`, rhs `−demand`). With no
   link conductance left, head = −demand/10⁻¹². The comment at `:179-181`
   acknowledges a 10⁻¹² m³/s-per-metre leak for the demand-free case; with demand
   the same touch *amplifies* demand by 10¹² instead. Booking then multiplies the
   absurd head by demand (`liquid.rs:283`).
3. **Failing scenario:** reservoir (H = 5) — shut valve — junction
   (demand 0.002 m³/s), `step(1.0)`. Expected (first principles/EPANET): an
   isolated demand is simply unmet; head is indeterminate/dry (≈ elevation,
   pressure ≥ 0 gauge at a dry tap), exported energy ≥ 0 and ≤ demand·ρg·H·dt.
   Actual (measured): head = −2.000000×10⁹ m exactly as −0.002/10⁻¹² predicts,
   pressure −1.958×10¹³ Pa, `converged = true` in 1 iteration, ledger exported
   = −39,156,384,386 J, `relative_imbalance = 1.0`.
4. **Severity/frequency:** major. Mechanism certain and measured. No shipped
   topology isolates a demand junction today (powerhouse junctions have
   demand 0; town/house benches stay grounded through their tank), but it is
   constructible in-crate and is the first thing a player-built network with
   shuttable valves + open taps will do. Frequency today: bench/API only.
5. **Failing-first test:** `a_cut_off_demand_is_unmet_not_a_billion_metres` —
   scenario above; assert head ≥ elevation − tolerance (or a documented dry
   value), exported energy ≥ −1e-9, `relative_imbalance < 1e-9`; second case:
   demand junction in a component with no reservoir/tank but with internal links.
6. **Save/protocol/perf:** probe/head readings feed logic (`controls.rs`); a
   saved powerhouse-like plant would persist the absurd head via tank stocks
   only if a junction became a tank — junction heads are not saved. No perf
   impact (1 iteration).

### M3. `carry()` after a dry cut moves tracer by only the final substep’s flows (old audit #6, still present)

1. **Player sees:** run the waterworks tank dry (pump off, valve open), then look
   at the dye: the tank’s water is gone but its dye mass stays at the pre-dry
   value — dye/temperature permanently desyncs from the water level after the
   first dry-out, while the dye ledger still “closes”, so nothing reports it.
2. **Root cause:** `dry.rs:88-124` steps to the dry moment (secant), then steps
   the remainder dry; only the *final* flows survive in `links[].flow`.
   `carry.rs:41-58` then applies those final flows for the whole dt:
   `tracer.step(&flows, &draws, dt)`.
3. **Failing scenario:** single tank (1 m², floor 0, 0.5 m of dyed water) over a
   50 mm orifice to a reservoir 3 m below its floor, one `step(60)` +
   `carry(60)`. Torricelli: dry at ≈ 31.9 s
   ((√3.5−√3)/(a·√(g/2))). Expected: tracer tank mass ≈ ρ·A·(head−floor) ≈ 0.
   Actual (measured): head = 6×10⁻¹⁵ m (correctly dry), tracer tank mass =
   499.1 kg (unchanged — final flows ≈ 0 applied to all 60 s), i.e. a full
   step’s worth of dye (≈ 500 kg of water) stranded in an empty tank.
   Bench-reachable: `water_bench.rs:220-221` (`tick` then `carry(h)`), tank
   draina ble dry via the pump/valve sliders; `fluids_bench.rs:146-147` same shape.
4. **Severity/frequency:** major (silent wrong content; the bench’s own dye
   imbalance at `water_bench.rs:318` stays 0, hiding it). Confidence: high
   (measured; mechanism identical to old audit #6).
5. **Failing-first test:** `carry_after_a_dry_cut_moves_only_the_water_that_left`
   — scenario above; assert `tracer.mass(tank) ≈ ρ·A·(head − floor)` within
   1e-6 relative after the dry step, and that downstream received the pre-cut
   segment’s dye.
6. **Save/protocol/perf:** tracer state is never saved today. Perf: fix records
   substep segments and replays them — O(segments) extra in carry only on
   dry-cut steps.

### M4. Atmosphere layers may cross 0 K: pressure/density become NaN and poison every aero force

1. **Player sees:** load a planet (data pack) whose temperature profile reaches
   0 K in some layer: every body in the air gets NaN density/sound, drag forces
   go NaN, and bodies silently vanish into NaN positions — no error at load.
2. **Root cause:** nothing checks layer temperatures stay positive.
   `crates/creeer_terrain/src/air.rs:74` validates only surface pressure/
   temperature > 0, rising tops, and fraction sums. `crates/creeer_fluids/src/
   atmosphere.rs:80` extrapolates `t_top = t + lapse·(top − base)` unchecked;
   `:156-162` then computes `(t1/t0)^(non-integer)` — `libm::pow(negative,
   fractional) = NaN` — and `:122-136` propagates it (`density = pM/RT`).
   `Atmosphere::new` succeeds with NaN layer pressures baked in.
3. **Failing scenario:** lawful-per-validator data: surface 288.15 K, one layer
   (top 20,000 m geopotential, lapse −0.02 K/m). T crosses 0 at H = 14,407.5 m.
   Expected: load-time rejection naming the layer. Actual (measured):
   `at(H=10,000)` fine (T = 88.15 K); `at(H=14,407.5)` T = −0.00, p = NaN,
   ρ = NaN; `at(H=15,000)` T = −11.85 K, p = ρ = NaN — and every
   `Surface::force`/`linearised` reading it returns NaN via
   `creeer_sim/src/aero.rs:156`. Programmatic `AtmosphereData` (benches/tests
   construct it directly) bypasses even the existing checks; composition not
   summing to 1 also silently scales `molar_mass` (`atmosphere.rs:70-74`).
4. **Severity/frequency:** major when triggered (whole-world corruption, no
   panic to notice). Requires a pack/profile no shipped planet has (shipped
   profiles stay ≥ ~180 K). Confidence: high (measured + IEEE pow semantics).
5. **Failing-first test:** `atmosphere_layers_stay_above_zero_kelvin` — build the
   data above (and a −0.02-lapse-to-20 km variant through the pack loader);
   assert `Err` naming the layer/temperature. Companion: non-summing
   programmatic composition is rejected or normalised in `Atmosphere::new`.
6. **Save/protocol/perf:** atmospheres are rebuilt from planet data at load
   (`surroundings.rs:50`), never saved — so a bad pack re-poisons every load
   deterministically. No tick cost to the fix (load-time check).

### M5. A network with nodes but no links panics on its first step

1. **Player sees:** build the first node of a pipe network (a tank, before any
   pipe is laid) and tick it: crash, `index out of bounds: the len is 0 but the
   index is 0` at `liquid.rs:182`.
2. **Root cause:** groundedness reuse (`liquid.rs:139-150`): “same links open”
   is tested as `reach.0.len() == linear.len()` — for a link-free network both
   are 0 (vacuously equal), so `grounded()` is never run, `reach.1` stays the
   initial empty vec, and `reached[i]` indexes an empty slice.
3. **Failing scenario:** one junction node (demand 0.002), no links,
   `step(1.0)`. Expected: no flow, heads unchanged (a lone tank holds its
   level). Actual: panic at `crates/creeer_fluids/src/pipes/liquid.rs:182:46`
   (measured; this is also what a lone tank or lone junction does).
4. **Severity/frequency:** major-latent: crash class, trivially constructible,
   and exactly the state a player-built network passes through while being
   laid out (node before pipes). No shipped topology is link-free (every
   shipped/bench network is built with links before stepping). Confidence: high
   (measured). Note an empty (nodeless) network steps fine — verified.
5. **Failing-first test:** `a_link_free_network_steps` — lone tank keeps its
   head; lone junction with demand keeps its head and books nothing;
   `steps_at_every_tick` agrees. Assert no panic + `relative_imbalance < 1e-9`.
6. **Save/protocol/perf:** none. Fix is the pattern-emptiness guard (compare
   contents/lengths of nodes too, or initialise `reach.1` from `grounded` once).

---

## Minor

### m1. Dry-cutting still handles only the first tank to run dry (old audit #15, still present)

`dry.rs:68-81` picks one tank per step (the earliest crossing — max
(floor−H)/(H_old−H) = min crossing fraction, correct choice), cuts there
(`:88-124`), then takes a single remainder step with the dry set frozen at the
cut. A second tank crossing later in the same step drains below its floor
until the *next* step’s `dry()` catches it. Measured on this base (asymmetric
pair so crossings separate: areas 1 m² and 3 m², 1 m of water each over a
−3 m reservoir, one 300 s step): first tank stops at −8×10⁻¹⁵ m, second ends
at **−0.448 m below its floor** (−1.34 m³ of negative water), ledger still
closing — the symmetric pair passes only because both cross together and the
cut’s dry set catches both. Still **unreachable in every shipped topology**
(powerhouse lower basin only fills; benches have one draining tank), and at
sim rates (dt = 1/60, schedule h ≤ 0.1 s) the overshoot is ≤ millimetres of
level for one step — hence minor, not major as the old audit’s ranking might
suggest today. Fix test (from old audit, still unwritten):
`two_tanks_running_dry_in_one_step_stop_at_their_floors` — the asymmetric
scenario above; assert both heads ≥ floor − 1e-9 and ledger closes.
Save/perf: none; fix loops the cut until no tank is below its floor (cost:
extra `step_once`s only on dry-crossing steps).

### m2. Degenerate inputs panic or silently NaN instead of erroring

A cluster of one-line guards missing at API boundaries (all bench/API-reachable,
none reachable from shipped data/builders):

- **Zero gravity:** `Network::new(water, 0.0)` step “converges” with
  `flow = NaN` (measured): `links.rs` divides by `2g`; NaN flows make every
  convergence comparison false→equal, so `moved` stays 0 and the step reports
  success (`liquid.rs:200-227`). No panic — silent corruption is worse.
- **`colebrook(0, rr)` / `colebrook(-5, rr)` return NaN** (measured;
  `friction.rs:40-64` has no Re guard; internal callers guard Re > 2000, the
  pub API does not). `darcy(0)` is clamped finite (6.4×10¹³) by accident of
  `re.max(1e-12)` — inconsistent pair.
- **Panel with `aspect = 0`** (or area < 0): force = [NaN, NaN, NaN] (measured;
  `coefficients.rs:123` divides by aspect; `wing_slope` at `:62-65` → ∞/∞).
  `Shape`/`Surface` constructors validate nothing.
- **Sphere with zero-viscosity air:** force = −0 (measured): Re = ∞ makes the
  Morrison viscous sum NaN, and `f64::max(NaN, 0) = 0` quietly zeroes the drag
  (`coefficients.rs:161-192`). Right answer is the finite high-Re drag.
- Trace-only siblings (same cluster, not separately executed): gas pipe
  `length = 0` → `k = ∞` in `gas.rs:82`; pump `best_efficiency > 1` or negative
  `speed` set directly on the pub fields → shaft work < hydraulic work (energy
  creation in `book()`, `liquid.rs:264-268`); tank built with head below its
  floor books negative volume via `stored()` (`mod.rs:200-211`). Logic-driven
  settings are clamped (`controls.rs:110-118`), shipped builders are sane.

Fix test: `degenerate_fluid_inputs_are_refused_or_finite` — each case above
asserts either a construction-time error/panic-with-message at the boundary or
finite forces/flows; in particular assert no step reports `converged` with a
non-finite flow. Save/perf: none.

### m3. Tracer step caps substeps at 4096: beyond it, pipe fluid inventory breaks (and carry cost is parts × links)

1. **Sees:** force a short connector pipe to flush > 2048× its holdup in one
   step: the pipe’s fluid inventory (parcels) ends up holding ~9× the pipe’s
   holdup of tracer fluid, and downstream is under-delivered by the same amount
   over that horizon — with every ledger still closing (silent, like M3).
2. **Root cause:** `content/step.rs:35-43`: `parts = clamp(ceil(2·flush), 1,
   4096)`. The half-pipe-per-part exactness argument needs
   `|m|·τ ≤ holdup/2` per part; past the cap a part tries to draw more than the
   parcels hold, `draw()` (`:194-215`) silently takes what exists, and `feed()`
   still adds the full `|m|·τ` upstream (`:105-116`) — parcels accumulate the
   shortfall. Ledgers book actual transfers, so they close; the *inventory*
   (parcels vs fixed holdup) is what breaks.
3. **Scenario (measured):** source→source pipe, holdup 0.196 kg, flow 2 kg/s,
   dt = 3600 s (flush = 36,735). Expected held = 0.196 kg (in = out, pipe
   inventory = holdup). Actual: parts = 4096 (cap), held = 1.7578 kg — 9× the
   holdup stranded in the pipe, mass/dye ledger imbalances 10⁻¹⁷/0 (silent).
   Reachability: needs |flow|·dt/holdup > 2048 — extreme dt or a near-zero
   holdup connector; shipped bench steps (dt ≤ 1 s liquid, 10 s gas carry) stay
   far below. Confidence: high (measured).
4. **Perf (item 6 of the brief):** carry cost is O(parts × (links + nodes)) with
   parts ∝ max flush — one short, fast pipe forces up to 4096 whole-network
   passes per carry (4096 × 4,900 links ≈ 2×10⁷ link visits for the town grid
   if it were ever flushed that hard). Tracer carry has no schedule/rate
   limiting (unlike the liquid step, `schedule.rs`).
5. **Fix test:** `a_pipe_flushed_past_the_part_cap_still_conserves` — scenario
   above at several flushes (10³, 10⁵); assert pipe inventory (held mass) returns
   to the holdup (0.196 kg) when in = out, and downstream received the full
   transported amount; plus a parts-count assertion so the fix can’t just raise
   the cap silently. Save/protocol: none.

### m4. Tracer panics on a directed loop of zero-holdup links

`content/step.rs:184-188` asserts Kahn settling covers every node; a circulating
flow through pumps/valves only (e.g. two pumps head-to-tail, both running the
same way round — a legal hydraulic circulation with no storage change) panics
with “the flow goes round a loop of links that hold nothing” (measured:
flagged panic, documented in the `# Panics` doc at `:30-32`). Documented, but a
crash on a constructible topology; real networks route circulation through
holdup pipes, which is why benches never hit it. Fix test:
`a_pump_loop_carries_content_around` — two zero-holdup links in a rotational
flow (plus a holdup pipe anywhere in the ring); assert step completes and
ledgers close. Save/perf: none.

### m5. Turbine Euler law applied to reverse flow gives forward torque

`links.rs:63-71` + `turbine.rs:38-45`: nothing limits a `Turbine` link to
forward flow (`one_way` at `links.rs:95-100` covers pumps/check pipes only).
Measured: reservoirs 0 m → turbine → 20 m gives flow −0.0316 m³/s (backwards),
stall torque **+399 N·m** (ρ·a·Q², sign-blind), slope **+0.710** (torque *grows*
with shaft speed; at ω = 100 rad/s, T = +470 N·m). The books close (verified
algebra: shaft work = ρgQ·h_euler with both factors negative), so this is wrong
sign physics, not energy creation: water backing through a forward-swirl runner
should not drive it forward with rising torque. No shipped topology reverses a
turbine (powerhouse inlet sits ~25 m above the basin). Fix test:
`a_turbine_under_reverse_flow_makes_no_forward_torque` — assert torque ≤ 0 (or
link shut) under reverse flow while forward case still passes Euler/runaway
tests. Save/perf: none. **Wave-0 flag:** `g3-rotor-flow` (plan
`docs/plans/g3-trees-later.md`) would put this link in the millrace playing
loop — settle the reverse-flow rule there or here, before flume playtests.

### m6. Hardcoded air constants where the medium should be data (LAWS 2)

- `coefficients.rs:21-23` `GAMMA = 1.4`, `aero/mod.rs:28` `PRANDTL = 0.71`,
  `:32` Sutton–Graves 1.7415e-4 (an *air* constant) are applied to whatever
  `Air` is passed — including sea water (via `sea/mod.rs:80-90` medium) and
  alien atmospheres. `Air` (`atmosphere.rs:20-28`) carries no γ, cp, or molar
  mass, so `heating()` (`aero/mod.rs:180`) invents cp = a²/((γ−1)T) with
  γ = 1.4: for water that is 19,004 J/kg·K against the true 4,186 (4.5×);
  recovery-temperature rise at Mach 2 is 1.714·T (γ = 1.4) vs 1.517·T for a
  CO₂ atmosphere (γ = 1.29) — a 13 % temperature-rise error from the constant
  alone. Supersonic `lift_drag`/`stagnation_cp` have the same baked-in γ.
  Mitigating fact: `heating()` has **no sim caller** today (grep: tests only),
  and Earth-air panels are correct; hence minor. But γ *is* atmosphere data
  (the table at `atmosphere.rs:91-98` already computes it) — carrying it on
  `Air` closes the gap.
- Same class, documented approximations (not counted as defects): bluff
  Cd = 1.0 for every box/hull (`surroundings.rs:17`), added-mass ½ρV for every
  shape (`sea/mod.rs:33`) — both stated in module docs with their references.
- `Liquid::WATER_20C` (`pipes/mod.rs:43-49`) and `Gas::METHANE_15C`
  (`gas.rs:22-29`) are in-code fluid presets; the powerhouse always runs 20 °C
  water regardless of the planet’s ocean data. Presets-as-consts are the
  current pattern (cf. `Section::PLATE`); flagged so the fix branch can decide
  data-vs-preset once, honestly.

Fix test: `heating_uses_the_mediums_own_gamma` — CO₂ Air (γ table-driven) at
Mach 2: recovery ratio within 1 % of 1.517 (not 1.714); water-medium heating
finite and within a factor-2 band of a Whitaker hand calculation. Save/perf:
none (Air gains fields; no wire/save impact — Air is never persisted).

### m7. Powerhouse abstract↔detailed transitions bypass the pipes ledger

`powerhouse/machine.rs:70-74` (`set_amounts`) writes tank heads directly;
`Network::node` is the only path that books `ledger.joined(stored − held)`
(`pipes/mod.rs:165-176`). `Abstract::restore` (`abstraction/snapshot.rs:78-84`)
builds a fresh `Powerhouse` (whose `start` stores were captured at build
heads, `build.rs:264`) and then `set_amounts` — nothing rebaselines either the
pipes ledger `initial` or `house.start`. Consequence (trace): after any
save-load restore or abstract stretch application (`abstraction.rs:276`), the
pipes ledger’s imbalance is permanently offset by ΔPE of the tank-level jump
and `Powerhouse::books()` (`mod.rs:229-249`) reports against build-time stores.
Water *volume* stays correct (amounts are authoritative stocks); only the
energy accounting drifts. No server code asserts the pipes imbalance, so today
it is silent bookkeeping rot, not wrong play. Fix test:
`a_restored_powerhouse_pipes_ledger_still_closes` — snapshot → restore at
different tank levels → assert `relative_imbalance(stored()) < 1e-9` and
`books()` unaccounted ≈ 0. Save/protocol: this *is* the save crossing (see
below); the fix must not add a save version — rebaseline on restore instead.
Perf: none.

### m8. Worst-tick: step cost estimates assume ~2 Newton iterations; dry cuts and unconverged hunts cost multiples

Reasoning (brief item 6), no shipped blow-up measured:

- `schedule.rs:47-62` estimates a step as 2 law evaluations + 1 factorisation +
  5 solves, from structure alone (deliberately machine-independent). Observed
  worst in scratch hunts: 14 iterations on the house network (S9c) — 7× the
  assumed count — inside the 60-iteration cap (`liquid.rs:18`). A transient
  (valve slam, pump start) on an every-tick network therefore spikes the tick
  by up to an order of magnitude over estimate; every-tick networks are small
  (share ≥ 10 µs at min-spec estimates), so absolute impact today is tens of
  µs — but the estimate’s headroom is spent silently.
- A dry-crossing step costs up to 8 secant `step_once`s + 2 (`dry.rs:108-124`)
  inside one tick/call. On a slow (worker) network this is fine until
  `take_pending` (`schedule.rs:146`): `recv()` **blocks the tick thread** if
  the worker overruns its interval — worst tick then equals the step duration,
  unbounded by the 5 ms budget for a sufficiently large network.
- Gas `step` (`gas.rs:213,98`) runs up to 50 outer × 40 inner Newton iterations
  with finite-difference slopes (each inner iteration: 2 Colebrook-grade
  friction evaluations) and has no schedule at all — currently bench-only
  (dt = 1/60, 10 pipes), but the fixed iteration product is ~10³× a liquid
  step per pipe in the worst case.

Fix test: `a_dry_cut_step_stays_inside_its_schedule_share` (town grid forced
dry at its slowest rate; assert worker finishes within its interval under the
bench’s timing harness) and an iteration-count regression pin in
`fluids_bench`. Save/protocol: none.

### m9. Server-side underwater aero uses air for body shapes (tiny double drag; bench/server divergence)

`surroundings.rs:169-172` calls `aero::push(sky, None, …)` — the sea-aware
branch (`aero.rs:148-155`, water medium for submerged surfaces) is never taken
on the server; the client bench path (`physics_fluids.rs:243`) passes
`Some(sea)`. Server-side, a submerged body’s per-shape bluff/sphere frame still
books an *air* drag (sea-level density, full surface/4 area) on top of the
floater’s water drag. Magnitude ≈ ρ_air/ρ_water ≈ 0.12 % of the water term —
physically wrong sign of tidiness, numerically negligible; panels (the only
surfaces where the medium really matters) are not created server-side at all
(`surroundings.rs:255-286` builds Sphere/Bluff only). Client prediction uses
the same `Surroundings` (`predicted.rs:174-176`), so prediction and server
agree; only the sandbox bench diverges. Fix test:
`a_submerged_shape_gets_no_air_drag_on_the_server_path` — sunken box at
2 m/s: total drag equals floater drag alone within 1e-6. Save/perf: none.

---

## Suspected, unverified (not findings)

- **Liquid step commits unconverged states.** `step_once` calls `book()` and
  returns the last iterate regardless of `report.converged` (`liquid.rs:236-245`);
  `Powerhouse::tick` discards the report (`powerhouse/mod.rs:166`). Scratch
  hunts (pump slam 0→1.2→0 against check pipe, valve slam dt = 5, house network
  ×50) all converged (≤ 14 iterations) — no shipped trigger found. If one is
  found, junction volume balance leaks silently (books still close by
  construction, `liquid.rs:256-259`). Gas analogue is M1 (proven).
- **Stale-rate premature convergence.** The `predicted` exit
  (`liquid.rs:223`) trusts last step’s quadratic-contraction rate on a new
  step’s first iteration; a regime change (valve opened) invalidates the
  estimate. Bounded by the same bookkeeping argument as above; no scenario
  produced a wrong-but-converged step in scratch runs.
- **`eigen::positive_part` repeated-eigenvalue edge.** For a repeated eigenvalue
  the cross-product eigenvector (`eigen.rs:57-68`) can return zero →
  `normalize_or_zero`, leaving a negative eigenvalue in the “damping” matrix.
  Existing tests cover repeated cases (`aero/tests.rs:234-257`) and pass; the
  gap needs a rounding-level coincidence (middle eigenvalue computed ≥ 0 while
  low == middle < 0). Dashpot consumers assume PSD.
- **Surroundings water restore alignment.** `restore()` zips saved added-mass
  values onto floaters in build order (`surroundings.rs:106-114`); correct for
  an unchanged world, silently misaligned if shapes change between save and
  load (pack update). Codec itself is `audit-save-net`’s; named here because
  the fluids state crosses there (see crossings).
- **Zero-area isolated tank is singular** (diag 0, no touch since tanks count
  as grounded): trace-only — the link-free panic (M5) fires first on the
  tested path; with a shut-valve link attached the Cholesky `expect`
  (`liquid.rs:194`) is the predicted failure. Unverified by execution.
- **Gas `flow()` slope at m ≈ 0:** central difference with
  d = 10⁻⁷·max(|m|, 10⁻⁹) (`gas.rs:99-109`) can return a garbage/zero slope →
  `dm_ds` huge → singular Jacobian panic. No trigger observed (gas tests pass);
  the `.max(1e-300)` guards turn sign errors into infinities rather than
  fallbacks.

---

## Old-audit reconciliation (`docs/audits/bug-hunt/chem-fluids-electric.md`)

Fluid-relevant findings only. Its chem (#1 reactor, #7 Jacobian, #10 equilibrium),
electric (#3 battery, #8 diode), orbit (#5 push, #9 definitions, #14 elements),
thermal (#4 islands) and materials (#11 20 K, #12 non-finite data, #13 formulas)
parts are **out of scope here** and not covered — they belong to their own audits
(and #12’s materials-validation hole is in `creeer_materials`, not fluids; M4 is
the fluids/terrain analogue for atmosphere profiles).

| Old # | Verdict on g3 `cbde6ae7` | Evidence |
|---|---|---|
| #2 gas demand booked in full | **Still present** → M1 | `gas.rs:294` unchanged shape; measured imbalance 0.549 (S1) |
| #6 carry after dry cut | **Still present** → M3 | `dry.rs:88-124` + `carry.rs:41-58`; measured 499.1 kg stranded (S6) |
| #15 two tanks dry in one step | **Still present, still unreachable shipped** → m1 | `dry.rs:68-81,118-124` unchanged; shipped topologies single-draining-tank |
| “Fluids friction, liquid GGA signs, gas p² law, atmosphere hydrostatic signs, aero coeffs/eigen: check out” | **Re-verified** | Algebra spot-checked (loss slopes, GGA assembly, p² law, ΔH profiles); full fluids suite + sim aero/hydro suites pass (below). One new suspected edge in eigen (above) |
| “Schedule rates derive only from structure; no HashMap in crate” | **Re-verified** | `schedule.rs` unchanged in substance; grep: no HashMap/HashSet in `creeer_fluids`; rayon `collect_into_vec` order-preserving (`liquid.rs:122-129`) |

Context change since that audit: its scope note (“F-domain crates not yet in the
player loop”) is now stale for liquid pipes + aero/sea — the powerhouse (F6.8)
and `Surroundings` run every server tick (`world/step.rs:13,31`). Gas networks
and tracers remain bench-only (no `creeer_sim` caller — grep-verified).

## Save / protocol crossings (named, not audited — `audit-save-net` owns codecs)

Fluid state that crosses a save or the wire today:

1. **Added-mass water per floater:** `Save.water` + `ParkedBody.water`
   (`crates/creeer_server/src/world/persist.rs:54,67`, `regions.rs:102`) ↔
   `Surroundings::water()/restore()` (`surroundings.rs:134-161`). Floaters’
   `added` is the only fluids quantity persisted per body.
2. **Powerhouse tank stocks:** abstract amounts (tank volumes from heads,
   `powerhouse/machine.rs:56-60`) via `Abstract::snapshot/restore`
   (`abstraction/snapshot.rs:53-103`); pipes ledger/solver state is never
   saved (rebuilt in `build.rs`) — see m7 for the rebaseline gap.
3. **Not persisted (rebuilt deterministically):** atmosphere (from planet
   data, `surroundings.rs:50`), aero frames/floaters (from body shapes at
   `meet()`), gas networks/tracers (bench-only, unsaved). No protocol version
   is taken by this audit.

## Direction flags (other tracks’ unmerged work would change these findings)

- **`g3-rotor-flow`** (wave 2, `docs/plans/g3-trees-later.md`): flume turbine
  via the existing pipe/turbine link puts M1-adjacent turbine bookkeeping and
  m5’s reverse-flow question into the mill playing loop; hydro’s
  prepare/finish coupling is the reuse point.
- **Heat/fuel (G3.2 metal pool):** tracer temperature (`of_mixture`/
  `temperature`, `carry.rs:97-119`) entering play promotes M3/m3 from
  bench-visible to player-visible; molten-metal `Liquid` (viscosity ≫ water)
  stresses the laminar/turbulent loss paths (verified sound here).
- **Trees W3-7/W3-9:** born solids change which bodies `Surroundings::meet`
  outfits (more shapes in air/water); m9’s double-drag and the seat of aero
  surfaces follow automatically — no fluids code change expected.
- **Player-built pipe networks (future):** M2, M5, m1, m4 all change from
  constructible-latent to ordinary play (nodes before pipes; valves shut
  around taps; multi-tank plants). Fix before that surface opens.

## Scope covered / not covered

Covered: all of `crates/creeer_fluids/**` (aero incl. coefficients/slope/eigen,
atmosphere + tests, pipes: liquid/gas/dry/schedule/solve/links/friction/turbine/
carry/content + tests); sim crossings `aero.rs`, `hydro.rs`, `controls.rs`,
`powerhouse/**`, `surroundings.rs` (air/sea driver), `sea/couple.rs` +
`sea/volume.rs` couplings only where `aero.rs`/`Surroundings` cross them;
server callers by grep (`world/step.rs`, `world/regions.rs`,
`world/persist.rs`, `world/machines.rs`, `predicted.rs`); terrain atmosphere
validation (`air.rs`) as M4’s cause. Bench callers read as reachability
evidence (`water_bench.rs`, `fluids_bench.rs`, `physics_fluids.rs`).

Not covered: `creeer_chem` transport/kinetics internals (Wilke mixture behind
the atmosphere table — spot-checked only via atmosphere tests), materials
species data, physics-solver dashpot/AddMass internals, sea `volume.rs`
geometry beyond the coupling spot-checks (sphere cap and box polyhedron
algebra verified; hull winding rests on `sea/tests.rs` hull case passing),
thermal/electric/mech internals inside the powerhouse, save/net codecs,
client rendering, trees/solids/felling and physics detect/hull/joint code
(excluded by brief), chem/electric/orbit/materials items of the old audit
(named above).

## Verification

All runs release, logs in `target/agent-tmp/` (compile queue waits included;
runs launched detached and polled from logs per brief):

- `cargo test -p creeer_fluids --release` → **45 passed, 1 failed, 1 ignored**
  (`fluids-test.log`). The failure is scratch S2b hitting M5’s panic (its
  output is M2+M5 evidence). The ignored test is the pre-existing
  `schedule_tests::calibrate` bench, untouched.
- Scratch suite (temporary, deleted): `fluids-scratch.log` (parallel,
  interleaved prints) and `fluids-scratch2.log` (serial, clean prints) —
  S1–S14 as cited per finding.
- `cargo test -p creeer_sim --release aero_tests` → **5 passed**
  (`sim-aero.log`). `… hydro_tests` → **2 passed** (`sim-hydro.log`).
- `cargo xtask fast` deliberately not run (docs-only diff; lead gates at merge).

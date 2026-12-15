# ADR-0070: Fluids audit fixes (M1–M5, m1–m9)

- **Status:** Proposed (branch `fix-audit-fluids`; lead assigns the number at
  merge). Implements the confirmed findings of `docs/audits/audit-fluids.md`
  (g3 `56fd3c6c`). One failing-first test per finding (commit `95eac95c`),
  names from the audit's §item-5s. **No save or protocol version change**
  anywhere: `Air` is never persisted, the powerhouse rebaselines instead of
  bumping, gas networks and tracers remain unsaved bench state.
- **Laws served:** 2 (medium data on the medium), 3 (nothing from nothing —
  unmet demand is not booked mass), 4 (the bench and the server are the same
  path), 9 (core bugs fixed with reproducing tests), 10 (determinism — every
  new ordering is by index, never by timing or hash), 11 (worst-case costing),
  12 (one path: dry junctions, signed turbine torque, sea-aware surroundings).

## Prior work

| Source | What it does | Taken |
|---|---|---|
| EPANET (Rossman, EPA/600/R-94/057) — the model this crate already follows | A demand node cut off from supply is simply unmet; its head is indeterminate/dry, never a demand amplified through a regularisation. EPANET's Lagrangian tracer places fluid by the flows that actually occurred over each substep. | **Dry semantics (M2)** and **segment replay (M3)** in EPANET's terms, inside our GGA/step structure. |
| Weymouth / Panhandle pipeline equations (`gas.rs` module doc) | Line capacity at a collapsed gate pressure is finite (≈25 kg/s on the bench line); demand past it is unmet, not supplied. | **M1**: a non-converged step books only its solved draw; the shortfall is the unmet demand, reported, never mass. |
| US Standard Atmosphere 1976 (NOAA/NASA/USAF), as the pack data is written | Layer temperatures stay hundreds of kelvin above zero at every shipped top (51 km: 270 K; mesosphere tops ≈180 K). | **M4** load-time refusal naming the layer, in both the pack validator and `Atmosphere::new`. |
| Sutton & Graves (NASA TR R-376); Whitaker's sphere correlation | Air hypersonic stagnation heating constant; sphere Nu correlation needing the medium's cp for its conductivity. | Kept as **documented air/gas presets** (m6); the medium's own γ/cp now feed both. |
| Dunlop/EPANET transition interpolation, Colebrook–White (`friction.rs`) | Laminar 64/Re at Re→0 is the finite limit of every law here. | **m2**: Colebrook at Re ≤ 0 answers with that laminar limit, finite as `darcy(0)` already did. |

## Decision (the track lead's, as taken)

- **M1 — gas demand past capacity.** After Newton's loop, pipe flows are
  re-evaluated at the solved pressures and each store's solved draw is
  `demand − residual`, clamped to `[0, demand]` (the constrained solution at a
  collapsed gate: `inflow + stored/dt`, which is `< demand` exactly when the
  unconstrained root is at negative pressure). Only that is booked;
  `converged = false` reports the shortfall. `GasNetwork::carry` passes the
  actually-drawn rates. The water bench surfaces non-convergence in its status
  line ("demand not met") instead of discarding the flag (`water_bench.rs`).
- **M2 — cut-off demand is dry.** Where `grounded()` lives (`liquid.rs`): a
  junction joined by open links to no reservoir or tank is dry — its demand is
  dropped from its balance and its books, and the 10⁻¹² touch holds its head at
  its elevation (zero gauge pressure). **M5** with it: the groundedness cache
  requires its nodes' vec to be present, so a link-free network computes it
  instead of indexing an empty one.
- **M3 + m1 — dry cuts recorded and looped.** `Network::step` loops the cut
  until no tank is below its floor (m1's second tank included), recording each
  accepted piece's (dt, flows, actually-drawn demands). `carry` replays the
  pieces in order. Cost is O(segments) in carry, only on dry-cut steps; a
  normal step records nothing. Tanks' demands in `carry` are the actually-drawn
  ones (`last_demands`), so a dry junction's unmet demand carries no tracer.
- **M4 — atmospheres stay above 0 K.** Both validators refuse, naming the
  layer: `creeer_terrain::air` (pack loader, `layers[k]` with its top
  temperature) and `Atmosphere::new` (layer temperatures ≤ 0, a surface at
  ≤ 0 K or ≤ 0 Pa, non-rising tops, negative/non-finite fractions, and a
  programmatic composition not summing to 1 — refused, not scaled).
- **m2 — degenerate inputs.** Zero gravity panics at `Network::new` with its
  reason (heads are per-unit-weight potentials). Colebrook at Re ≤ 0 or ∞ is
  finite (laminar limit / Re clamped at 10¹²). A panel of zero aspect gives
  zero force and damping (finite) at the `Surface` boundary and in
  `wing_slope`/`lift_drag`. A sphere at infinite Re takes the correlation's
  finite high-Re limit (≈0.25) instead of Morrison's ∞/∞ → 0 drag.
  *Trace siblings:* a gas pipe of non-positive length/diameter panics at
  `GasNetwork::pipe` (its constructor exists). A pump's `best_efficiency > 1`
  or negative `speed` set on the pub fields, and a tank built below its floor,
  have no setter to guard and no shipped builder does either — **reported,
  not guarded** (inventing a panic there could break sanctioned builders;
  logic-driven settings are already clamped in `controls.rs`).
- **m3 — flushed past the part cap.** The 4096-part cap stays. Within a part, a
  holdup pipe's parcels give what they hold; the shortfall is pass-through
  fluid, pending to the downstream node next part (credited after the last),
  and only the retained remainder is fed — so the pipe ends holding its
  holdup at any flush, and downstream receives the full transported amount.
  **m4 — pump loops.** Kahn settling appends a zero-holdup cycle's nodes in
  index order; transfers to already-settled nodes are deferred one part and
  credited after the last. No panic, books close.
- **m5 — turbine signed law.** Torque `ρ·a·Q·|Q| − ρ·|Q|·r²·ω` and the Euler
  head `T·ω/(ρgQ)` of it, in both `turbine.rs` and `links.rs`. Reverse flow:
  stall torque and slope ≤ 0. Forward flow: byte-identical Euler's equation,
  stall and runaway tests unchanged. No mech/rotor file touched.
- **m6 — γ and cp on the medium.** `Air` gains `gamma` and `cp` (from the
  atmosphere table in `at()`; the sea medium supplies water's own cp = 4186
  J/kg·K, γ = 1). `heating()` takes its stagnation rise `v²/(2·cp·T)` from
  `cp` (identical to `½(γ−1)M²` for an ideal gas, correct for water), and the
  supersonic laws take `gamma` (`stagnation_cp(m, gamma)`,
  `lift_drag(…, gamma)`, the slope's panel likewise). PRANDTL and Sutton–Graves
  stay documented air/gas presets. `Liquid::WATER_20C` / `Gas::METHANE_15C`
  **stay named const presets**: moving fluids to data packs is out of scope
  here (it would collide with the running packs branch's data files) — stated
  honestly, decided once, revisit with that branch.
- **m7 — restore rebaselines.** `Network::rebaseline()` moves the pipes
  ledger's starting store so the books close at the tanks' present levels;
  `Powerhouse::set_amounts` calls it and rebaselines `start.water`. Restore
  and abstract stretches write levels in; the jump is absorbed into where
  counting started, never booked as flow. No save version bump.
- **m8-partial — worst-case costing.** `schedule.rs` costs
  `WORST_ITERATIONS = 19` law evaluations and `2·19−1` solves per step (first
  iteration's direct solve plus PCG's two per later iteration), one
  factorisation. Measured basis: the pin test (house swing + pump restart +
  tap slam) peaks at 19; the audit's hunt saw 14; `calibrate` town averages
  ~2/step (99 in 50 steps, step 1588 µs, nnz 38,271, flops 617,056). At the
  new costing the town's worst step (≈14.4 ms min-spec estimate) fits no rate
  and takes the 10 Hz fallback; the house (≈38 µs) likewise picks 6 ticks;
  the powerhouse (≈8.6 µs < its 10 µs least share) still steps every tick.
  **Deferred, by lead decision:** the blocking `take_pending`/`recv()`
  redesign (pending a powerhouse-owner decision) and a dry-cut
  schedule-share timing test — the suite has no timing harness (`calibrate`
  is ignored and print-only), so the iteration count is pinned instead and
  the harness gap recorded here for the lead to reconcile.
- **m9 — server sea branch.** `Surroundings` passes its sea to `aero::push`
  as the bench does. In `aero.rs` the sea-aware branch takes water as a
  panel's medium (fins/rudders), while a submerged sphere/bluff hull frame
  books nothing — the sea's floaters carry that hull's drag on the same
  shapes. A sunken box's total drag is the floater's alone.

## Measured and rejected

| Experiment | Measured | Verdict |
|---|---|---|
| Raise the tracer part cap past 4096 (m3) | Cost is O(parts × (links+nodes)): uncapped flush 10⁵ ⇒ 2×10⁵ whole-network parts; at the town grid's 4,903 links the capped cost is already ≈2×10⁷ link visits. | **Rejected.** Pass-through within the cap instead: flush 10⁵ ends holding 0.196 kg at exactly 4096 parts. |
| Book the unclamped solved gas draw (M1) | At a boundary (collapsed gate) the unclamped draw is `inflow + stored/dt < demand` exactly when the root is negative; elsewhere converged steps draw exactly `demand`. | Clamp to `[0, demand]` kept: inactive at every solved step in the test, so the books still close to <10⁻⁹ every step. |
| Cost schedules at a typical step's 2 iterations (old m8) | Pin scenario peaks at 19 iterations in one step; a pump restart alone re-factors and re-solves a whole transient. | **Rejected.** Costed at 19; rates for house/town fall to 10 Hz worst-case, powerhouse unchanged. |
| Sea-density aero frame for a submerged hull (m9 first reading) | Would roughly double the floater's drag (same shapes, same Cd·A), failing "total = floater alone". | **Rejected.** Panels take the water medium; hull frames book nothing submerged. |
| Turbine: clamp reverse torque at 0 only (m5 alternative) | Leaves the slope positive (torque growing in ω) and the head law inconsistent with `T·ω = ρgQ·h`. | **Rejected.** Full signed law in curve and head law; forward unchanged. |

## Deferrals and known limits (for the lead; not `future-improvements.md`)

- m8 blocking `take_pending` scheduler redesign — pending the
  powerhouse-owner decision (scope-out by the lead). The estimate now admits
  the worst step; making `take_pending` non-blocking is the remaining half.
- Dry-cut schedule-share timing test — no harness in the suite; iteration
  counts pinned instead (`newton_iterations_stay_inside_the_estimated_worst_case`).
- m2 trace siblings not guarded (pump pub fields, tank below floor) — see m2
  above.
- `Liquid::WATER_20C` / `Gas::METHANE_15C` const presets stay (see m6).
- Out of scope untouched, per the brief: the audit's "Suspected, unverified"
  list, m6's documented bluff-Cd/added-mass approximations, save codecs /
  `persist` / regions.

## Evidence

Red (base `56fd3c6c`, commit `95eac95c`): head −2.0×10⁹ m (M2), panic at
`liquid.rs:182` (M5), 499.105 kg stranded (M3), tank at −0.448 m (m1),
converged-with-NaN at zero gravity, stall torque +399.28 N·m (m5), CO₂
recovery 1.714 (m6), NaN layer pressure baked in (M4). Green: fluids 46
passed; terrain pack test, powerhouse restore, surroundings submerged and
water-heating tests pass; `cargo xtask fast` status in `AGENT_REPORT.md`.

## Round 1 addendum (review `REVIEW.md` 12:24, FIX FIRST)

- **Item 1 (blocker) — a Mix's final slug.** Round 0's final credit set a Mix
  recipient's content ratios but neither forwarded nor booked the arriving
  slug (Source/Store recipients were exact, which is all the round-0 tests
  exercised). Measured red at `aefc949c` (test commit `3c731642`): flush
  10⁵ into a Mix, dye relative imbalance 2.34e-4 with mass closing by a
  phantom first-part forward; a one-part pump loop deferred into a Mix, dye
  imbalance 0.5 (held dye 18.18 kg against 28). Fix (`content/step.rs`): a
  Mix forwards at most what reached it in a part (draws, passing links and
  feeds capped at its inflow — it holds nothing, so forwarding more is mass
  from nothing), its unforwarded rest is deferred credit, and after the last
  part an extra settle forwards the final slug in proportion to its
  outflows' last amounts at the slug's content (Source/Store final credit
  unchanged). Green: both probes <1e-9 on mass and dye, sink/store delivered
  in full; round-0 m3/m4 tests unchanged and green. The extra settle runs
  only when pending/deferred fluid remains.
- **Item 2 (minor) — reverse turbine slope.** The signed reverse head law's
  true slope is negative where Euler dominates, and past shutoff no root
  exists (the law jumps at Q=0); the FLATTEST clamp made Newton report
  `converged=true` at flow = −inf (ω=10 probe, `links.rs`). Fix: in reverse
  flow the linearisation takes the slope's magnitude — the fixed point is
  unchanged where friction dominates (shipped loss 10⁴ at rest converges
  finite, asserted), and where no root exists the step reports
  non-converged with finite flow. Forward branch untouched.

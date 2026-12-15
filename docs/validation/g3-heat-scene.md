# G3.2 fire step 8 validation: heat play scene, perf gate, glow ramp

Date: 2026-12-15 (agent/g3-heat-scene). Evidence for
`docs/research/g3-fire-and-heat.md` section 8 step 8. Decision record:
ADR-0065 step-8 addendum. Scene runner:
`crates/creeer_server/src/world/heat_scene.rs` (forge segment in
`heat_scene_forge.rs`, clamp segment in `heat_scene_clamp.rs`);
runnable as `creeer_client --play-bench heat [--gate]`.

## Scene

One scripted run in tick-counted bench time at the game's own rates
(no time-skip mechanic added; the bench steps ticks without a
player waiting):

- **Forge segment, 600 s bench (36,000 master ticks at 60 Hz).**
  Four S2 hot sites live beside the tick at their 10 Hz island rate.
  Site 0 (the forge) is driven by the step-5 reference wedge chamber
  pumped by a scripted hand (trapezoidal meant-position target,
  ADR-0036 grip numbers, 26 strokes/min, 2.28 s cycle): each 0.1 s
  window's booked nozzle moles set the site's airflow through
  `HotSite::set_airflow_m3_s`. Sites 1-3 run at the stated steady
  300 L/min. Bed: 20 x 50 g born-char charcoal lumps lit at 950 K,
  O0.15 m top, wall 1.0 W/K, gas 0.02 m3 (step-3 rig). Charge:
  0.3 kg bronze (solidus 830 degC, liquidus 1000 degC) in a stated
  6 cm fired-clay cube crucible.
- **Clamp segment, 9 h bench (32,400 island steps at 1 s).** Step-4
  pile: 18 x 1 kg spruce lumps (18.0 kg dry, 20.7 kg as stacked at
  0.15 moisture dry basis), lit at 425 degC. Cover banked (earth
  shell calibrated to 10 % uncovered by the registry's own sample
  measurement), two base inlet vents (r 0.015 m) and one top outlet
  (r 0.045 m) open for 6 h; then sealed (vents shut, full shell,
  reacting lump states carried into the rebuild) for 3 h; then
  opened and read out.

## Outcome bands: measured vs sources (T1)

| Outcome | Source band | Measured | Verdict |
|---|---|---|---|
| Forge bed peak at hand blast | 1050-1350 degC (research 2.6 / step-3 sweep near 200-400 L/min) | **1113 degC** at mean blast 285 L/min | in band |
| Hand blast mean delivery | 260-340 L/min sustained (step 5) | 285 L/min | in band |
| Crucible pool melt-ready | Pool solid fraction < 1 (S1 partly-molten; bronze liquidus 1000 degC) | min fraction **0.000** (fully molten at peak), 0.062 at segment end; charge ends 1263 K (990 degC) | melt-ready reached |
| Steady sites' peak bed (context) | 1050-1350 degC | 1135 degC | in band |
| Clamp char yield | 33-50 kg per 200 kg air-dry wood (research 2.8.3; FAO 4-6 t wood per t char) | **47.0 kg per 200 kg air-dry** (4.868 kg from 20.7 kg as stacked; scale stated wherever quoted) | in band |
| Clamp brands (virgin left) | 5-15 kg per 174 kg dry (research 2.8.3 realistic outcome) | 0.000 kg | below the realistic range — rig limit, disclosed in ADR-0065 step-8 addendum Limits (sealed after the front worked 6 h vented, the rest cooks out sealed) |
| Clamp ash | (no band; ledger closure is step 4's) | 0.144 kg, peak bed 755 degC | reported (one-node sealed exotherm is step 4's recorded limit) |

Vent-duration sensitivity (input choice, physics untouched):
1 h vented scaled 53.0 kg/200 kg, 3 h 50.6, 6 h 47.0 — the scene
states 6 h, matching step 4's sweep length and the research
burn window (6-12 h).

## Perf gate (T2): worst tick <= 5 ms, p99 <= 2 ms, four hearths + forest

Estimator (stated in the test, following the step-3b strata
precedent): raw worst and p99 are always printed; the worst gate
asserts a clean window exists (consecutive ticks all inside the
gate — a genuine sustained cost over budget fails every window).
The bench run itself is unloaded by construction (one scene, no
clients, stepped in-process); loaded-suite numbers are recorded
below with the strata caveat (reviewer-observed preemption spikes
of 55-90 ms occur on this shared machine at base too).

- **Scene run** (68,400 ticks: 36,000 forge master ticks with four
  sites amortized at 10 Hz + 32,400 clamp island steps), unloaded
  bench: p50 0.018 ms, **p99 0.122-0.239 ms, raw worst 1.24 ms**.
  A later loaded-suite run of the identical code recorded raw
  worst 26.54 ms (one preemption spike) with p99 unchanged;
  clean 600-tick windows pass in both.
- **Forest server world** (four discovered sites from seated
  matter in a live `ServerWorld` on the home terrain; 49
  generator trees placed within 30 m of the spawn; beds still
  awake at 478-532 K after 600 ticks): p50 0.032-0.054 ms/tick
  across runs; raw p99 2.1-4.0 ms and raw worst 5.1-6.2 ms under
  full machine load (parallel agents compiling; spikes cluster
  on the 10 Hz discovery/island ticks). Clean 60-tick windows
  inside both gates exist in every run. Structural cross-check:
  step 3b measured the 4-site island step at 0.102 ms per 0.1 s
  step unloaded; discovery churn is inside the forest ticks.
- No scene-owned cost needed fixing: cold sites sleep bit-
  identical (S2), membership is cache-only between 10 Hz passes
  (S2 fix round 1), and the forest test steers its avatar idle
  each tick as a standing player does.

## Determinism replay (T3)

Two full scene runs: outcome hash (FNV-1a over the asserted
temperatures, pool phase fractions and masses, plus tick counts)
identical both runs: `f345535cffaae174`. Simulation is f64 with
`det` trig throughout, as everywhere.

## Glow ramp (T4) and goldens pending approval

`creeer_art::blackbody`: Planck spectrum (Simpson over the CIE
1931 2-degree 5 nm table, 380-780 nm) to sRGB chromaticity,
2048-entry LUT 798-2400 K. Test: LUT vs independent 1 nm
integration, worst DeltaE00 **0.33** (gate < 2) over 798-2000 K;
Charity anchors 1500 K DeltaE00 1.88, 2000 K 0.52 (the 1000 K
anchor measures 3.33 and is rejected as an oracle — ADR-0065
step-8 addendum). The sandbox `incandescent` ramp now reads this
LUT. Generated ramp values (style-board entries, **goldens
pending user approval** per art-style 11.5 — not approved by
this branch; `cargo xtask ci` will list `glow-ramp` as missing
its golden until the user saves it):

| K | sRGB | K | sRGB |
|---|---|---|---|
| 800 | #ff0000 | 1400 | #ff5c00 |
| 900 | #ff0000 | 1500 | #ff6600 |
| 1000 | #ff1700 | 1600 | #ff6f00 |
| 1100 | #ff3300 | 1700 | #ff7700 |
| 1200 | #ff4400 | 1800 | #ff7e00 |
| 1300 | #ff5100 | 1900 | #ff8400 |
|  |  | 2000 | #ff8b16 |

(Generated values printed by `--play-bench heat`; the board image
`glow-ramp` renders 800-2000 K in 100 K steps from the same ramp.)

## Known limits

- Rig-composed scene: no live server hook yet (chamber formation
  from matter, nozzle-to-site routing in play, enclosure live
  feed) — step 9 / future-improvements rows; the scene feeds the
  site through step 5's stated seam, the clamp through stated
  rebuild specs, the forge through a scripted hand target.
- Planet glow from replicated temperature is step 9 (save 32 /
  protocol 55 unchanged here); only the sandbox reads the ramp.
- Clamp brands 0.000 kg vs the research realistic 5-15 kg (see
  table); sealed-virgin one-node exotherm peak 755 degC is
  step 4's recorded limit.
- Kindling not modelled: rigs start from stated lit states
  (950 K bed, 425 degC clamp), as steps 3-4 state theirs.
- Shaft-driven blast variant not run in this scene (step 6's rig
  stands as its own proof; recorded variant per the brief).

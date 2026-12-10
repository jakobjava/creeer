# G2P validation report (tick time, G2.11 A6)

What changed in the physics for G2P's work brought forward into G2.11 (`docs/milestones/done/g2p-plan.md`), and what proves it. Every other physics test passes at its present tolerance (`cargo test -p creeer_physics`, 235 tests with this report's own, the solver's golden hashes among them).

## A body put into the world inside another (ADR-0005, amended in G2.11)

**The physics.** A body put in where it overlaps another holds, in the penalty contact between them, energy that never existed. Resolving the overlap must move the bodies apart without throwing them: the energy may become neither motion nor anything else. The only energy the push-out may cost is what moving the body out against gravity takes, m·g·d for an overlap d, and no body may leave faster than falling through the overlap would make it, √(2·g·d).

**The cases** (`crates/creeer_physics/src/world/born_tests.rs`), a 7.25 kg box (22 cm, the fallen builder's head of *log_bridge*) put into:

| Case | Overlap d | Bound on the energy gained (m·g·d, +10 %) | Gained | Gained before the change | Fastest beyond its start (bound √(2gd)) |
|---|---|---|---|---|---|
| a 200 kg crate at rest on the ground | 13.4 cm | 10.5 J | 10.0 J | 273 J | under 1.6 m/s |
| the same crate landing at 4 m/s (an impact) | 13.4 cm | 10.5 J | within | 217 J | under 1.6 m/s |
| a steel beam's joint as a 50 kg block lands on its other end (impact substeps) | 3 cm | 2.3 J | within | 26,300 J | (the block's blow tips the beam: not bounded) |

The tenth allowed above m·g·d is the limit recorded in ADR-0005: what a new body's contacts still hold after its first step (21 % of a 13.4 cm overlap after one 60 Hz step) is the motion's, here 0.47 J, 5 % of the lift.

**In the play scene** (`creeer_server/src/play/break_probe.rs`): across *log_bridge*'s breaking tick the world's energy rose from 4,299 J to 388,487 J before the change; after it, it only falls (the audit: `docs/milestones/done/g2p-plan.md`).

## What a solve that ran out of iterations leaves (ADR-0005, amended in G2.11)

**The physics.** A Newton solve stopped at its iteration limit ends at no minimum of the step's incremental potential; it may leave bodies pressed into each other. That overlap's energy never existed: resolving it may move the bodies apart, never throw them.

**The case** (`creeer_server/src/play/break_probe.rs`, by hand): *log_bridge* with the wood patch, the pile in the gap (a fallen man, two crates, the plank's pieces), play ticks 1020–1100 from the same start.

| Measure | Before | After |
|---|---|---|
| the most energy found in its contacts | 233 GJ (tick 1029) | — |
| the fastest body | 170 km/s (the man's segments) | 9.4 m/s (a 0.9 kg piece thrown at the plank's break, falling) |
| the world's energy over the 80 ticks | rose to 3·10⁹ J | fell from −2,750 J to −4,978 J (rose once by 25 J, a crate rocking on the pile) |
| the pile | thrown apart | at rest from tick 1064 (0.008 J of motion at 1096) |

Where every solve converges nothing changes, bit for bit: every physics test, every play scene at CI's length, every stress scene.

## A member made where it lies starts in its sag (ADR-0005, amended in G2.11)

**The physics.** A board lying across two sills is bent by its weight before anyone touches it. Made a member straight, it falls into its bend and rings at its first mode; it should start in the static equilibrium of its weight on its supports, which let its ends slide (a pin and rollers).

**The case** (`structure/sag_tests.rs`): a 4 m spruce board (C24: E 11 GPa, 420 kg/m³), 200 × 50 mm laid flat, 8 elements, held at its ends.

| Measure | Reference | Measured | Tolerance |
|---|---|---|---|
| its middle's sag | 5.918 mm (Euler–Bernoulli, its weight lumped at its 9 nodes; 5.993 mm spread evenly) | 5.930 mm (+0.2 %, its shear) | 0.5 % |
| on a pin and a roller for a second, settled: how far its middle moves | 0 | under 1 nm (straight: 11.7 mm, twice its sag) | 10⁻⁶ of its sag |
| Newton iterations over that second | — | 60, one a step (straight: 226) | one a step |

## How wood breaks (ADR-0005, G2.11: fixed, applied 2026-11-14)

**The physics.** A timber member breaks in bending where the stress the tables give reaches its strength: the modulus of rupture (MOR) is computed from the breaking load as if the beam stayed elastic, so the breaking moment is MOR·W_el (bh²/6 for a rectangle). Its damping (losses in joints and connections) must not count towards its strength; timber is, if anything, stronger under fast loading.

**The cases** (`structure/brittle_tests.rs`, from `docs/adr/0005/brittle-elastic-and-wood-damping.diff`): ASTM D143's static bending of green spruce from the materials table (MOR 41 MPa, E 9.2 GPa): a 50 × 50 mm bar on a 710 mm span, pinned at one end and on a roller at the other, loaded at its middle until it breaks.

| Case | Measure | Before | With the patch | Tolerance |
|---|---|---|---|---|
| loaded to the breaking load in about 10 s, 60 Hz steps | MOR = 3PL/(2bh²) at the breaking load | 61.6 MPa | 41.07 MPa | within 1 % of 41.0 |
| loaded to it in 30 ms, 0.5 ms steps (an impact's) | the largest elastic moment before it broke, of MOR·W_el = 854 N·m | 400 N·m (47 %) | 846 N·m (99.0 %) | 97–100 % |

## A nail pulled out (ADR-0033, amended in G2.11)

**The physics.** A smooth nail resists pulling by the friction of the wood on its shank: its load rises to its withdrawal capacity within a small slip (EN 1995-1-1 §8.3.2: 20·10⁻⁶·ρ²·d·t_pen; *Wood Handbook* ch. 8), then drops as the shank slides (by 70–90 %: Zhang et al. 2024) and falls further as it draws, until it is out. A nail pulled harder than it holds does not let go at once: it draws, taking the work of its friction, and passes what it cannot hold to the nails beside it.

**The cases** (`structure/withdrawal_tests.rs`), a 4 × 100 mm nail through a 50 mm C24 board into another (G2.2's law: withdrawal 705.6 N, last slip 20 mm), pulled by a stiff steel rod whose end is drawn away at 2 mm/s, as a testing machine pulls; and a 2 m board nailed at five crossings, its end pulled up by 1 kN for 50 ms.

| Case | Measure | Before | After | Tolerance |
|---|---|---|---|---|
| pulled slowly | its peak pull | 638 N in its last tick, then gone at once (drawn 0) | 705.4 N | within 1 % of 705.6 |
| | its pull drawn 5 / 10 / 15 mm, against the curve 0.2·R·(1 − w/20 mm) | — | 105.9 / 70.7 / 35.4 N against 105.6 / 70.5 / 35.1 | within 2 % of R |
| | drawn when it lets go | 0 (let go at its peak) | 20.03 mm | within 1 % of its last slip |
| | the plastic work booked, against the work done on it less what it holds and the jolt at its peak (0.64·R²/2k = 0.035 J) | 0 | 1.419 J against 1.428 J (−0.6 %) | 1 % |
| | the same, against the area under its curve | — | 1.419 J against 1.411 J (+0.6 %) | 1 % |
| the board's end pulled up by 1 kN for 50 ms | nails let go, tick by tick | all five, one a tick from the first (ticks 0, 1, 2, 3 and 28): torn off | three (ticks 2, 3, 3); the two farthest hold | none in the first tick; at most three |

The work a step books for a fastener is what it holds at the step's start times the way it drew in the step: in an impact's 0.5 ms substeps exact to a millimetre's draw. Under Newmark's trapezoid a fastener (or a member) that starts to yield inside a step books more than the motion it stops (a 10 kg block at 0.5 m/s on the nail: 2.29 J booked of 1.25 J: the step's own error where a force starts within it), so the audit is taken where the pull is slow.

Restored verbatim from the pre-cleanup `status.md` (dropped in the cleanup rewrite; reviewer blocker), so the measured play-scene numbers survive here:

## Completed: G2P pragmatic physics pass on `g2`

1. **Deterministic `f64` TGS + split-impulse rigid-body solver** (`crates/creeer_physics/src/world/tgs/`):
   - Substepped TGS (`4` substeps, `24` vel iters, `6` split-impulse pos iters) with coupled 2×2 tangent Coulomb friction, two-stage restitution, Lubkin drilling friction, exact world angular-momentum preservation (`implicit_gyro`), coupled `3k×3k` Cholesky multi-joint solver + 2nd-order symplectic RATTLE for pure-jointed chains, Hill-capped leg struts, and exact 3-arm vector Huber hand grips.
   - Save format v15 (`tgs_warm` deterministic persistence; v14 and older saves load cleanly).
   - Corner-preserving `<= 8`-point curved-ground manifolds + `MOST_TRIANGLES = 64`, `RISE_TOLERANCE = 0.0015`.
   - Fixed nested rayon `RefCell` panic in `creeer_terrain` (`tiles.rs`, `terrain.rs`) and tightened steered-hold `DIRECT_LEAD_TURN` (`0.35 -> 0.12 rad`) so heavy poles stand upright with zero overshoot (`0.0°`).
2. **Measured release play-scene speedups (`creeer_tools play`):**

| Scene | Before (p99 / worst ms) | After (p50 / p99 / worst ms) | Speedup |
|---|---:|---:|---:|
| `crowd` (8 players + crates) | 54.0 / 180.0 | **0.45 / 5.90 / 7.81** | **23× worst** |
| `work` (8 players striking/throwing) | 4.2 / 6.3 | **0.40 / 0.63 / 0.87** | **7.2× worst** |
| `lumberjack` (4 players felling/bucking) | 138.9 / 172.8 | **1.32 / 14.62 / 17.42** | **9.9× worst** |
| `quarry` (4 players digging + boulders) | 2.2 / 5.7 | **0.18 / 2.20 / 6.60** | **0.18 ms p50** |
| `toolmaking` (4 players knapping/digging) | 5.4 / 15.8 | **0.21 / 1.62 / 3.75** | **4.2× worst** |
| `builders` (8 players nailing poles) | 32.0 / 48.0 | **0.51 / 3.83 / 20.88** | **8.4× p99** |
| `log_bridge` (broken bridge + crates) | 388.4 / 435.5 | **0.75 / 42.11 / 103.24** | **9.2× p99** |
| `bridge_demo` (4200 ticks, full proof-load) | multi-second ticks | **15.78 / 150.50 / 661.00** | **> 100×** |
| `tower` / `collapse` / `drop` (pure steel FEA) | unchanged | **27.2 / 31.5 / 4.1 p50** | FEA intact |


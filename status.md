# Status (2026-12-02)

Read this first when resuming.

## Where things are

- **Branches.** `main`: F0–F7 and G1. `g2`: G2 building + G2.11 playability + G2P pragmatic physics pass (TGS rigid-body solver + sparse terrain manifolds + terrain cache fix), verified and pushed. `g2p-p1-ground` (old soil-plasticity WIP) is superseded.
- **The plan.** `plan.md` (§G2P revised 2026-12-01).
- **Not ours:** `planet_world.creeer` (untracked save in repo root): leave it.

## Rules (revised 2026-12-01 with user)

- **Player-perceived realism + real engineering core:** keep implicit beam FEA for built structures (real E/G/A/I/J, yield, fracture, Eurocode 5 fasteners) and real G3–G8 chemistry/metallurgy/drivetrains/circuits/fluids/orbits. Loose rigid contacts, ragdolls, struts, grips, and ground manifolds use a deterministic `f64` TGS (Temporal Gauss-Seidel) + split-impulse solver with sparse curved-ground manifolds so physics feel realistic and stay fast.
- **Fast dev loop:** `cargo xtask fast` (file length, fmt, clippy -D warnings, release unit tests) for normal commits; full `cargo xtask ci` (debug tests + visual goldens) before milestone merges.
- **Invariant gates over chaotic micro-gates:** test physical invariants and frame budgets rather than fragile chaotic trajectory hashes.
- **Code hygiene:** max 400 lines per `.rs`/`.wgsl` file, zero `unsafe`, deterministic (`f64`, `libm`, ordered `rayon`). ADRs for major architectural decisions only.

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

## Next

- Merge `g2` to `main` after playtesting `--bridge`, then begin **G3 (Mechanical power & first production chains)**.

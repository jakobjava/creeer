# Status (2026-11-30)

Read this first when resuming. It says where the project stands and what to do next, so that a
new session need not re-read the plans and history. Details live in the files it points to;
read those only for the part you work on.

## Where things are

- **Branches.** `main`: F0–F7 and G1. `g2`: the open G2 milestone (building) plus G2.11
  (playability) and G2P (performance), HEAD `f91100e`, `cargo xtask ci` green, pushed.
  `g2p-p1-ground`: work in progress on top of `f91100e` (below), CI not run, pushed. Merge to
  `main` happens at the milestone's end (squash).
- **The plan.** `plan.md` (roadmap; G2P is §"G2P: Performance"). The detailed plan of the
  current work: `docs/g2p-plan.md` (Part 3 = today's baseline and decisions). Every known
  limit and deferral: `docs/future-improvements.md`. Contacts, friction and the energy guard:
  `docs/adr/0005-contacts-impacts-plasticity.md` (latest section: "Measured in G2P P1").
  G2.11's parallel streams: `docs/playability-plan.md` ("State of the streams"; its agent
  worktrees from 2026-11-15 are stale).
- **Not ours:** `planet_world.creeer` (untracked, a saved world in the root): leave it.

## Rules the user set (enforced or expected)

- Never loosen physics, tolerances, tests or gates for speed; performance and realism together.
- Research prior work before designing; cite it in the ADR's "Prior work".
- Every rejected experiment goes in its ADR's "Measured and rejected" table, its patch beside
  the ADR (`docs/adr/0005/*.diff`); every deferral in `docs/future-improvements.md`.
- At most 400 lines per `.rs`/`.wgsl` file (CI checks); no `unsafe` (also no
  `std::env::set_var` in tests); deterministic (f64, `libm`, ordered `rayon` collection).
- Golden hashes (`tests/scenarios/play.txt`, `stress.txt`) are renewed only for an intended
  change, with the reason in the commit. CI checks the short lengths only; `cargo xtask perf`
  checks the full ones.
- Small commits on `g2` with CI green, pushed. Subagents run on Opus (`model: "opus"`); remove
  agent worktrees after merging (each holds ~10 GB).
- Ask the user when their input would save time; they decide physics-model questions.

## G2P: what is done

- `ed80cc9`, `2b566c3`: rigid-pile Schur coupling, parallel detection, lock-free terrain caches,
  parallel ground projection (`log_bridge` p99 296 → 75 ms; a beam over the gully 9.8 → 1.05 ms).
- `f91100e` (today): baseline after `2b566c3` (tables in `docs/g2p-plan.md` Part 3); three stale
  full-length goldens renewed; P1's rest taken apart (ADR-0005 "Measured in G2P P1").

Baseline, full lengths (ms; p50 / p99 / worst): crowd 0.72 / 14.8 / 62 · work 0.53 / 1.5 / 2.2 ·
lumberjack 1.2 / 13.9 / 34 · quarry 0.13 / 0.8 / 1.2 · toolmaking 0.19 / 2.6 / 6.3 · tower
25.6 / 124 / 137 · collapse 25.8 / 121 / 126 · drop 3.3 / 184 / 285 · builders 1.6 / 11.5 / 47 ·
log_bridge 0.8 / 71 / 522. Gates: worst ≤ 5, p99 ≤ 2 (only work and quarry meet them).

## G2P P1 (rest): findings that matter for the next step

1. **Today's friction anchors are wrong.** On the lone felled trunk they sit up to 19 mm off
   (stick distance 0.1 mm); bodies "rest" only because the energy guard stops them dead every
   step. Fix = carry each contact's friction spring as a vector into the next step
   (Luding 2008; `docs/adr/0005/carried-springs.diff`).
2. **The ground's contacts were concrete** (30 GPa) everywhere; forest soil is ~10 MPa.
3. **A body at rest still trips the guard** almost every step (sub-µJ from contacts found anew).
4. **Faces over curved ground can't simply be sampled more sparsely**: two attempts rejected
   (the fan's fine cut catches rims the fitted curvature misses).

**User decided (2026-11-30):** adopt carried springs and fix what they expose before
committing; make ground contacts of the terrain's own material; continue P1 before P3, P2.

## In progress: branch `g2p-p1-ground` (one WIP commit on `f91100e`)

- Rocks carry `youngs` and `poisson` (`data/geology/rocks.ron`, sources in its header; soil
  10 MPa, gravel 80 MPa, mud 3 MPa, rocks 15–120 GPa).
- `Terrain::rock_under(p)` (`creeer_terrain/src/ground_rock.rs`): filled edit's rock, else the
  generated rock of the 10 cm cell (evaluated at the cell centre: deterministic across threads).
- `Ground::surface(p)` + `RawContact.surface`, set in `world/detect.rs` for ground contacts and
  used in `world/pass.rs`; `TerrainGround` maps rock → `Surface`. Fixed shapes and analytic test
  grounds keep `World::static_surface` (physics unit tests unchanged).
- Carried springs applied.

Measured on it: physics and terrain unit tests pass; the lone trunk sleeps within its gate; rim
poles 10° and 20° still over their whole last second (gates met), **30° rattles** (0.11 m/s,
0.24 rad/s; foot 0.9 mm). Scenes, crate-prediction gates, goldens, full CI: **not yet run**.

**Cause of the 30° rattle (measured with a guard trace):** on soil, contacts sink millimetres,
the same order as the ground sampling's 1 mm tolerance, so contacts found anew hold more than
the last step left (2.29 J surplus at one step). The guard takes a surplus only from kinetic
energy (`structure/group.rs`, `surplus`); with the pole nearly still, the rest stays in the
contacts and comes out over the next steps as lift and rattling.

## Next steps, in order

1. **Make a found-anew surplus "owed"**, as for bodies new to the world (`structure/owed.rs`,
   `Contacts::owed_energy` in `world/contact/normal.rs`): per contact pair, what its contacts
   hold as found beyond what that pair held at the last step's end (`world/left.rs`,
   `Left::energies`, by `Sides`) is owed, split over its contacts by energy; each owes the least
   of that and what it holds now. Today `owed` only covers `Body::born`. Validate as
   `world/born_tests.rs` does (energy bound, push-out speed); re-measure the 30° pole.
2. **Soil's bearing capacity:** elastic Hertz on 10 MPa soil gives ~10 MPa contact pressure
   under a pole's edge, far beyond soil's bearing capacity (~0.1–0.5 MPa). If rattles or sinking
   remain, research a capped (plastic) soil contact law; the rocks already carry cohesion and
   friction angle (`Strength::Loose`).
3. With 1–2 in: run the full play scenes (lumberjack's worst tick and log_bridge's p99 were
   slower with carried springs on concrete), `walking_into_crates_is_predicted` (lossless worst
   share gate 0.061), every rest/rim test, then `cargo xtask ci`; renew goldens with the reason;
   record results in ADR-0005 and `docs/g2p-plan.md`; un-ignore
   `a_pole_leaning_20_degrees_on_a_narrow_holes_rim_is_still` and make 10°/30° "still" gates;
   squash `g2p-p1-ground` onto `g2`.
4. Then the rest of P1 (`plan.md`): the guard tripping at rest (finding 3), ragdolls as one
   articulated body (RedMax; crowd's worst tick), friction within Newton. Then P3 (subcycling
   struck structures: log_bridge, drop), then P2 (SIMD members: tower, collapse).

## How to measure (Windows, Git Bash)

- Release tools: `cargo build --release -p creeer_tools`; with phase timings:
  `CARGO_TARGET_DIR=target/prof cargo build --release -p creeer_tools --features creeer_physics/profile`.
- Play scenes, full length: `target/release/creeer_tools.exe play [--only <scene>] [--check]`;
  short (CI's): add `--short`. Slow ticks with phases: `PLAY_TRACE=<ms>` on the profile build.
  Stress: `creeer_tools stress [--check]`. All of `log_bridge` takes ~5 min.
- Rest gates: `cargo test --release -p creeer_server --lib -- --include-ignored --nocapture rim_tests a_felled_trunk_alone`
  (prints each lean's last-second speeds).
- Full CI: `cargo xtask ci` (~45 min here; runs tests in debug).
- Probing a resting body: step it alone (`World::from_bytes_of` on
  `creeer_server/src/play/fixtures/lumberjack-felled.bin`, `retain_bodies`) and print per tick
  KE + m·g·h, spin, `solver.fallbacks`; for the guard's books add a temporary `static AtomicBool`
  flag in `structure/group.rs` (remove before committing).
- To compare with an older commit: `git worktree add <dir> <commit>` and build with its own
  `CARGO_TARGET_DIR`; its binary looks for `data/` at its build path; remove the worktree after.

## Gotchas met

- Python on Windows writes CRLF unless `open(..., newline='')`; the repo is LF.
- Shell heredocs with quotes inside break; write long text with a file and a small script.
- `perl -0pi s|..|..|` / `sed` with `|` in the text corrupt files (memory note): use Edit or Python.
- A golden that differs at full length may just be stale: check determinism (two runs, 1 and 3
  threads) and the previous commit's build before suspecting the code.

# Creëer

Creëer (Dutch for "create") is a realistic-physics building and engineering sandbox on smooth procedural planets: node-beam soft bodies, chemistry-level manufacturing, machines, vehicles and rockets, in singleplayer and multiplayer. It runs on a custom engine written in Rust; influences include Minecraft/Create, KSP, Astroneer, Dream Car Builder, Factorio and Poly Bridge. Performance and maximum realism, together, are paramount — physics is never simplified to gain speed. Current state: [`status.md`](status.md).

## Build, run, test

Requirements: the Rust toolchain (pinned by `rust-toolchain.toml`, installed automatically by rustup). On Windows you also need the Visual Studio C++ build tools.

```sh
cargo xtask fast          # daily gate: file length, fmt, clippy (-D warnings), every unit test in release (all failures listed)
cargo xtask ci            # full check (debug tests + visual goldens) before milestone merges
cargo xtask perf          # spike budgets + regression check against perf/baseline.txt
cargo build --release -p creeer_client
./target/release/creeer_client.exe --creative   # interactive creative sandbox (tools, jetpack, kit)
./target/release/creeer_client.exe --mech       # interactive mechanical-power showcase (G3.1)
./target/release/creeer_client.exe --play-bench fell --seconds 6   # scripted play scene (also: knap), frame phases timed
cargo run -p creeer_client --release -- --screenshot shot.png --view far --overlay temperature
cargo run -p creeer_client --release -- --bench 600   # headless render benchmark
cargo run -p creeer_client --release -- --planet surface shot.png   # planet views: orbit/high/low/surface/tunnel/night
cargo run -p creeer_client --release -- --planet-bench 40   # fly from orbit to the ground: frame times
cargo run -p creeer_client --release -- --system moon shot.png   # solar system: home/orbit/moon/map/system/lagrange/transfer
cargo run -p creeer_client --release -- --system-bench   # solar-system sandbox: frame times
cargo run -p creeer_server --release -- --save world.creeer   # dedicated server (UDP 27015; console: save, players, quit)
cargo run -p creeer_client --release -- --connect 127.0.0.1:27015 --name ada   # join it (V walks)
```

## Layout

- `crates/`: one crate per subsystem (`creeer_math`, `creeer_physics`, `creeer_orbit`, ...). Simulation crates have no rendering dependency.
- `xtask/`: project automation (`fast`, `ci`, `perf`, ...).
- `data/`: game content (materials, reactions, parts, planets, solar systems) as RON files.

## Doc map

Start with `status.md` for where things stand today, then `plan.md` for why.

- [`LAWS.md`](LAWS.md) — the twelve laws every system must follow (accepted 2026-12-10); read before designing or building.
- [`status.md`](status.md) — current truth: branches, current milestone, known failures, next steps.
- [`plan.md`](plan.md) — stable vision, architecture and gameplay principles (incl. Principle 14), tech stack, workspace, system designs, budgets, and the compact roadmap.
- [`docs/milestones/g3-plan.md`](docs/milestones/g3-plan.md) — current milestone: pen-and-paper drafting, mechanical power, physical metal (G3.0 done, G3.1 in progress).
- [`docs/milestones/g3-from-nothing.md`](docs/milestones/g3-from-nothing.md) — the order G3 is finished in: every step from spawning with nothing to metal, what works and what is missing.
- [`docs/milestones/playability-plan.md`](docs/milestones/playability-plan.md) — G2.11 playability (merged with G2; follow-ups in `status.md`).
- [`docs/milestones/future-roadmap.md`](docs/milestones/future-roadmap.md) — full pre-trim roadmap detail for G4–G11, performance track P1–P8, Phase A exit criteria, archived F0 steps.
- [`docs/milestones/done/f6-plan.md`](docs/milestones/done/f6-plan.md) — F6 simulation domains (done).
- [`docs/milestones/done/f7-plan.md`](docs/milestones/done/f7-plan.md) — F7 scale and hardening (done).
- [`docs/milestones/done/g1-plan.md`](docs/milestones/done/g1-plan.md) — G1 player and interaction (done).
- [`docs/milestones/done/g2-plan.md`](docs/milestones/done/g2-plan.md) — G2 building system (done).
- [`docs/milestones/done/g2p-plan.md`](docs/milestones/done/g2p-plan.md) — G2P tick-time performance (done with G2).
- [`docs/validation/f6-validation.md`](docs/validation/f6-validation.md) — F6 domains checked against analytic/reference results.
- [`docs/validation/f7-validation.md`](docs/validation/f7-validation.md) — F7 scale, determinism and LOD evidence.
- [`docs/validation/g2p-validation.md`](docs/validation/g2p-validation.md) — G2P physics changes and their proof.
- [`docs/validation/review-2026-10-18.md`](docs/validation/review-2026-10-18.md) — physics reviewed against the state of the art (2026-10-18).
- [`docs/adr/README.md`](docs/adr/README.md) — ADR index (0001–0046) with status and one-line summaries; read `plan.md` §1 principle 12 before designing.
- [`docs/future-improvements.md`](docs/future-improvements.md) — every known limit and deferred improvement, by area.
- [`docs/art-style.md`](docs/art-style.md) — how the game looks (the authority).
- [`docs/blender-mcp.md`](docs/blender-mcp.md) — making authored models in Blender via MCP.
- `docs/audits/`, `docs/research/` — being added by parallel agents; listed here so the map stays complete.

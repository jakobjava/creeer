# Creëer: Game Plan (custom Rust engine)
Current state: [`status.md`](status.md). Milestone plans: [`docs/milestones/`](docs/milestones/). Decisions: [`docs/adr/README.md`](docs/adr/README.md) (index of ADR-0001–0046).

## Context

**Creëer** (Dutch for "create") is a passion and learning project: a 3D sandbox about building and engineering, with singleplayer and multiplayer. Its influences are Minecraft and the Create mod (the main ones), plus KSP, Astroneer, Dream Car Builder, Factorio and Poly Bridge.

**Core pillars, agreed in Q&A:**
- **A realistic physics foundation:** node-beam soft bodies (deformation and fracture from real material properties), rigid bodies, collision, orbital mechanics, electricity, thermodynamics, fluids and gases, aerodynamics, and a physics-based player character.
- **Realistic manufacturing at chemistry level:** real minerals and ore grades; crushing, grinding, flotation, smelting, refining and alloying; real reactions with stoichiometry, energy balance and kinetics; casting, rolling, machining. Material properties feed into the physics.
- **Smooth voxel planets** (no blocks), KSP-like scale (radius roughly 300-600 km), procedurally generated, fully interactive (mining, digging, tree felling), with many resources based on real geology.
- **Free-form, part-based building** with deep customisation: parametric dimensions and materials. Buildings, bases, machines, vehicles and rockets. There are few designed parts, in the spirit of Dream Car Builder (rods, tubes, plates and panels of any material and size, joined as built), not a catalogue of finished machines as in Satisfactory or Minecraft.
- **No artificial tech tree.** Progress is gated by what you can actually manufacture. **Nothing is given** (the user, 2026-10-22): a survival player starts in the clothes they wear and makes everything else, from stone tools on. The game is hard and expects real knowledge of chemistry, mechanics and physics. It explains (the Codex) but does not hand-hold.
- **Flexible, generic systems with attributes** (the user, 2026-10-22; expanded in Phase B Principle 14, 2026-12-08). One system per kind of thing, driven by data, built around fundamental physical interactions from which gameplay emerges naturally as a side effect: a tool's behaviour comes from the pieces it is made of, a tree is a species' attributes, and cutting, splitting, felling, or carving all come from the same physical tool-matter interaction. Tweaking attributes makes content; new content is data, not code.
- **Light survival:** health, hunger, thirst, oxygen and suit pressure, temperature, fall damage.
- **PvE and PvP:** fauna, environmental hazards, player-built physical weapons and raids.
- **Multiplayer:** server-authoritative. Players can host (2-16 players), or run a headless dedicated server.
- **Art style:** Factorio-like. Stylised, readable, softly textured, strong colours per material. Real, smooth shapes, never blocky, voxel-like or low-poly (no Minecraft geometry). Grounded and industrial, never futuristic. Stylised in its surfaces and palette, not photographic. The rules, palette and checks that keep it from drifting: `docs/art-style.md`; models are made in Blender (`docs/blender-mcp.md`).
- **Data-driven and mod-ready:** all content lives in data files.
- **Tech decision:** a custom engine in Rust instead of Godot. The reasons: full control over performance, threading, the GPU and precision; very little need for an editor because content is procedural or player-built; precedent from Factorio, Teardown and Kitten Space Agency.
- **Working style:** Claude writes most of the code, and the user understands code at a basic level. That makes the process **iterative**, with heavy testing and documented, double-checked decisions.
- **Performance and maximum realism, together, are paramount.** Neither is traded for the other: physics is never simplified, nor its tolerances loosened, to gain speed, and slowness is never accepted as the price of realism or left "for later". Where the two seem to conflict, the answer is a formulation that is both exact and fast. There are hard, measured budgets from F0 onwards (see §5), on the worst tick as well as the typical one.
- **Development approach à la Kitten Space Agency:** Phase A builds the technical foundation (engine and every simulation system, validated and fast). Phase B adds the gameplay.
- **Cross-platform:** Windows, Linux (including Steam Deck) and macOS (Apple Silicon). The dedicated server runs on Linux, Windows and macOS, x86-64 and ARM64. Consoles and mobile are out of scope: closed SDKs and too little CPU for this simulation.

Environment: Windows 11 development machine (RTX 4070 SUPER); Rust pinned by `rust-toolchain.toml` (see `README.md`).

---

## 1. Architecture principles

1. **Simulation first, engine-agnostic.** All game logic and physics live in crates with no rendering dependency. The same code runs in the client, the headless dedicated server and the test runner.
2. **Server-authoritative from day one.** Singleplayer is an in-process server reached through a local channel transport, which is the same code path as multiplayer. Networking is never retrofitted.
3. **f64 everywhere in the simulation.** Rendering is camera-relative in f32 with reversed-Z depth. Each planet has its own reference frame (rotating near the surface, inertial in space).
4. **Data-oriented hot paths.** Solvers (beams, circuits, pipes, chemistry) use their own struct-of-arrays data. The ECS only handles entity bookkeeping. Parallelism comes from `rayon` and simulation "islands".
5. **Multi-rate fixed tick.** The game ticks at 60 Hz. Structures are stepped implicitly (BDF2, one step per tick, ADR-0004); low XPBD substep counts proved far too soft for steel (ADR-0002). Electrical and fluid systems update every tick; chemistry and thermal at 10-20 Hz; orbits run adaptively.
6. **Simulation LOD:**
   - **Active:** full physics in a radius of about 2.5 km around players.
   - **Abstract:** unloaded factories run as rate equations with buffers, so factories keep producing while you're away.
   - **On rails:** distant vessels are propagated with orbital mechanics only.
7. **SI units internally.** The data loader parses unit strings such as `"7850 kg/m^3"`.
8. **Every important decision gets an ADR** (Architecture Decision Record in `docs/adr/`, conventions in `docs/adr/README.md`), backed by a survey of prior work (principle 12) and by a spike or benchmark wherever possible.
9. **Simulation and rendering are decoupled.** The simulation runs on its own threads at a fixed rate. The renderer interpolates between the last two simulation states, so frame rate never depends on simulation load, and a slow tick never causes a stutter.
10. **Portable by construction.** Only pure-Rust or cross-compiling dependencies are used. `wgpu` translates to Vulkan, DX12 and Metal. Nothing platform-specific lives outside a small `platform` module.
11. **Realistic and fast at once.** Every sandbox scene runs in real time with room to spare: its worst tick is gated by a test (§6), measured with the physics crate's `profile` feature when it is not. A scene that lags is a bug, fixed before new work starts.
12. **Research before building.** Before designing a solver, a system, a performance package or a look, survey how others have solved it: published papers (SIGGRAPH, TOG, arXiv), other engines' documentation (PhysX, MuJoCo, Havok, Jolt, Bullet), open-source code and shipped games. The survey goes into the ADR's **Prior work** section (`docs/adr/README.md`) with its sources, and the design starts from what it found; a method is built from first principles only where the survey shows nothing fits. Skipping it cost weeks in P1 (2026-10-18, ADR-0024): the ragdolls' slowness had a known answer (reduced coordinates, RedMax 2019) that ADR-0022 had rejected without looking, and P1's planned method (a group split across cores) was shown by published results not to pay for groups that small. See also `LAWS.md` law 12, “Adapt before inventing”.

## Gameplay principles (Phase B)

Revised 2026-10-18, before G1, with the user's answers: the physics' deferred speed work comes **just in time** (in the milestone whose gameplay first makes it matter), gameplay scenes are gated at a **worst tick ≤ 5 ms** on the development machine (aim 2–3 ms), the first loop is **Create-style** (mechanical power before the production chains), and each milestone is planned in sub-milestones here, with a fuller `docs/gN-plan.md` written when it starts.

1. **The physics is the game.** No rule is faked where the simulation can answer it. A crusher's throughput comes from its shaft power and the ore's Bond work index, not from a recipe time; a building stands or falls by its members' stresses; a fall hurts by the deceleration the body takes, not by the height fallen.
2. **Vertical slices.** Each milestone ends playable as one loop, in singleplayer (in-process server) and multiplayer (hosted and dedicated). Saves carry the new state (save version raised, migration tests for the old ones), and everything new replicates within the bandwidth budget (§5: ≤ 256 kbit/s per client).
3. **Data first.** Every part, machine, tool, creature and process parameter lives in data packs (ADR-0018) and is checked by `creeer_tools validate`. Nothing gameplay-related is hard-coded where a modder would want to change it.
4. **Play scenes, gated.** Each milestone defines **play scenes**: headless, scripted recordings of what players will actually do, such as felling a forest or collapsing a tower (list per milestone below). Their gates:
   - **Worst tick ≤ 5 ms** on the development machine (≈ 10 ms projected to min-spec, so a 60 Hz server never falls behind), aiming at 2–3 ms; the p99 ≤ 2 ms.
   - Their Newton iterations are gated in CI (work) and their times in `cargo xtask perf`, as for the sandbox scenes (ADR-0017).
   - The reference tick (§5) stays ≤ 10 ms projected, and grows with the game: from G2 it includes a building, from G6 vehicles.
   
   A milestone is done only when its play scenes meet their gates. If a scene misses for a reason a later performance package (below) addresses, that package moves earlier; the gate does not move.
5. **Realism debts are paid when gameplay reaches them.** Each milestone lists the items of `docs/future-improvements.md` its gameplay would expose, and lifts them. One that is not lifted is recorded there again, with the user's decision.
6. **Playtest at every milestone's end.** The user plays the milestone's demo (and from G4 with others, on a rented server). The feedback is taken in before the next milestone starts.
7. **Process as in Phase A.** Branch `gN`, small commits per sub-milestone passing `cargo xtask ci`, a squash-merge at the end; ADRs for decisions; a validation report in `docs/validation/` where physics changed.
8. **Research first, in every milestone and package** (§1, principle 12). Each `gN-plan.md` and each performance package starts with a survey of prior work (papers, engines, games) for what it builds; its findings decide the method, and it is recorded in the ADR's Prior work section. A sub-milestone's design is not started before its survey is written. The survey is focused on what the step builds: enough to choose the method well.
9. **Nothing given** (the user, 2026-10-22). Survival gives the clothes worn and nothing else: no landing pod, no kit, no free refills, no endless sources. Handouts belong to creative and test servers.
10. **Fundamentals first, and development time is limited** (the user, 2026-10-22: "basic and fundamental gameplay mechanics and systems and not spend hours on little polish things"; "i DO NOT have unlimited usage and want to get to the fun part of designing production, buildings, vehicles, etc. soon"). Each milestone builds the smallest version of its loop that is real and fast, tested where its physics and gates need it, and the user plays it as soon as it is playable. Story, staging, decoratives, UI themes, golden images of the UI and other polish go to G11 through `docs/future-improvements.md`. Performance is a fundamental, never polish. In the user's words: "good quality but focused and research driven; no faffing about; the game can always be fleshed out later to make it look more flashy". **Amended 2026-11-13** (the user, after playing G2: "looks horrible, plays horrible, is not fun"; "massively improving almost everything the player interacts with, the current state is unbearable"): what the player always sees, hears and handles (the ground, parts and trees, their own hands, the HUD, moving, sound, the frame rate) is a fundamental, not polish, and is brought to a good standard in G2.11 (`docs/milestones/playability-plan.md`) before G2 closes. Story, staging, decoratives and UI themes still go to G11.
11. **Generic systems, few designed parts** (pillars above). A milestone builds the system with its attributes and a few data entries that prove it is generic, not a catalogue of hand-made content.
12. **Foundations now, refinement later** (the user, 2026-10-22: "you (opus 5.5) lay the foundations of the game and make the actual important design and architecture decisions; and then later one can refine it easily because everything is flexible and data driven (so i can use cheaper models for that)"). Each milestone builds the architecture and the generic systems, with a few data entries that prove them. More content, tuning and polish come later and are data work. Every data file says in its header how to add to it, the validator catches bad entries, and the tests check every entry generically.
13. **Precision is technology** (the user, 2026-10-23: "one should only be able to build precise things if one has the technology to do so, visually it should not really be more than what you see in real life"; "proper things like vehicles and rockets will need a pen and paper, tape measure, cad-software etc"). The build interface shows only what a person on site would see: no ghost previews, snapping, grids, symmetry, numeric input, undo or "will it hold?" preview. A part goes where hands put it and is as straight as the eye judges it. Precision comes from tools the player has made, on a ladder: **by eye** (G2: cut where you point, copy a length by marking against another part) → **measuring and marking tools** (G3: tape measure, steel rule, square, spirit level, jigs and templates, with the lathe's tolerances) → **paper drawings** with dimensions, followed with those tools (before G6's vehicles) → **CAD, CNC and design files** shared between players (computers, G7/G10). Each tool's accuracy is data. Debug views such as the stress overlay exist on creative and test servers as information, not as a survival tool; creative gives free materials, not conveniences. Note (2026-12-10): snapping to in-world aids is now allowed per `LAWS.md` law 8.
14. **Interactions are fundamental; gameplay emerges as a side effect** (the user, 2026-12-08: "systems we implement should be ways a player interacts fundamentally with the world, there is no need for specialised implementations, if the player can interact intuitively with the world the fun and interesting interactions will follow naturally"). Build a small, orthogonal set of physical ways a player interacts with matter — removing/cleaving/scraping material at the contact point, real cross-section structural fracture, real joining/anchoring, real manipulation, and real mechanical joints — rather than bespoke single-purpose mechanics. Do not build a dedicated "tree-chopping system", "debarking percentage counter", "plank-riving mode menu", "2D carving mini-game", or "sawmill special case": a falling tree, a split plank, a debarked log, a notched joint, a sawn board, or a carved gear must emerge naturally as physical side effects of those fundamental interactions (ADR-0046). Before adding any new command, mode, or subsystem, first ask whether an existing fundamental interaction should be generalized instead — and delete the special case once superseded.

## 2. Tech stack (Rust)

Exact versions are pinned in `Cargo.lock` during F0. Each choice gets an ADR and can be revisited.

| Area | Choice |
|---|---|
| Window and input | `winit` |
| Rendering | `wgpu` (Vulkan/DX12), WGSL shaders, compute shaders for meshing |
| Math | `glam` (DVec3 for simulation, Vec3 for rendering) |
| ECS | `bevy_ecs` standalone, pinned (fallback: `hecs`) |
| Parallelism | `rayon` |
| Collision | Own narrow phase for spheres and boxes (SAT with clipping), sort-and-sweep broad phase (ADR-0005); `parry3d-f64` when convex hulls and meshes are needed. Dynamics come from our own solvers: implicit Newmark/BDF2 for structures (ADR-0004), contacts, impacts and plasticity per ADR-0005 |
| Sparse linear algebra | Own deterministic sparse block Cholesky for structures (ADR-0004; bit-identical across platforms). `faer` remains an option for non-deterministic tools |
| Noise and worldgen | `fastnoise-lite` / own noise implementation |
| UI | `egui` + `egui_plot` with a custom theme |
| Audio | `kira` |
| Networking | `renet` (UDP, reliable/unreliable channels); serialisation with `bitcode`/`postcard` + `zstd` |
| In-game scripting | Lua 5.4 (built from source, deterministic) through `mlua`, sandboxed with an instruction budget |
| Data | `serde` + RON files |
| Profiling and logging | `tracing`, `tracy-client`, `puffin` |
| Testing | `cargo test`, `proptest`, `insta`, `approx`, `criterion` |

## 3. Workspace layout

```
creeer/
  Cargo.toml                 # workspace
  crates/
    creeer_math/             # f64 math, reference frames, units parsing
    creeer_core/             # ECS setup, tick scheduler, ids, events
    creeer_physics/          # structures (implicit), rigid bodies, contacts, plasticity, fracture
    creeer_orbit/            # n-body bodies (IAS15), ephemerides, rails for ships and small bodies, generation, analysis
    creeer_terrain/          # planet gen, geology, ore deposits, voxel octree, meshing, edits
    creeer_materials/        # species DB, mixtures, material properties, microstructure
    creeer_chem/             # reactions, kinetics, equilibrium, unit operations
    creeer_mech/             # drivetrain network (shafts, gears, belts) à la Create
    creeer_electric/         # MNA circuit solver (DC, transient, AC phasors)
    creeer_thermal/          # lumped thermal network (conduction, convection, radiation)
    creeer_fluids/           # pipe networks, atmospheres, aerodynamics, buoyancy
    creeer_logic/            # signals, gates, sensors, Lua controllers
    creeer_building/         # parts and fasteners -> physics structures; design files later
    creeer_sim/              # composes everything: world, sim LOD, save/load
    creeer_net/              # protocol, replication, interest management
    creeer_render/           # wgpu renderer
    creeer_ui/               # egui panels and overlays
    creeer_audio/
    creeer_client/           # binary
    creeer_server/           # binary (headless)
    creeer_tools/            # data validator, headless scenario runner, benchmarks CLI
  data/                      # species, reactions, minerals, rocks, parts, planets (RON)
  tests/scenarios/           # headless physics scenarios with expected results
  docs/adr/                  # decision records
  docs/validation/           # validation reports
  docs/milestones/           # milestone plans (done/ holds finished ones)
```

## 4. System designs (summary)

**Physics core (`creeer_physics`):** structures (anything built from members) are stepped implicitly (Newmark for free structures, BDF2 for groups in contact, ADR-0004): an energy minimisation with line-searched Newton steps on a prefactorised sparse direct solve in the body frame (ADR-0004). Structures at rest use the exact quasi-static FEM (ADR-0002). Contacts, joints and loose objects follow ADR-0005.
- Structures are nodes plus beam elements (stretch, bending and torsion; 6 DOF per node), with stiffness derived from the material's E and G and the cross-section's A, I and J.
- Plasticity: rest lengths and angles change once stress passes the yield strength. Fracture happens past the ultimate tensile strength (UTS) or a strain limit.
- Contacts and friction use parry. Islands are solved in parallel.
- Static structures such as buildings sleep, and a quasi-static solve runs whenever their load changes. Poly Bridge-style collapse is possible.

**Orbital mechanics (`creeer_orbit`, `creeer_sim::universe`, ADR-0007):**
- **Everything pulls on everything that matters.** Stars, planets, moons and the few asteroids heavy enough to matter are integrated together under their mutual gravity (no Kepler rails): orbits precess and resonate, and **pushes** (engines, mass drivers, what stands on a body) change them, so machines can one day move asteroids, moons and planets.
- Ships and small bodies are test particles on rails under the gravity of all bodies (restricted n-body); ships towing an asteroid by gravity are integrated together with it. Lagrange points exist naturally (Trojans stay at L4/L5 only below Routh's mass ratio, as tested).
- One integrator for every trajectory: IAS15 (15th order, adaptive, errors below f64 rounding, close encounters resolved), with compensated sums. The bodies' trajectories are stored as an ephemeris (truth up to now, forecast after; a push rewrites the forecast).
- The physics bubble turns with the body near the focus (static terrain) or free-falls with a floating origin in space; gravity in it includes every other body's tides. What stands or hovers on a body pushes it back (Newton's third law through the ground and gravity).
- Procedural systems from data, checked for stability by integrating them for centuries. Predicted paths are computed and drawn in a plotting frame (centred on a body, or turning with a pair). Maneuver nodes come with G8.

**Terrain (`creeer_terrain`, ADR-0006):**
- Heights live on cube-sphere tiles (one quadtree per face); the 3D terrain is a planet-centred octree of voxel chunks (32³ cells, 1 m at full detail) at every level of detail, from the ground to the whole planet. Sea level is the equipotential of the planet's gravity and rotation.
- The density is computed from the heights and the edits; the rock comes from the geology. Meshing uses Surface Nets; each chunk is clipped exactly at its box, with caps over the rock its faces cut where a neighbour has another level, and vertices blend into the next coarser level towards a level border (geomorphing).
- Edits are an ordered log of dig/fill brushes: deltas against the seeded generator, saved bit-exactly.
- Geology: crust layers, igneous, sedimentary and metamorphic rocks, and real deposit models (porphyry Cu-Mo, banded iron, placer gold, laterite bauxite, evaporites, coal seams, oil/gas traps, nickel sulfides, uranium).
- Trees are procedural beam structures that can be felled into logs.

**Materials and chemistry (`creeer_materials`, `creeer_chem`):**
- A species database: elements and compounds, phases, molar mass, ΔHf, S°, Cp (NASA polynomials), and melting and boiling points.
- A mixture is a composition vector plus temperature, pressure and phase.
- Reactors are lumped batch/CSTR models with Arrhenius kinetics, Gibbs equilibrium where appropriate, and full mass and energy balances.
- Unit operations: crushers (Bond work index → energy use), screens, ball mills, flotation (recovery vs. particle size and reagents), thickeners, roasters, blast furnace, BOF/EAF, electrolysis (Faraday), distillation, crystallisation, Czochralski, and more.
- Solid parts carry their material plus microstructure (carbon content, grain size, heat treatment), which determine E, yield strength and UTS in the physics.
- Items come in two kinds: **bulk** (mass + composition) and **discrete** (a part instance with material, dimensions and quality/tolerance).

**Mechanical power (`creeer_mech`):** a 1D rotational network: shafts, gears (module and tooth count), belts, chains, clutches and flywheels, with inertia, torque, friction losses and backlash. On vehicles it couples to the 3D body through reaction torques.

**Electricity (`creeer_electric`):**
- A Modified Nodal Analysis solver covering DC, transients, and AC phasors for power grids.
- Wire resistance comes from material, cross-section and length.
- Components: batteries, DC and induction motors, generators, transformers, solar panels, capacitors, inductors and diodes; transistors come later.
- Joule heating feeds into the thermal network.

**Thermal (`creeer_thermal`):** a lumped network over parts, with conduction, convection and radiation (Stefan-Boltzmann), so radiators matter in space. Covers re-entry heating and engine thermodynamic cycles.

**Fluids (`creeer_fluids`):**
- Pipe network solver: nodal pressures, Darcy-Weisbach friction, compressible gases, and mixtures carrying composition. Pumps, compressors, valves and tanks.
- Each planet has an atmosphere with composition, scale height and temperature profile.
- Panel-based aerodynamics (lift and drag per surface element) and buoyancy in oceans.

**Logic (`creeer_logic`):** signal wires, gates and sensors, plus Lua 5.4 microcontrollers with a fixed instruction budget per tick. An emulated RISC-V CPU is an optional later extra for real nerds.

**Building (`creeer_building`):**
- A parametric part catalog: structural members (I-beams, tubes, rods, plates with chosen profile, dimensions and material), joints (welded, bolted, hinge, bearing), and mechanical, electrical, fluid, logic and propulsion parts.
- Building by hand: parts are held, put in place and fastened with tools. Precision (measuring, drawings, CAD and design files) comes from tools the player has made (Phase B, principle 13).
- A part's physics data (mass, inertia, beam stiffness) is computed from its geometry and material.

**Player:** a physics-based character with real mass and friction, gravity towards the planet's centre, a jetpack or EVA RCS in zero-g, ragdoll on big impacts and impulse-based fall damage. Survival covers health, hunger, thirst, O₂ and suit pressure, temperature and radiation.

**PvE and PvP:**
- Procedural fauna per planet with behaviour-tree AI.
- Hazards: storms, meteor showers, radiation, extreme temperatures, quakes.
- Weapons: ballistics with drag, penetration based on material, and explosives as blast impulses on beam structures.
- Server rules: PvP toggle and raid windows.

**Multiplayer (`creeer_net`):**
- Interest management by spatial region. Players get client-side prediction and reconciliation; other entities use snapshot interpolation.
- Soft bodies replicate their rigid frame plus *plastic deformation deltas*. Elastic jiggle is computed locally.
- Terrain edits are sent as events; factory state syncs at low frequency.
- Time warp is server-wide and only allowed when no player is in an active physics bubble (or by vote).

**Rendering (`creeer_render`):**
- Camera-relative rendering with reversed-Z and an infinite far plane.
- Triplanar terrain materials, atmospheric scattering, sun and stars, cascaded shadow maps, and instancing for thousands of machines.
- The stylised Factorio-like look.
- Engineering overlays: stress heatmap, temperature, voltage, pressure, flow arrows. Plus an orbit map view.

**Nerd UI (`creeer_ui`):** production statistics graphs, a part inspector, reactor composition, a circuit "oscilloscope", a Δv and staging calculator, a maneuver planner, and a **Codex** that explains the physics and chemistry with the actual formulas.

**Persistence and modding:**
- Region files hold zstd-compressed voxel deltas plus versioned entity snapshots, with migration tests.
- Mods are data packs that override or extend `data/`. A Lua scripting API comes later.

## 5. Performance and platforms

**Target hardware and budgets.** These are checked on every milestone, on all three operating systems.

| Tier | Hardware | Target |
|---|---|---|
| Minimum | 6-core CPU (around Ryzen 5 2600), GTX 1660 / RX 5600-class GPU, 16 GB RAM, 4 GB VRAM | 1080p, 60 FPS on low/medium |
| Steam Deck / Apple M1 | | 720p-1080p, 30-40 FPS on low |
| Recommended | 8-core CPU, RTX 3060-class GPU | 1440p, 60+ FPS on high; 144 FPS possible |
| Simulation tick | Minimum CPU | 60 Hz tick ≤ 10 ms with the reference load: 20k active beams, 1,000 machines, 2 km² of loaded terrain, 8 players |

**CPU techniques**
- Struct-of-arrays data, no allocations in hot loops (arenas and pools), and cache-friendly node ordering.
- Prefactorised sparse direct solves (nested-dissection ordering) for structures; parallel islands.
- SIMD through `glam` and `wide`.
- `rayon` work-stealing across simulation islands.
- Sleeping bodies and islands, adaptive substeps, quasi-static solves for buildings.
- Simulation LOD (active, abstract, on rails).
- Chunk generation, meshing and saving run on background workers and never block the frame.

**GPU techniques**
- Instancing for all repeated parts, and merged meshes for static builds.
- Frustum culling plus Hi-Z occlusion culling on the GPU.
- Terrain and part LODs, texture arrays, a minimal number of draw calls.
- Cached shadow cascades for static geometry.
- Quality presets and a render-scale slider (temporal upscaling later).
- Streaming within a 4 GB VRAM budget.

**Network:** about 256 kbit/s or less per client in typical play, with delta compression, quantisation and interest management.

**Build settings:**
- Shipping builds use the `dist` profile: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, stripped. Day-to-day `release` builds use thin LTO and keep line tables, so they compile faster and work with profilers.
- The CPU baseline is x86-64-v2, with runtime dispatch (`multiversion`) to AVX2 for hot kernels. ARM64 uses NEON.
- PGO comes later.
- Dev builds use opt-level 1 for our own crates and 3 for dependencies, so debug runs stay playable.

**Performance gates:**
- `criterion` benchmarks plus headless **stress scenarios**: a large factory, 50k beams, 10 cars crashing, a planet flyover. They log frame-time percentiles (p50, p99, max).
- CI fails on a regression of more than 10% against the stored baseline.
- An in-game profiler overlay (`puffin`), plus Tracy for deep dives.

**Cross-platform measures:**
- A CI matrix on Windows, Linux and macOS (build, test, run the stress scenarios headless).
- Shaders are written in WGSL and translated by naga to SPIR-V, HLSL and MSL. Only wgpu features that exist on all three backends are used (no Vulkan-only extensions).
- Simulation-critical transcendental functions (sin, exp, …) go through the `libm` crate, so replays, tests and golden hashes are bit-identical across platforms. FMA is never relied on implicitly.
- OS paths through `directories`, and audio through `kira` (cross-platform).
- Packaging: Windows installer/zip; Linux AppImage plus a Steam runtime build; a signed, notarised macOS `.app` (needs an Apple developer account when releasing); and a Docker image for the dedicated server.

## 6. Quality and verification strategy (essential)

- **Unit tests** in every crate. CI runs a file-length check, `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test`, through `cargo xtask ci` locally and in GitHub Actions.
- **Small files:** at most **400 lines per source file** (`.rs` and `.wgsl`, tests included), enforced by `cargo xtask ci`. Code is split by responsibility (for example, one module per render pass; large test blocks in a sibling `tests.rs`), so every file stays readable for the project owner.
- **Physics validation suite** against analytic results, each with a documented tolerance:
  - Mechanics: pendulum period; projectile flight with and without drag; terminal velocity; cantilever deflection δ = FL³/3EI; Euler buckling load; a beam's natural frequency; momentum and energy conservation in collisions; friction on a ramp (μ).
  - Orbits: energy and angular-momentum drift over 1000 orbits (also at e = 0.99); Hohmann transfer Δv; escape velocity; Kepler as the two-body oracle; Lagrange points as equilibria and Routh's Trojan criterion; rotating vs inertial frames; bubble vs rails; momentum through the ground (ADR-0007).
  - Circuits and heat: RC time constant, voltage divider, RLC resonance, 1D heat conduction.
  - Fluids: pipe flow against Darcy-Weisbach.
- **Data integrity tests** run automatically over the whole database: every reaction conserves elements and charge; ΔG signs match known spontaneous and non-spontaneous reactions; all unit strings parse; no recipe cycle produces mass from nothing.
- **Property tests** (`proptest`): conservation laws under randomised inputs.
- **Determinism tests:** the same seed and inputs give the same state hash; world generation has golden hashes.
- **Snapshot tests** (`insta`) for data loading and world-gen outputs.
- **Benchmarks** (`criterion`) with a performance budget per milestone, tracked for regressions.
- **Real-time gates:** every sandbox scene's worst tick (not only its typical one) is tested against a budget of a few milliseconds on the development machine. Speed-ups are checked against the physics validation suite, and a change of rounding is proved as such before golden hashes are regenerated.
- **Headless scenario runner:** scripted scenarios (dropping a car from 10 m, a bridge under load, a rocket to orbit) with checked outcomes.
- **Process:** a survey of prior work before each design (§1, principle 12), an ADR before each major decision (with that survey as its Prior work section), validation reports in `docs/validation/`, and at the end of each milestone a demo for the user plus a review before the next one starts.

## 7. Roadmap

This follows the **Kitten Space Agency approach**: first build a solid, validated technical foundation (engine, renderer, physics, planets, orbits, networking and every simulation domain), and only then add the fun gameplay layers on top, because realism and performance cannot be retrofitted. There are no deadlines. Every milestone ends with a visible demo, a green test suite and its performance budgets met. Current state: [`status.md`](status.md).

### Phase A: technical foundation — done

Each milestone delivered a **tech sandbox**: a free-fly camera with debug UI where you can spawn objects, poke at the simulation and watch the numbers. Full exit criteria as written before this trim are preserved in [`docs/milestones/future-roadmap.md`](docs/milestones/future-roadmap.md).

| # | Milestone | Status | Decisions / plan / evidence |
|---|---|---|---|
| F0 | Toolchain & engine skeleton | Done | ADR-0001, ADR-0002 |
| F1 | Renderer core | Done | ADR-0003 |
| F2 | Physics core | Done | ADR-0004, ADR-0005 |
| F3 | Planets & terrain | Done | ADR-0006 |
| F4 | Orbital mechanics & solar system | Done | ADR-0007 |
| F5 | Networking & persistence | Done | ADR-0008 |
| F6 | Simulation domains | Done | [Plan](docs/milestones/done/f6-plan.md) · [Validation](docs/validation/f6-validation.md) · ADR-0009–0016 |
| F7 | Scale & hardening | Done | [Plan](docs/milestones/done/f7-plan.md) · [Validation](docs/validation/f7-validation.md) · ADR-0018–0021 |

Foundation gate (F7): every validation suite green and every budget met on Windows, Linux and macOS before Phase B started.

### Phase B: gameplay

The stable gameplay principles (including Principle 14) are in "Gameplay principles (Phase B)" above. Per-milestone detail lives in the plan docs below; the pre-trim wording is preserved in [`docs/milestones/future-roadmap.md`](docs/milestones/future-roadmap.md).

| # | Milestone | The loop it makes playable | Plan | Status |
|---|---|---|---|---|
| G1 | Player & interaction | Start with nothing but clothes; make stone tools, fell a tree, dig ore, carry it home | [done/g1-plan.md](docs/milestones/done/g1-plan.md) | **Done/merged** (`aba29df`, 2026-10-23) |
| G2 | Building system | Build a bridge or a tower by hand; load it until it holds or collapses | [done/g2-plan.md](docs/milestones/done/g2-plan.md) | **Done/merged** (`6543bd4`, 2026-12-06) |
| G2.11 | Playability | Bridge site, HUD, sound, look and movement to a good standard | [playability-plan.md](docs/milestones/playability-plan.md) | Merged with G2; follow-ups in `status.md` |
| G2P | Performance | G1/G2 play scenes within gates (deterministic TGS rigid solver, sparse terrain manifolds) | [done/g2p-plan.md](docs/milestones/done/g2p-plan.md) | **Done/merged** with G2 (revised 2026-12-01) |
| G3 | Mechanical power & first production chains | Draft on white paper, stake in 3D, drive with composable primitives, smelt and cast metal | [g3-plan.md](docs/milestones/g3-plan.md) | **In progress**: G3.0 done, G3.1 in progress, G3.2 outlined |
| G4 | Heat engines & electricity | Coal → boiler → steam engine → generator → grid → lights, motors, aluminium | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G5 | Chemistry & fluids | Crude oil → fuels and plastics; air → oxygen; ammonia → fertiliser | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G6 | Vehicles | Build a truck, boat or plane from your own parts and fuel; crash it | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G7 | Automation & logic | An ore-to-steel line that runs itself under Lua controllers | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G8 | Rockets & space | A rocket from your own aluminium and liquid oxygen, to orbit and the moon | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G9 | Survival, PvE, PvP | Needs, food, fauna, hazards, weapons and raids | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G10 | Advanced tech | Chips from quartz, fission, superalloys, composites | [future detail](docs/milestones/future-roadmap.md) | Planned |
| G11 | Polish | The game as others will first meet it | [future detail](docs/milestones/future-roadmap.md) | Planned |

### Performance track (P1–P8)

Each package lands where gameplay first produces its load, so it is built and measured against real play. Full detail (what, why then, target) is preserved in [`docs/milestones/future-roadmap.md`](docs/milestones/future-roadmap.md).

| Package | Lands in | Status |
|---|---|---|
| P1 piles | G1 (first pass); rest G2P | Second pass done; pile gates open (ADR-0024) |
| P2 the structure solve | G2 (first pass); G2P (second) | First pass built; targets not met (ADR-0035) |
| P3 struck structures | G2P (measured in G2) | Measured, not built (ADR-0035) |
| P4 networks beside the tick | G3 (drivetrains); G4 (grids, heat) | Planned |
| P5 meshed pipe networks | G5 | Planned |
| P6 many vehicles | G6 | Planned |
| P7 servers on VMs and real hardware | G4 | Planned |
| P8 final pass | G11 | Planned |

## 8. Risks and mitigations

- **Scope:** this is a multi-year project. Vertical slices keep each step playable; abstraction mode and LOD keep simulation cost bounded.
- **Soft-body performance:** spike in F0, simulation LOD, sleeping, parallel islands; GPU compute is an option later.
- **Physics sync in multiplayer:** server authority, plastic deltas only, local elastic visuals.
- **Chemistry data authoring:** automated integrity tests and validator tooling; start with a small, correct set and grow it.
- **Custom renderer effort:** keep the art style simple; build only the features the look actually needs.
- **macOS/Metal differences:** use only features available on every wgpu backend, and the CI matrix catches breakage early. There is no Mac on hand, so CI is the main safety net there.
- **Performance drifting over time:** perf gates in CI and per-milestone budgets. A milestone counts as done only when it stays within budget.

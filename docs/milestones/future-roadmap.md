# Future roadmap detail (moved from plan.md)

On the docs cleanup, `plan.md` section 7 was trimmed to a compact roadmap. The long detail below is that section's wording, moved here verbatim (doc paths updated to the new layout) so nothing is lost. The stable principles, tech stack, system designs and budgets stay in `plan.md`.

- Phase A exit criteria and the performance track (P1–P8) in full.
- The Phase B milestones table as it stood, then the per-milestone detail for G1–G11. G1, G2, G2P and G3 are expanded in their milestone plans under `docs/milestones/` (see `plan.md`); their `plan.md` wording is kept here too.
- Archived F0 bootstrap steps (old `plan.md` sections 8–9), completed long ago.

## Phase A: exit criteria (full)

### Phase A: Technical foundation

There are no gameplay loops in this phase. Each milestone delivers a **tech sandbox**: a free-fly camera with debug UI where you can spawn objects, poke at the simulation and watch the numbers. Like KSA's early builds, the sandbox is already fun to explore.

| # | Milestone | Exit criteria |
|---|---|---|
| **F0** | Toolchain & engine skeleton | Toolchain, workspace, CI script + 3-OS CI matrix, decoupled simulation/render threads, window + free camera + debug lines + egui FPS/frame-time overlay, headless runner, perf-gate harness. Three spikes measured: (a) XPBD with 5k beams at ≥ 8 substeps × 60 Hz within 4 ms on the minimum CPU class; (b) voxel chunk meshing throughput (target ≥ 200 chunks/s on 6 cores); (c) camera-relative rendering at 500 km radius with no jitter. ADR-0001 (engine/language) and ADR-0002 (solver) written |
| F1 | Renderer core | wgpu renderer: PBR-lite stylised materials, sun lighting + cascaded shadows, instancing, GPU culling, LODs, reversed-Z at planetary scale, atmosphere scattering, stars, engineering overlay system, egui integration. Budgets: 10k instanced parts at 60 FPS on minimum spec |
| F2 | Physics core | **Done** (ADR-0004, ADR-0005). Solver comparison spike (ADR-0004: implicit BDF2 + sparse direct solve). Structures (beams with stretch/bend/torsion, damping, rigid bodies, contacts, friction, plasticity, fracture, sleeping, parallel islands) + the full mechanics validation suite green. Sandbox: bridge under load with stress overlay, crash test, stacking |
| F3 | Planets & terrain | **Done** (ADR-0006). Cube-sphere planet, geology + ore deposit generator (data-driven), voxel octree + LOD meshing, dig/fill edits, terrain collision with the physics world, radial gravity, day/night, edits saved as deltas. Sandbox: fly from orbit down to the surface without hitches, and dig tunnels |
| F4 | Orbital mechanics & solar system | **Done** (ADR-0007). Procedural solar system (stability-checked), **full n-body for the bodies** with pushes (instead of Kepler rails), restricted n-body rails for ships and small bodies, Lagrange points, reference-frame switching (rotating ↔ free fall), floating origin, time warp (governed), map view with predicted paths and a co-rotating frame. Orbit validation suite green. Sandbox: put a ship in orbit, fly to the moon, push bodies |
| F5 | Networking & persistence | **Done** (ADR-0008; ADR-0005 amended). Client/server split, in-process server for singleplayer, interest management, snapshot interpolation, prediction for a test avatar, replication of soft bodies (plastic deltas) and terrain edits, dedicated server binary, versioned saves + migration tests. Bandwidth budgets met (typical play: 157 kbit/s to a client, 46 from it; budget 256). Sandbox: the planet sandbox is a client of a server it hosts or of a dedicated one (`--connect`); walk a test avatar (V), drop crates, balls and steel frames, dig; save and load the world (F3 edit files load too). **Also in F5, finishing F2–F3 work:** seamless terrain levels of detail (done: geomorphing, clipped meshes with caps instead of skirts, crease-free elevation; ADR-0006 amended) and more realistic contacts (done: contact laws from the materials, Hertz points and face patches in series with the resolvable stiffness, which stiffens with the load a contact carries at rest, critically damped on the gap's own rate; strain hardening and Cowper–Symonds rate-dependent plasticity; rigid bodies solved jointly with the structures they rest on; slender members that buckle, split as they are compressed and given EN 1090-2's crookedness; convex hulls as collision shapes (rocks, wedges, any convex part); ADR-0005 amended; then the contact law revised: the forces of a face's lifted corners reach the bodies, impacts carry friction, normals turn with their bodies and balls are measured to a box's or hull's closest point, faces on curved ground press with the ground's depth measured at their triangles' corners and as a punch of the area they press with, and bodies dropped on bumps come to rest; ADR-0005's last amendment. Still soft: sharp corners on flat faces) |
| F6 | Simulation domains | **Done** (ADR-0009–0016; ADR-0004 and ADR-0005 amended; fast ticks after it: ADR-0017; `docs/validation/f6-validation.md`; plan: `docs/milestones/done/f6-plan.md`). The engines for each domain, each validated against analytic or reference results, each with a sandbox scene: **materials & chemistry** (species DB, mixtures, kinetics, equilibrium, mass/energy balance), **thermal** network, **electrical** MNA (DC/transient/AC), **fluids** (pipes, atmospheres, aero panels, buoyancy), **mechanical** drivetrain, **logic** (signals + sandboxed Lua VM) |
| F7 | Scale & hardening | **Done** (ADR-0018–0021; `docs/validation/f7-validation.md`; plan: `docs/milestones/done/f7-plan.md`). Data packs with a validator and hot-reload; simulation LOD (resting islands parked bit for bit beyond 3 km); abstract machines (rates measured from their own full simulation by probes, the rate solver exact between events; every stock within 1 % of full); stress scenarios whose hashes are identical on Windows, Linux and macOS; a profiler of our own and the pass it found (the reference tick within 10 ms projected). Exit criteria: Simulation LOD (active / abstract / on rails), the abstract-mode rate solver, stress scenarios on all three operating systems, data/mod pipeline (data packs, validator, hot-reload), profiling pass. **Foundation gate:** every validation suite green and every budget met on Windows, Linux and macOS before Phase B starts |

## Performance track (full)

#### When the physics gets faster: the performance track

The levers within the solvers' present design were measured and taken or rejected in ADR-0017 and ADR-0021. What remains needs different methods (weeks each). Each package is scheduled where gameplay first produces its load, so it is built and measured against real play rather than synthetic scenes:

| Package | What | Lands in | Why then | Target (development machine) |
|---|---|---|---|---|
| **P1: piles** | First pass (brought forward after G1.2d) done 2026-10-18: the legs' struts and about 8 % off a ragdoll's step; what follows stays here, starting from its measurements (ADR-0024, "Outcome of the first pass"). Revised after its survey of prior work (ADR-0024, 2026-10-18): jointed bodies (ragdolls) stepped as one articulated body in reduced coordinates within the implicit step, joints in maximal coordinates kept for loops and grabs (RedMax's hybrid); friction updated within Newton's iterations; a large group's contact solve split across cores by consensus ADMM where groups have hundreds of bodies (piles). With it: friction on fresh normal forces (no contact's friction on a normal force more than 5 % off its own), edge contacts and face patches made consistent (no rattling rocks kept awake), per-group turn substeps, cheaper faces over curved ground | **G1** (first pass); the rest **G2P** | Felled logs, mined boulders and dropped items pile up on terrain | Rock pile worst 18.2 → ≤ 5 ms, p99 14.2 → ≤ 2; 50 crates on terrain no slower than on a plane ×1.2 |
| **P2: the structure solve** | SIMD kernels with runtime AVX2/NEON dispatch, fewer passes over the elements, less memory traffic when many structures step at once | **G2** (first pass); the second **G2P** | Buildings put the reference load's 20,000 beams into real play | Reference tick ≤ 8 ms projected (today 9.1–9.7, a thin margin); eight 5,000-beam bridges at once ≤ 1.3× one alone (today 1.6×). **First pass (2026-10-23, ADR-0035): not met.** SIMD block kernels built, bit for bit (welded block solve −9 %, factorisation −15 %; the bridge and the reference tick unchanged: their solves are bound by memory bandwidth, not arithmetic). Eight at once is bound by the factors' bytes (eight 12 MB factors overfill the 96 MB L3; streaming alone is 2.4–2.8× slower per thread with eight at once): 1.3× needs about three times fewer bytes a solve, which only an f32 factor or fewer solves give (both change trajectories: a decision). The reference tick needs the members' evaluation in SIMD, bit for bit (next) |
| **P3: struck structures** | Subcycling the struck region: its joints in short steps, the rest of the structure in the tick's, energy exact where they meet | **G2P** (measured in G2) | Collapsing buildings and loads dropped on structures are G2's core | Bridge struck 32.8 → ≤ 5 ms; crash 19.0 → ≤ 5; every crush, crash and impact test within its present tolerance. **Measured, not built (2026-10-23, ADR-0035):** bridge 31.7–33.2 ms, crash 16.8–17.5 (best of seven). 5 ms is 0.15 ms an impact substep. The crash's 12-node frame is struck whole, so subcycling cannot help it: its tick is 495 Newton iterations, most of them in members' plastic splits. Subcycling (Prakash–Hjelmstad) stays the method for large structures struck at a few joints, weeks of work |
| **P4: networks beside the tick** | A network's ordering, analysis and first factorisation built on worker threads and swapped in at a fixed tick; the same for an edit of an island's topology | **G3** (drivetrains), **G4** (grids, heat) | Players build and edit networks while they run | No tick > 5 ms when a 20,000-node network is built, loaded or edited (today 20.7 ms) |
| **P5: meshed pipe networks** | Supernodal Cholesky (SIMD kernels from P2), PCG for large meshed thermal and electrical islands | **G5** | Refineries mesh their pipes | A 2,500-junction meshed network at 60 Hz within its share of the tick (today it is stepped at 20/10 Hz) |
| **P6: many vehicles** | Islands on their own thread groups; impacts of many crashing soft bodies (with P3) | **G6** | Eight players each driving a soft-body vehicle | Ten cars crashing in pairs at 15 m/s: worst tick 91 → ≤ 5 ms |
| **P7: servers on VMs and real hardware** | Parallel grain chosen from the wake-up cost measured at start; the first measurement on a real min-spec CPU | **G4** (first playtest on a rented Linux server) | Dedicated servers run on VMs, and min-spec is only projected so far | Reference tick in a Linux VM within 1.25× of native (today 28.8 ms projected against 9.2); min-spec projection confirmed or the budgets corrected |
| **P8: final pass** | PGO, `dist` builds measured, every play scene on real min-spec hardware on all three operating systems and the Steam Deck | **G11** | Headroom; the hardware matrix | Every gate met on real min-spec hardware |

## Phase B milestones table (as written before the trim)

#### Milestones

| # | Milestone | The loop it makes playable | Performance |
|---|---|---|---|
| G1 | Player & interaction | Start with nothing but clothes, make stone tools, fell a tree, dig ore, carry it home, with friends | P1 |
| G2 | Building system | Build a bridge or a tower from parts, load it, watch it hold or collapse | P2 (first pass) |
| G2P | Performance | Every G1 and G2 play scene within its gates: piles and fallen players at rest, struck and collapsing structures, large steel frames | P1 (the rest), P3, P2 (second pass) |
| G3 | Mechanical power & first production chains | Water wheel or windmill → shafts → crusher, mill, furnace → your own steel, made into your own beams | P4 (drivetrains) |
| G4 | Heat engines & electricity | Coal → boiler → steam engine → generator → grid → lights, motors, aluminium | P4 (grids), P7 |
| G5 | Chemistry & fluids | Crude oil → fuels and plastics; air → oxygen; ammonia → fertiliser | P5 |
| G6 | Vehicles | Build a truck, boat or plane from your own parts and fuel; crash it | P6 |
| G7 | Automation & logic | An ore-to-steel line that runs itself under Lua controllers | — |
| G8 | Rockets & space | A rocket from your own aluminium and liquid oxygen, to orbit and the moon | — |
| G9 | Survival, PvE, PvP | Needs, food, fauna, hazards, weapons and raids | P3 rechecked (explosions) |
| G10 | Advanced tech | Chips from quartz, fission, superalloys, composites | — |
| G11 | Polish | The game as others will first meet it | P8 |

## Per-milestone detail (as written before the trim)

#### G1: Player & interaction

Detailed plan: `docs/milestones/done/g1-plan.md` (its sub-milestone numbering supersedes the outline below; it adds joints, a play-scene harness and the art direction with an asset pipeline). **Re-planned 2026-10-22, before G1.5:** there is no landing pod and no kit. The player starts in their clothes, gathers stones and wood, and makes tools with one generic tool system (a head, a haft and a joint, with properties from their materials). Trees are one generic system of species' attributes. Only the fundamentals are built, so that G1 is playable soon.

- **G1.1 The character.** The ball avatar (ADR-0008) becomes a physics character:
  - real mass (about 80 kg plus suit and load); walking as forces through the feet, so slopes are climbable by friction (μ from the materials underfoot) and the ground is pushed back (a raft moves when walked on);
  - jumping, crouching, climbing (ladders and handholds as constraints with a grip-force limit), swimming and drowning (lifts *avatars in water*: buoyancy and drag on the body);
  - a jetpack and EVA thrusters with finite propellant (Δv = Isp·g₀·ln(m₀/m₁));
  - a ragdoll (articulated rigid bodies with joint limits) on big impacts;
  - **injury** from the body's peak deceleration and impulse, not from height.
  
  Lifts *predicting bumps into things*: the client's prediction world holds the bodies near its player, so walking into a crate is predicted rather than corrected.
- **G1.2 Interaction.** Tools (hands, pick, shovel, axe, saw; powered drills with G3–G4) used on what the crosshair points at, within 2.5 m of the hands. Carrying and throwing bodies through a grab constraint whose force limit is the character's strength (a 500 kg crate cannot be lifted, only dragged if friction allows). The time a dig takes comes from the tool's power and the rock's strength in the geology data. Lifts *small edits vanish at a distance*: a dug hole stays visible at every level of detail.
- **G1.3 Mining with real composition.** A dug volume yields its rock's mass and mineral composition at that point (ore grade from the deposit models, ADR-0006) as bulk items. Breaking larger pieces makes boulders (hull bodies). Prospecting: rock colours per material, and an assay tool that reads a sample's composition.
- **G1.4 Trees.** Procedural trees as beam structures from wood species data (density, stiffness and strength along the grain), placed by biome. Felling by cutting members: the tree falls and breaks under its own physics. It is bucked into logs (structure bodies) and wood items.
- **G1.5 Inventory.** Bulk items (mass, composition, temperature) and discrete items (a part instance with material, dimensions and quality). Capacity by mass and volume, not slots. Dropped items are physical bodies; containers hold items. Every transfer is a server-authoritative transaction, saved.
- **G1.6 HUD and first vitals.** Health; suit readouts measured from the surroundings (pressure, temperature, O₂; consumption and needs come in G9); interaction prompts; the inventory window (egui, the game's theme) showing mass and composition.
- **P1: piles** (performance track).
- **Play scenes:** *lumberjack* (20 trees felled on a slope, logs rolling and piling); *quarry* (a 10 m pit dug, 200 boulders and dropped bags); *crowd* (8 players walking, jumping and carrying in one place, ≤ 256 kbit/s each).
- **Demo:** spawn with nothing but clothes, make a stone axe and a pick, fell a tree, dig ore, carry both back, save, load; then the same with a second player.

#### G2: Building system

Detailed plan: `docs/milestones/done/g2-plan.md`. Re-planned 2026-10-23, before G2, with the user (principle 13): building is by hand, as on a real site. Parts are carried, put in place and fastened; nothing snaps, previews or undoes. Blueprints and precise placement move to the tools that make them possible (G3, G6, G7/G10).

- **G2.1 Parts and fasteners** (`creeer_building`), as one generic attribute system:
  - parts are the discrete items the player has (G1.5), with the material and dimensions they were made with: logs, sawn beams and planks, rods and bars, panels and plates. A part's mass, inertia and section properties are computed from its shape and material (lifts *the sandbox's built-in S235*), tested against section tables. Rolled sections (I, H, channels, angles, tubes) are the same system's data once G3's rolling mill makes them;
  - fasteners are data with physical attributes: a joint's stiffness, slip and strength come from its fastener's count, size and material and the parts it joins (Eurocode 5's dowel-type rules for nails and pegs; friction and rope strength for lashings). G2 proves the system with **lashings, wooden pegs and nails**. **Welds and bolts** must later be data entries and one joint law each, with no change to the system. Nails need iron, so survival players get them with G3; creative servers have them from the start.
- **G2.2 Building by hand.** A part is held by the grab constraint (G1.2), so its weight is real: a heavy or overhead beam needs props, rope, scaffolding or a second player, and a brace holds a part still against the body. It is put against another part by hand, as straight as the player judges it, and fastened with a tool action that takes time (lash, drill and peg, hammer a nail). The joint forms where the parts touch. Cutting to length is a saw cut where the player points, or along a mark made against another part to copy its length. Fastening takes the fastener items from the inventory; creative servers give materials freely. Taking a structure apart means pulling the nails, cutting the lashing or sawing the member.
- **G2.3 Structure → physics.** Fastened parts are a structure (ADR-0004): resting on the ground by friction, or anchored by a post dug in and backfilled (its pull-out and lateral strength from the soil). It is quasi-static at rest and collapses when overloaded (yield, buckling, fracture, joints that slip and pull out). Lifts *lateral-torsional buckling* (beams in buildings are bent about their strong axis) and *members colliding with each other* (a collapse must not fold through itself). In survival a structure shows only what a real one does: sag, sway, cracks and failure. The stress overlay is a debug view on creative and test servers.
- **G2.4 Damage and deconstruction.** Cutting members (saw now, torch later); salvage returns the material less the cut's waste; bent parts keep their plastic deformation; pulled fasteners can be reused when undamaged.
- **P2: the structure solve** (performance track): its first pass. P3 and P2's second pass moved to G2P (the user, 2026-10-24: G2's gaps recorded and left; 2026-10-29: a performance milestone before G3).
- **Play scenes:** *tower* (a 20-storey steel frame of about 20,000 beams under wind, at rest); *collapse* (the tower loses a ground-floor column); *drop* (the sandbox's 10 t block on a 40 m bridge); *builders* (8 players building by hand at once). The tower and the bridge are assembled by script, as play scenes are.
- **Demo:** in survival, build a log bridge across a gorge by hand with lashings and pegs, load it with crates, watch it sag, overload it until it collapses; on a creative server, the same with nailed timber and the stress overlay.
- **G2.11 Playability** (added 2026-11-13 with the user; `docs/milestones/playability-plan.md`): everything the player meets brought to a good standard before G2 closes, by streams worked side by side: ground, sky and light; parts and trees; HUD and menus; moving and looking; frame time; tick time (G2P's breaking tick and poles at rest brought forward); sound; and the building system, oriented on The Enjenir, with the bridge as the first thing that must be fun.

#### G2P: Performance (Pragmatic Physics Split — Revised 2026-12-01)

Updated 2026-12-01 with the user to prioritize **realistic player-perceived physics and fast iteration to G3**:

- **Clean physics split:**
  - **Keep 100% realistic (Creëer's engineering core):** implicit beam FEA for built structures (`Structure`, real `E/G/A/I/J`, plasticity, fracture, Eurocode 5 fasteners), plus real chemistry, metallurgy, thermal, drivetrains, circuits, fluids, and orbital mechanics.
  - **Simplify loose rigid contacts, ragdolls & ground manifolds:** replace stiff Hertzian penalty contacts + 640-triangle curved ground patches + energy-guard workarounds on loose rigid bodies and ragdolls with a **deterministic `f64` TGS (Temporal Gauss-Seidel) impulse + split-impulse contact/joint solver** and **sparse terrain contact manifolds**, coupled cleanly to implicit FEA structures with **capped impact substeps (≤ 4)**.
- **Deferred:** P2's skyscraper SIMD (`tower` / 500-node steel frames) is deferred until large steel frames matter in gameplay; soil-plasticity / 30°-rim micro-work (`g2p-p1-ground`) is superseded by TGS contacts.
- **Fast development workflow:** `cargo xtask fast` (~30 s, release unit tests) for daily commits; full `cargo xtask ci` (with visual goldens) before milestone merges; gate on **physical invariants and playable frame budgets** (normal play ≤ 5 ms, worst collapse ≤ 16 ms = 60 FPS) rather than brittle chaotic micro-hashes; ADRs reserved for major architectural decisions.
- **Demo:** every G1 and G2 play scene smooth and realistic on the development machine, then merge `g2` and start **G3**.

#### G3: Mechanical power & first production chains

Detailed plan: `docs/milestones/g3-plan.md` (re-planned 2026-12-06 with the user: minimal prebuilt parts, no Factorio/Satisfactory inventory-slot machines, KSP-like physical feel, starting with 2D white-paper drafting & site guides in ADR-0044). Machines are built from generic parts wherever their function can be computed from them: a crusher is jaws, a frame and a drive; a mill is a drum, its charge and a drive. A machine is a single designed part only where the physics cannot yet be composed, and that is recorded as a limit.

- **G3.0 From stone to metal.** Fire by friction (a bow drill: heat from the friction's power, ignition from the wood's data); charcoal; clay dug and fired in a pit kiln (ceramics as materials); copper from malachite or native copper in a charcoal-fired pit furnace, cast in clay or stone moulds; bronze with tin from cassiterite. The generic tool (G1.6d) takes metal heads. Each step is one generic process (heating, reduction, casting) from `creeer_thermal` and `creeer_chem`, not a recipe.
- **G3.1 Power sources.** A hand crank; a windmill (aero panels on its blades, lifts *a wind field*: a height profile and gusts); a water wheel fed from a reservoir through a sluice (pipe network). Rivers are not part of the terrain yet: decided at G3's start whether they come here.
- **G3.2 Drivetrains as gameplay** (`creeer_mech`, ADR-0012). Shafts, gears (module, tooth count), belts, chains, clutches and flywheels, as parts on structures (reaction torques). Lifts *gear-mesh and belt compliance*, *belt creep*, *Stribeck friction*, *gearboxes' churning losses* and *two machines on one drivetrain coupled within a step*: chained machines expose all of them.
- **G3.3 First machines and bulk handling.** A jaw crusher and a ball mill (energy from the Bond work index, the product's size distribution), screens, a sawmill (logs → planks and timber members), a trip hammer. Conveyors driven by shafts, chutes, hoppers and bins; material on a belt is a bulk flow, not bodies. A simple arm with taught positions (programmed in G7).
- **G3.4 Concentration.** Gravity concentration (jigs, shaking tables) and magnetic separation first; froth flotation with a collector from the chemistry (recovery against particle size and reagent).
- **G3.5 Heat and smelting.** Charcoal from wood (pyrolysis), coal; a bloomery, crucible furnaces and a blast furnace, with temperatures from the thermal network and reactions from `creeer_chem` (carbothermic reduction of iron oxides; roasting and smelting copper sulfides to matte and copper). Lifts *activity models* as far as smelting needs: a slag model (FeO–SiO₂–CaO) for slags and the metal they leave.
- **G3.6 Shaping.** Casting (solidification time from the heat flow), forging, a rolling mill, wire drawing, a lathe and a mill with tolerances; measuring and marking tools (tape measure, steel rule, square, spirit level, jigs and templates), the second step of principle 13's ladder. A part's microstructure (carbon content, grain size, heat treatment) sets its E, yield strength and UTS, so **a beam rolled from your steel has your steel's strength**.
- **G3.7 Steel.** Pig iron fined to steel with air (Bessemer; oxygen comes in G5), carbon controlled by the chemistry.
- **G3.8 Progression and statistics.** No tech tree: an engineering notebook records what the player has identified and made (minerals, reactions, alloys), and the Codex opens by observation, not by unlocks. Production statistics per machine and network, from their ledgers. The player's machines go abstract when nobody is near (ADR-0020); lifts *machines sharing stocks*.
- **P4: networks beside the tick**, for drivetrains (performance track).
- **Play scenes:** *mill* (a water wheel driving 30 machines through 200 shafts and gears, conveyors carrying ore); *smelter* (a blast furnace and five furnaces, thermal and chemistry); *away* (the factory abstract while its player is away and back, every stock within 1 % of full simulation).
- **Demo:** from an ore outcrop to a steel I-beam rolled from your own steel, built into a structure, its properties shown in the inspector.

#### G4: Heat engines & electricity

- **G4.1 Steam.** Boilers burning fuel by real combustion chemistry, a steam engine (pistons, a real Rankine cycle, efficiency from the states) and a steam turbine, condensers, safety valves. Lifts *two-phase heat transfer* (boiling and condensing on surfaces) and *two-phase pipe flow* (steam lines). A boiler can burst: pressure in its wall's stresses, so a vessel fails as its structure does.
- **G4.2 Generators and motors as gameplay.** Dynamos, alternators that synchronise to a grid, induction motors; wires as parts (material and cross-section → resistance and heating; insulation that melts); switches, fuses and breakers.
- **G4.3 Grids.** AC grids, transformers, transmission lines. Lifts *unbalanced three-phase grids* and *mixed AC/DC* (rectifiers and inverters, as average models: batteries meet grids here).
- **G4.4 Storage.** Lead-acid batteries from their real chemistry, flywheels, pumped hydro.
- **G4.5 Electrochemistry.** Hall-Héroult aluminium (bauxite → Bayer alumina → cryolite-bath electrolysis, Faraday's law), copper electrorefining, an electric arc furnace for steel.
- **P4: networks beside the tick**, for grids and heat; **P7: servers on VMs and real hardware** (performance track).
- **First multiplayer playtest** on a rented Linux server.
- **Play scenes:** *powerplant* (three boilers, two engines, a grid of 20,000 nodes lighting a base); *grid edit* (players connecting and cutting parts of a running grid); *potline* (an aluminium smelter's cells).
- **Demo:** a coal-fired steam plant that lights a base and runs an aluminium smelter.

#### G5: Chemistry & fluids

- **G5.1 Pipes and tanks as gameplay.** Pipes as parts (diameter, material and wall → burst pressure), pumps, valves, tanks, gauges, heat exchangers; leaks and bursts. Lifts *compressors in gas networks* and *heat exchange of pipes with their surroundings*, and *water hammer and cavitation* if pumps and valves show the need.
- **G5.2 Reactors.** Batch, stirred and plug-flow reactors as parts with real kinetics, heating and cooling jackets; runaway reactions as a hazard (heat and kinetics coupled).
- **G5.3 Separation.** Distillation columns, absorbers, crystallisers, filters, dryers. Lifts *distillation-grade vapour pressures* and *activity models* for azeotropes (ethanol and water).
- **G5.4 Chains.** Air separation (oxygen, nitrogen, argon; lifts *cryogenic liquids*, which G8 needs; the jetpack's nitrogen comes from here, or its compressed air from G4's compressors, and nothing refills it for free), Haber-Bosch ammonia → nitric acid → fertiliser, the contact process (sulfuric acid), crude distillation → fuels, cracking → ethylene → polyethylene (plastics as materials with properties), cement and concrete (a structural material for G2's catalog), glass. Oxygen steelmaking replaces Bessemer.
- **P5: meshed pipe networks** (performance track).
- **Play scenes:** *refinery* (a meshed network of 2,500 junctions with columns, at 60 Hz); *chemical plant* (100 reactors).
- **Demo:** crude oil to petrol and plastic; air to liquid oxygen; ammonia to fertiliser.

#### G6: Vehicles

- **G6.1 Wheels.** A tyre model (Pacejka or a brush model fitted to the rubber's properties: load sensitivity, slip, heat); springs and dampers as parts; steering geometry.
- **G6.2 Engines and drivetrains.** Combustion engines (Otto and Diesel cycles from G5's fuels: torque, consumption, exhaust composition), clutches, gearboxes and differentials; electric drive from G4. Lifts *a drivetrain feeling its body's linear acceleration*.
- **G6.3 Building and driving vehicles.** Vehicles are free structures built with G2's tools, made precise with G3's measuring tools and paper drawings (principle 13: paper from wood pulp, a drawing board, dimensions written on the drawing and followed with the tape measure); they deform and tear in crashes. Seats and controls: the character drives.
- **G6.4 Water.** Boats and propellers. Lifts *waves* (a sea state, roll damping by radiation), *water over the deck*, *sloshing in hulls*, *added mass as a tensor* and *hull drag*.
- **G6.5 Air.** Aircraft from aero panels, lifts *aero interference* (downwash on tailplanes, panels' pitching moments).
- **G6.6 Vehicles in multiplayer.** A driver predicts their own vehicle; others are interpolated; plastic deltas of crashed vehicles within the bandwidth budget.
- **P6: many vehicles** (performance track).
- **Play scenes:** *crash* (ten cars crashing in pairs at 15 m/s); *convoy* (8 players driving trucks over terrain); *harbour* (five boats in waves); *airfield* (three planes).
- **Demo:** a truck with a diesel engine built from your own steel hauling ore; a crash test; a boat; a small plane.

#### G7: Automation & logic

- **G7.1 Sensors and actuators.** Position, speed, pressure, temperature, level, composition (a spectrometer) and item sensors; valves, motors, pistons, arms as actuators.
- **G7.2 Signals.** Gates and wires as parts; lifts *messages between controllers* beyond wires (buses, radio).
- **G7.3 Lua controllers in the game** (ADR-0015). A code editor window, the instruction budget shown, prints and stepping for debugging. *Saving a script's functions and coroutines* is decided here (lift or keep restarting from source).
- **G7.4 Logistics.** Programmable arms, sorting by composition, routing items between machines; carts on rails.
- **Play scenes:** *automated factory* (500 controllers at their budgets, 1,000 sensors).
- **Demo:** the G3 ore-to-steel line running by itself under Lua control.

#### G8: Rockets & space

- **G8.1 Rocket engines.** Isp from the propellants' chemistry (combustion equilibrium → chamber temperature, γ, molar mass → c*, nozzle expansion), pressure-fed and pump-fed cycles, gimbals; cryogenic tanks that boil off (thermal).
- **G8.2 Staging.** Decouplers, launch clamps, the Δv and staging calculator.
- **G8.3 Flight.** Maneuver nodes on the map (lifts *maneuver nodes*); lifts *the transonic gap*; re-entry heating with heat-shield and ablative materials.
- **G8.4 Other worlds.** Landing on and building on moons and planets: lifts *other bodies' terrain* (more than the nearest body streamed, eclipses) and *the sea in the solar-system view*; *J2* if sun-synchronous orbits are wanted. Life support for bases is basic here, full in G9.
- **G8.5 Moving bodies.** Engines and mass drivers on asteroids push them (ADR-0007); lifts *spins never change* (pushes torque bodies).
- **Play scenes:** *launch* (a 2,000-part rocket at lift-off, its structure flexing under thrust and aero); *station* (two players assembling a station in orbit); *landing* (on the moon).
- **Demo:** a rocket of your own aluminium on liquid oxygen and kerosene, to orbit and down on the moon.

#### G9: Survival, PvE, PvP

- **G9.1 Needs.** Hunger, thirst (water quality from its chemistry), O₂ and CO₂ (a suit and base life support with real gas exchange), body temperature (the body as a thermal node with metabolism), radiation dose. Food: crops that need soil, water, light and G5's fertiliser; cooking.
- **G9.2 Fauna.** Procedural creatures per planet: articulated physics bodies, behaviour-tree AI, hunting.
- **G9.3 Hazards.** Storms (the wind field), meteor showers, quakes (ground motion into structures), extreme temperatures, radiation belts. Lifts *terrain edits far from players*: a landslide or crater wakes what stands there first.
- **G9.4 Weapons.** Ballistics with drag, penetration from the target's material, explosives as blast pressure on structures; weapons are manufactured parts.
- **G9.5 PvP rules.** A PvP toggle, raid windows, land claims. Lifts *secure connections* (connect tokens) and *signed packs* for public servers.
- **P3 rechecked** with many struck regions at once (explosions).
- **Play scenes:** *raid* (8 players with explosives against a fortified base); *storm* (a base in a storm); *herd* (50 creatures).
- **Demo:** survive a night on a new planet: food, air, a storm, a raid.

#### G10: Advanced tech

- **G10.1 Semiconductors.** Quartz → metallurgical silicon → the Siemens process → Czochralski → wafers → lithography → chips. Lifts *transistors* and electronic components, and chips feed G7's controllers (the optional RISC-V CPU is decided here). Computers run CAD and drive CNC machines, the last step of principle 13's ladder: design files (data files validated like a pack) are shared between players, and machines and robot arms build from them exactly. Whether a simpler CAD comes earlier on G7's controllers is decided at G7.
- **G10.2 Fission.** Uranium deposits (ADR-0006) → enrichment → reactors with kinetics and decay heat, shielding, radiation.
- **G10.3 Materials.** Stainless steels, superalloys, titanium (Kroll), carbon-fibre composites. Lifts *local buckling of thin walls* (shell elements) if thin aerospace structures need it.
- **Demo:** a chip made from sand running a controller; a fission plant on the grid.

#### G11: Polish

- **G11.1 Look and sound.** The art pass (the Factorio-like style everywhere), audio (`kira`). With it comes the polish deferred from earlier milestones (principle 10, `docs/future-improvements.md`): decoratives, the UI's theme and font, icons in the inventory, golden images of the UI, a first-person camera, and the ragdoll's off-centre collision boxes.
- **G11.2 Learning and the start.** The complete Codex with its formulas, and onboarding for the first hour. The arrival's staging and story (a landing pod or another start), which never gives the player more than the clothes they wear.
- **G11.3 Settings.** Quality presets, the render-scale slider, temporal upscaling, MSAA settings (lifts *MSAA memory*), accessibility, key bindings.
- **G11.4 Modding.** Modding docs and the Lua scripting API for mods.
- **G11.5 Shipping.** Packaging for all three operating systems and the Steam Deck (§5).
- **P8: final pass** (performance track).

## Archived: F0 bootstrap steps (old plan.md sections 8–9)

## 8. Immediate next steps (F0, after approval)

1. **The user installs the Rust toolchain:** `rustup` (stable, MSVC target) plus the Visual Studio Build Tools (C++ workload). Then I check that `rustc` and `cargo` work.
2. `git init`, a `.gitignore`, and the Cargo workspace with the crate skeletons from §3 (empty crates with one smoke test each). Set up the release and dev profiles from §5.
3. `creeer_math`: f64 frames, the camera-relative transform and `libm`-based deterministic functions, with tests.
4. `creeer_client`: a winit + wgpu window, free-fly camera, reversed-Z, grid and debug-line renderer, egui overlay (FPS, frame-time graph), and a simulation thread with render interpolation.
5. `creeer_tools`: a headless scenario runner skeleton, `cargo xtask ci`, and `cargo xtask perf` (stress scenarios + regression check against a baseline).
6. A GitHub Actions matrix for Windows, Linux and macOS. This needs a GitHub remote; I'll ask before pushing anything. Until then, `xtask ci` runs locally.
7. Spikes a/b/c with `criterion` benchmarks; results go in `docs/adr/0001-engine-and-language.md` and `docs/adr/0002-physics-solver.md`.
8. Demo and review with the user, then on to F1.

## 9. Verification for F0

- `cargo xtask ci` passes: fmt, clippy with no warnings, all tests.
- `cargo run -p creeer_client --release` opens a window with a flyable camera, grid, debug lines and an FPS/frame-time overlay. It runs at the monitor's refresh rate, and frame time stays stable even with an artificially slowed simulation tick, which proves the decoupling works.
- `cargo xtask perf` prints the spike numbers and p50/p99 frame times against their budgets.
- A test at a 500 km offset shows camera-relative rendering error below 1 mm.
- A cross-platform determinism test: the same scenario gives the same state hash on Windows, Linux and macOS in CI.

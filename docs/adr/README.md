# Architecture decision records

One file per decision, numbered in order (`NNNN-short-name.md`). A decision that changes later is amended in its own file ("Amended in …"), with the date and the reason, and never silently rewritten.

## What every ADR contains

1. **Status, context, builds on, evidence.** The header: whether it is proposed, in progress or accepted; what asked for it; the ADRs it rests on; where its code, tests and benchmarks are.
2. **Prior work** (required, from 2026-10-18; plan.md §1, principle 12). Before the design: how others have solved the problem, with sources.
   - **Where to look:** papers (SIGGRAPH, ACM TOG, Eurographics, arXiv), other engines' documentation and source (PhysX, MuJoCo, Havok, Jolt, Bullet, Box2D, Godot, Unreal), shipped games and their talks (GDC), standards and handbooks for physical data.
   - **What to record:** each relevant method in a line or two (what it does, its reported results and limits), and what it means for Creëer: taken, adapted, or why not. A table with sources is the usual form.
   - **What decides:** the design starts from what the survey found. A method is built from first principles only where the survey shows nothing fits, and the ADR says so.
   - A survey that finds nothing is recorded too, with what was searched.
3. **Decision.** What was built, and why, with the numbers that decided it.
4. **Measured and rejected.** Every variant tried and not taken: what it was, what it measured, why it was rejected. Kept patches go beside the ADR (`docs/adr/NNNN/`), since session scratch space does not last.
5. **Validation.** The tests and their results against analytic or published references.
6. **Cost.** Its budget and what it measures, on the development machine.
7. **Limits.** What it does not do, each also in `docs/future-improvements.md`.

## Why the survey is required

P1 (ADR-0024) spent weeks on methods the literature had already settled. The ragdolls' slowness had a known answer, reduced coordinates with maximal-coordinate constraints only where loops close (RedMax, 2019). ADR-0022 had rejected reduced coordinates for closed loops without looking. The method P1 planned, a group split across cores, was shown by published results not to pay for groups of tens of bodies. An hour's search would have found both.

ADRs written before 2026-10-18 have no Prior work section. When one of them is amended, or its subject comes up again, its survey is done then and added.

## Index (all ADRs)

Status is the ADR's own header, shortened. "Partly superseded" means one decision in it was settled later (see the note at the top of that ADR); the rest stands.

| ADR | Title | Status | Summary |
|---|---|---|---|
| [0001](0001-engine-and-language.md) | Custom engine in Rust | Accepted | Rust custom engine; F0 spikes confirm the choice. |
| [0002](0002-physics-solver.md) | Physics solver: XPBD for dynamics, exact FEM for structures | Accepted, partly superseded by ADR-0004 | XPBD dynamics + exact FEM at rest; moving stiff structures settled by ADR-0004. |
| [0003](0003-render-architecture.md) | Render architecture | Accepted | wgpu renderer: planetary scale, instancing, Vulkan/DX12/Metal portability. |
| [0004](0004-structural-dynamics-solver.md) | Structural dynamics: implicit BDF2 with a prefactorised sparse direct solve | Accepted | Implicit BDF2 structures with deterministic sparse direct solve. |
| [0005](0005-contacts-impacts-plasticity.md) | Contacts, rigid bodies, impacts and plasticity | Accepted (amended through G2.11) | Energy-guarded implicit contacts, impacts, plasticity, fracture and hulls. |
| [0006](0006-planets-and-terrain.md) | Planets and terrain | Accepted | Cube-sphere voxel planets, geology, diggable terrain, saves as deltas. |
| [0007](0007-orbital-mechanics.md) | Orbital mechanics and the solar system | Accepted | Full n-body bodies with pushes; IAS15 rails for ships and small bodies. |
| [0008](0008-networking-and-persistence.md) | Networking and persistence | Accepted | Authoritative client/server, prediction, versioned saves, bandwidth budgets. |
| [0009](0009-network-kit.md) | The network kit shared by the simulation domains | Accepted | One sparse network solver kit and ledgers shared by every F6 domain. |
| [0010](0010-thermal-networks.md) | Thermal networks | Accepted | Lumped conduction, convection and radiation with melting. |
| [0011](0011-electrical-networks.md) | Electrical networks | Accepted | Modified nodal analysis: DC, transient and AC phasor circuits. |
| [0012](0012-mechanical-drivetrains.md) | Mechanical drivetrains | Accepted | Rotational shaft/gear/belt network with reaction torques on bodies. |
| [0013](0013-chemistry.md) | Materials and chemistry | Accepted | Species thermodynamics, Gibbs equilibrium, kinetics, balanced reactors. |
| [0014](0014-fluids-air-and-water.md) | Fluids, air and water | Accepted | Pipe networks, atmospheres, aero panels, buoyancy and flooding. |
| [0015](0015-logic-and-lua.md) | Logic and Lua microcontrollers | Accepted | Signal wires, gates, sensors and sandboxed Lua 5.4 controllers. |
| [0016](0016-integration-and-multi-rate-coupling.md) | Integration and multi-rate coupling | Accepted | Fast/slow domain coupling that keeps mass and energy ledgers closed. |
| [0017](0017-fast-ticks-solver-redesign.md) | Fast ticks without loss: impacts, Newton and friction redesigned | Accepted (closed 2026-10-18) | Measured speedups kept; 2–3 ms target deferred by the user. |
| [0018](0018-data-packs.md) | Data packs, the validator and hot-reload | Accepted | Packs merge by name; `creeer_tools validate`; content hash on join. |
| [0019](0019-simulation-lod-for-bodies.md) | Simulation LOD for bodies: active, parked, on rails | Accepted | Parked islands beyond ~3 km return bit for bit. |
| [0020](0020-abstract-mode.md) | Abstract mode: rate equations measured from the machines themselves | Accepted | Away factories run measured rates, probed against full simulation. |
| [0021](0021-profiling-pass.md) | The profiling pass: a profiler of our own, and what it found | Accepted | Own profiler and the pass it found; reference tick analysis. |
| [0022](0022-joints.md) | Joints | Accepted | Articulated joints: reduced coordinates, maximal for loops and grabs. |
| [0023](0023-character.md) | The character | Accepted (growing with G1.2) | Physics person: walk, climb, swim, jetpack, ragdoll, injury. |
| [0024](0024-piles.md) | Piles and ragdolls (P1) | Second pass done; gates not met | Pile/ragdoll performance; remainder measured (see ADR). |
| [0025](0025-predicting-nearby-bodies.md) | Predicting nearby bodies (G1.2e) | Accepted | Client predicts bodies near the avatar; corrections gated. |
| [0026](0026-the-look.md) | The look: models, materials, ambient occlusion and the engineer (G1.3) | Accepted | Blender models, palette surfaces, AO, skinned engineer. |
| [0027](0027-tools-reach-carrying.md) | Tools, reach and carrying, and the body's motion (G1.4) | Accepted, partly superseded by ADR-0036 | Tools, 2.5 m reach, body motion; carrying replaced by ADR-0036. |
| [0028](0028-items-and-inventory.md) | Items and inventory | Accepted | One generic item kind (bulk/discrete); inventory by mass and volume. |
| [0029](0029-loose-ground.md) | What lies loose on the ground | Accepted | Sticks/stones lie free until touched, identical for every player. |
| [0030](0030-making-by-hand.md) | Making by hand, and the one generic tool | Accepted | Knapped tools from one head/haft/joint system by material. |
| [0031](0031-trees.md) | Trees, one generic tree | Accepted | Procedural trees from species attributes; free until touched. |
| [0032](0032-digging.md) | Digging, one law for every tool | Accepted | Dug yield from geology at that point; mass conserved. |
| [0033](0033-fastened-joints.md) | Fastened joints | In progress | Joint laws from fasteners (lashings, pegs, nails; Eurocode 5). |
| [0034](0034-members-colliding.md) | Members of one structure colliding with each other | Accepted | A collapse must not fold through itself. |
| [0035](0035-structure-solve-and-struck-structures.md) | P2 and P3: the structure solve and struck structures | In progress; targets not met | SIMD kernels built; P2/P3 targets measured short, needs recorded. |
| [0036](0036-holding-by-hand.md) | Holding by hand: a firm grip, steered by the player | Amended; awaiting play at `--bridge` | Firm spatial hold; replaces ADR-0027 carrying. |
| [0037](0037-sound-from-the-simulation.md) | Sound from the simulation | Built; awaiting the user's ears | Sound synthesised from materials, velocities and breaks. |
| [0038](0038-hud-prompts-and-menus.md) | The HUD, prompts and menus | Accepted | Prompts, menus and rebindable keys: what, how, and why refused. |
| [0039](0039-the-bridge-site.md) | The bridge site: a place to build a bridge, load it and see why it broke | In progress | Prepared gully site, kit, failure readout and stress overlay. |
| [0040](0040-ground-sky-and-light.md) | The ground, its cover, and the light on it (G2.11 A1) | Accepted (amended) | Layered ground, cover, softer shadows and contact shadows. |
| [0041](0041-things-as-drawn.md) | Things as drawn: parts, logs, stones and trees (G2.11, stream A2) | Accepted (amended) | Drawn shape is the simulated shape, smooth at every distance. |
| [0042](0042-moving-and-looking.md) | Moving and looking, as the player meets them | Built; awaiting the user's play | Client-measured movement/looking fixes; two limits left open. |
| [0043](0043-a-clients-frame.md) | A client's frame: what its prediction costs, and what it need not do | Accepted | Client frame budget and prediction cuts (G2.11 A5). |
| [0044](0044-pen-and-paper-drafting.md) | Pen & paper 2D drafting and site build guides | In progress; awaiting playtest | White-paper Folios staked in 3D; blueprint snapping (G3.0). |
| [0045](0045-composable-mechanical-power.md) | Composable mechanical power primitives | In progress | Bearings/shafts/gears/winches as primitives on structures (G3.1). |
| [0046](0046-unified-solid-interactions.md) | Unified Compound-Convex Solids & Fundamental Tool-Matter Interactions | Accepted | One solid/cut/join system; gameplay emerges (Principle 14). |
| [0047](0047-felling-plasticity.md) | Felling by plastic stress block and lean-carrying loads | Accepted | A cut section holds by plastic hinge mechanics; lean, bow and wind load it; amends 0046/0031. |
| [0048](0048-tool-work-calibration.md) | Tool-work calibration — removed material from measured cutting physics | Accepted | Tool blows sized from energy, edge and material data; fitted constants labelled. |
| [0049](0049-mech-persistence-and-powered-saw.md) | Machines survive a save; the powered saw cuts by feeding | Accepted | Save v16 keeps `MechWorld`; the saw refuses crowned trunks, cuts only by feeding through its own disc and kerf, dust in one heap; amends 0045. |
| [0050](0050-adaptive-snapshot-interpolation.md) | An adaptive jitter buffer, a time-dilated playback clock, and blended run-on | Accepted | Snapshot interpolation fits its delay to measured jitter; catch-up by rate, not bursts; run-on blends back without a pop. |
| [0051](0051-xtask-law-checks.md) | LAWS.md enforced by `cargo xtask` | Accepted | Banned activity words, dependency direction and a line-count report in `fast`/`ci`; the law-2 made-up-material test (3 live, 2 ignored debts). |
| [0052](0052-solid-engine-audit-fixes.md) | Solid-engine audit fixes | Accepted | Dust-aware subtraction, local peel, staged promotion, area-exact stems, oriented bounded kerf patches, numerical severance tolerances; amends 0046. |
| [0053](0053-no-hidden-knowledge-hud.md) | No hidden knowledge on the client (LAWS.md law 8) | Accepted | The predicted chalk cut-line, coming-action labels and percentage throughs are deleted client-side; only honest sight remains. |
| [0054](0054-strike-timing.md) | A blow lands when the swing lands: one timing law from the tool's inertia, shared by client and server |
| [0055](0055-shared-carry-prediction.md) | The client steps the held load with the server's own carry law; legs brace against the push |
| [0056](0056-matter-law.md) | One material law per material id: every number the solvers read is pack data (W3-1) | Accepted |
| [0057](0057-shape-is-the-truth.md) | The object's current shape is the truth; a cut is only a message (W3-0) | Accepted |
| [0058](0058-structure-fea-fixes.md) | Structure-FEA bug fixes: hands, cut hulls, drawn joints, split records | Accepted |
| [0059](0059-bond-graph.md) | Cohesive bond graph derived from shared cell faces; breaking by load (W3-2) | Accepted |
| [0060](0060-aim-poses-solid-caches.md) | Each solid decoded once for aiming; poses sampled once a frame; rebuilt meshes freed | Accepted |
| [0061](0061-shared-faces-and-one-crown-material.md) | Internal faces never drawn; a felled crown wears the tree's material | Accepted |
| [0062](0062-powered-contact.md) | Powered saw and cam emit contacts through apply_contact (W3-6) | Accepted |
| [0063](0063-stone-chip.md) | Stone chips through the generic contact path, mass conserved (W3-5) | Accepted |
| [0064](0064-bench-view.md) | The dedicated bench view (a stance at a measured surface) | Accepted | Interact at a bench: server stance pose plus a client bench camera; same aim path and server-judged contacts as anywhere else. |
| [0065](0065-g3-2-heat-state.md) | Reaction data, and heat state on solids (G3.2 steps 0-1) | Accepted | Temperature/moisture/char trail each solid spec (save v26); reaction/refractory pack data; nothing heats yet. |
| [0066](0066-bench-holding.md) | The bench, the hook and the holdfast as made things | Accepted | Nailed bench, hook batten and forged holdfast from kit stock; blank held 287 N east / 131 N lift within 2 mm, 102 kg proof unbroken. |
| [0067](0067-mech-api-guards.md) | `creeer_mech` boundary guards: degenerate parameters refused, restored grips normalised | Accepted | Finite parameter ranges at build (audit-mech m7); a restored wrong-kind grip resets to the fresh default (m2). |
| [0068](0068-item-decode-depth.md) | Item decode is depth-bounded at 64 levels | Accepted | Deeply nested ITEM bytes are damaged, not a loader crash (audit-save-net M6); no save/protocol bump. |
| [0069](0069-prismatic-fixed-joints.md) | Prismatic and fixed joint kinds beside ball and hinge | Accepted | Exact slider/fixed constraints in both solvers (core-future-needs item 4); save tags append-only, no save/protocol bump. |
| [0070](0070-fluids-audit-fixes.md) | Fluids audit fixes (M1–M5, m1–m9) | Accepted | Dry junctions and booked-only draws, carry segment replay, 0 K layer refusal, signed turbine law (audit-fluids); no save/protocol bump. |
| [0071](0071-generic-rooted-solids-and-fracture.md) | Generic rooted solids and one contact/fracture chain (audit groups A+B) | Proposed | Design only: compound stem+branch data model, one contact→material→bond chain; GS-1…GS-15 task plan in docs/plans/generic-solids-tasks.md. |
| [0072](0072-electric-device-presets.md) | Electric device presets as pack data | Accepted | Seven device presets move from code constants to data/electric/devices.ron (audit row 57, T18); equations unchanged, no save/protocol bump. |
| [0073](0073-fluid-presets.md) | Fluid presets as pack data | Accepted | Water/methane presets move from code constants to data/fluids/presets.ron (audit row 57, T19); shipped numbers unchanged, no save/protocol bump. |
| [0074](0074-tool-hold-head-dims.md) | Tool recipes state hold and head block | Accepted | Recipe hold_n + head_dims are required pack fields (audit row 40, T09); 50_000 literal and invented head aspects deleted, no save/protocol bump. |
| [0075](0075-chem-real-gas-data.md) | Real-gas behaviour as pack data | Accepted | Critical/LJ rows move from closed code tables to data/chemistry/real.ron sidecar merged by species name (audit row 26, T16); `== "H2O"` branches deleted, no save/protocol bump. |
| [0076](0076-ground-surface-data.md) | Ground contact surface from pack data | Accepted | Required surface_modulus/surface_poisson on every rock row, stamped onto World at build (T05a); no save/protocol bump. |
| [0077](0077-mech-audit-fixes.md) | Mech audit fixes | Accepted | Cam energy bookkeeping, mixed-island freeze gather gate, incremental rebuild stamps, hooked joint, per-part gravity; save v30, protocol 53 unchanged. |
| [0078](0078-thermal-fluid-data.md) | Thermal convection fluids as pack data (T17) | Accepted | Medium enum/tables replaced by data/thermal/fluids.ron rows; shipped numbers unchanged, no save/protocol bump. |
| [0079](0079-soil-spring-data.md) | Soil springs as pack data (T08) | Accepted | Required ultimate_slip_share/soil_damping/soil_interaction on loose rows; finite skin-friction withdrawal replaces the f64::MAX sentinel (audit row 39); no save/protocol bump. |
| [0080](0080-render-audio-audit-fixes.md) | Render/audio audit fixes | Accepted | Crystal-pattern plain shadows, oak/bast loss from data, pascal loudness, culled-raise-top removed, tombstone draw guard, finite audio guards (audit-render-audio-ui M1–M6); no save/protocol bump. |
| [0081](0081-orbit-hang-fixes.md) | Orbit hang fixes | Accepted | Coincident-body and non-expanding-spacing refusals at load, rails approach reach includes body travel (audit-building-terrain B2/B3/M1); no save/protocol bump. |
| [0082](0082-building-audit-fixes.md) | Building audit fixes | Accepted | Degenerate parts/joints refused in assembly, soil/hammering/rock inputs guarded, folio caps enforced (audit-building-terrain M2/M3/M4/M7/m5); no save/protocol bump. |
| [0083](0083-terrain-streamer-fixes.md) | Terrain streamer fixes | Accepted | Any-overlap edit occupancy descends the streamer to a resolving level, share-on-write edit snapshot with memoised window and replacement journal, hashed 64-bit chunk ids (audit-building-terrain B1/M5/M6); no save/protocol bump. |
| [0084](0084-rates-net-guards.md) | Rates/network boundary guards | Accepted | Non-finite rates refused at the Stock/Flow/Process boundary, finite ledger sums asserted, validating Schedule constructor with panic-free due() (audit-electric m9/m10); no save/protocol bump. |
| [0085](0085-electric-audit-fixes.md) | Electric audit fixes | Accepted | Battery overcharge bounded (no charge past capacity from over-delivery), undelivered power not booked, ideal diode converges via guarded fresh-island first linearisation, finite wells share at full delivery, capacitor C>=0 guard (audit-electric B1/B3/M1-M3 + round 1); no save/protocol bump. |
| [0086](0086-render-minors.md) | Render audit minors | Accepted | LOD max-radius cull bound, morph-following terrain pattern, continuous shadow frame through zenith, shared may-cast gate, tapered normals, signed heatmap scale, clamped caps, degenerate fallbacks, retained scratch (audit-render-audio-ui m1–m9); no save/protocol bump. |
| [0087](0087-audio-minors.md) | Audio audit minors | Accepted | Control commands win queue overflow, continuous-voice lifecycle on change/kind-change, normalised wind gusts, look-ahead limiter knee, degenerate-rate silence, per-second eases, decay floor above shipped losses (audit-render-audio-ui m10/m11/m13/m14/m16–m21); no save/protocol bump. |
| [0088](0088-logic-audit-fixes.md) | Logic audit fixes | Accepted | Lua table.move/string.find charged by the sandbox budget, crafted saves refused at load, persist depth capped, PID recovers from non-finite state, deterministic sort across the 1 s boundary (audit-electric B2/M4/M5/M6/M7); no save/protocol bump. |
| [0089](0089-marks-on-solids.md) | Marks on solids — scribe/awl as made items | Accepted | Body-local Mark data (cap 2048, 0.5 mm coalesce) in the solid spec trailing field, pruned and inherited with cells; made scribe/awl lay marks through the one contact path (mark-only, no volume/energy), client ribbons 0.3 mm off the face; save v32, protocol 55. |
| [0090](0090-ui-minors.md) | UI audit minors | Accepted | Dead progress ring deleted, windowed plates capped to the screen rect (shipped ≥800pt behaviour preserved), finite perf overlay on zero stats (audit-render-audio-ui m28–m30); no save/protocol bump. |
| [0091](0091-art-validator-guards.md) | Art validator guards | Accepted | NaN-safe model checks, bounded ground density/width/slope data, cyclic-graph and missing-level refusals, deterministic worst-facet reports (audit-render-audio-ui m22–m27); no save/protocol bump. |
| [0092](0092-terrain-pack-finite-guards.md) | Terrain pack finite guards | Accepted | Infinite/f32-overflowing planet/air/sea pack quantities refused at load naming the field (audit-building-terrain m3); no save/protocol bump. |
| [0093](0093-ground-march-deep-shaft.md) | on_ground bracketed march to deep shaft floors | Accepted | Bracketed march + bisection past the capped march reaches deep-shaft floors within 1e-4 m; base-recorded draws bit-identical (audit-building-terrain m6); no save/protocol bump. |
| [0094](0094-client-poses-per-frame.md) | Per-frame poses/things/snapshot sampled once | Accepted | Shared poses accessor + things/snapshot caches cut per-frame clones and aim sweeps (audit-client M3, m14a/b/d); planet_net_snapshot.rs split ratified at merge (400-line rule); no save/protocol bump. |
| [0095](0095-electric-constants-data.md) | Electric constants as pack data; sleeping islands wake on a new dt | Accepted | Electrolyzer/induction-motor rows and battery reconnect become pack data (shipped values bit-identical), the 1.229 V fallback literal is deleted, and a sleeping island woken by a dt change solves at the new dt (audit-electric m1+m8); contact-field and preset-deletion sub-items STOPped outside the whitelist; no save/protocol bump. |
| [0096](0096-geology-m4-guards.md) | Geology load guards and layer-position deposit suppression | Accepted | Duplicate graded minerals and non-positive/non-finite breaks/hardness refused at load; ore suppression keyed on layer position so a recurring top rock no longer hides deeper deposits (audit-building-terrain m4); no save/protocol bump. |
| [0097](0097-orbit-minors.md) | Orbit audit minors m1 + m2 — degenerate inputs never silently NaN | Accepted | Overflow-safe near-parabolic propagation and finite documented contracts for degenerate helper inputs (audit-building-terrain m1/m2, sequel to ADR-0081); golden hashes unchanged; no save/protocol bump. |
| [0098](0098-logic-minors.md) | Logic audit minors (audit-electric m2–m7) | Accepted | Unkeepable script memory refused loudly at persist, wiring inputs validated, Min/Max NaN-propagating, cycle edges exposed, script faults atomic, global tick ceiling (audit-electric m2–m7, sequel to ADR-0088); vendored C untouched; no save/protocol bump. |
| [0099](0099-save-net-b1-machine-refusal.md) | Machine saves restore cannot index are refused at decode | Accepted | Old saves whose machine blocks lack the stocks restore indexes are refused loudly at decode (Damaged naming the machine) instead of panicking the server — no migration invented, fixture bytes untouched (audit-save-net B1); no save/protocol bump. |
| [0100](0100-carved-gear-mount.md) | A made gear mounts by measurement and runs at its measured centres | Accepted | Hand-carved gear solids are measured at mount (bore, pitch, teeth and centres from the made shape and material law bands) and run through the ordinary rigid mesh element at those measured centres; parked/returning gears relink from matter at load within the same physics (step 8); protocol 56, save v32 unchanged. |
| [0101](0101-delete-across-rocklaw.md) | Delete the duplicated `across` field; rock-law equalities move to the pack | Accepted | The duplicated `across` field is deleted and rock-law equalities move to the pack (T06, material-data row 37); fasteners read across-grain values from the pack law; no save/protocol bump. |
| [0102](0102-save-net-b2-laid-counter.md) | The laid-id counter survives save/load (no reissue of taken ids) | Accepted | `next_laid` derives from laid ∪ taken ids carrying the laid bit on load, so a taken laid id is never reissued after save/load (audit-save-net B2); no save/protocol bump. |
| [0103](0103-fasteners-side-refusal.md) | `fasteners::side()` refuses unstated across-grain data | Accepted | A wood fastens only by its law's stated across-grain strength/modulus (no compressive/10 or E/30 inventions); unstated or non-finite values are refused by name, and the cog bench restaging seats the jam under the true C24 bearing (audit M8 fasteners half); no save/protocol bump. |
| [0104](0104-solid-view-staleness.md) | Standing-solid staleness by cached spec bytes | Accepted | Standing-tree staleness is byte equality against the spec cached at rebuild (a memcmp, not a per-frame FNV fold), so frame work no longer grows with cut history; tree/stress views ride the shared poses sample (audit-client m14(c) sequel); no save/protocol bump. |
| [0105](0105-pattern-transfer.md) | Pattern transfer + direct layout — paper pricks and dividers | Accepted | A persisted radial pattern prints as a paper sheet (creative staging), pricks through onto the clamped slab, or lays out directly with dividers seated on stored pricks (step 5); protocol 61, save unchanged. |
| [0106](0106-predicted-reconcile-guards.md) | Stale-avatar snapshots skipped whole; agreeing snapshots apply carried mass | Accepted | A snapshot that left the avatar stale is skipped before any mutation (no stale-baseline reconcile), and an agreeing snapshot applies the carried dry-gas/load mass on the fast path (audit-save-net M2/M3); no save/protocol bump. |
| [0107](0107-save-empty-sections.md) | A save section is empty only when every field is default | Accepted | The tree and machine empty-section predicates cover every field, so edits/counters/next-id-only sections survive a save instead of being dropped; no save/protocol bump (audit-save-net m3). |
| [0108](0108-kind-gates-from-claims.md) | Validator Kind gates from claims | Accepted | `e_perp` is required when a row claims anisotropy, for every kind; isotropic rows keep the `e_par` fallback; `check_bark` drops its Kind test (Group C T12, audit row 53); no save/protocol bump. |
| [0109](0109-crown-drag-from-pack.md) | Crown drag is pack data (`Crown.drag`), not a code constant | Accepted | Per-species crown drag values live in the flora pack, range-checked `(0, 2]` at load; the `CROWN_DRAG` constant is deleted and `wind_on_crown` consumes pack data (Group C T11, audit row 41b); no save/protocol bump. |
| [0110](0110-bind-friction-pair.md) | The bind lashing's friction comes from the pack pair (T01, row 31) | Accepted | `bind`/`bind_split` take the binding×haft friction pair resolved from `data/friction.ron` by the caller (named refusal, no pair); the hardcoded `FRICTION` constant is deleted (Group C T01); no save/protocol bump. |
| [0111](0111-snapshot-removal-spread.md) | Snapshot removals are spread to fit the byte budget | Accepted | Pending removals queue in the sender (ascending id, exact encoded-cost accounting) and emit across snapshots within budget instead of one oversized write; `has`/`ever_sent` follow emission (audit-save-net M5); no save/protocol bump. |
| [0112](0112-flora-growth-form-required.md) | Flora growth/form required pack data | Accepted | Every shipped species states `growth`+every `form` field at today's defaults, code defaults deleted; `leader_count` (u8,u8) required+range-checked, `gnarl` disjunct deleted; bit-identical leaders (Group C T13, audit row 52); no save/protocol bump. |
| [0113](0113-pacer-head-reserve.md) | A large reliable head reserves its cost in the pacer bucket | Accepted | Reliable head priority claim in the pacer so a >~735 B message cannot starve behind budget-filling snapshots; FIFO unchanged (audit-save-net M1); no save/protocol bump. |
| [0114](0114-interp-span-and-decode-reserve.md) | Interpolation span edges and vec decode reservation | Accepted | Bodies are not drawn before the snapshot that introduces them nor dropped a span early at departure (audit-save-net m8); wire vec counts reserve at most the bytes left, no pre-Hello amplification (m9); no save/protocol bump. |
| [0115](0115-tick-budget-clean-window.md) | Clean-window estimator for the two worst-tick perf tests | Accepted | Grooved-blank and prick-through budget tests judge the clean-window estimate beside the raw worst (budget 5 ms unweakened, sabotage-proven); scheduler preemption no longer masquerades as compute overruns. |
| [0116](0116-bark-peel-work-entry.md) | Bark peel: work-driven entry, law-sized laid strips | Accepted | Peel entry priced by excess tangential work over the normal share (continuous at the equal-work boundary), standing peels take the outcome patch radius, strips laid at law thickness; B3 width divisor kept as the documented measured fallback (radius and radius/1.6 re-measured failing) (Group C T02 remainders, round 1); no save/protocol bump. |
| [0118](0118-bite-flake-law-fields.md) | Bite and flake numbers in the material law | Accepted | Seven required MatterLaw fields (bite_across, bite_with_grain, flake_thick_share, flake_aspect, flake_plane_tilt, flake_extent_cap, flake_patch_factor) replace code constants; shipped values unchanged; alloys take family scalars from alloy_curves.ron (Group C T03, rows 33+36); no save/protocol bump. |

# W3-9 `rooted-tree` — implementation plan

Row: `ARCHITECTURE.md` §5 W3-9 (merge 7), after W3-8 + W3-2. Laws 1, 4, 5, 7, 9, 11, 12.

## 1. Goal (3 lines)

A standing tree is one rooted solid: a stem `SolidBody` anchored by `BondEnd::Ground` root bonds,
plus one branch solid per branch on a node bond — no `Standing` store, no trunk statics, no lazy
stem. A blow is an ordinary `Strike{Target}` on that entity; severance is the structural tick
(ADR-0047 plastic block) cutting ring bonds, so the upper component falls on a hinge bond.
Player-visible change: none intended — same notch, creak-free fall, denser crown collision;
the "% through"/tree-id strike path and `Kind::Tree` disappear from the wire.

## 2. Current code map (tip `483a213`; re-grep at branch start, step 0 makes this a checklist)

Server (`crates/creeer_server/src/world/` unless noted):

| Symbol | Site | Callers / role |
|---|---|---|
| `Trees{cuts,felled,log,parts,hinged,trunks,bucks,limbing,debarked,cells,pending,edits}` | `trees.rs:25-50` | stored truth replaced by solids+bonds |
| `ServerWorld::standing(id)->(Standing,Tree)` | `trees.rs:70` | `contact_work.rs:69`, `felling.rs:33`, `spawn.rs:66`, `tree_joints.rs:232`, `trees.rs:230` |
| `lay_trunks` / `lay_trunks_now` / `trunk_shapes` | `trees.rs:135,178,268` | `trees_after_step:86`, `felling.rs:104`; client `tree_view.rs:307` |
| `release_hinges` | `trees.rs:186` | `trees_after_step:81-88` (step order `step.rs:40-41`) |
| `trees_since`/`tree_cut` -> `TreeCut` | `trees.rs:209,219` | `session.rs:274` queues `ServerMessage::Trees` (`message/server.rs:88`) |
| `clear_of_trunks` | `trees.rs:370` | `commands.rs:149,160,175,185,193` (Kit/Crate/Box/Ball/Frame refusal) |
| `saved_trees`/`restore_trees`, `tree_part` | `trees.rs:315,334,286` | `persist.rs` save assembly; `looks.rs:121` |
| `contact_standing_tree` | `contact_work.rs:62-198` | `strikes.rs:176-185`; legacy `Cut` mirror `:133-152`, `% through` `:180`, `fell()` `:193` |
| `standing_stem_solid` (5 straight rings ≤cut_top, replays `Cut`) | `spawn.rs:143-193` | `contact_work.rs:94-96`, `spawn.rs:81` (`notch_tree:65`) |
| `strike_tree` | `felling.rs:25-49` | `commands.rs:140-146` (`Command::StrikeTree`); locks `z` to existing cut `:38` |
| `fell()` + hinge `Joint` (if left by W3-7) | `felling.rs:71-120` | called only from `contact_work.rs:193`; `lay_trunks:104` |
| `Aim::{Ground,Body,Tree,Lying}` | `strikes.rs:14-23` | `Aim::Tree` set `felling.rs:47`, matched `strikes.rs:176,196` |
| `Solids.standing: BTreeMap<u64,SolidBody>` | `solids.rs:20-27` | insert `contact_work.rs:94`, `spawn.rs:82`; read `trees.rs:232-237`; removed `contact_work.rs:192` |
| `body_for_solid`, `commit_solid`, `encode_solid` | `solids.rs:31,270,51` | generic path W3-9 reuses; anchored variant needed (§3 step 3) |
| `fasten_to_tree`/`tree_joint`/`trunk_at`/`touching_tree`/`let_go_of_tree` | `tree_joints.rs:199,225,89,112,291` | `building.rs:285`, `commands.rs:111,130`; `fix_to` axis = world-held node, released at `fell` (`felling.rs:94`) |
| `Connection::strike_tree{,_command}` | `client/aim.rs:342,349` | `lumberjack.rs:105`, client `planet_view.rs:336`, `play_scripts.rs:93` |
| mat. radius pacing | `trees.rs:15-21` (`TRUNKS_EVERY=10`, `CELLS_PER_TICK=4`, 12 m/4 m) | reused as materialise neighbourhood (§3) |

Sim (`creeer_sim`): `Standing` `trees.rs:64-71`, built by `Forest::in_cell` (`trees/place.rs:33`; id `TREE_ID|cell<<bits|k` `:90`);
  `Forest::grow` `trees.rs:91`; `Tree`/`Branch`/`Node` `trees/grow.rs:66,29,58`, `grow()` `:87`, `radius(z)` `:182`, `stem_exact`
  `:220`, `branch()` `:237`, `load_at` `trees.rs:127`, `wind_on_crown` `:109`; `trunk_boxes` `trees/felled.rs:112` (sole prod caller
  `trunk_shapes`); `spine::{leaned_stem_turn,mesh_turn}` `trees/spine.rs:52,46`. Solid reuse: `slice_section`/`utilisation`/`hinge`
  `solid/section.rs:178,49,72`, `mass_properties`/`physics_hulls`/`raycast` `solid/mod.rs:185,237,218`.

Net/client: `Kind::Tree(TreePart)` `entity.rs:116,161`, codec tag 6 `entity_codec.rs:59,136`; `Command::StrikeTree`
  `message/command.rs:67,223,308` (tag 24), tick-translated `server/reach.rs:47`; `Drawn::Tree` `looks.rs:37` -> `replicate.rs:54`;
  client aim `tree_view.rs:221-273` (tapered-cylinder ray) via `planet_aim.rs:30-31,57-99`, strike `planet_view.rs:336`; client draw
  `tree_view.rs:140-217` + `solid_view.rs:92-126` (`emit_standing_notches`); `Kind::Solid` already drawn/aimed (`solid_view.rs:63`,
  `client/aim.rs:176`, F10 cache).

## 3. Steps in order (each commit: `cargo xtask fast` green; bench `fell` at steps 3,4,6)

0. **Baseline + pin deps.** Record `--play-bench fell --seconds 6` and `lumberjack` scene test numbers; re- baseline tree-joint
  failures (ARCH §6: 6 red at `7571bdc`, `failing-tests` may fix — never carry silently, never loosen). Grep §2 inventory on the
  tip; any symbol already deleted by W3-3/W3-7/W3-8 moves from §4 to "verify absent". ADR addendum to 0046: Prior work = ADR-0047's
  table (Foderi hinge, Peltola/Gardiner wind moment, Lundström root plate) plus ARCH §1.3/§2.5; decisions D1/D2 below.
1. **Sim spawn records (no server change).** In `trees/grow.rs` add pure fns on `Tree`: `stem_rings()` (full height, ring every ≤0.85
  m like `solids.rs:149`, centres offset by `spine` bow so posed rings match `leaned_stem_turn` frame) and `branch_rings(node,branch)`
  (tapered `Branch::radius`→tip 0.015 m along `Branch::direction()`). Tests §5a. This is the seam W3-11 later swaps for
  `trees::skeleton::grow`.
2. **Spec key (D1).** Add optional forest key to `SolidSpec` codec (stem: tree `u64`; branches: `(tree,node,branch)`): client needs
  tree→entity to suppress far-forest drawing, server needs it to rebuild `stems` registry from `SOLI` on load. Pose-matching rejected
  (two trees 1.5 m apart, `place.rs:19`, alias). If W3-0 already added it, verify only.
3. **Materialise (replaces statics).** `Trees.stems: BTreeMap<u64,Stem>` (`Stem{entity, branches: Vec<EntityId>, record: Standing}` —
  derived cache) + `materialise_tree(standing)` in `trees.rs`: stem solid from step-1 rings (grain +Z, species wood id),
  `body_for_solid` + `Structure::set_support(0, Support::Clamped)` (`physics/structure/mod.rs:106`, `set_support: 212`), pose
  `base`/`leaned_stem_turn`; branch solids likewise (mass incl. foliage kg via `Tree::branch` inertia, `grow.rs:237`), bonds: root
  `Cell–Ground` at base rings (area = base disc π·r(0)²), node `Body–Cell` at branch base ring. Driven from the existing
  neighbourhood scan (12 m player/4 m awake body, paced `CELLS_PER_TICK`); dematerialise only untouched (revision 0, all bonds intact,
  no fastening) far trees. `lay_trunks` deleted in this commit; `trunk_shapes` excluded-materialised or deleted (client `trunks()`
  interim: keep client-local boxes via `Tree::trunk_boxes` until step 6, server statics tail = 0). Client double-draw guard interim:
  `looks.rs::drawn` returns `Solid` for stems only from step 6; until then stem bodies are collision-only (assert: no solid mesh
  emitted).
4. **Blow path on the entity.** `contact_standing_tree` repointed: look up `stems[tree].entity`, read/write `solids.bodies[entity]`
  (delete `Solids.standing`); keep `Aim::Tree` entry this commit, drop the legacy mirror (if W3-8 left it) and the utilisation fall-
  check: apply cut via `commit_solid`, mark stem+ancestors `dirty` for step 5, lay chips/bark as today. `fell()` still triggered from
  here (behaviour preserved) until step 5.
5. **Structural tick + severance (the core).** New `rooted_tick` called in `step()` after `blows_fall()` (`step.rs:34`), before
  `trees_after_step`: for each dirty/loaded rooted stem (blow landed, bond severed, fastening changed, wind changed since last tick —
  far untouched windfall deferred, §6) run W3-2's sim tick (§7): slice stations every 0.5 m (`CHECKED_EVERY`, `trees.rs:51`), plastic
  utilisation under `load_at(z, wind_in_stem_frame)` (mass above from cells + bonded branch wood/foliage), traction-descending sever
  order. On sever: `commit_solid` split (W3-2 bond-aware) → stump keeps root bonds/anchored body; upper component gets free body +
  hinge `Joint` at `CrossSection::hinge` pivot + hinge `Bond` (damage<1); branches re-parent by following their bond's cell fragment;
  fastenings anchored above sever `z` let go (rekey `let_go_of_tree` to stem entity + local z, `tree_joints.rs:291`). Hinge release:
  existing rule (`trees.rs:196`, stem·up ≤ cos(`chop::OPENING`)) now severs hinge bond + removes joint in tick. Branch follow while
  bonded: pose branch bodies before `world.step()` (`step.rs:18`) from parent fragment pose ∘ bond anchors (D2) with matched
  velocity; on node-bond sever, unclamp + foliage kg → `Bulk` debris at branch centre. Delete `fell()`, `release_hinges`,
  `Trees.hinged`. D2: bonds need per-end local anchors (`a_at/b_at: DVec3`) — ARCH `Bond` (`§1.3`) lacks them; propose adding in
  W3-2 (step 0 asks).
6. **Wire deletion + protocol bump (one bump, lead renumbers).** Client aim at a materialised stem is the existing body path
  (`Aim::Body` via `client/aim.rs` solid raycast + F10 cache): delete `Command::StrikeTree`, `Aim::Tree`, `strike_tree`
  (server+client), `contact_standing_tree` (fold its tool/energy/chips into `blow()`→`contact_body` for anchored bodies: no impulse,
  `energy = swing.energy` as today, `strikes.rs:177-185`); delete `Kind::Tree`/`TreePart`/ `Drawn::Tree`/`TreeCut` (changes now ride
  `Kind::Solid` spec updates via `changed[]`); `looks.rs::drawn` now returns `Solid` for stems and `tree_view` skips forest- draw for
  trees whose stem entity is live (D1 key). Minimal client touches outside owns (flag in report): `planet_aim.rs`,
  `planet_view.rs:336`, `tree_view.rs` aim/draw/`trunks()`, `solid_view.rs` `emit_standing_notches`, `Kind::Tree` match arms
  (`held_load.rs:96`, `hud_seen.rs:185`, `people_ground.rs:224`, `sounds_*.rs`, `planet_net.rs:285`, `play_bench.rs:289` — compiler-
  led).
7. **Fasten/clear rekey + save.** `trunk_at`/`touching_tree`/`tree_holding`/`joint_to_tree_near` use stem/stump entity pose + solid-
  local z (world touch now reports stem body, not statics); `clear_of_trunks` uses materialised stem local radial check (Forest-record
  fallback for host-placed far trees). `stem_of` registry excluded from save (rebuilt from `SOLI` + D1 key); hinge bond damage<1 in
  `SOLI` recreates hinge joint on load; `SavedTrees` fields deleted. Terrain edit under a base (`remake_edited_cells`): untouched stem
  re-posed to new ground, cut stem shifted by same delta; root-plate uprooting stays deferred (ADR-0047 Limits).

## 4. Deletion list (gone at tip; line = current tip, step 0 re-verifies)

Server/net/sim: `Aim::Tree` (`strikes.rs:20`, arms `:176,196`) step 6; `strike_tree`
(`felling.rs:25-49`), `fell()` (`felling.rs:71-120`, if present), `contact_standing_tree`
(`contact_work.rs:62-198`), `standing_stem_solid` (`spawn.rs:143-193`), `notch_tree` staging
(`spawn.rs:65`, W3-8 may pre-delete), `Solids.standing` (`solids.rs:24`),
`lay_trunks{,_now}`+`trunk_shapes` (`trees.rs:135,178,268`), `release_hinges` (`:186`),
`trees_since`/`tree_cut` (`:209,219`), `Trees.{cuts,felled,log,hinged,trunks}` (`:28,30,32,36,38`),
`clear_of_trunks` old body (`:370`), `Commands::StrikeTree` (`commands.rs:34,140`),
`server/reach.rs:47` translation, `Connection::strike_tree{,_command}` (`client/aim.rs:342`),
`Drawn::Tree` (`looks.rs:37`, `replicate.rs:54`), `tree_part` (`trees.rs:286`),
`Kind::Tree`+`TreePart` (`entity.rs:116,161`), codec tag 6 (`entity_codec.rs:59,136`),
`Command::StrikeTree` (`command.rs:67,223,308`), `TreeCut`+`ServerMessage::Trees`
(`message/trees.rs`, `server.rs:88`, `message.rs:171`), `Connection.trees` (`client.rs:96`),
`Tree::trunk_boxes` (`trees/felled.rs:112`) once client `trunks()` switches to stem bodies
(`stem_only` stays — W3-11 owns generator dedup), client `emit_standing_notches`
(`solid_view.rs:92`), `TreeView::aim` tree-cylinder (`tree_view.rs:221`, W3-12 may take it —
delete here only if aim-by-body landed).
Test helpers rewritten: `trees_tests::{chop,feller,stand,put}` (`:66,97,35,42`),
`lay_trunks_now` callers (`trees_tests.rs:54`, `tree_joints_tests.rs:56,231`),
`Command::StrikeTree` uses (`trees_tests.rs:77`, `contact_work_tests.rs:112`,
`made_tools_tests.rs:56,222`), `solids.standing` reads (`trees_tests.rs:137-142`,
`contact_work_tests.rs:142,156`), `lumberjack::{notch_tree:35, strike_tree_command:105,
Kind::Tree drawn_stems:149}` → test-local wedge staging applying real `SolidCut::Wedge` +
chips, blows via `Strike{Target{body:stem}}`.
Banned-words allowlist entries that must vanish with the above (verify zero at tip):
`world/contact_work.rs:{chop,fell}`, `world/spawn.rs:{chop,felled}`,
`world/trees.rs:{chop,felled}` (+`bucks,limbing` if W3-7 left them),
`world/trees_tests.rs:{chop,felled,feller,notched_on_one_side_and_cut_from_the_other_it_falls_away_from_its_fell er}`,
`world/contact_work_tests.rs:{felling,feller}`, `world/made_tools_tests.rs:{chop,felled,feller}`,
`play/lumberjack.rs:{fell,felled,felling,bucking}`, `world/{lod_tests,re...}.rs:fell` where the
identifier was `felled()`/`fell`, `tree_joints_tests.rs:{fell,felling_the_tree_lets_the_pole_go_and_it_falls}`
(renamed to severance wording). Entries owned by W3-3/W3-7/W3-8 (`debarked`, `bucks/limbing`
maps, `trees/chop.rs`) are "verify absent", not re-deleted here.

## 5. Tests (physical fact + numbers; scenes before/after)

(a) Spawn records: 30 cm spruce stem solid mass vs `Tree::stem_exact(0,H)` ≤1%;
branch wood+foliage sums equal species biomass (`grow.rs:150-161`) to 1e-9 rel.; ring radius
at station == `Tree::radius(z)` exactly.
(b) `a_character_walks_into_a_rooted_stem_and_stops` — re-point `trees_tests.rs:108`:
across ≤ `radius(1.0)` never penetrated over 240 ticks.
(c) `a_precut_stem_severs_in_the_tick_without_a_blow`: grown spruce, face notch ⅓, hinge left
8% of D (ADR-0047: 2° lean crosses at 8.3%, band 4–18% `tests_hinge.rs:65-83`, Foderi D/10);
step only → sever, hinge bond+joint, falls toward face; stump+upper+branches+chips mass ==
grown total to 1e-9 (pattern `trees_tests.rs:154`).
(d) Wind/back-lean severance alone, from ADR-0047 numbers: vertical balanced hinge stands in
still air, 10 m/s against notch severs backwards (`tests_hinge.rs:172-192`); −2° back lean
severs backwards not into notch (`:104-137`). Server versions via stem tick with
`surroundings.sky.wind` set.
(e) `branch_severance_lays_its_foliage_as_bulk`: cut at node → foliage `Bulk` == record
`Branch.foliage` kg to 1e-9, wood conserved (chips+branch body).
(f) Fastening: pole above sever lets go and falls, below-cut joint holds (re-pointed
`tree_joints_tests` cluster; baseline per step 0). `clear_of_trunks`: crate into stem refused.
(g) Save: cut stem (3 blows), `to_save`→load → stem entity anchored, spec bytes equal, tick
sever completes identically; double-run determinism: identical save bytes (pattern
`trees_tests.rs:298`); dematerialise-far: untouched stem gone >12 m, regrown `Standing`
identical, re-materialised spec hash equal.
(h) Grab refusal: grabbing anchored stem refuses/drops (today's statics were ungrabbable).
Before/after scenes: `--play-bench fell --seconds 6` (row bench: 4 trees fall by severance,
worst tick in budget) and `lumberjack` scene test (drawn stems counted exactly once per tick,
`lumberjack.rs:175` assertion re-pointed to solid+forest draw; 4 felled, ≥4 trunk blows).

## 6. Risks and early detection

Perf: materialisation burst + per-tick slicing (48-step plastic bisection/station,
ADR-0047 Cost) — pace like `CELLS_PER_TICK`, dirty-gate tick, count bodies near player;
detect at step 3/5 via `fell` bench worst-tick vs 16.7 ms and a 200-tree stand step test.
Branch-follow jitter/contact energy while clamped — detect in (c)/(h) velocities + bench
crown behaviour; fallback (record in ADR measured-rejected): carry branches by physics
joints instead of kinematic follow. Determinism: BTreeMap iteration only, fixed sever order
(traction desc, bond id — ARCH §1.3), tick position in `step()` fixed. Save/protocol: one
protocol bump (step 6), `SOLI` schema check (D1/D2 fields) before step 3; v≤16 fixtures load
via W3-0/W3-8 migration, then materialise. Parking/LOD: bonded-but-unjointed bodies may park
separately — assert rooted entities excluded or parked as one bond component.
Client seam: double-draw/walk-through during steps 3–6 — `lumberjack` drawn-stems assertion
every tick catches step 3; step 6 removes interim guards.
Known limits to `docs/future-improvements.md`: far-tree windfall (recipes unticked), root-plate
uprooting, branch-follow vs joint carry outcome, foliage-as-bond-mass approximation.

## 7. Dependencies on in-flight branches (assumed deliveries; pin names at step 0)

- **W3-0 `shape-truth`** (branch tip currently = `solid-bugs` merge: save v17, staged `ensure_solid->(SolidBody,DQuat)`,
  `solids.pending`, `STEM_SIDES=20`): `Shape::{Recipe,Cells}` + face tags, `CurvedStem.gen`, `SOLI` save section (`save/solids.rs`),
  fragments own cells, `SolidCut` applied identically both sides. W3-9 needs D1 key — add there if absent.
- **W3-1 `matter-law`**: `Densities::law(id)` `MatterLaw` (strengths/`g_c`/pair friction); W3-9 reads stem/branch law for bond
  `t_peak/g_c` + tick plateaus (species bending/compression mapping pinned at step 0). No `WorkMaterial` constants remain.
- **W3-2 `bond-graph`** (not started; critical path): `Bond`/`BondEnd::{Cell,Body,Ground,Node}`
  (`{area,normal,centroid,t_peak,g_c,damage,slip}` + D2 anchors), `SolidCut::Sever{bond}`, components from `damage<1` bonds, sim
  structural-tick fn (name/signature pinned step 0), `commit_solid` split translating external bond endpoints to fragments, bonds in
  spec/save.
- **W3-7 `crowned-solid`** (spine predecessor via W3-8): fell creates stem+branch solids+bonds,
  `ensure_solid`/`try_limb_or_buck_crowned`/`bucks`/`limbing`/`part_body`/`notched_hull` gone, crowns are `Kind::Solid`. W3-9 then
  deletes its `fell()` trigger only (replaced by tick).
- **W3-8 `legacy-delete`**: `trees::Cut`/`chop`/`trees::Section`, `trees.cuts`, `TreeCut.notches`, `notch_tree` backdoor, server "%
  through" strings gone (v11–v16 fixtures via `SOLI` migration).
- **W3-4 `tools-items`**: `apply_contact` API + held-head `WorkTool`; anchored-stem blows use it with `energy=swing.energy`, no impulse
  (ARCH §2 step 2).
- **W3-3 `dead-delete`**: `debarked` byte/map/net field, duplicate `capsule_ray` gone.
- **`solid-bugs`** (in W3-0/W3-1 tips): save v17/protocol 39 baselines, area-exact frustums.
- **`one-tree-look`→W3-11** (after W3-9): `trees::skeleton::grow` replaces step-1 records; no `skeleton` module on current tip —
  W3-9 must not pre-empt it. **`strike-timing`**: per-tool blow tick (`blows_fall` due-tick API) — tick ordering uses it as landed.
  **`failing-tests`**: tree-joint cluster baseline (§5f). **`w3-hand-feel`**: carry/grab of severed branch bodies unchanged; anchored
  refusal (§5h) is W3-9's only hands touch.

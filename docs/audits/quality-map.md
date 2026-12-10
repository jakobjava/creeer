# Quality map — how much of Creëer is slop? (G1 / G2 / G3)

- **Date / HEAD:** 2026-12-10, `4f9ca80` on `agent/quality-map`. Code is identical to
  `7571bdc` audited twice already — `git diff --stat 7571bdc..HEAD` shows only `LAWS.md`
  added. This map therefore reuses `docs/audits/g3-architecture-audit.md` (arch audit) and
  `docs/audits/g3-interaction-audit.md` (jank audit, findings F1–F14) for G3 matter/interaction
  findings instead of redoing them, and extends the inventory to every module in the seven
  named crates plus one row per remaining crate.
- **Read-only rule honoured:** no `cargo`/`rustc` was run for this audit (CPU saturated by
  parallel agents). Line and test counts were reproduced exactly by script (203,201 `.rs`
  lines + 2,845 `.wgsl`, 1,422 `#[test]`s, 85 `#[ignore]` — matching the arch audit to the line,
  §4.1 there). Test *pass/fail* status is the arch audit's workspace run at this code HEAD:
  **1,321 passed, 16 failed, 85 ignored**, all 16 failures in `creeer_server --lib`, reproducible
  on clean HEAD. `cargo xtask fast` therefore cannot pass on this HEAD (its test step fails with
  those 16; file-length/fmt/clippy pass). Spot-checks below were re-verified by grep/read on this
  branch, not copied on trust.
- **Yardstick:** `LAWS.md` (2026-12-10). Laws 1–3 (one matter, complete material data, conservation),
  4 (seen shape = simulated shape), 5–7 (one contact→response chain; activities are names, never
  code), 8 (no hidden knowledge; aids only if the player put them in the world), 9–11 (core reliable,
  immediate, deterministic, fast), 12 (one path, delete the old path in the same branch; ≤400-line
  files; zero `unsafe`). Note: the banned-words check LAWS 7/12 say `cargo xtask` performs does not
  exist in `xtask/` today (grep for banned/activity words: no hits) — one reason the special-case
  ratings below persist unchecked.

## How to read the ratings and percentages

- **Module** = a logical unit: a `src/` subdirectory, or a named group of root files for the flat
  crates (`creeer_client` has 139 root files; `creeer_server/world/` has 74). Every `.rs` file in
  the seven crates is assigned to exactly one module (81 modules, 708 files, verified by script).
  The 18 other crates get one row each (99 rows total).
- **Milestone** = milestone that introduced the module (`git log --reverse` first commit, whose
  subjects carry the squash tags `F#`, `G1`, `G2`, `G3.…`), with six documented overrides where the
  dominant current content was rewritten later (Appendix). It is an *origin* label, not a last-touch
  label: e.g. `creeer_physics/spike` is F-era and still F-era.
- **Rating** (brief): **clean** = one clear job, follows LAWS, tested. **duplicated** = same job as a
  named other module. **special-case** = activity/per-item code in front of the generic path (LAW 7).
  **dead/legacy** = unused, or kept only for old saves/fixtures/HUD. **broken** = failing tests
  (arch audit list) or a confirmed bug cited to its audit.
- **One rating per module** = its dominant structural disease, not a claim that every line in it is
  slop. Percentages below are therefore *“lines living in modules rated X”*. Secondary diseases are
  named in each row's evidence. Sensitivity: the single judgement call that moves the headline most
  is `creeer_render` (16,780 lines incl. WGSL) rated **duplicated** for its third tree generator
  while its GPU core is clean — counting it clean instead moves duplicated from 27.0 % to 18.9 %
  and clean from 54.5 % to 62.7 %. Both numbers are reported so the lead can choose.
- **Layer:** *engine* = solvers/kernels/codecs/catalogues tooling; *gameplay* = world rules the
  player touches (server world + sim rules); *presentation* = client/render/audio/UI (including the
  client-side code that lives inside `creeer_server`).

## Headline answer

**The bottom of the stack is not slop; the layer the player touches mostly is.** Of 206,046 lines
(`.rs`+`.wgsl`, 25 crates + `xtask` excluded from module rows):

| Rating | Lines | Share | Modules | Tests | Ignored |
|---|---:|---:|---:|---:|---:|
| clean | 112,325 | 54.5 % | 60 | 820 | 17 |
| duplicated | 55,616 | 27.0 % | 17 | 303 | 9 |
| broken | 19,434 | 9.4 % | 11 | 175 | 46 |
| dead/legacy | 11,438 | 5.6 % | 7 | 68 | 13 |
| special-case | 7,233 | 3.5 % | 4 | 56 | 0 |

Per milestone (G2P folded into G2; G2P alone is 4,626 lines, all in clean-rated solver modules):

| Milestone | Lines | clean | duplicated | special-case | dead/legacy | broken |
|---|---:|---:|---:|---:|---:|---:|
| F | 132,479 | 78,038 (58.9 %) | 34,306 (25.9 %) | 0 (0.0 %) | 11,103 (8.4 %) | 9,032 (6.8 %) |
| G1 | 42,436 | 16,551 (39.0 %) | 11,192 (26.4 %) | 6,072 (14.3 %) | 0 (0.0 %) | 8,621 (20.3 %) |
| G2 | 15,271 | 7,363 (48.2 %) | 6,345 (41.5 %) | 0 (0.0 %) | 0 (0.0 %) | 1,563 (10.2 %) |
| G2P | 4,626 | 4,626 (100.0 %) | 0 (0.0 %) | 0 (0.0 %) | 0 (0.0 %) | 0 (0.0 %) |
| G3 | 11,234 | 5,747 (51.2 %) | 3,773 (33.6 %) | 1,161 (10.3 %) | 335 (3.0 %) | 218 (1.9 %) |

By layer — this is the sharpest cut:

| Layer | Lines | Share | Clean lines | Clean share |
|---|---:|---:|---:|---:|
| engine | 106,209 | 51.5 % | 86,091 | 81.1 % |
| gameplay | 32,136 | 15.6 % | 3,403 | 10.6 % |
| presentation | 67,701 | 32.9 % | 22,831 | 33.7 % |

In one paragraph: **G1 is the worst vintage that still carries the player loop** (39.0 % clean;
20.3 % of its lines sit in modules with red tests or confirmed feel bugs — play scenes, tree
joints, contact silos). **G2 (incl. G2P playability/TGS work) is the cleanest gameplay vintage**
(60.3 % clean) because the TGS/sparse-manifold rewrite and the fastener law are disciplined — but
31.9 % of it is the duplicated building workflows that produce the red build tests. **G3 is half
clean** (51.2 %): the new `SolidBody` engine, draft model and mech solver are clean, but the
server/client wiring around them duplicates or bypasses them (33.6 % duplicated, 10.3 %
special-case) — exactly the arch audit's verdict that ADR-0046 claims a unification only ~30 %
landed. F-phase foundations are 58.9 % clean by origin (8.4 % dead/legacy is the F0 spike, F-era
benches/views shipped in prod binaries, and the F5 ball avatar).

Duplication pairs the lead should hold in one list (each row names its pair too):
`Hull` (`physics/world`) ↔ `ConvexCell` (`sim/solid`); legacy `trees::Cut`/`Section` ↔ `SolidBody`
cuts/`CrossSection` (kept "for v11 save fixtures & HUD"); tree generators ×3 (`sim::trees`,
`render::tree_skeleton`, client `tree_draw`); catalogue `Tool` ↔ `Item::Made` ↔ client-preview
fake tools; server grip-carry ↔ kinematic placing ↔ client steered prediction; `sim::mech_world`
↔ `creeer_mech` ↔ net `MechSpec`; abstract `Powerhouse`/`abstraction` ↔ real `MechWorld`;
`Bulk` hand-literals ×4; aim raycasters ≥8; `people_ground::capsule_ray` = verbatim copy of
`aim_rays::capsule_ray`.

## Module tables — the seven crates

Counts are `.rs` lines including inline/separate test files (tests attributed to the module they
test). `Tests` shows `#[test]` count, with ignored in brackets where non-zero. Evidence cites are
`path:line` on this HEAD unless marked “arch §” / “jank F”, which refer to the two prior audits at
the identical code HEAD.

### creeer_server (30,079 lines, 146 files, 221 tests, 45 ignored)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| entry (host/session/server/world shell) | 8 | 1,722 | 0 | F | clean | Tick shell + session; friction defaults leak in here (`world.rs:117` 0.7) — LAWS 2. |
| client connection + aim/hold/draw (in server crate) | 14 | 2,361 | 6 (1 ign.) | F | duplicated | Client `steered.rs:58-84` replays hand law without supports/tether the server applies (`hands_plan.rs:44-172`) — drawn carried part penetrates 10–30 cm (jank F3). Aim raycasters duplicated ≥8 ways (arch §3.3). |
| prediction (predicted avatar) | 6 | 1,336 | 6 (3 ign.) | F | clean | Local avatar prediction/rewind; standard lag-comp shapes. |
| replication | 2 | 435 | 3 | F | clean | Snapshot building only; one job. |
| server/ reach judging + integration tests | 13 | 2,735 | 37 (2 ign.) | F | broken | Holds 6 of the 16 red tests (`build_flow_tests.rs`, `build_deck_tests.rs` — arch §4.2 #7–10,12,13). Reach judge is linear (`reach.rs:169`) vs client Hermite draw (jank F2.3/F8). |
| play scenes & probes | 29 | 5,825 | 54 (34 ign.) | G1 | broken | 34 of 54 tests `#[ignore]`d, reasons unknown (LAWS breach). Holds failing `every_scene_keeps_within_its_work_and_its_bandwidth` (arch §4.2 #16). |
| world core (commands/step/reach/history/persist) | 10 | 1,425 | 15 | F | broken | Dispatch/step/hist. sound, but in-module `lod_tests.rs:75` fails: parked pile does not round-trip bit-for-bit (arch §4.2 #14, LAWS 9/10). Commands inline body friction 0.6/0.7 (`commands.rs:178-195`). |
| world contact/strikes/solids | 6 | 1,519 | 6 | G1 | special-case | `contact_body` pre-emptions: `try_limb_or_buck_crowned` (`felling.rs:147`) and `cut_member` (`unbuilding.rs:84`) run before generic `plan_cut`; wood gate (`contact_work.rs:196-208`) makes stone Chip server-unreachable (arch §2.1). `contact_standing_tree` separate path, no impulse. |
| world trees/felling state | 5 | 1,744 | 12 | G1 | broken | 6 of 16 red tests, one root cause: pole nailed to trunk slides/leans wrong (`tree_joints_tests.rs:63`, arch §4.2 #1–6; LAWS 4/9). `debarked` byte (`trees.rs:44`) never incremented — always 0, still replicated. |
| world building & fastening workflows | 17 | 3,623 | 21 (2 ign.) | G2 | duplicated | One Eurocode-5 `JointLaw` (good) under 3+ timed-work workflows: held/free/to-tree/tack (arch §1.6). In-module failure: crossing second nail does not double withdrawal (`building_crossing_tests.rs:125`, arch #11). |
| world carry/hands/placing | 9 | 1,955 | 15 (1 ign.) | G1 | duplicated | Second carry engine: `TakeToPlace` removes body from physics, teleports on Place (`placing.rs:37,123`). LAWS 6/9/10. Shares `sim::carry` maths kernel (the good part). |
| world items/loose/making | 9 | 2,183 | 20 | G1 | duplicated | `Bulk` literals hand-built ≥4 prod sites with magic 288.15 K/grain (arch §1.4). Dedicated `Strip` (`making.rs:149`) parallels generic Peel. |
| world digging/holes | 4 | 876 | 9 (2 ign.) | G1 | broken | Dedicated dig→`Bulk`+brush path, no `SolidBody` (arch §2). In-module `rim_tests.rs:77` fails: 30° pole on hole rim still moving 0.324 m/s (arch #15; LAWS 9). |
| world mech/machines | 5 | 1,161 | 6 | G3 | special-case | Powered saw bypasses `plan_cut`/energy via raw `SolidCut::Plane{kerf:0.003}` (`solids.rs:316`); cam uses magic hardness 6.0e9 (`mech.rs:300`). `MechWorld` not saved at all (arch §1.9). Origin F7 `machines.rs` shell. |
| world people/spawn/survival | 9 | 1,179 | 11 | G1 | duplicated | `Person` sidecar ↔ single `Body` ↔ 15-body ragdoll: pocket mass mirrored into body (`items.rs:144`, arch §1.10). Test staging (`notch_tree`, `set_spawn`) is `pub` on prod `ServerWorld` (`spawn.rs:56`). `hurt` replicated, never saved. |
| **Subtotal creeer_server** | **146** | **30,079** | **221** | | | |

### creeer_sim (23,860 lines, 131 files, 206 tests, 15 ignored)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| character (body/legs/ragdoll) | 19 | 3,403 | 42 (4 ign.) | G1 | clean | Body pushed through feet, harm from mechanics (G1 principles 1–2); 42 tests. Note: ≤39-line creative jetpack (`jetpack.rs`, ADR-0023); 4 ignored. |
| items (Piece/Bulk/Item/Store) | 6 | 1,369 | 9 | G1 | clean | One place for Piece/Bulk/Item (`items.rs:1-5` invariant), codec-tested. `Form` shapes are analytic approximations of Hull/`SolidBody` (LAWS 4 tension, arch §1.4). |
| tools & making (catalogue, knap, bind) | 3 | 846 | 12 | G1 | special-case | Catalogue `Tool` is a parallel matter rep; `Tool::to_item` (`tools.rs:83`) has zero prod callers (1 test, `solid/tests.rs:320`). `knap()` (`making.rs:51`) shrinks core, bypasses generic Chip. |
| trees (Species/Tree/Cut/Section/spine) | 11 | 1,910 | 13 | G1 | duplicated | Second tree+failure model vs `solid/`: legacy `Cut`/`Section` σ=M/W kept “for v11 fixtures & HUD” (`contact_work.rs:127`), straight stem vs bowed render (LAWS 4). `Part` carries no generator version. |
| solid engine (SolidBody/clip/work) | 8 | 2,542 | 7 | G3 | clean | The generic engine: `plan_cut` Bore/Chip/Saw/Wedge from contact profile+material (arch §2.1). Clean but server wiring routes around it; only 7 `#[test]` in dir (property tests in `tests.rs`). |
| save codec (v15 sections, fixtures) | 16 | 1,787 | 26 (8 ign.) | F | broken | No solids/mech section: load silently demotes edited `SolidBody`s to anonymous Hulls and deletes `MechWorld` (arch §1.9 — confirmed data-loss bug). v1 `CREEDITS` reader kept; fixtures pin v1–v11, none for v12–v15; 8 ignored. |
| scatter (loose scenery items) | 5 | 749 | 5 | G1 | duplicated | Same loose thing cycles `Lying→Item→Body→laid→Store→held→SolidBody` (arch §1.1). One job, four representations. |
| mech_world (sim-side mech parts) | 6 | 1,645 | 6 | G3 | duplicated | `MechKind`×8 with invented densities 700–800 kg/m³ in code (LAWS 2) mirrors both `creeer_mech` solver parts and net `MechSpec` (arch §1.10). |
| powerhouse (abstract power) | 5 | 827 | 1 | F | duplicated | Abstract `Powerhouse` saved in MACH while real `MechWorld` is unsaved — two power models (arch §1.5/§1.9). 1 test only. Fed by `abstraction` (see below). |
| universe (bodies/vessels/orbits) | 10 | 1,822 | 12 | F | clean | F4 orbital domain, one job; prod friction literal `bubble.rs:68` (0.7) is LAWS-2 residue. |
| sea + surroundings | 7 | 1,238 | 8 | F | clean | F6 domains; sensing/surroundings helpers. |
| carry maths (shared steered/grip kernel) | 1 | 266 | 2 | G1 | clean | Shared hand-law maths both server grip and client prediction should use (arch §3.3 “the good part”); client copy diverges (see server client module). |
| strike timing & energy | 2 | 176 | 5 | G1 | broken | Every blow lands exactly 1.000 s after click whatever the tool: `TO_BLOW = 0.5*CYCLE` (`strike.rs:27-30,67`), raise defined as gap-filler. Confirmed feel defect, jank F1 (bow-saw downswing 0.098 s waits 0.90 s). Energy physics itself measured (Cross & Bower). |
| dig laws | 2 | 326 | 10 | G1 | clean | Energy/mass dig laws (`sim::dig`) feeding server heap accounting. |
| aero | 2 | 521 | 5 | F | clean | Panel aero; one job. |
| heat/hydro/electrochem roots | 7 | 873 | 8 | F | clean | F6 domain roots; small, tested. |
| drive/mount/controls roots | 5 | 687 | 4 | F | clean | F6 drive/mount/control helpers. |
| planet root | 2 | 276 | 4 | F | clean | Planet maths root (tests set friction literals — test-only). |
| content roots (data packs) | 2 | 585 | 5 | F | clean | Data-pack loading root. |
| lod/reach/ageing/abstraction roots | 9 | 1,681 | 18 (3 ign.) | F | duplicated | `abstraction::{Abstract,Mode}` (`abstraction/probe.rs`, `snapshot.rs`) feeds the abstract-powerhouse silo in `machines.rs:2,17` — parallel to real mech matter. LOD/reach roots themselves are fine. |
| avatar (F5 ball, fixture-keeper) | 2 | 263 | 4 | F | dead/legacy | Self-described F5 ball “kept for the save fixtures” (arch §3.2); prod callers: none (only `save/tests.rs:52,67`). Sets friction 0.9 in prod code (`avatar.rs:45`). |
| lib/decl | 1 | 68 | 0 | F | clean | Crate declaration only. |
| **Subtotal creeer_sim** | **131** | **23,860** | **206** | | | |

### creeer_client (38,312 lines, 173 files, 175 tests)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| animate/ (avatar animation) | 20 | 4,478 | 35 (1 ign.) | G1 | clean | Avatar posing; 35 tests. Known gap: drawn swing arc is fixed, never aimed at locked target (jank F13). |
| app/ (app shell) | 8 | 1,561 | 0 | F | clean | App/window shell; 0 tests — glue, low risk. |
| draft_ui/ (G3 drafting UI) | 6 | 1,792 | 2 | G3 | clean | Player-drawn paper guides = LAWS-8-allowed aids. Client-local by design; server has zero draft code (arch §2). Lightly tested (2). |
| planet_* (view/aim/camera/net/ui/shots) | 10 | 2,863 | 6 | F | broken | Loose/tree aims skip eye-occlusion check (`planet_aim.rs:57-99`) — hands reach through crates/walls (jank F11, LAWS 9). Dead click eats input silently (`planet_view.rs:338-344`, jank F2.4). Origin F3. |
| tree/solid/loose views | 5 | 1,372 | 0 | G1 | duplicated | Third tree generator (client `tree_draw` bow/hash) vs sim `grow/spine` vs render skeleton — 3 bow formulas (arch §3.1). Shows `notch % through` (`tree_view.rs:296`, LAWS 8). `standing_cut_stem` notch branch unreachable (sole caller passes `cut=None`). 0 tests. |
| solid_preview (chalk cut-line preview) | 1 | 218 | 0 | G3 | broken | Preview mispredicts server: camera ray vs shoulder ray, whole-swing vs collision energy (1.2–2.7× overstated), invented fake solids from kind strings (jank F4). Labels “Notch wood”/“Cleave along grain” (`solid_preview.rs:170-171`, LAWS 8). |
| builder client (place/fasten preview) | 10 | 2,722 | 5 | G2 | duplicated | Client half of kinematic placing (second carry engine, server module above). Deck play-test fails through this path: drawn part 0.37 m from aimed pose (jank F3, arch §4.2 #10). |
| draft_* client (site/snap) | 2 | 639 | 2 | G3 | clean | Staking/snap preview only; world changes only via later Place/Fasten (arch §2). Segment maths duplicates aim rays (arch §3.3, minor). |
| mech_* client UI | 11 | 2,128 | 4 | G3 | duplicated | `mech_aim` segment rays duplicate the aim-raycaster family (arch §3.3). Origin F6 abstract-mech shell; current content G3.1. |
| physics_* sandbox benches/views | 12 | 2,179 | 14 (10 ign.) | F | dead/legacy | F2-era sandbox views shipped in the game binary; 10 of 14 tests ignored. |
| system_* views/benches | 9 | 2,103 | 1 | F | dead/legacy | F4-era system-domain views/benches; 1 test in 2,103 lines. Not part of the G1–G3 player loop. |
| lab_* benches | 5 | 740 | 4 | F | dead/legacy | F6 chem-lab bench screens; dev-showcase weight in prod binary. |
| HUD/prompts/input/menus | 17 | 3,707 | 32 | G1 | special-case | Prompt labels name the coming action (LAWS 8: no “labels naming what is about to happen”). `kit_ui.rs`/`content.rs` reload catalogues bypassing shared `Densities` facade (arch §1.8). Bindings table itself is clean. |
| client sounds | 7 | 1,563 | 8 | G2 | broken | Blow sound synthesised for whatever is under the crosshair 1 s later, not the clicked target (`sounds_blows.rs:14-28`, jank F7). Synth engine otherwise sound. |
| avatar/hands client | 9 | 1,844 | 11 | G1 | duplicated | `people_ground::capsule_ray` is a verbatim duplicate of `aim_rays.rs:32` (arch §3.3). Holding/pose logic itself fine. |
| parts/models/icons rendering | 12 | 2,811 | 17 | F | clean | Part meshes/views/icons. `stress_view` overlay must stay creative/test-only (LAWS 8) — gating not verified in this audit. |
| ground views | 5 | 993 | 8 (1 ign.) | G2 | clean | Ground cover/look rendering; 1 ignored. |
| dev benches/shots/tools in client binary | 23 | 4,290 | 26 (3 ign.) | F | dead/legacy | ~1,700 lines of `--bench/--play-bench` modules ship unconditionally in the client binary (arch §3.3). `golden.rs`/`headless.rs` are CI-used — needs split, not blanket delete. 3 ignored. Origin F0/F1. |
| main (entry) | 1 | 309 | 0 | F | clean | Binary entry only. |
| **Subtotal creeer_client** | **173** | **38,312** | **175** | | | |

### creeer_building (3,041 lines, 17 files, 31 tests)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| assembly (Part->FEA elements) | 5 | 1,073 | 21 | G2 | clean | `Part→Element` + prism Hulls; 21 tests. The FEA bridge is genuine. |
| carve sim (CarveWorkpiece) | 2 | 335 | 2 | G3 | dead/legacy | Verified: only caller is own `carve_tests.rs:19`. No server caller (arch §3.1). |
| carve_pattern (2D guides) | 1 | 189 | 0 | G3 | clean | 2D gear/cam guides live in draft UI; no `CarvePattern→part` conversion exists (arch §1.6) — guide data only. |
| draft data model (Folio/Sheet) | 3 | 585 | 5 | G3 | clean | Folio/Sheet RON model; never becomes authoritative server matter (guide overlay only, arch §1.6). |
| fastener law (Eurocode-5) | 3 | 621 | 2 | G2 | clean | One law: `Fastener::law→dowels/lashing→JointLaw` (arch §1.6 “genuine progress”). Workflow duplication is server-side, not here. |
| soil springs | 2 | 214 | 1 | G2 | clean | Winkler post springs from soil data. |
| lib/decl | 1 | 24 | 0 | F | clean | Crate declaration. |
| **Subtotal creeer_building** | **17** | **3,041** | **31** | | | |

### creeer_physics (34,804 lines, 172 files, 239 tests)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| root (gravity/rotation/so3/profile) | 7 | 832 | 15 (1 ign.) | F | clean | Small tested roots; 1 ignored (rayon bound probe). |
| world bodies/hulls/detect/save | 47 | 9,941 | 76 (2 ign.) | F | duplicated | `Hull` near-duplicates sim `ConvexCell` (same fields −surface +edges; arch §1.7). World friction defaults in code: 0.5 `body.rs:91`, 0.6 `mod.rs:143` (LAWS 2). Solver core itself is the disciplined part. |
| world/contact (contact laws/patch/friction) | 20 | 4,115 | 17 | F | clean | Contact/patch/friction laws; deterministic f64. |
| world/joint (joint solver) | 11 | 2,848 | 20 | G1 | clean | Joint/grip/strut solver (G1); 20 tests. |
| world/tgs (TGS solver) | 7 | 2,014 | 0 | G2P | clean | G2P TGS+split-impulse solver (status.md). 0 `#[test]` in-dir — behaviour tests live in world core modules. |
| world/ground (ground manifolds/sample) | 8 | 1,466 | 6 (1 ign.) | G2P | clean | Curved-ground manifolds; dominant content is the G2P rewrite (`ground_sample` 70 ms→0.8 ms, status.md), origin F3. |
| structure/ (FEA beam solver) | 55 | 10,914 | 77 | F | clean | Implicit Timoshenko FEA + fastener joint elements; 77 tests. Real engineering core (status.md). |
| sparse/ (sparse manifolds) | 8 | 1,146 | 11 | G2P | clean | Sparse manifold support; dominant content G2P, origin F2. |
| spike/ (F0 solver spike) | 9 | 1,528 | 17 | F | dead/legacy | Includes XRBD/XPBD solver ADR-0002 rejected — yet `tools/spikes.rs:252` still gates perf on it (arch §3.3). 17 tests pin the rejected solver. |
| **Subtotal creeer_physics** | **172** | **34,804** | **239** | | | |

### creeer_terrain (9,058 lines, 39 files, 86 tests)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| geology/ (Rock/deposits) | 5 | 1,223 | 7 | F | clean | Pack-driven Rock/deposit model; dug mass conserves grade (G1 principle 3). |
| terrain/tiles/edits core | 12 | 3,052 | 39 (3 ign.) | F | clean | Height tiles (regenerated, never saved) + ordered `Edits` log (saved). 39 tests; 3 ignored. |
| surface/elevation/mesh | 13 | 3,203 | 22 | F | clean | Surface-nets/elevation stack. |
| noise/sea/air/stream | 9 | 1,580 | 18 | F | clean | Domain helpers. Residue: F0 `spike.rs` file in this group — tiny legacy leftover, not a module. |
| **Subtotal creeer_terrain** | **39** | **9,058** | **86** | | | |

### creeer_net (5,395 lines, 30 files, 34 tests)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| message/ protocol | 15 | 2,716 | 11 | F | duplicated | 32-variant `Command` spine is clean; payloads mirror legacy reps: `TreeCut.notches` duplicates solid cuts, `MechSpec` mirrors `MechPart` (arch §1.5). `debarked` u8 rides `entity.rs:171`. |
| entity/quant/snapshot codec | 6 | 1,174 | 9 | F | clean | Quantised codec; `debarked` field here is dead weight (see server trees) but codec itself sound. |
| channel/link/udp/interest | 5 | 752 | 4 | F | clean | Transport plumbing. |
| interp (snapshot interpolation) | 2 | 222 | 3 | F | broken | Fixed-delay playback + extrapolation-then-freeze: bodies stop dead then jump (jank F8; `EXTRAPOLATE=6` ticks, `interp.rs:16,55`). LP/HP: small code, wrong constants for law 10. |
| predict (input+jitter buffer) | 2 | 531 | 7 | F | clean | Input/jitter buffering; standard shapes. |
| **Subtotal creeer_net** | **30** | **5,395** | **34** | | | |

## Other crates (one row each)

| Module | Files | Lines | Tests | Milestone | Rating | Evidence |
|---|---:|---:|---:|---|---|---|
| creeer_art | 19 | 3,861 | 37 | G1 | clean | Art direction checks (palette/model/skin/levels); 37 tests. Presentation-only by design. |
| creeer_audio | 24 | 4,462 | 37 | G2 | clean | Synth engine (modes/scenes/voice). Crate shell F0 but empty until G2.11 filled it (playability plan: “creeer_audio is empty”, 2026-11-13) — content milestone G2. |
| creeer_chem | 19 | 2,599 | 25 | F | clean | Equilibrium/kinetics domains; one job each. Not yet wired into the G1–G3 player loop. |
| creeer_core | 6 | 1,173 | 17 | F | clean | Small core utilities; 17 tests. |
| creeer_data | 8 | 940 | 6 | F | clean | Data-pack loading; 6 tests — thin coverage for a loader. |
| creeer_electric | 17 | 3,529 | 23 | F | clean | Circuit domain solver; not yet in the player loop. |
| creeer_fluids | 26 | 4,295 | 35 (1 ign.) | F | clean | Fluid domain solver; not yet in the player loop. |
| creeer_logic | 12 | 2,274 | 15 (2 ign.) | F | clean | Logic/circuit domain; not yet in the player loop. |
| creeer_materials | 10 | 1,352 | 14 | F | clean | Material catalogue→engineering curves. Structure clean; data completeness (missing tension/shear/toughness, LAWS 2) is tracked in docs/audits/material-data-audit.md, not rated here. |
| creeer_math | 19 | 3,435 | 38 | F | clean | Deterministic math core. Residue: dead `Frame64` inverses (`frame.rs:48-62`, 0 callers, arch §3.3). |
| creeer_mech | 10 | 1,983 | 13 | F | clean | Scalar drivetrain solver (ω per node). The duplication lives in its mirrors (`sim::mech_world`, net `MechSpec`), not here. |
| creeer_network | 6 | 400 | 5 | F | clean | F6 shared network-solver infra (Islands/Ledger/Exchange, ADR-0009) — NOT a second transport; the name is the trap (arch §1.1). |
| creeer_orbit | 25 | 4,272 | 48 | F | clean | F4 orbital mechanics; feeds `sim::universe`. |
| creeer_rates | 10 | 2,043 | 16 | F | clean | Reaction-rate tables/helper domain. |
| creeer_render | 66 | 16,780 | 80 | F | duplicated | GPU renderer + WGSL. `tree_skeleton.rs` is generator #2 of 3 (sim grow/spine, client tree_draw) with its own bow formula (arch §3.1; jank F9). Excludes 2,845 WGSL lines from line totals below — see note. |
| creeer_thermal | 14 | 2,427 | 17 | F | clean | Thermal domain; not yet in the player loop. |
| creeer_tools | 26 | 5,083 | 2 | F | clean | Validate + play-bench harness. Only 2 `#[test]`s (gates live in server play scenes); still gates perf on the rejected spike solver (`spikes.rs:252`, arch §3.3). |
| creeer_ui | 5 | 589 | 2 | F | clean | Small UI toolkit; 2 tests. |
| **Subtotal other crates** | **322** | **61,497** | **430** | | | |

`xtask` (589 lines, the gate itself) is not rated as a game module; note only that it implements
file-length/fmt/clippy/tests but **not** the LAWS 7 banned-words or LAWS 12 line-count-report
checks yet.

## The 10 worst areas for the player's experience (ranked)

Ranked by (how often a player hits it) × (how wrong it feels), from jank findings F1–F14, the arch
audit §4.2 red list, and LAWS' known-breaches table. One sentence each; fixes live in the audits
(P1–P12 jank; merges 0a–10 arch).

1. **Every blow lands exactly 1.000 s after the click, whatever the tool** — `TO_BLOW = 0.5*CYCLE`
   (`creeer_sim/src/strike.rs:27-30,67`); a bow-saw's 0.098 s downswing waits 0.90 s in a fake raise (jank F1, LAWS 10).
2. **The carried part you see ignores the world and then snaps** — client steered prediction replays the hand law without supports/tether (`creeer_server/src/client/steered.rs:58-84` vs `hands_plan.rs:44-172`); deck play-test drawn pose is 0.37 m off (jank F3).
3. **Input feedback lies or vanishes** — silent whiffs after walking during the raise, refused swings as transient strings, dead clicks eaten (`planet_view.rs:338-344`), and the blow sound plays on whatever is under the crosshair a second later (`sounds_blows.rs:14-28`) (jank F2/F5/F7).
4. **Building by hand is unreliable** — held parts miss their nail target, poles do not sink into holes, second nail does not double withdrawal: five build-flow/deck/crossing tests red (`build_flow_tests.rs`, arch §4.2 #7–13; LAWS 9).
5. **The chalk cut-line preview mispredicts the cut** — different ray, whole-swing instead of collision energy (1.2–2.7× over), invented fake solids (`creeer_client/src/solid_preview.rs` vs `world/contact_work.rs:218-220`; jank F4).
6. **A pole nailed to a tree slides and leans wrong, and poles slide down drawn trunks** — six `tree_joints_tests` red on one shared assert (arch §4.2 #1–6); simulated trunk ≠ rendered trunk (LAWS 4/9).
7. **Save/load silently destroys work** — no solids or mech section in save v15: edited `SolidBody`s demote to anonymous Hulls that can no longer be cut, and every `MechWorld` part vanishes (arch §1.9; verified: no `SolidBody`/`MechWorld` in `save.rs` sections).
8. **Trees pop on first hit and on felling, and crowns sink through ground** — straight sim stem vs bowed render bow (2–19 cm), branch bases re-hashed at the fall, stem-only collision for the crown (jank F9; `tree_view.rs`, `render/tree_skeleton.rs`, `world/felling.rs:347-368`).
9. **Pickup/wield is a round-trip away** — hands state has no local echo, so swing-after-pickup clicks do nothing and double-Take races send Grab instead of Drop (`planet_aim.rs:145-195`; jank F6).
10. **Everyone else judders and freezes** — fixed-delay interpolation with extrapolation-then-hold (`creeer_net/src/interp.rs:16,55`); bodies stop dead for a burst then jump (jank F8; low locally, medium on a real server).

## What is genuinely clean (keep, don't churn)

Deterministic `f64` physics core (`world/contact`, `world/joint`, `structure/` FEA, `world/tgs`,
`sparse/`), terrain SDF + `Edits` log + geology catalogues, net codec/transport, `sim::solid`
engine internals, `sim::carry` maths kernel, the single Eurocode-5 `JointLaw`, `creeer_building`
assembly/draft/fastener modules, character harm-from-mechanics, and the ≤400-line/fmt/clippy
discipline (52 files at 381–400 lines — pressure is real but the rule holds). The F-phase domain
crates (chem/electric/fluids/orbit/logic/rates/thermal/mech/network) are structurally clean solvers
that are simply not wired into the G1–G3 loop yet — “clean” here means sound, not present in game.

## Caveats — what this map does not prove

- No compilation or test run (read-only rule): **broken** ratings rest on the arch audit's
  workspace run at this code HEAD plus jank-audit reproductions, with spot greps re-verified here.
  If the lead wants fresh red/green, run `cargo test -p creeer_server --release` once the machine
  is free — expect the same 16 (arch re-ran one in isolation).
- Interactive feel (1.0 s blow, carry caps, 144 Hz) is code-constant + bench evidence from the
  jank audit, not a human playtest; that audit lists its own unverified items.
- Milestone is first-commit origin; G2P rewrites inside F-originated dirs (`world/ground`,
  `sparse/`) are called out as overrides, but smaller rewrites (e.g. `structure/` fasteners in G2)
  keep their F origin.
- One rating per module hides mixed modules; evidence names secondaries (e.g. save codec is rated
  broken for data loss though most codecs are sound; `creeer_render` duplicated for one generator
  though its renderer core is clean — sensitivity in the headline).
- Data completeness against LAWS 2 (missing tension/shear/toughness, oak-as-birch, five friction
  constants 0.3–0.9) is the material-data audit's scope; here it is cited only where code constants
  themselves were verified (prod literals: 0.5 `physics/world/body.rs:91`, 0.6 `physics/world/mod.rs:143`
  + `world/felling.rs:364` + `world/solids.rs:44`, 0.7 `server/world.rs:117` + `world/persist.rs:25`,
  0.9 `sim/avatar.rs:45`).

## Appendix — method artefacts

- Milestone overrides (dominant-rewrite, vs first commit): `physics world/tgs` G2P; `physics
  world/ground` G2P (origin F3); `physics sparse/` G2P (origin F2); `server world mech/machines`
  G3 (origin F7 shell); `client mech_*` G3 (origin F6 shell); `creeer_audio` G2 (F0 shell, G2.11
  content). Everything else is first-commit subject classification.
- Activity-word spot counts on this HEAD (word-boundary, lowercased, all `.rs` in crate):
  `creeer_server` fell 189 / dig 136 / debark 13; `creeer_sim` notch 79 / saw 54 / fell 46;
  `creeer_client` dig 120 / fell 108. The arch audit's fuller table (§2.3) separates real
  specialised code from homographs (FEA *buckling*, wheel *notches*); the load-bearing words
  `fell/buck/limb/knap/chop` are real code sitting in front of the generic path.
- Dead-code spot-verified here: `CarveWorkpiece` (only `carve_tests.rs:19` calls it),
  `Tool::to_item` (`tools.rs:83`, sole caller `solid/tests.rs:320`), `sim::avatar` (sole callers
  `save/tests.rs:52,67`), `Trees.debarked` (`trees.rs:44`; only remove/propagate at
  `felling.rs:288-306`, `solids.rs:129` — never incremented), chalk labels
  (`solid_preview.rs:170-171`), `% through` (`tree_view.rs:296`), `TO_BLOW` (`strike.rs:27-30`).
- Suggested first moves (full ranked list in arch audit §5): delete the truly dead (~900–1,200
  lines, merge 0a), persist `SolidBody`+`MechWorld` in save v16 (0b) before any more unification,
  then wire stone/powered-tools/Items through the existing generic engine (1–3), fix the 16 red
  server tests that sit exactly in the fastening/placing cluster those merges touch.

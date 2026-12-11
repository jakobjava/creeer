# ADR-0046: Unified Compound-Convex Solids & Fundamental Tool-Matter Interactions

- **Status:** Accepted (G3.1 architectural unification, 2026-12-08; `plan.md` Phase B Principle 14). Amended in ADR-0047 (2026-12-10): the Eurocode-5 elastic section check below is replaced by the plastic stress block with lean-carrying loads.
- **Context:** Playtesting G3.1 revealed three compounding issues: (1) forest GPU rendering dropped to 35.2 ms p50 (~28 FPS) on an RTX 4070 SUPER due to analytical 16-loop per-pixel leaf SDF evaluation across 4 shadow cascades + depth prepass + main pass and `discard` disabling Early-Z on opaque tree trunks; (2) crooked standing trees jumped straight as a needle on the first axe hit because untouched trees rendered from `creeer_render::tree_skeleton` while hit trees swapped to legacy straight-cylinder `standing_cut_stem`; (3) a workspace audit found 6 separate tool models, 9 parallel world-object silos, 11 divergent matter-cutting/breaking pipelines, 6 joining systems, 2 competing carry engines, and 6 raycasters. The user directed that systems must be fundamental physical interactions from which gameplay emerges naturally as a side effect.
- **Builds on:** ADR-0005 (convex hulls & contacts), ADR-0006 (terrain Surface Nets SDF), ADR-0027/0028/0030 (items, assemblies, reach, making), ADR-0031 (trees), ADR-0033 (fastened joints), ADR-0043 (client frame budgets), ADR-0045 (composable mechanical power).
- **Evidence:** `--play-bench fell` (before: 35.23 ms GPU render p50, 2.3 ms CPU), `crates/creeer_sim/src/solid/`, `crates/creeer_sim/src/trees/skeleton.rs`, `crates/creeer_render/src/renderer/foliage_atlas.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **Sutherland–Hodgman half-space clipping** (1974; Ericson, *Real-Time Collision Detection*, §8.3) | Clips any convex polyhedron against a plane into two exact convex polyhedra in O(V+E) with deterministic `f64` arithmetic; never produces non-manifold concave boolean failures. | **Taken.** Core primitive for exact plane slicing (saws, grain cleavage/riving, hewing, miters, rock fractures) and wedge-notch subtraction across compound convex cells. |
| **Teardown** (Dennis Gustafsson, GDC / blog 2020) | Voxel-brick destructible solids with 6-connected component island splitting so cutting through any support naturally separates and drops unsupported parts under gravity. | **Adapted.** Connected-component island splitting over shared convex-cell faces gives the same emergent separation without voxel blobbiness or memory bloat on thin 18 mm planks and 3 mm saw kerfs. |
| **Gibson (1998) Surface Nets & Ju et al. (2002) Dual Contouring** | Local quantized SDF grids meshed into smooth surfaces (already used in `creeer_terrain`, ADR-0006). | **Kept for terrain; rejected for discrete cuttable parts.** At 1.5–2 cm voxels, 18–25 mm planks and 3 mm saw kerfs blur or vanish, fine grids blow memory 64×, and `creeer_physics` requires convex `Hull` decomposition anyway. |
| **Eurocode 5 (EN 1995-1-1) section modulus & bending fracture** | Computes exact area `A`, centroid `c`, and section moduli `W_x, W_y` of any arbitrary remaining 2D cross-section polygon to test `σ = M/W > f_m`. | **Taken.** Applied directly to the surviving cross-section polygon of a notched trunk or cut beam so trees naturally snap and fall in the direction of their lean and cut with zero "felling percentage" script. |
| **Baked alpha-coverage foliage atlases** (Castano 2013, *Computing Alpha Mipmaps*; Unreal/Frostbite foliage pipelines) | Pre-bakes procedural botanical leaf/needle cards into a mipmapped `texture_2d_array` with coverage-preserving mips so shadows, prepass, and main shading sample 1 texel instead of running per-pixel SDF loops. | **Taken.** Replaces `foliage_cutout.wgsl`'s 16-loop `pow(sin(...))` shader across all 4 shadow cascades + prepass + main pass. |

## Decision

1. **GPU Forest Performance Rescue & Shared Tree Geometry (Phase 1):**
   - Pre-bake the 4 botanical leaf-spray types once at renderer startup into a `256×256×4` mipmapped `Rgba8Unorm` `texture_2d_array` (`foliage_atlas.rs`), replacing per-pixel SDF loops with 1 hardware-filtered texture sample.
   - Route solid (`fade >= 0.995`) tree wood instances through the opaque pipeline (no `discard`, restoring hardware Early-Z across 95% of forest trunks), trim `tree_bark_surface` from ~22 to ~6 3D texture fetches, and gate micro-bump by screen footprint.
   - Move deterministic curved `TreeSkeleton` generation into `creeer_sim::trees::skeleton` so GPU-instanced standing trees, client crosshair raycasting, server collision, and lazily promoted cuttable trunks share identical curved geometry (zero crooked-to-straight pop).
2. **Compound Convex Polyhedra (`creeer_sim::solid`, Option B):**
   - Any cuttable discrete solid (trunk section, log, beam, plank, wooden blank, stone core) is represented as a rigid compound of exact `f64` convex polyhedra (`SolidBody { cells: Vec<ConvexCell>, material, density, grain, revision }`), replicated compactly via its deterministic base primitive + `Vec<SolidCut>` edit log.
   - Every `ConvexCell` maps 1:1 to a `creeer_physics::world::hull::Hull` (exact inertia, exact flat contact patches, zero V-HACD) and renders with razor-sharp flat faces at any thickness (`2 mm` plates, `3 mm` kerfs, `18 mm` planks, `35°` axe V-notches).
   - Four atomic operations on `SolidBody`: `carve_wedge` (subtracts a convex V-notch right at contact `P`), `cut_plane` (exact half-space split for saws, grain cleavage/riving, and brittle fracture), `peel_face_shell` (removes outer bark layer on touched faces with conserved mass), and `bore_prism` (punches an N-sided cylindrical bore hole into surrounding convex sectors).
   - Two automatic physical consequences: shared-face `connected_components()` splits severed solids into independent rigid bodies; exact 2D polygon `slice_section()` feeds `σ = M/W > f_bending` so rooted trees and loaded beams fracture naturally.
3. **One Tool Model, One `ContactWork` Pipeline, One `Join`, One `Take`:**
   - All tools (including creative `1–4` hotkeys) are real `Item`s carrying `ContactProfile` (`Blunt`, `Wedge(Edge)`, `Toothed`, `Auger`), mass, hardness, wear, and binding `hold`.
   - All cutting, felling, limbing, bucking, riving, hewing, sawing (hand and powered `MechKind::Saw`), bark peeling, rock knapping, and trip-hammer (`MechKind::Cam`) strikes go through one `ContactWork` pipeline enforcing hardness/sharpness efficiency, Archard wear, `dig::peak_force` binding load, and exact mass conservation.
   - Obsolete specialized silos (`woodworking.rs`/`lumber.rs`/`lumber_ui.rs`, `trees/chop.rs`/`section.rs`, `felling.rs`/`bucking.rs`, `debark_nearest_log`, `standing_cut_stem`, `carve_ui.rs`, duplicate `placing.rs`) are deleted as each unified replacement passes its tests.

## Measured and rejected

- **Local quantized SDF bricks (`1.5–2 cm` voxels) for discrete parts:** Rejected because 18–25 mm planks and 3 mm saw kerfs fall below voxel Nyquist resolution, finer grids (`5 mm`) multiply memory/CPU ~64×, smooth meshing violates Creëer's crisp non-blobby art style, and `creeer_physics` would require extra convex decomposition for collisions. SDF remains the right tool for terrain (`creeer_terrain`).

## Validation

- Phase 1: `--play-bench fell` GPU `render` p50 drops from 35.23 ms to `< 10 ms` on RTX 4070 SUPER; `--planet-bench 2` shows no terrain regression; curved tree aim matches rendered trunks.
- Phase 2–4: `creeer_sim::solid` mass/volume conservation, sharp V-notch & plane-split tests, exact cross-section `σ = M/W` natural tree felling, grain-cleavage planks without metal, live circular-saw slicing, hardness-checked knapping, and full workspace `fmt`/`clippy`/`test` gates.

## Cost

- Foliage atlas memory: `256 × 256 × 4 × 4 bytes × 1.33 (mips)` ≈ **1.4 MB VRAM** total.
- Per-object `SolidBody`: ~1–4 KB RAM (~12–60 vertices per notched log or split plank); plane/wedge clip takes `< 50 µs` on CPU.

## Limits

- Freeform organic sculpting with dozens of tiny curved gouges (e.g., hollowing a smooth canoe interior) is capped by a cell-count/sliver-volume budget to prevent convex cell fragmentation; organic volume sculpting remains terrain SDF's domain.

## Addendum: a struck tree's lower trunk keeps its bark (2026-12-10, bark-look)

**Context.** Striking a standing tree once promoted its lower stem to a `SolidBody`, drawn by `solid_view` as plain flat-shaded meshes: a constant bark colour double-converted through the renderer's sRGB instance colour, no pattern, no micro-bump, flat facet normals. The uncut trunk beside it drew the species' palette bark token through the procedural tree-bark shader. The lower trunk visibly changed colour on the first strike.

**Prior work.**

| Source | What it does | For Creëer |
|---|---|---|
| This engine's tree-bark path (`tree_mesh.rs`, `foliage.wgsl`, `surface.wgsl`) | Continuous fluted trunk in the species' bark token, 3D solid-texture furrows in stem coordinates, per-pixel micro-bump, baked height occlusion | **Taken as the one bark look.** Solid bark faces now name the same token (and marks token), carry smooth area-weighted normals (creases past ~65° stay flat), the trunk limb's tone `0.5`, its height occlusion/collar law, and are instanced with the tree's own `Material::tree` tone/variation — so the pattern, evaluated in the same stem coordinates, is continuous across the seam. |
| This engine's log parts (`parts.rs`, `parts.wgsl`) | A log's side is bark as a round-grain part; its ends are `wood_cut` round grain (rings about the pith) | **Taken for cut faces and promoted logs.** `CutWood` faces are `wood_cut` round-grain parts (end grain across the grain, fibres along a split). A felled log promoted to a solid keeps its rod's key-derived tone/seed and species token, so bucking it does not repaint it. |
| Area-weighted welded vertex normals (standard smooth shading) | Shared vertices average their faces' normals weighted by area; sharp edges split | **Taken for bark only.** Cut faces stay flat — a notch's edge must stay sharp against the bark. |

**Measured and rejected.**

- **Plain dielectric bark with a corrected colour**: rejected — even with the double sRGB conversion fixed it has no furrows, no micro-bump and flat facets, so the seam would remain (the reported bug's other half). Verified in the `--planet tree`/`felled` shots during the fix: the notched birch's lower stem, drawn in its token, is indistinguishable in colour and marks from the uncut birches around it.
- **Drawing the upper stem in the tree-bark shader too**: deferred, not rejected — the upper stem is a log rod whose instance carries no stem-origin offset, so its bark phase is centre-relative; giving part instances a stem offset (or clipping the whole-tree mesh at the cut) is listed in `docs/future-improvements.md` (Rendering). The colour and furrow scale already match across the seam; only the noise phase jumps.

**Validation.** `crates/creeer_client/src/solid_view_tests.rs`: every species' solid bark names its palette token/marks in the tree-bark grain, its material equals the uncut tree's `Material::tree(standing_tone, 1.0, variation)`, bark normals are welded averages (radial where flat facets would sit 18° off), the canonical grain-up frame composes to the mesh turn exactly, colours are converted once. `--play-bench fell` still fells its tree; meshes still rebuild only when the spec hash changes.

**Limits.** The solid stem's silhouette has no root flare or fluting (server geometry from `Tree::radius`); the shot harness (`--planet`) does not draw solids yet, so no golden holds the seam — both listed in `docs/future-improvements.md`.

## Addendum: wave-3 dead-code deletion (2026-12-10, W3-3)

**Context.** ARCHITECTURE.md §5 row W3-3 (audit merge 0a): delete code verified unreachable
from the game at base `483a213`, keeping `Tool::to_item` (W3-4) and all tree-drawing files
(one-tree-look). Each item was verified by grepping every caller in `crates/` and by building
the client and server before deleting.

**Deleted.**

| Item | Proof it was dead |
|---|---|
| `CarveWorkpiece` sim (`creeer_building/src/carve.rs`, 271 lines) + its test (64) | Only caller was its own test; no server/client caller. The live `CarvePattern` draft guide stays; its radial-symmetry test moved into `carve_pattern.rs`. |
| `Trees.debarked` map, `TreePart.debarked` net byte (protocol 39 → 40) | No code ever inserted a nonzero value: the only insert propagated a removed value guarded `> 0`, seeded from nothing. Logs always drew bark-on; promoted solids always `bark: true`. |
| `creeer_sim::avatar` as a production module | Zero production callers; only `save/tests.rs` staged its scene with the F5 ball. Moved verbatim to `save::test_avatar` (`#[cfg(test)]` only); save fixtures unchanged. |
| `Frame64::inverse_transform_point` / `inverse_transform_vector` | Zero callers outside their own proptest (`inverse()` itself is live in client grasp/holding). |
| Duplicate `capsule_ray` (client `people_ground`, server `aim_rays`) | Two near-identical copies; both alive. One copy now lives in `creeer_physics::world::ray` returning `(distance, normal)`; aim takes the distance (W3-12 removes the remaining aim paths). |
| `MemoryEnd::exchange_client` / `exchange_server` (`creeer_net/src/link.rs`) | Zero callers in the workspace. |

**Left for their owners (verified dead or stale, not touched here).** `standing_cut_stem`'s
notch branch (`tree_draw.rs`; sole caller passes `cut=None`) — one-tree-look/W3-11 owns that
file; recorded in `docs/future-improvements.md` (Rendering). `sim::carry::aimed_step` — W3-13's
row deletes it. `Tool::to_item` — W3-4 needs it as the catalogue-spawn recipe.

**Validation.** `cargo xtask fast` on the base fails only at its release-test step with the 16
known `creeer_server` failures (LAWS.md breaches, listed in the W3-3 report); after these
deletions the same 16 fail and everything else passes — no test was weakened or removed except
the `CarveWorkpiece` test of the deleted sim itself.

## Addendum: tools are items, one contact entry point (2026-12-11, W3-4)

**Context.** ARCHITECTURE.md §5 row W3-4 (audit merge 3) and `docs/plans/W3-4-tools-items.md`,
on top of merged W3-0/W3-1/W3-2 and the strike-timing law (ADR-0055, untouched). This
addendum's predecessor claim — "creative tools are real Items" — was false at the audit:
creative keys indexed a catalogue (`Tool` scalars, `wields: Option<u8>`) with its own strike,
edge and wear paths, and `Tool::to_item` had no production caller.

**Decision.** One striking source and one sizing entry point:

- Catalogue tools are spawn recipes (`creeer_sim::tools::Recipe`, `data/tools.ron`): mass,
  head mass, length, materials, edge/teeth/tip, and the measured swing (`grip`, `radius`,
  `carry`, `gyration`, `strike`) kept as the validation datum those pieces are built to
  reproduce. `Command::HandTool { tool }` (protocol 44) makes the recipe an `Item::Made` at
  law densities and takes it in hand (creative only; away is `Drop` — the tool lies in the
  world, LAWS 3). `wields` (server map, drawable, wire) is deleted; a held tool is told and
  drawn as any carried item.
- `Recipe::item(&Densities)` sizes the haft (radius solved from the haft's mass share at
  the law density, so total and head masses are exact) and the head (volume from its mass
  at its law density; a blunt head's thinnest dimension is twice its tip radius and it
  carries that radius as a new `WorkingEnd::Point`). Head material is a new pack row,
  `steel_hardened` (below).
- A swing locks its head with its numbers: `begin_swing` captures the held entity's head
  piece (profile, law hardness, material id) into the swing; the blow needs no re-read, so a
  tool swapped mid-raise changes neither timing nor head (empty hands at the blow still
  miss — ADR-0055's law kept). `work_tool_of`, `striking_edge`/`GROUND_EDGE`,
  `Swinging.tool`/`Blow.tool`/`Miss.tool`, `digging_head`'s catalogue branch and
  `wear_head`'s catalogue exemption are deleted; `held_edge(locked)` reads the locked head.
- `apply_contact(&mut SolidBody, &MatterLaw, SolidHit, &Contact)` (ARCHITECTURE §2) is the
  only cut planner: ADR-0048's sizing demoted to a private `plan` in `solid/work/sizing.rs`,
  plus `solid.apply` and the Archard wear charge (moved verbatim). `WorkTool` and
  `WorkPlan` (with its dead chalk `line`/`guide`) are deleted; both server strike sites
  collapse to raycast → `Contact` → `apply_contact` → chips/commit. `Contact` also carries
  pair friction (sizing's bite/wedge terms need it; the caller resolves it from
  `Densities::friction` on the locked head's material) and impulse (for W3-6's powered
  contacts; sizing reads energy).
- The client derives a held thing's swing and head size from what the server told of it —
  parts' places, turns, sizes and (new on the wire, protocol 44) masses, swung by the same
  `Assembly` maths — for sound timing/timbre and swing animation. The catalogue drawing
  table (`Held`, authored tool meshes) is deleted; spawned tools draw as haft+head parts.

**Prior work.** ADR-0027 decision 3 (catalogue tools, G1.4c); ADR-0046 (this file, tools-as-
items intent); ADR-0048 (calibrated sizing integrals, kept verbatim inside `plan_cut`'s
successor); ADR-0055 (per-swing timing/locked aim — extended here from locked numbers to a
locked head); audits `g3-architecture-audit` merge 3, `quality-map`, `g3-interaction-audit`
F6/F7; ARCHITECTURE §2 (contact API) and §5 row W3-4; W3-1's `MatterLaw`/`Densities::law`
(the hardness and densities above come from it). No external code was adapted: the swing law
(Cross & Bower, `strike.rs`) and Archard wear were already in-tree and unchanged.

Equivalence (recipe item vs measured row, `tools.rs` harness): mass exact for all four;
carry and gyration about the handle's end — pick 0.763 m / 0.812 m (row 0.771 / 0.807),
shovel 0.964 / 1.020 (0.964 / 1.047), axe 0.685 / 0.713 (0.685 / 0.711), bow saw 0.096 / 0.294
(0.092 / 0.330). Player-action proofs (`world/tools_items_tests.rs`): spawned steel axe
depth 14 mm at 242 J (ADR-0048 band 10–20 mm), steel/stone per-blow removed-volume ratio
7.9 at the made axe's own 92 J swing; spawned-head wear grows and its edge blunts
(10 µm → 43 µm over 200 blows); spawn → Drop → Grab and a save round-trip keep the item at
its recipe mass; a mid-swing swap moves removed volume by 0.06 % (aim perturbation only);
a birch stick refuses chert while the same blow in steel chips it; a spawned pick digs at
0.80× the catalogue row's blow.

**Measured and rejected.**

| Rejected | Measurement |
|---|---|
| Haft radius = recipe `radius` at exact mass | Impossible jointly: at birch_green (840 kg/m³) the pick's haft at 18 mm × 0.915 m is 0.78 kg against its 1.13 kg share; the shovel's at 19 mm × 1.485 m is 1.42 kg against 0.82 kg. Solved radius (14–22 mm, inside the hand range) adopted; mass (LAWS 3) outranks the grip datum. |
| Head centre with its far face at `strike` | Pick carry 0.642 m vs measured 0.771 m (CoM pulled in by half the head). Carry-solved centre adopted (0.763 m). |
| `steel_s235` as the head material | Its law hardness is 1.5 GPa; forged heads are HRC 52–58 ≈ 6 GPa (`tools.ron`'s own datum). At 1.5 GPa the dig law's hardness factor `(H_tool/H_rock)²` falls ~16× on rock and the chip gate (0.25×) sits on a knife-edge. New `steel_hardened` pack row adopted (hardness 6.0 GPa; Tabor-derived strengths flagged as estimates there). |
| Re-reading the held head at the blow | A swap between raise and blow changed the removed volume while the swing numbers stayed locked — the blow must be one contact, locked whole. Adopted locking; letting go entirely still misses (ADR-0055 kept). Bit-identical removed volume downgraded to 0.06 %: the striker's body is perturbed by carrying a different load, which legitimately moves the aim; the locked swing energy and head are exact. |
| Pick tip from face geometry alone (the plan's expected gap) | Superseded by `WorkingEnd::Point`: the tip is stated data and the thin geometry agrees. Dig ratio 0.80 of catalogue (band ×0.5–2), not the face-radius shortfall feared. |
| Bow-saw frame as a mid-length rod | Carry 0.358 m vs measured 0.092 m. Frame-at-grip placement adopted: carry 0.096 m, gyration 0.294 m vs 0.330 m (−11 %, ~10 % of swing energy) — a bow is not two pieces; recorded as a limit below. |
| Authored tool meshes for spawned tools (model id on `Assembly`) | Deferred, not smuggled: it is a codec/save change and a lead decision (the plan flagged it). Spawned tools draw as parts meanwhile. |

**Cost.** `cargo xtask loc`: 220 850 → 221 933 lines all-in (+1 083, tests and the two new
data rows included); production `.rs` +294 (new `Point` working end + codec tag, save v21,
locked-head swing plumbing, spawn-and-take, per-part-mass wire, client swing-from-parts) —
the row's −200 estimate did not price those. Deletions: catalogue strike/edge/wear branches,
`wields` state/wire/drawing, the `Tool` struct's runtime paths, `WorkTool`/`WorkPlan`.

**Validation.** New `tools_items_tests` (T1/T3/T4/T5/T6 above) plus the re-pointed ADR-0048
suites (T7, assertions unchanged) and T2's equivalence harness. `--play-bench fell` and
`knap` (6 s): identical outcomes before/after (0 trees felled in-window, 1 flake, same last
note); tick times varied run-to-run under parallel-machine load and are not claimed.
`cargo xtask fast`: see the branch report for the failure list diffed against the base
(12 known failures at the base, unchanged in kind).

**Limits.** Bow-saw frame gyration −11 % (above). `Assembly::swinging`'s corner reach
over-reads a perpendicular head (pick strike 1.093 m vs measured 0.910 m; shovel 1.336 m vs
1.479 m) — dig energy ratio measured 0.80 regardless. Client swing derivation uses block
forms and farthest-part head selection (no edge data on the wire). Spawned tools draw as
haft+head boxes, not the authored catalogue meshes. Save v21 and protocol 44 to be
renumbered at merge if clashed.

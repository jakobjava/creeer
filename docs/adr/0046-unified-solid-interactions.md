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
  reproduce. `Command::HandTool { tool }` (protocol 45 on merge with g3, which took 44 for its
  struck-member blows and typed refusals) makes the recipe an `Item::Made` at
  law densities and takes it in hand (creative only; away is `Drop` — the tool lies in the
  world, LAWS 3). `wields` (server map, drawable, wire) is deleted; a held tool is told and
  drawn as any carried item.
- `Recipe::item(&Densities)` sizes the haft (radius solved from the haft's mass share at
  the law density, so total and head masses are exact) and the head (volume from its mass
  at its law density; a blunt head's thinnest dimension is twice its tip radius and it
  carries that radius as a new `WorkingEnd::Point`). Head material is a new pack row,
  `steel_hardened` (below).
- A swing locks its head with its numbers: `begin_swing` captures the held entity's head
  piece (entity id, profile, law hardness, material id) into the swing; the blow needs no
  re-read, so a tool swapped mid-raise changes neither timing nor head — but empty hands
  at the blow land nothing (a tool dropped mid-raise misses, review blocker 2), and wear
  and binding load are charged to the locked entity, never to whatever is carried at the
  blow (blocker 3). A held head of a material the packs do not know refuses the swing
  outright (no silent hardness fallback). `work_tool_of`, `striking_edge`/`GROUND_EDGE`,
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
  parts' places, turns, sizes and (new on the wire, protocol 45) masses, swung by the same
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

**Cost.** `cargo xtask loc` against the merged g3 tip: 224 377 → 225 735 lines all-in
(+1 358, tests and the two new data rows included); production `.rs` +227 (new `Point`
working end + codec tag, save v22,
locked-head swing plumbing, spawn-and-take, per-part-mass wire, captured-swing plumbing) —
the row's −200 estimate did not price those. Deletions: catalogue strike/edge/wear branches,
`wields` state/wire/drawing, the `Tool` struct's runtime paths, `WorkTool`/`WorkPlan`.

**Validation.** New `tools_items_tests` (T1/T3/T4/T5/T6 above) plus the re-pointed ADR-0048
suites (T7, assertions unchanged) and T2's equivalence harness. `--play-bench fell` and
`knap` (6 s): identical outcomes before/after (0 trees felled in-window, 1 flake, same last
note); tick times varied run-to-run under parallel-machine load and are not claimed.
`cargo xtask fast` on the merged tree: file-length, banned-words, fmt and clippy
clean; release tests stop at `creeer_server` with 205 passed and the same 12 known
failures as the branch base, identical by name (build_deck/build_flow/lod/tree_joints
LAWS breaches); sim 260 passed.

**Limits.** Bow-saw frame gyration −11 % (above). `Assembly::swinging`'s corner reach
over-reads a perpendicular head (pick strike 1.093 m vs measured 0.910 m; shovel 1.336 m vs
1.479 m) — dig energy ratio measured 0.80 regardless. Client swings are captured at the
click from the item's told swing params (exact Assembly maths, server-side); bare hands
fall back to the forearm swing. Spawned tools draw as
haft+head boxes, not the authored catalogue meshes. Merged onto g3 (strike-followups:
captured swings, `Swing::span`/`progress`, `StruckMember` blows, `RefusalKind`; one-tree:
the single generator, save v21 on their side): protocol renumbered 44 → 45 and save
21 → 22 here, fixture references regenerated; the client derivation duplicate deleted
(g3's captured swing is the one path, fed by item swing params for spawned tools).
## Addendum: one tree generator — a tree is one tree (2026-12-10, one-tree-look)

**Context.** ARCHITECTURE.md §3 (approved target), §1.1 (shape is truth), started early at the
user's playtest: a bowed, tapered, fluted trunk turned into a straight uniform cylinder at the
first strike (the lower stem was promoted to a `SolidBody` from straight rings), and a felled
crown switched to plastic-looking low-detail foliage. Three generators made three trees: the
sim's `trees::grow`/`spine` (straight stem, its own bow hash), the renderer's
`tree_skeleton`/`TreeSpec` archetypes (its own bow/gnarl/flare RNG, seeded per variant, never
per tree), and the client's `tree_draw`/`tree_canopy` (a third bow hash, straight rods, clump
foliage). The promoted stem (`world/spawn.rs::standing_stem_solid`, 5 straight rings) differed
from the drawn trunk by the whole bow (2–30 cm) and the root flare.

**Decision.** `creeer_sim::trees::skeleton::grow(species, seed, dbh)` (f64, deterministic) is
the single shape generator: stem centreline (bow, gnarl), radius profile (taper, root flare,
flute lobes as data), surface roots, leaders, stubs, boughs with ring chains, forks, foliage
anchors and mass branch records. A tree's shape is its *variant archetype's* skeleton
(`skeleton::variant`, band × archetype from the tree's seed via the existing
`spine::variant_of`), scaled by the renderer's own instance scale
(`(dbh/ref_dbh).clamp(0.65, 1.55)`, `(height/ref_height).clamp(0.70, 1.45)`) — the six
instanced archetypes per species stay (forest tick/frame budget), but sim, mesh, aim, trunk
boxes, felled hulls and promoted solids all read the same rings. Per-tree identity is lean
(frame), tone and scale. `Tree` gains `stem_rings` (centreline + mean fluted radius),
`spine_points`, `skeleton`; `radius(z)` stays the analytic taper for the mass integrals.
Branch radii are Leonardo's rule in the skeleton (the renderer's visual radii summed to ~3×
the section the stem loses; the crown's biomass totals are unchanged, allocated by section).
The promoted/felled stem solid is built from `Tree::stem_solid_rings` (skeleton centreline,
mean fluted radius), so the first strike changes only the notch. Rendering consumes the
skeleton as plain data (`tree_mesh::SkeletonData`, converted f64→f32 with the tree→mesh frame
turn (x,z,−y) in the client); the renderer's and client's bow/gnarl/branch formulas are
deleted. Felled crowns draw the standing leaf-card builder's clusters at the distance LOD
(same builder, grain and tokens; per-branch clusters, not the whole-crown mesh — see Limits).
Cut faces draw real end grain (render-only, from stem-local coordinates; separate section
below in the same addendum).

**Prior work.**

| Source | What it does | For Creëer |
|---|---|---|
| This engine's renderer skeleton (`tree_skeleton.rs`, `tree_boughs.rs`) | Bow/gnarl/flare/lobe/leader/bough/fork generation with tuned ranges, swept into tube meshes with 3 LODs | **Taken, moved.** Formulas and ranges ported unchanged to `sim::trees::skeleton{,_grow,_crown}` in f64 tree frame; the renderer keeps only tube sweeping and foliage cards over the resulting data. |
| This engine's sim `grow.rs`/`spine.rs` | Analytic taper mass integrals (exact, spans add up), biomass allocation, lean frame (`gravity_tilt`/`mesh_turn`), variant choice | **Kept.** Mass law, tilt and `variant_of` unchanged; the separate bow hashes (`bow_max`, `world_spine`, client `stem_bow`) deleted — bow is the centreline's. |
| Leonardo/Eloy area preservation (already in sim grow) | Branch sections sum to the stem section lost at the node | **Taken for branch radii** in the skeleton, replacing the renderer's visual `stem_r·U(0.28,0.44)/√n` radii (measured 2.9× the lost section at a node). |
| Treehouse / SpeedTree-style archetype instancing (industry) | A few archetype meshes instanced per species, scaled per instance | **Taken as the frame budget.** Per-tree unique meshes for a forest of thousands are not paid; sameness is achieved by making the archetype the sim shape, not by mesh-per-tree. |

**Measured and rejected.**

| Experiment | Result |
|---|---|
| Per-tree skeleton meshes for near trees (exact per-seed shape everywhere) | Rejected: builds a tube+foliage mesh per tree entering the near set (seconds of hitch on regather, unbounded cache) to fix a ≤30 cm bow that archetype-as-truth fixes exactly. Recorded in `docs/future-improvements.md`. |
| Keeping the renderer's visual branch radii, Leonardo only for mass | Rejected: two radii for one branch is a second shape (standing tube vs felled rod would differ ~1.7×). One radius (Leonardo) everywhere; branch biomass totals unchanged by construction. |
| Promoted stem from analytic straight rings with a bow offset only at mid-height | Rejected: still a different shape from the drawn trunk between rings (gnarl, flare). Rings are the skeleton's, sampled at its nodes. |

**Limits.** (see `docs/future-improvements.md` Rendering): the solid is round where the drawn
collar is fluted (deviation = flute amplitude, decaying above the flare; tolerance tested);
felled foliage is per-branch leaf-card clusters from the standing builder, not slices of the
whole-crown variant mesh (a bucked crowned part keeps its branches' clusters; whole-mesh
slicing needs the W3-9 born-solid crown); aim above a crown split still approximates the
leaders with the spine line (W3-12 owns one aim).

**End grain (render-only, from the stored pith axis).** A stem solid carries its pith axis
(`SolidBody::pith`: body-local centreline points, index-aligned with the base rings, grown
centreline plus lean eccentricity at build, shifted by every translate and cloned by every
fragment — ARCH §1.1(f)). Cut faces mesh as `Grain::EndGrain`: each vertex carries the pith
point at its height along the grain (interpolated on that axis), and the shader draws growth
rings about it at the species' ring width (`Growth::ring_width` in `flora/trees.ron`:
spruce 1.8 mm, pine 2.2 mm, birch 2.8 mm, oak 1.6 mm — a 30 cm spruce is ~80 rings), light
earlywood with a thin dark latewood band, darker heartwood inside the radius at
`outer − Growth::sapwood`, paler sapwood to the bark ring of `Growth::bark` thickness.
Split faces (normal across the grain) show long grain: the same ring cylinders sliced
lengthways, zoned the same way by radius. Both sides of a sever read the same stored axis,
so their rings meet. The axis is presentation data: it rides the spec codec as a trailing
field (pre-pith payloads derive it from the rings), and no mass/collision/cutting law reads
it. `agent/w3-shape-truth` adds Split/Knapped face tags in parallel; until it merges, cut
wood is `FaceSurface::CutWood` and the pith axis above is the stem-local frame those tags
will share (one-line merge note recorded here as requested).

**Validation.** Sim: skeleton centreline/bow contract, Leonardo in the archetype frame,
promoted-stem section centroid/area exact on the centreline, stored-pith matching across a
sever + codec roundtrip (`trees::tests`). Client: promoted surface vs the rendered mesh's
actual LOD0 vertices within that mesh's peak-to-valley fluting + sag (`solid_end_grain`
tests), felled clusters are the standing builder at one anchor (render test), LOD bands =
standing cross-fade midpoints. Benches (`--play-bench fell --seconds 6`, same machine):
g3 base frame p50 21–24 ms, HEAD 23 ms (second runs; first HEAD run cold-started at 42 ms);
aim p50 0.33 → 0.65 ms (segment aim, allocation-free); server tick p50 unchanged 0.11 ms.
Planet surface shots before/after in the run's `target/agent-tmp/`.

## Addendum: a built member's truth is its part solid (2026-12-12, W3-10 `beam-cut`)

**Context.** ARCHITECTURE.md §5 row W3-10 (audit merge 6) and `docs/plans/W3-10-beam-cut.md`:
cutting a built member ran through `cut_member`'s synthetic volume counter
(`chop::chopped` accumulated per element until `notch_volume` filled, invisible until
sever). A built part now has a `SolidBody` born beside its FEA assembly from the same
transient `Part` (Board → box, Round → two-ring stem, grain along local +Z so the slice
frame is the section frame). A blow on a built structure is ordinary contact work on
that solid (`apply_contact` with the locked head's `Contact`, chips and Archard wear as
the generic path); every element of the part is then re-sliced and its FEA `Section`
rewritten (`Structure::set_member_section`: stiffness and node mass follow), and the
member severs when its ligament is spent. `cut_member`, `Building.cuts` and the server
uses of `chop::chopped`/`notch_volume` are deleted (the `chop` module itself is W3-8's).

**Prior work.**

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0033 (G2.6 decision) | A built member cut through is severed in the FEA structure; salvage returns its items | **Kept.** `Structure::cut_at` + `Body::recut_shapes` remain the strand sever; `come_apart` attribution (first piece keeps items, woods per element) is unchanged and tested. |
| ARCHITECTURE §1.5 | A part's `Section` is sliced from its part solid; identical to the analytic section for a virgin part; stations re-sliced on a cut, sever at zero ligament | **Taken.** Virgin identity measured below; the one deviation is sampling (next para). |
| ADR-0048 `plan_cut` sizing | Calibrated wedge/kerf integrals inside `apply_contact` | **Kept verbatim.** No new sizing: axe/saw behaviour on built members is the same calibration as on logs. |
| Eurocode-5 section polygons (this ADR) | Exact area/second moments of any remaining outline | **Taken.** `slice_section` polygons feed area, `I`, extents and the equal-area plastic moduli. |

**Decisions.**

- **D1 (sever).** If the contact already split the part solid into ≥2 components, that
  is the sever: the element is broken (`sever`, no `cut_at` on top) and the components
  become the sub-parts. Measured exception: at a node (or part end), breaking the
  severed element would leave one piece with no elements at all (a saw kerf centred
  exactly on the mid node of a 2 m board), so there the neighbouring element is cut
  with `cut_at` instead and its hulls clipped there. A spent ligament that has not
  yet split the solid (area < ε or no slice, ε = `SLIVER_VOL`/0.1 m mouth = 2e-5 m²)
  always severs by `cut_at`.
  **Review revision (blocker 2).** "Split into components" alone was wrong: a turned
  blade's along-grain cleave also splits the solid (into strips side by side), and
  reading that as a crosswise sever partitioned the part by centroid station and cut
  the element across. The sever is now recognised only where the components part
  *across* the grain (`building_cut_gap::crosswise_gap`): a candidate station (the
  blow's, or the midpoint of a gap between disjoint component station ranges) where
  no component straddles the plane — touching at it is the wedge apex — or where the
  slice there is already below ε. Longitudinal strips' ranges overlap along the
  whole member, so no candidate holds and the member stands, its section the sliced
  union of the strips (one element for both strips: recorded limit below).
- **D2 (section from slice).** Area, `I_y = i_uu`, `I_z = i_vv`, extents (farthest
  outline reach from the centroid) and both plastic moduli (first moments about the
  equal-area axis, the sand-heap rule) come from the slice polygons. Torsion keeps
  the virgin section's ratio to its polar moment and plastic torsion scales with
  (area ratio)^1.5 — no closed form exists for an arbitrary polygon; stated
  approximation, recorded in `docs/future-improvements.md`. Shear factors are the
  virgin section's.
- **Sampling.** Each element is sliced at its mid-station *and* at the hit station
  clamped into it, leaner slice wins. Measured necessity: a wedge apex is a line —
  its depth at axial offset s falls as `depth − |s|/tan(half-angle)`, so a 10 mm deep
  first notch is gone 25 mm from its centre; mid-station slices alone (elements to
  1 m) would never see it. The hit station is the raycast point's own, not the
  counter's clamped station (5% of an element short at a node).
- **Aim and edge.** The cast follows the generic pattern (from behind the aimed
  point along the swing); an oblique swing that grazes past the remaining surface
  by <1 mm (measured: aimed point standing where wood was cut away) falls back to a
  square cast at that station. On groove-wall faces (normal along the grain, where
  `grain × normal` degenerates and the generic fallback could pick the grain itself
  and cleave) the edge is taken across the swing's drive instead.
- **Hulls.** The struck element's half-hulls are rebuilt per blow from the edited
  solid's cells (per-cell physics hulls, ≤8 per half). Measured: one `Hull::new` over
  all half points panics the hull builder's edge map on a cracked/disconnected half.
- **Save.** `SOLI` (v24) trails each built structure's part solids (spec, element
  list, origin station, birth length, virgin profile). Pre-v24 saves rebuild virgin
  part solids at load from their saved elements run by run (their partial cuts were
  never saved under the counter either; geometry is never fabricated beyond the
  virgin profile the saved sections imply). `Built.woods` stays as a derived cache
  (seven reader sites; W3-14/§1.5 finish it). Chunky-post FEA boundary (ARCH open
  question 1) is untouched.

**Measured and rejected.**

| Experiment | Measurement |
|---|---|
| Counter baseline (step 0, deleted path) | 100 J steel axe, fixed: `chopped` 2.77e-5 m³/blow severed a 50 mm member in 2 blows in both pole and 150×50 board (`notch_volume(25 mm, 50 mm)` = 4.91e-5 m³). |
| Mid-station-only re-slicing (the plan's literal step 3) | First 10 mm notch invisible at every element mid (apex axial extent ±depth·tan θ ≈ ±4 mm); the member would never weaken. Replaced by mid + hit-station sampling above. |
| Strict D1 at a node | Saw kerf on the mid node of a 2 m board: breaking the containing element leaves the far piece element-less; `cut_at` on the neighbour is the sever there. |
| One `Hull::new` over a half's points | Panics (`no entry found for key`, hull_build edges) on a cleaved, disconnected half. Per-cell hulls adopted. |
| Swing-only cast for oblique swings | Grazing miss by 0.86 mm past a 25 mm radius pole, every later blow lost. Radial fallback cast adopted. |
| Any ≥2-component split read as a crosswise sever (review blocker 2) | Turned blade, 100 J, on a board already notched at 0.5 m: the blow removed ~1.2e-4 m³ of along-grain kerf and the old code emitted "cut through", cut the element at the hit station (`cut_at`) and partitioned the part solid by centroid station (the strips' cells sorted by station, not by strip). `crosswise_gap` above replaces it; the member now stands with both strips in one part and one element, and a later blow on a strip's face still bites. |
| Sliced-section perimeter by `k + len − 1` indexing (review blocker 3) | Every term but the closing edge read past the polygon's end (`get` → the vertex itself, distance 0): a virgin 150×50 mm board carried perimeter 0.05 m against the true 0.40 m, a ⌀100 mm round 0.0158 m against its outline's 0.3155 m — the heat-exchange surface of every cut section understated ~3–8×. Modulo edge walk now; both virgin tests assert perimeter. |
| `bury_member` splitting elements without noting the halves (review blocker 1) | A 2 m pole set in its hole: the buried-length splits' appended elements (2, 3) belonged to no part solid, so they could not be struck and the part's chain ran compressed (its notch landed at the wrong station). `note_split_element` in `bury_member`, as `node_at` already did; the chain now runs the pole's 2.0 m. |
| Notch-hull refresh replacing one hull and inserting the rest (review minor 4) | A ⌀50 mm pole at 10 J a blow: body shapes 4 → 16 by the eighth blow (each refresh inserted its half's new hulls over the previous extras, which stayed as phantom collision). Stale hulls of the half are retired first; the same pole now stands at 5 shapes after eight blows. |
| Chip threshold on built members (review minor 9) | A 1 J blow removed 5.1e-5 kg and laid no chips (the borrowed 1e-4 kg threshold): mass left the world. Any removal on a built member now lays its chips; the generic loose-solid path keeps its threshold (future-improvements). |
| Player-swing board staging (review minor 8, attempted, rejected as staging) | `Command::Strike` swings at a loose board: landed 46 times (5.5e-4 m³ removed) while the board crept out of reach, then whiffed; the notch also spreads as the aim follows the creep. Recorded in future-improvements (re-put pattern) rather than fixed here; the player path stands proven on the built-pole Strike test. |

**Validation.** Virgin identity (`building_section` tests): board area/`I`/plastic
moduli/extents vs `Section::rectangle` to 1e-9 relative; round ⌀100 mm area to 1e-9
(area-exact polygon) and second moment to 1e-9 against the exact polygon ratio
`x(2+cos x)/(3 sin x)`, x = 2π/20 (1.00002, not the circle's — the §1.5 identity is
exact for boards and polygon-exact for rounds). Axe: 5 measured 100 J blows sever the
150×50 board (removed 6.4/19.3/32.2/44.4/55.7e-6 m³; chips mass = removed × 800 kg/m³
to 1e-9 kg per blow; raycast notch depth 10→41 mm over blows 1–4), then pieces come
apart with salvage intact (first keeps the item, woods all spruce, solids + chips =
virgin volume to sliver dust). Saw: 2 strokes at 100 J. Utilisation: at 10 kN acting
20 mm toward the struck face, virgin section 0.078 holds, the section after 4 blows
(area 19% left) is 6.03 — fails where its twin holds. Save: notched 40% deep, saved,
loaded — part solid, volume and notch depth identical to 1e-9, severing in 3 further
blows (5 in all). Review fixes (`building_cut_review_tests`): a turned-blade cleave
removes its kerf (~1.2e-4 m³) with no element broken or cut and a later strip blow
still bites; a set post maps every element to its part, its chain runs 2.0 m and a
blow on its top element notches that station's slice; virgin perimeters assert to
1e-9; pole hulls hold at 5 shapes after eight 10 J blows (was 16); a 1 J blow's
5.1e-5 kg still lays its chips to 1e-9 kg. Play benches (6 s, this machine): `fell` 0 trees in-window and
`knap` 1 flake, as the base; `bridge` builds under way (server p50 0.29 ms); worst
ticks under parallel load are not claimed.

**Cost.** Against the branch base the row adds +1,417 production lines against its
−120 estimate, which priced only the counter's deletion: the part-solid birth,
section slicing, hull refresh, v24 save and their syncs on absorb/split/come-apart
are new shared machinery, and the counter was ~70 lines. Deletions: `cut_member`,
`Building.cuts`, two allowlist entries. `cargo xtask loc` total 231,752.

**Limits.** Torsion/plastic-torsion scaling (D2); a part spanning pieces at an
overload break keeps its birth origin station on each piece (offset error bounded by
the severed span; cut severs pre-partition their solids so they are exact); the drawn
member box follows the sliced extent, so the visible notch is the extent change plus
the collision hulls, not the full groove silhouette (Rendering row in
`docs/future-improvements.md`).
**Review limits (measured).** FEA node mass follows the leanest slice over the whole
element: after one 100 J blow on the 1 m board element the FEA mass fell
12.0 → 9.56 kg against 0.005 kg of chips (after four: 2.26 kg against solid-plus-chips
12.0 kg; the solid ledger itself closes to 1e-9 kg per blow in the tests). An
along-grain split's strips share one FEA element (union section), and fragment cells
freed by a cut stay in the part solid. Both rows are in
`docs/future-improvements.md`.

## Addendum: bark in the law, species bast and tallow, hand-tool recipes (2026-12-13, `g3-packs-hand-tools`)

Task: `docs/plans/g3-trees-later.md` §3 `g3-packs-hand-tools` (data only, no
behaviour change; sources `docs/research/g3-hand-lumber.md` L0 and
`g3-shafts-and-gears.md` S0). This addendum records the data decisions the
later sizing tasks (`g3-peel-species`, `g3-saw-angle`, `g3-hand-work`) build on.

**Prior work.** Bark thickness per species was already in the flora tables
(`data/flora/trees.ron` `growth` triple: spruce 8 mm, pine 18 mm, birch 6 mm,
oak 20 mm) but sizing read none of it (fixed 4 mm peel). The research bands:
fresh slipping cambium separation 1–20 J/m² (estimate, hand-lumber §1.1),
greased wood-on-wood μ 0.10–0.18 and journal practice (shafts §1.5), tool
dimensions from craft sources (§1.1–1.5 of both research docs). Bast fibre
strengths follow `spruce_bast`'s existing estimate band (G1.6d).

**Decision.**
- `MatterLaw` gains `bark_thickness` (m) and `bark_separation` (J/m²); the
  four green woods state both plus a row-level `bark_material` id on the
  `Material` row (identity on the row, numbers in the law — a law stays
  `Copy`). Thickness equals the flora row's bark (held equal by test:
  moving the number out of the flora would touch the tree-drawing code,
  outside this task's files, for no gain while the test holds one number
  checked twice). Separation: spruce 4, pine 6, birch 3, oak 12 J/m² —
  estimates inside the slipping band, ordered by how readily each bark
  slips (birch sheets easiest, thick oak bark last). Validator: thickness
  in (0, 50 mm] (below the smallest flora stem radius, birch dbh 140 mm, so
  a unit slip cannot pose as bark), separation in (0, 1000] J/m² (admits
  frozen bark, refuses mis-scaling), pair + bast id stated together.
- New materials `pine_bast` (600 kg/m³), `birch_bast` (620), `oak_bast`
  (700) beside `spruce_bast`, strengths flagged estimates in their sources;
  and `tallow` (rendered beef tallow: 910 kg/m³, melting 40–50 °C, kind
  Ice for want of a fat kind — the kind drives no behaviour). Friction:
  bast self-pairs 0.5; wood-on-tallow-film pairs 0.12 for the four green
  woods and spruce C24; tallow self 0.15. Tallow is a material body to be
  rubbed on (later tasks), never a flag.
- Tool recipes appended in `data/tools.ron` (indices 0–3 unchanged):
  `broad_axe` (edge 28°, 0.21 m), `maul`, `froe` (edge 0.25 m),
  `scaling_wedge`, `glut`, `bark_spud` (blunt face, tip radius 20 mm),
  `drawknife` (22°, 0.25 m), `spokeshave` (28°, 0.055 m), `adze` (35°,
  0.09 m), `frame_saw` (kerf 2.8 mm, pitch 6 mm, blade 0.9 m), `pit_saw`
  (3.2 mm, 7 mm, 1.5 m), `crosscut_saw` (2.5 mm, 4 mm, 1.2 m). Each row's
  carry/gyration is its built item's (rod haft + head block) balance, as
  the bow saw's row already records actuals. `model` names the nearest
  catalogue tool: held tools draw as their made parts (W3-4), so the model
  entry is the validator's datum until art entries exist.

**Measured and rejected.**

| Proposal | Verdict | Measurement / reason |
|---|---|---|
| Bast id as a field of `MatterLaw` | Rejected | A `String` field ends `Copy`; compile failed at two solids test sites outside this task's files (`bonds_tests.rs:264`, `bonds_tests2.rs:40`). The id moved to the `Material` row; laws stay `Copy`. |
| Move bark thickness out of `flora/trees.ron` into the law only | Rejected for now | The flora value also draws end-grain rings (sim tree code, outside scope). Equality is held by `bark_law_matches_the_flora_rows` instead — one number, checked twice. |
| Brace + auger/spoon bits and calipers as recipes now | Deferred, then shipped for the bits in fix round 1 (below) | `Recipe` then had no auger field; the fix round adds it. Calipers still need a hinged two-leg assembly (`g3-shaft-measure`). Rows would lie about their working ends. |
| New tool models (`.glb`) for the new rows | Rejected | Art authoring is outside this data task; W3-4 draws held tools as parts. Placeholder model names recorded in `tools.ron`. |

**Evidence.** `cargo test -p creeer_materials --release`: 28 passed,
including the five new bark/tallow tests (flora equality, range refusals,
invented-wood law, hand-work rows, greased pairs) and the material count
26 → 30. `cargo test -p creeer_sim --release tools::`: 4 passed — all 16
recipes build items at exact row mass, carry/gyration inside the harness
bands (3 cm / 5 %, teeth 13 %), and every row's working end (edge angle,
length, tip; teeth kerf/pitch/length; blunt face diameter) matches its row.
`cargo test -p creeer_server --release a_player_takes_a_tool_in_hand_and_is_seen_with_it`:
passed (index 16 refused, 0–15 valid).

**Limits / deferred (proposed for `docs/future-improvements.md` at merge).**
Brace, auger bits (Ø10/16/25) and spoon bit recipes wait on a `Recipe`
auger field; calipers wait on the hinged-assembly item work. Tool model
entries/art for the twelve new rows. Bark separation is the fresh-slipping
value only (no season/frozen factor in data). Bast and tallow strengths
are flagged estimates pending tests. Two-grip tools (drawknife, pit and
crosscut saws) are modelled hafted until hand-work holding lands.

### Fix round 1 (2026-12-13, review VERDICT: FIX FIRST)

The two blockers in `REVIEW.md` (2026-12-13 02:28) are closed; the
deferral above for the bore tools is superseded as follows.

- **Bore tools shipped.** `Recipe` gains `auger: Option<(radius, pitch)>`
  mirroring `teeth` (spawn-time only, `#[serde(default)]`, no save or
  protocol change). `Recipe::item` sets `WorkingEnd::Auger` exactly;
  `problems()` refuses a row stating more than one of edge/teeth/auger
  and non-positive bit values. Rows appended (indices 0–15 untouched,
  catalogue now 21): `brace` (crank modelled hafted, fitted with the
  Ø25 bit: radius 12.5 mm, pitch 4 mm/rev), `auger_10` (5 mm, 3 mm/rev),
  `auger_16` (8 mm, 4), `auger_25` (12.5 mm, 5), `spoon_20` (10 mm, 6 —
  no lead screw, fed by push, so the largest pitch). The harness looks
  each up by name and asserts its spawned `WorkingEnd::Auger` at exactly
  its row radius/pitch, and the blunt arm again requires no edge.
  A brace spawns as a real made item boring at 0.0125 m radius, 4 mm/turn.
- **Bast ids validated at load.** `MaterialTable::parse`/`from_data` run a
  post-parse check over the complete table: every stated `bark_material`
  must name an existing Wood row, else the load is refused naming the
  wood and the bad id (a `pine_bbark` typo no longer reaches peel time).
  The invented-wood test renames the bast row with the wood, so its table
  parses for real (asserts unchanged).
- **Calipers remain deferred, now precisely**: the hinged two-leg item
  (legs + hinge bond holding its setting) belongs to `g3-shaft-measure`,
  which owns the hinge state (`docs/plans/g3-trees-later.md`); recorded in
  `docs/future-improvements.md`. A packs row today would lie about its
  working end.
- **Limits added**: tallow's `Kind::Ice` draws with the ice palette token
  (cream fat vs pale blue, LAWS law 4) until a fat kind/token exists —
  `docs/future-improvements.md` row; the flora-equality test's text scan
  of `trees.ron` fails opaquely on a formatting change — row there too.
  Perf: none (pack/validate path only; worst server tick unchanged).

## Addendum: peel to the species thickness, blunt tangential included (2026-12-13, `g3-peel-species`)

**Context.** `docs/plans/g3-trees-later.md` §`g3-peel-species` (source hand
L1 in `docs/research/g3-hand-lumber.md`). Peel sizing shaved a fixed
`BARK_PEEL_DEPTH` = 4 mm on a grazing wedge only, and the laid strip was
always `spruce_bast` at a clamped length — species-blind in depth and in
matter. The bark law shipped by `g3-packs-hand-tools` (above) already
carries per-species `bark_thickness`/`bark_separation` and each wood row's
`bark_material` bast id; nothing read them at sizing or laying time. A
loose solid struck softly also lost sub-1e-4 kg removals to nowhere
(the W3-10 remainder row in `docs/future-improvements.md`).

**Prior work.** Hand-lumber §1.1 (spud/drawknife geometry and travel,
cambium shear as the separation mechanism, species bark 6–20 mm in the
flora tables) and L1's model; the packs addendum above for the law rows.
The grazing seam itself is ADR-0048's (`|aim · normal| < 0.42` peels on
bark, in every orientation) — kept, not replaced.

**Decision.**
- Sizing: on a `Bark` face under the grazing seam, any profile that
  travels tangentially — wedge edge or blunt face (the spud's form) —
  peels, to depth = the workpiece law's `bark_thickness`. The fixed
  constant is deleted (LAWS 2/12: law read replaces it in the same
  branch). Patch radius keeps the former bound, from the working face's
  width (edge length, or blunt diameter): `(width·1.6)` clamped to
  [0.10, 0.28] m — byte-identical for wedges. A law stating no bark
  thickness never peels here; the contact falls through to the ordinary
  rules (wedge glance/cleave/notch, blunt bruise). A square blunt blow
  (`|aim · normal| ≥ 0.42`) still only bruises. Zero energy peels
  nothing (the standing top gate, extended by test to both laws and
  both peeling profiles).
- Laying (`contact_work.rs`, local to `lay_bark_strip` and its caller's
  bulk branch): the strip is the stem species' bast
  (`Densities::material(wood).bark_material`, density from the pack),
  its length solved from the removed mass at the strip's fixed width
  and `making::BARK` thickness — no clamp, so strip mass equals removed
  mass to float rounding. A wood stating no bast lays the same mass as
  bulk chips of the wood itself. Any positive removal from a loose
  solid now lays its bulk whole (the 1e-4 kg threshold is gone; the
  built-member side already did this under W3-10).

**Measured and rejected.**

| Proposal | Verdict | Measurement / reason |
|---|---|---|
| Energy-metered partial depth (`A = η·E/G_bark`, depth < thickness on weak passes) | Deferred to `g3-hand-work` | Per-stroke hand energies do not exist yet to meter a pass; the brief pins depth = species thickness with the zero-energy gate as the floor. Row in `docs/future-improvements.md`. |
| Grain-parallel travel term on the seam (research L1b) | Rejected for now | The ADR-0048 wedge seam peels across the grain too (`work_tests2` at85) and its tests pin that reading; a blunt-only grain term would fork one seam into two profile branches (LAWS 7). Row in `docs/future-improvements.md`. |
| Clamped strip length [0.25, 1.10] m at spruce density | Deleted | The audit's mass leak: clamped length creates/destroys matter and the species was wrong for every non-spruce stem. Length is now solved, never clamped. |

**Validation.** Sim (`work_tests5`): a tangential spud pass on Ø300 mm
stems cuts depth exactly 8 mm (spruce) / 20 mm (oak) from the law,
removed volumes 2.730e-4 m³ vs 7.491e-4 m³ (ratio 2.74, centred on
20/8 over the same patch — a fixed depth would read 1.0), and a second
blunt pass on the peeled patch only bruises (no deeper). Tangential
blunt peels; square blunt bruises with the solid unchanged;
`zero_energy_peels_nothing` covers both laws, both profiles, and the
no-bark-law fallthrough (seasoned spruce). Server
(`contact_work_peel_tests`): a tangential spud pass on an oak stem lays
one `oak_bast` strip at the removed mass to ≤1e-9 kg; a 1 J tap
removing 7.8e-7 kg now lays its bulk whole (drift ≤1e-9 kg). Existing
peel expectations (`work_tests2`/`work_tests3` grazing wedge) stand
unchanged at the new depth. One W3-4 server proof changed its
expectation from the physics, with the derivation in the test: its
steel blow grazes and peels (base 4 mm layer 3.353e-4 m³; now the
law's 8 mm, 6.724e-4 m³), so its former way-cast "depth" band
measured the grazing projection 1/|aim·normal|, not a bite; it now
measures the normal inset against an uncut reference (7 mm measured,
law band 6–10 mm) from a mirrored stance for both tools (ratio 1.89 =
patch-area geometry, radii 0.144 m vs the 0.10 m floor).

**Cost.** One law read per peel candidate on the same bounded clip;
worst server tick unchanged within run-to-run variance (play benches
in the branch report).

**Limits.** Energy-metered partial peel and the grain-parallel seam
term (table above, rows in `docs/future-improvements.md`). The
zero-`aim` degenerate contact keeps the seam's historical reading
(server contacts always carry a real aim).

## Addendum round 1: bounded strips, energy-metered peel (2026-12-13, review FIX FIRST)

**Context.** Review of the addendum above (items 1–5): uncapped strip
length laid a 10.2 m ribbon from a 0.10 m patch; peel took the full law
thickness at any positive energy (`bark_separation` unread); a
zero-aim blunt contact peeled square; the T1 bands needed an
independent leg; the bast fallback could drop mass.

**Decision.**
- *Energy coupling (sizing).* Peel depth = `bark_thickness ×
  clamp(W_tangential / (bark_separation × π·radius²), 0, 1)`, where
  `W_tangential = E·(1−(aim·normal)²)` is the tangential share of the
  stroke — the complement of the wedge branch's fresh-surface
  `E·cos²θ` bite (same cosine transfer, other component): the normal
  share drives the blade in, the tangential share shears the cambium
  Mode-II at the law's separation energy over the patch the cut will
  take. A law stating no separation keeps the full-depth behaviour
  (validator pairs the two bark fields; stated either way). Depth
  tends to 0 with energy, like every other plan in sizing.
- *Zero aim.* The peel branch requires a real travel direction
  (`aim != ZERO`, as the `into` fallback already tests): directionless
  contacts fall through to the ordinary rules (blunt bruises; wedge
  glances/notches as before — its ordinary paths unchanged).
- *Bounded strips (server).* `work_body`'s peel call site plumbs the
  cut's patch radius into `lay_bark_strips`: strips at bark thickness,
  each ≤ patch diameter (2×radius), laid in a row at successive
  offsets, summing to the removed mass to float rounding. Legacy
  callers without the cut keep the old signature bounded by the sizing
  clamp's floor patch (0.10 m ⇒ ≤0.20 m strips).
- *Never-drop fallback.* With no bast row or no density data the peel
  lays its mass as bulk chips of the wood itself at the workpiece
  density (`lay_bulk`'s contract: mass verbatim, density only packs
  volume) — the mass lays in every case `lay_bulk` would lay it.

**Prior work.** Round-0 addendum above (law thickness, species strip);
hand-lumber §1.1 (cambium shear 1–20 J/m² slipping band);
ADR-0048's cosine-squared useful-energy transfer.

**Measured and rejected.**

| Proposal | Verdict | Measurement / reason |
|---|---|---|
| Full depth at any E > 0 (round 0) | Rejected (this round) | A 0.01 J pat removed the full 20 mm oak layer (7.49e-4 m³ at 50 J equally at 0.01 J on the red run). Metered: same pat now plans 0.065 mm (0.01·(1−cos²θ)/(12·π·0.28²) of 20 mm). |
| One strip, length solved (round 0) | Rejected (this round) | Oak pass laid one 10.19 m block from a 0.10 m patch. Bounded: 51 strips ≤0.20 m, Σmass drift ≤1e-9 kg (server test). |
| Zero-aim reading of the seam (round 0) | Rejected (this round) | Directionless blunt peeled full depth on the red run; now bruises, solid unchanged. |

**Validation.** Sim (`work_tests6`): pat pin exact from the formula
(0.065 mm at r = 0.28 m, <1 mm), strong pass still exactly 20.00 mm,
walked 0.05 J pats strip a band (max inset 2.6 mm, never past the law
layer); directionless blunt removes nothing. Control (item 4):
fixed patch/stance/energy, invented thicknesses 5 mm vs 12.5 mm ⇒
insets 5.2 mm vs 12.9 mm, ratio 2.48 ≈ 2.5 — depth follows
`bark_thickness`, independent of the T1 patch geometry. Server:
bounded strips (every strip ≤0.20 m, Σ drift ≤1e-9 kg), ghost-wood
fallback lays 0.25 kg whole. All pre-existing peel blows pay full
price at their energies (95–242 J vs ≤0.6 J separation cost over
their patches), so no existing expectation moved.

**Cost.** Contact-time only: one multiply/divide per peel candidate;
no new per-tick work. Play-bench in the branch report.

**Limits.** The grain-parallel seam term remains deferred
(`docs/future-improvements.md`); the energy-metered row is removed
there (shipped here). Sustained per-stroke hand energies
(`g3-hand-work`) will feed this same gate with metered travel.
## Addendum: a fall severs the played solid; the crown is born solid (2026-12-11, W3-7)

**Context.** ARCHITECTURE §1.4/§5 row W3-7 and the user's 2026-12-11 playtest
(`docs/audits/play-2026-12-11/tree-looks.md` S3, `branches.md`): at the fall the notched
standing solid was deleted and replaced by analytic spans (clean straight cuts on stump
and butt, a synthetic 45° ramp hull, an empty replicated solid), and a felled crown's
branches were untouched by blows except as a stem-height volume counter that respawned
whole branches as straight synthetic rods. Prior work: ARCHITECTURE §1.1–1.4 (one matter,
bonds), plan `docs/plans/W3-7-crowned-solid.md`, ADR-0047 (plastic block decides the fall),
ADR-0059 (cohesive bonds), Leonardo/Eloy node area sharing in the skeleton generator.

**Decision.** `fell` severs the standing solid itself at the failing section: a 2 µm plane
slab through the hinge line, inclined at the notch opening (`chop::OPENING`) toward the
fall, splits its cells; the lower component stays as the stump solid (sent in
`TreeCut.solid`, drawn with its sever face showing), the upper becomes the butt. The stem
above the promoted top is born from the skeleton (`Tree::stem_solid`, rings ≤0.6 m on the
drawn centreline at surface radii — measured 0.97–1.07× the analytic `stem_exact` integral
across the shipped species, so the played solid, not the integral, is now the mass basis).
Every kept branch is born its own solid from its drawn skeleton tube
(`Tree::branch_solid`): rings in a branch-local frame, arc and taper ratios exact, radii
scaled by one factor so volume·ρ equals the allocated wood (measured tube/allocation
0.33–2.49 across species and sizes, factor 0.63–1.72 — the archetype radii and the
allometric allocation disagree in the data; mass is the measured quantity, radius the
visual one). Branches join the stem by server node bonds (rigid ball joints): branch
foliage rides the bond as body mass and is laid as `Bulk` when the bond severs (split by
wood mass when severed mid-branch); `commit_solid` remaps bonds across recentring and
splits. Bonds sever by load when junction stress σ = |F|/A + |M|/W at the base holds above
the law's bending strength along the branch grain (`f_m_par`) for 30 ticks. Branches of one
bonded crown pass through each other (the joint `collide: false` rule over the crown),
restored on severance. Chips lay per blow from removed volume; the summary-chip lay at the
fall is deleted (`trees::Cut` remains only for save migration, W3-8). Deleted with it:
`try_limb_or_buck_crowned`, `bucks`/`limbing` counters, `part_body`, `notched_hull`/
`part_hull`, `Kind::Tree`/`TreePart` (protocol 46; felled stems and branches replicate and
draw as `Kind::Solid`), and the client rod draws of stump and felled stem. Save v24 adds
trailing node-bond records in `TREE`; legacy parts migrate to born solids at load in
`persist` (hinge pivot approximated at the span centreline; in-progress crown counters had
no geometry and are dropped — documented loss). The powered saw keeps its
`ensure_solid` caller for loose pieces and its bonded-stem refusal (W3-5/W3-6 have not
landed; W3-6 will saw bonded stems by contact energy).

**Measured and rejected.**

| Experiment | Measured | Verdict |
|---|---|---|
| Sever by rebuilding from the `Cut` summary (the old `contact_standing` removal + fallback) | Ledger +2.42 kg on a 615 kg tree: replayed wedges differ from played wedge+chip-out grooves | Rejected: sever the played solid itself (removed the pre-`fell` removal line) |
| Bond break force = πr²·Hankinson tension at the branch angle (plan step 2) | 151 of 155 bonds tore on landing (2–4 left after rest) | Rejected: a junction is a cantilever failing in bending, not an axial glue line across the stem angle |
| Instant bending-stress severance (σ vs `f_m_par`) | Same landing stripped ~98% of bonds on the impact spike | Rejected: fibres tear under sustained overload; severance now needs 30 ticks above stress |
| Stump statics topped at the sever plane's centreline height | Stem held at 5° from upright by the flat cylinder poking through the inclined butt | Rejected: statics top at the plane minimum (the hinge line, `cut.z`) → falls to 90° |
| Tip-only radius solve for branch mass (plan step 1 variant) | Required volume below the tube's fixed part for birch (tube/allocation 2.0–2.5): no non-negative tip radius reaches it | Rejected: uniform radius solve (taper ratios preserved) |
| Rigid ball locks policed only by their position stops (TGS `Ball` cone/twist limits as shipped) | Crown twigs reported 40–70 rad/s spin with frozen orientation (turn 0.001 rad/tick): at zero angle the limit axis degenerates and the velocity constraint vanishes, while split-impulse position projection unwound the pose each substep; the turn machinery then substepped and redid the whole crown group every tick (rest bench p50 116 ms, never asleep in 20 s) | Fixed in physics: a zero cone / point twist now constrains relative angular velocity on the locked axes directly (`pivot_ang_axis`, as hinges do). Rest bench after: p50 0.70 ms, fully asleep by tick 120 (base g3 on the same bench: p50 13.21 ms, worst 77.81 ms, never asleep) |

**Validation.** `cargo xtask fast` green. New acceptance tests (all player-action through
`Command::Strike`/`StrikeTree`): `a_tree_that_goes_over_keeps_its_notch_on_stump_and_butt`
(stump solid sent, notch CutWood faces on both sides, sever faces share vertices, ledger
to 1e-9), `a_blow_on_a_down_branch_cuts_the_branch_where_it_lands` (sever at the aimed
station, stub stays bonded, ledger to 1e-9), `a_branch_bond_holds_under_load_and_severs_
above_its_strength`, `a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass`
(bond count drops, stem parts in two, ledger to 1e-9), sim `born_branch_solids_carry_
allocated_wood_and_drawn_taper` / `born_stem_solid_rings_...`, save v24 bond roundtrip +
v11 fixture. `--play-bench fell --seconds 6` before/after (same machine): server worst tick
13.59 ms → 7.63 ms (no tree goes over inside the 6 s window on either side, so this does
not measure the crown's cost; the lumberjack scene in the suite passes). Production lines
+334 (tests +762): the plan estimated −300 assuming W3-2's bond infrastructure existed
server-side; it did not — the registry, commit remap, load severance, save records and
legacy migration built here are the shared path the deleted silo never needed, which is
why the branch grows despite deleting the crowned handler, the hull fakes and the client
rod draws.

**Limits.** Order-3 forks are not born solids (their foliage goes with them; the primary
branches' clusters hang on the born piths). The stump's fixed collision tops out flat at
the sever plane minimum, so its drawn front edge stands above collision by the ramp rise.
Crown air drag and branch flex remain absent (rigid branches spike joint stress on
landing, hence the sustained-overload severance rule). Foliage (added on review):
a branch solid carries its tree's seed (protocol 47, save v24 records after the bonds);
the client hangs clusters at 55%/80% of the branch pith arc, posed with the body, in
`Material::tree(standing_tone(seed), 1, variation)` — the same material law now also
fixed the notched standing crown, which instance through the same `foliage_material`.

**Continuation (2026-12-12, merged g3: fix-aim protocol, fix-looks, fix-carry, fix-stake,
fix-aim-perf).** Protocol is 48 on this branch (their 46 + W3-7's 46/47; lead renumbers).
Conflicts resolved keeping both: decoded-bounds aim culling (`Kind::Solid` reach 0.0 until
decoded; `Kind::Tree` arm dropped with the kind), mesh-id reuse in `solid_view` (the felled
stump keeps `open_top = false`), `foliage_material(seed, variation)` as the one signature,
and this branch's `axehand`/`strike_until` test helpers re-pointed at g3's aimed
`strike_tree_command`. Two game fixes fell out of finishing the piece-by-piece test:
(1) `reached`'s pose history kept only bodies whose *origin* was within 8 m of a player,
so the far end of a long stem was unaimable at arm's length ("not near a player when
seen" at 0.9 m from the hands) — keeping now measures a shape's surface
(`KEPT + bounding_radius`, history scope measured 0.01–0.03 ms/tick after). (2) TGS
velocity/position sweeps ran their full budget (64 velocity iterations × 4 substeps for
a 156-body group) regardless of convergence; both now stop when a sweep's largest
correction falls under 1e-5 (m/s, rad/s) / 1e-7 (m, rad). Measured on the crown-rest
bench (`--features creeer_physics/profile`, profiling on): pass mean 27.6 → 24.2 ms/tick,
p50 35.5 → 27.0 ms — modest, because Gauss-Seidel on the locked assembly rarely reaches
1e-5 inside the budget, so the early-out seldom fires. Rejected: lowering the iteration
cap for large groups (buys speed by loosening chain convergence — trades accuracy for
speed, LAWS 11).

**Measured and rejected (continuation).**

| Experiment | Measured | Verdict |
|---|---|---|
| Crown-rest bench after the g3 merge (aimed notch blows, stem starting below ground) | p50 25–27 ms, worst 1028–1526 ms (landing tick 315: pass 1177 ms, face searches 1160, turn redo), crown never asleep in 20 s: the assembly creeps (0.37 m/s uniform) and rolls on the slope instead of sprawling chocked as on the pre-merge fall | Not a solver-iteration defect: the group is awake because it genuinely moves (see piece-by-piece below). 5 ms budget not reached; remaining cost is the awake 156-body TGS group (pass 24 ms mean) + detect (8.5 ms) |
| Piece-by-piece test staged once per target (fixed side, 1.0 m stand-off from the aimed surface point; hand distance + refusal printed per blow) | Branch phase exact (ledger constant to 1e-6 over its blows, parted in 2–5 blows). Stem phase: 1–2 blows land, then the struck assembly rolls away (stem origin 33–52 m over the following ~600 ticks, ada stationary to 1e-13, hands 0.9 → 52 m); `wait_for_rest` never calms in 3000–6000 ticks on this slope. Flat-corridor pick (≤1.5 m rise along the fall line) rolls the same | Test red, reported not weakened: a player walks after a rolling crown, but once-per-target staging cannot sever it. Root physics question (why a bonded crown rolls instead of chocking on its branches) is open — see future-improvements |
| Pre-merge chase staging (previous agent's WIP loop, re-staging toward the stem whenever out of reach) | Stem severed, but ledger 721.546 → 721.033 kg (−0.512 kg, cause not isolated; per-blow ledger prints in later runs showed exact conservation through the branch phase and the first stem blows) | Superseded by the once-per-target staging above; loss left as an open measurement for whoever re-stages this test |

**Validation (continuation).** `cargo xtask fast`: file-length, fmt and clippy green;
release tests green except `a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass`
(235 passed, 1 failed in creeer_server). Post-merge test fixes, none loosening an
assertion: the notch test recovers the butt's recentring shift from the stump/butt piths
(the standing solid now starts below ground, so its first pith point is not at z = 0);
the bond test asserts the severance ledger over *all* bonds severed in the window (the
200× load tears a neighbour too; laid == severed bonds' foliage to 1e-9 measured); the
lumberjack scene aims bucking blows from the player's eye scanning the nearest pith
points (the old from-above aim lands 4.9 m from the hands and is rightly refused;
7 blows on trunks now). Made-axe felled-stem test: 128.1 s (baseline ~104 s; the tick
cost is the same awake rolling crown as the bench).

## Addendum: compound one-body crowns, bond loads from rigid motion, hinge by load (2026-12-13, W3-7 continuation)

**Context.** The review of the joint-based crown (156 rigid bodies + Ball locks per
tree) measured p50 24.8 ms, worst 98 ms, 0/156 asleep against the 5 ms budget, and
the plan's perf gate (§5/§6) prescribed the compound one-body fallback if blown. It
was blown; the fallback is now taken. Prior work: the plan
(`docs/plans/W3-7-crowned-solid.md` §5 step 2, §6), ADR-0059 (external bonds),
ADR-0047 (plastic block), and the lead's compound design (one rigid body per bonded
component; bonds stay stored truth; load from rigid motion + contacts; sever by
split; hinge wood measured at the sever).

**Decision.** A felled tree's bonded pieces (stem solid + branch solids) are ONE
rigid body: the stem piece is the root (its solid id is the entity id), branch
pieces sit in its frame (`Solids.piece_pose`), mass/centre/inertia summed exactly
from the solids (+ bonded foliage as point masses), hulls = every piece's cells
merged per piece (stem 8, branches 2). No Ball joints, no sibling pass-through —
pieces of one body never collide. Bonds stay in the `Solids` registry; each tick a
bond's load is its branch's free-body force `m·(a−g) − F_contacts` (a from the body's
Δv/Δω at the branch centre, angular terms included; contacts from
`World::supports` attributed by cached AABB/nearest-cell), moment about the base
vs `f_m_par` section — over for 30 ticks severs: the compound splits under the same
rigid motion (momentum exact for wood; severed foliage is laid loose as before).
A severance cache (mass/centre/AABBs/support flags, fingerprinted by piece
revisions, refreshed on ~20° body turn) makes the tick arithmetic-only. The stump
hinge tears by load: its strength is the standing solid's horizontal section
through the pivot measured before the sever (area A, modulus W about the hinge
axis through the pivot, `f_m_par`); per tick `|M|/W + |F|/A` with M the overturning
moment about the hinge line and F the joint reaction — past break stress the joint
is removed (the 45° rule remains as an upper bound). Save v25 adds piece poses,
hinge pivots and strengths, stem tags. Wire protocol 49: `Kind::Solid` carries
non-root pieces (spec + local pose); compounds are never client-predicted.

**Measured and rejected.**

| Experiment | Measured | Verdict |
|---|---|---|
| Joint crown (previous agent, reviewer numbers) | p50 24.8 ms, worst 98 ms, 0/156 asleep | Rejected (plan gate): compound one-body taken |
| Severance tick re-measuring solids (clone + mass_properties + cell scans per bond) | "trees" scope 212.8 ms/tick on a resting crown | Rejected: per-compound cache (0.18–0.21 ms/tick after) |
| 8 hulls per branch piece (~1000 hulls/crown) | detect mean 72.6 ms/tick awake | Rejected: 2 hulls/branch + AABB midphase in detect (0.47 ms/tick mean) |
| Hinge held by angle rule alone (45°) | Tree hangs at notch closure (~31°), creeping 0.011 m/s forever, never sleeps | Rejected: hinge tears by load (stress crosses 41 MPa at 9.7° on the scripted notch, tree lies at 92°) |
| Hinge section from butt/stump face overlap after the sever | Strip is in neither solid post-sever (joint stands for it); overlap measured the full diagonal section (A 0.071 m², never tears) | Rejected: measure the standing solid's section through the pivot before severing (A 0.0052 m², W 1.96e-4 m³ on the scripted notch) |
| TGS rigid-lock velocity fix (previous agent) | Generic two-body rigid-lock test passes with and without it; its only production user was the crown Ball joints (now deleted) | Reverted per brief; test kept as lock-semantics spec. Physics suite green (241) without it |
| Bark strip at nominal density with clamped length | Ledger drift +0.002 kg over piece-by-piece (grams created per peel) | Rejected: strip density sized so its mass is exactly the peeled mass |

**Validation.** Crown bench (`crown_rest_measure`, release): before (joint crown,
this branch): p50 35.9 ms, p99 61.0, worst 115.9, 0/156 asleep. After cache+hulls
(hinge still angle-held): p50 1.16 ms, worst 3.30 ms (hanging creep, never asleep).
After hinge-by-load: p50 3.5 ms, worst 339 ms — the bench crown now lands hard,
sheds branches in a landing cascade (24 bodies churning, never asleep in 1200
ticks): open, see Limits. Piece-by-piece test green with ledger exact to 1e-9
(721.545540 kg throughout; the earlier −0.512 kg loss was the bark clamp, now
exact). Branch-blow, bond-strength (airborne centre load, calibrated from the
bond's section), notch (lies 92–99°), hinge monotonicity (thick tears later and
further than thin), cache equality/invalidation, save migration (Part.cut honoured,
hinge pivots survive, loaded crown one body) all green. Made-axe felled-stem:
106 s release (baseline ~104 s). `cargo xtask fast`: file-length, banned-words
(allowlist 85→67), deps, fmt, clippy green; release tests green except
`the_lumberjacks_fell_their_trees_and_buck_them` (241 passed, 1 failed).

**Limits.** (1) Bench crown landing cascade: with the hinge tearing at ~10° the
crown drops unguided instead of pivoting to closure; landing bonds sever
progressively (rigid pile loads concentrate through propped branches; no flex),
pieces roll on the bench slope, and the crown does not sleep within the bench
window. Worst tick 339 ms is the churning pile, not the resting compound
(resting compound: p50 ~1.1 ms, detect 0.47 ms/tick, trees 0.18 ms/tick).

## Final wrap-up addendum (2026-12-14): measured bench and gate at `701fc825`

This addendum supersedes Limits (1) and (2) above and the failing-test note in
Validation for the code at `701fc825` (Neon's blocker commits `3f5258db`,
`49d56746`, `78755b08`, `803c89e1`, `6a54530d`, `6e2b47b0`, `701fc825`).
It changes no physics; it records the re-run numbers. Save format on this
branch is v25 and wire protocol is 49 (the lead renumbers both at merge
against `g3`).

**Crown bench** (`crown_rest_measure`, release, `--features
creeer_physics/profile`, 1200 ticks; log `target/agent-tmp/crown-bench.log`):

| Measure | Final (this run) | Earlier on this branch |
|---|---|---|
| p50 tick | 0.34 ms | 3.5 ms (hinge-by-load, cascade) |
| p99 tick | 1.72 ms | 61.0 ms (joint crown) |
| Worst tick | 2.30 ms (tick 332, 168 contacts, 2 awake) | 339 ms (landing cascade) |
| Worst tick after landing | 2.30 ms (tick 332) — within the 5 ms budget | — |
| Mean detect / pass (1200 ticks) | 0.218 / 0.048 ms per tick | detect 72.6 ms awake (8 hulls/branch) |
| Bodies in bench world / bonds | 3 bodies, 155/155 bonds intact | cascade shed ~24 bodies |
| Hinge section at sever | A = 0.005300 m², W_c = 1.519110e-5 m³, eccentricity 0.0169 m (`HINGE_INIT`) | A 0.071 m² full-diagonal measure (never tore) |
| Hinge tear | tick 215, angle 30.65°, total support force printed by the bench 249421 N (`HINGE_TORN`) | tore ~10° unguided (contact-relief cancellation) |
| First touch / landed flat | tick 305 at 75.4° (v 3.743 m/s); tick 332 at 99.4° (v 2.623 m/s, ω 0.864 rad/s, support 74378 N) | tree hung at notch closure ~31° when angle-held |
| Asleep | tick 481 (8.02 s from bench start), i.e. 2.48 s after the bench's landed-flat tick (332) | never asleep in 1200 ticks |

Honest note on sleep: on this run the crown is asleep 2.48 s after the
bench's landed-flat definition (angle ≥ 95°, ≥24 contacts), which is above
the ≤2 s post-landing target as defined here, even though the worst tick
(2.30 ms) is well inside the 5 ms budget and no bonds shed. The 2 s target
is therefore not claimed as met on this exact measurement; see
`AGENT_REPORT.md` (open question for the lead/reviewer). The bench prints
total support force at the tear tick; the hinge overload itself uses the
joint reaction force, the notch-closure stop torque, and the eccentric
axial term against `f_t_par`/`f_c_par`/`f_m_par`/`f_v`
(`crates/creeer_server/src/world/solids/hinge.rs`, `hinge_overloaded`).

**Gate.** `cargo xtask fast` at `701fc825` exits 0 (log
`target/agent-tmp/xtask-fast.log`): file-length (≤400 lines), banned words
(67 pre-existing allowlisted), dependency direction, fmt, clippy `-D
warnings`, and release tests all pass, including
`the_lumberjacks_fell_their_trees_and_buck_them`,
`a_thick_hinge_holds_longer_than_a_thin_one`,
`a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass`, and the
made-axe felled-stem test. No code fix was needed for the gate in this
wrap-up.

**Measured and rejected (final wrap-up).**

| Experiment | Measured | Verdict |
|---|---|---|
| Ball-joint crown bodies (156 bodies + Ball locks per tree) | p50 24.8 ms, worst 98 ms (reviewer numbers; 1028–1526 ms worst after the g3 merge), 0/156 asleep | Rejected (plan §5/§6 gate): compound one-body crown taken; see the 2026-12-13 table above |
| Aspect-ratio rolling hack (patch resistance switched on by face aspect, e.g. >6) | Dropped during the `78755b08` development; the shipped physics keeps only the long-standing aspect >20 face-patch term in `tgs/manifold.rs` | Rejected as the crown's rolling answer: replaced by the elastic-bed `roll_lever` derived from the 3-DOF Winkler contacts (`tabor_roll_lever`, `solids/winkler.rs`), fed into TGS. Final bench worst tick 2.30 ms with the crown asleep at tick 481 |
| Pure contact-relief hinge cancellation (overturning moment net of butt-on-stump contact) | Hinge tore at ~10° unguided; the crown dropped and shed branches in a landing cascade, never asleep in 1200 ticks, worst tick 339 ms | Rejected (`803c89e1`): hinge tears by the real joint reaction plus notch-closure stop torque against the measured section. Final bench: tear at 30.65° (tick 215), landed flat 99.4°, 155/155 bonds intact, worst tick 2.30 ms |
| Un-tapered piece hulls at 8 hulls per branch (~1000 hulls/crown) | Detect mean 72.6 ms/tick awake; severance re-measurement 212.8 ms/tick ("trees" scope) | Rejected: tapered frustum piece hulls (`solids/build.rs`) + hull cache + per-compound severance cache. Final bench: detect mean 0.218 ms/tick, "trees" scope 0.084 ms/tick |
| Hinge held by the 45° angle rule alone | Tree hangs at notch closure (~31°), creeping 0.011 m/s forever, never sleeps | Rejected: load rule above; the 45° rule remains only as the legacy fallback for sections saved without data (`hinge.rs:104`) |
(2) Lumberjack drawn-stems: a compound stem's kind (~42 KB of piece specs) goes
into pacer debt; its pose then lags the felled TreeCut by seconds of ticks
(sender sends it every round from tick 1500, receiver inserts it, yet
`poses()` never contains it in 165+ ticks — mechanism unresolved in
playback/sample; snapshots stop for all clients around tick 1626 in the
debug runs). The snapshot never-sent priority fix is in; the remaining lag
is open. (3) Severance contact attribution uses nearest-cell violation —
pile crowding can misattribute relief between neighbours. (4) Friction
forces are not in `supports` (normal component only), so sideways bond loads
are under-read. (5) Branch hulls at 2/piece deviate from drawn bends by the
bend sagitta (stated tolerance; aims judge against the solid itself).
(6) Hinge strength is carried across commits (not re-measured when a blow
carves a falling stem). Recorded in `docs/future-improvements.md`.

## Addendum: cut-member mass conservation & overload-break partitioning (2026-12-21)

Lifts two W3-10 limits recorded in `docs/future-improvements.md`:

- **Governing section vs. true integrated element mass (`W3-10 review minor 5`).**
  `Element::mass_kg: Option<f64>` (cold field, default `None`, so untouched prismatic
  members compute `density * section.area * rest_length` bit-identically as before)
  decouples the leanest notched slice (`Section`, governing stiffness and strength)
  from the member's true mass integrated over its `PartSolid` cells
  (`building_cut_gap::element_masses_from_solid`, using `split_cell` along `+Z` with
  slivers below `MIN_CELL_VOL` kept whole on their surviving side). `insert_node` splits
  `mass_kg` by `t` / `1 - t` and `split_member` halves it. `persist.rs` restores
  `mass_kg` from saved `PartSolid`s via `Structure::restore_member_mass` without
  modifying the already-saved node `mass`/`inertia` arrays (zero save format churn;
  golden save fixtures untouched).
  Measured on the 2 m, 150×50 mm spruce board (`12.0 kg`, 100 J steel axe):
  blows 1–4 drop governing section area `81.3% → 60.7% → 40.2% → 19.9%` of virgin
  while `structure.total_mass() + laid_chips_kg = 12.000000 kg` (`err = 0.000e0` on
  blows 1–4 and post-load severing blow 5; before: FEA mass dropped `12.0 → 9.56 kg`
  after blow 1 and `12.0 → 2.26 kg` after blow 4).
- **Clean `PartSolid` partition on structural overload breaks (`apart.rs`).**
  Before `World::fall_apart()`, `come_apart` snapshots `part_chain_all` (walking
  `Structure::member_ends` so broken elements retain their rest-length span) only for
  bodies with `elements_broken() > 0` and a `PartSolid`. Parts spanning ≥2 pieces are
  partitioned geometrically at the midpoint plane between consecutive piece spans via
  `split_cell` (`partition_solid_at_plane`), conserving mass exactly and setting each
  piece's `origin_z` to `old_origin_z + span.s_lo`. `split_for_piece` is deleted (one
  path). Measured on a 3 m, 4-element spruce board (`18.0 kg`, element 2 severed):
  `left = 11.250000 kg (origin_z = 0.000)`, `right = 6.750000 kg (origin_z = 2.250)`,
  mass error `1.066e-14 kg`; both halves notch cleanly at their real mid-stations.

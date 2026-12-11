# Bug hunt — render-core (`crates/creeer_render`)

Scope: surfaces, shaders, meshes, LOD, instancing, lights, GPU resource lifetimes in
`creeer_render`, plus its callers in `creeer_client`. Read-only hunt (no builds run).
Excluded per brief: code wave 3 deletes (`ARCHITECTURE.md` §5 — notably the render/client
tree generators in `tree_skeleton.rs` / `tree_mesh.rs`, being replaced by W3-11), and
issues already recorded in `docs/audits/review-7571bdc-a5c339e.md` (H9 mesh-arena leak /
whole-buffer re-upload, H10 foliage-atlas mip uploads, coverage rescale, seed collapse,
farthest-cascade foliage skip, caster sunward clamp, shadow-quality default; L5 WGSL
derivatives after `discard`), `LAWS.md` known breaches (Law 4 tree colour pop, poles
sliding), and `docs/future-improvements.md` Rendering deferrals (tree impostors, LOD-0
budgets, finer box level below ~0.2 m, plain surfaces without ageing).

## Findings

### 1. Coarse-grained rock patterns are misclassified as tree-bark cutout, so most such blocks cast no shadow — wrong physics, confidence high

- Where: `crates/creeer_render/src/mesh.rs:210-224` (`MeshArena::push_range` sets
  `cutout` from `detail` bits 8–15 via `Grain::is_tree_cutout`), called for every
  registered mesh; `crates/creeer_render/src/parts.rs:76` (`CRYSTALS = 10`);
  `crates/creeer_render/src/vertex.rs:75-77` (`TreeBark = 10` is a tree cutout);
  routed at `crates/creeer_render/src/renderer/mesh_pass.rs:263-265` (shadow partition);
  discarded at `crates/creeer_render/src/shaders/foliage_cutout.wgsl:38-43`
  (`shadow_lod_discard`); drawn un-bevelled at
  `crates/creeer_render/src/shaders/shadow.wgsl:40`.
- Failure scenario: the `detail` byte is dual-purpose — a *pattern* id on plain
  (`NO_TOKEN`) vertices (`vertex.rs:137-142`, `parts::patterned_box/patterned_sphere`)
  and a *grain* id on part/model vertices. `PATTERN_CRYSTALS` is 10
  (`shaders/surface.wgsl:32`), the same value as `Grain::TreeBark`, and `push_range`
  cannot tell the two apart, so every coarse-grained rock's dressed block
  (`parts::patterned_box(CRYSTALS)`, `crates/creeer_client/src/part_meshes.rs:169-174`)
  and lump (`patterned_sphere(CRYSTALS)`, `:165-168`) is flagged `cutout`. In the
  shadow passes those draws are partitioned into the cutout list
  (`mesh_pass.rs:263-265`) and shaded by `fs_cutout`, whose only discard for tag 10 is
  `shadow_lod_discard(in.fade)` with `fade = color.g`. For plain instances `color.g`
  is not a fade at all — it is the linear green of the rock's colour
  (`crates/creeer_client/src/part_view.rs:300-301` sets
  `Material::dielectric(rock_colour * tone)`, tone 0.9–1.1 from `tone_seed`). So a
  coarse block casts *no shadow in any cascade* whenever its linear green is < 0.25 or
  in [0.5, 0.75): that is every gabbro block (linear green 0.065–0.098 over the tone
  range, `data/geology/rocks.ron:35`), peridotite (:37), porphyry copper ore (:54),
  about half of marble (:51; linear 0.60 at tone 0.9, casts only when tone ≳0.99), and a tone-dependent
  subset of schist (:47, casts only when tone ≳1.02), gneiss (:49), anorthosite (:77)
  and rock salt (:64) — identical neighbouring blocks differ only by their per-thing
  tone hash. Granite (0.28–0.44) happens to sit in the casting band. Second-order
  effect in the same misroute: when such a block does cast, `vs_cutout` uses
  `position * scale` with no bevel (`shadow.wgsl:40`), so a dressed box's shadow is
  the sharp unit box, up to a bevel radius (≤2.5 cm) proud of the rendered rounded
  block on every edge.
  Should happen (LAWS 4): the shadow a coarse block casts is the block that is drawn,
  independent of its colour.
- Fix sketch: in `push_range`, only read the byte as a grain for vertices whose token
  is not `NO_TOKEN` (plain vertices carry a pattern there), or renumber
  `PATTERN_CRYSTALS` out of the grain range (≥16, with `surface.wgsl`). The shadow
  partition then never sees plain meshes as cutout, and `vs_cutout`'s missing bevel
  stops mattering for them.
- Test that would catch it: unit test in `mesh.rs` tests —
  `arena_classifies_crystal_pattern_as_plain_not_cutout`: register
  `parts::patterned_box(parts::CRYSTALS)`, assert `!arena.ranges[first].cutout`
  (today it is true). GPU-level companion in the `gpu_smoke` style: a gabbro-coloured
  dressed block on lit ground must darken the ground pixel in its shadow.

### 2. LOD frustum/shadow culling uses only the coarsest level's bounding radius, which some finer levels exceed — minor, confidence medium

- Where: `crates/creeer_render/src/renderer/mesh_gather.rs:112`
  (`bound = ranges[0].bounding_radius * instance.scale.max_element()`), used for the
  camera frustum test (:114) and every cascade test (:137).
- Failure scenario: `ranges[0]` is the coarsest level, but coarsest-first is an error
  ordering, not a size ordering — a finer level samples more directions and can reach
  further from the instance origin than the coarse level's vertices do. Recomputing
  the level builders' vertex bounds: `foliage::tier` at 32 segments reaches 0.6905
  (unit space) against 0.6774 at 6 segments (the registered first level,
  `crates/creeer_render/src/foliage.rs:162-188,244-247`); `parts::sack` reaches 0.6547
  at 16+ segments against 0.6458 at 6 (`parts.rs:95-126`). An instance whose centre is
  outside the frustum by more than the coarse bound but whose finer-level tip is
  inside (a crown tip at the screen edge, a sack corner) is culled whole — a pop of
  up to ~2% of the instance's scale at the exact frustum edge (and, via the same
  `bound`, a shadow caster can drop out of a cascade at its edge). Single-level
  meshes and the box/cylinder/sphere primitives are unaffected (every level's
  vertices lie on the same origin-centred sphere/box), and terrain chunks already
  take the analogous care (`crates/creeer_render/src/terrain.rs:183-189` adds morph
  reach; skinned models add their level errors, `skin.rs:144-149`).
  Should happen: the cull sphere covers every level that might be drawn.
- Fix sketch: compute the bound as the maximum `bounding_radius` over the mesh's
  ranges (in `gather_mesh`, or precomputed on `Levels` at registration).
- Test that would catch it: `lod_cull_bound_covers_every_level` — register
  `foliage::tier_levels`, assert the bound used for culling is
  ≥ max over levels of `bounding_radius` (today the first level's 0.6774 < 0.6905);
  a `prepare`-level variant asserts `instances_drawn` counts an instance centred
  just outside the frustum whose 32-segment tier tip crosses it.

### 3. Terrain pattern coordinates ignore the LOD morph displacement, so ground pattern swims against the drawn surface inside the morph band — minor, confidence medium

- Where: `crates/creeer_render/src/shaders/terrain.wgsl:64-70` — `world` includes
  `v.normal.xyz * (v.morph * m)`, but `out.local = v.position + i.pattern.xyz` does
  not, and `local` is the only input to `ground_at`/`canopy_over` (:90-91).
- Failure scenario: the pattern is documented as fixed to the ground in body-fixed
  coordinates (`terrain.rs:136-149`, `pattern_offset`; the CPU mirror
  `ground_pattern.rs:53-61` takes body-fixed points). A vertex blended towards the
  coarser level is drawn at its morphed body-fixed point but sampled at its fine
  point, so every pattern feature (layer patches, mottling, fine relief height via
  `ground_at`) is offset by the morph vector (along the normal, up to the fine–coarse
  surface distance) for the whole 4.25–5× chunk-size band
  (`globals.wgsl:111-118`), and fully offset beyond it. Decoratives placed from the
  CPU pattern at the fine surface point (`ground_pattern::layer_mask`) can then sit
  on a differently-patterned patch of drawn ground. Impact is bounded by the morph
  distance at band distances (sub-pixel for fine chunks, larger but also
  sub-footprint for coarse ones), hence minor.
  Should happen: `local` is where the drawn point lies in body-fixed space, morphed
  position included.
- Fix sketch: `out.local = v.position + v.normal.xyz * (v.morph * m) + i.pattern.xyz`
  in `vs_main` (the displacement is already computed for `world`).
- Test that would catch it: `terrain_pattern_follows_morph` in the `gpu_terrain`
  style — one chunk with a nonzero `morph`, camera placed so `m = 1` at a vertex;
  assert the drawn colour at that vertex equals `ground_at` evaluated at the morphed
  body-fixed point, not at the fine point (choose a pattern phase where the two
  differ by more than the pixel tolerance).

### 4. Shadow light basis flips discontinuously when the sun passes |y| = 0.99 (near zenith) — minor, confidence medium

- Where: `crates/creeer_render/src/shadow.rs:77-90` (`LightBasis::new` switches its
  reference axis from Y to X at `|to_sun.y| >= 0.99`); consumed by
  `compute_cascades` (:141-147, texel-grid snapping in basis coordinates) and
  `Cascade::may_cast_into` (:187-196).
- Failure scenario: as the sun's elevation crosses asin(0.99) ≈ 81.9° — every
  tropical noon near the zenith, and whenever the sandbox sun-elevation slider is
  dragged through it — `right` jumps discontinuously (e.g. from
  `(s_z, 0, −s_x)/|·|` to `(0, −s_z, s_y)/|·|`; for a sun in the XZ plane this is a
  sign flip of both in-plane axes, a 180° rotation of the shadow map). The ortho
  geometry is unchanged, but the snapped texel grid (`snap(u)`, `snap(v)` at
  :143-146), the receiver-slope frame in `lighting.wgsl`, and the caster cube tests
  all restart on the rotated frame, so shadow edges step by up to a texel for one
  frame and the caster set flickers at cascade borders. Continuity is the stated
  purpose of the world-fixed snapping (:8-11); the basis switch defeats it at the
  zenith.
  Should happen: the basis varies continuously with `to_sun` (any fixed reference has
  its own singularity; it must not sit on a travelled path).
- Fix sketch: carry the previous frame's `right` into `LightBasis::new` and
  re-orthogonalise it against the new `to_sun` (parallel transport), falling back to
  the current reference choice only when the previous axis is near-parallel to the
  sun.
- Test that would catch it: `light_basis_is_continuous_through_the_zenith` in
  `shadow.rs` tests — sweep `to_sun` in small steps through elevation 81.9° and
  assert `right · right_prev > 0.9` at every step (today the dot product is ≈0 or
  ≈−1 across the switch, depending on azimuth).

## Checked and found sound (no findings)

- GPU lifetimes: buffer/texture replacement on resize, palette swap, shadow-quality
  change and buffer growth (`renderer/mod.rs:235-290`, `palette.rs:231-241`,
  `shadow_pass.rs:273-281`, `grown.rs:31-42`, `mesh_pass.rs:169-196,277-281`) relies
  on wgpu keeping in-flight submissions' resources alive; bind groups are re-read
  from the owning pass each frame, and the skin bind group is invalidated on every
  grow path that affects it (`skin_pass.rs:195-202,303-314,317-323`). No use of a
  dropped/replaced resource was found in the encode order
  (`renderer/encode.rs:182-346`).
- Determinism: the one `HashMap` in the crate (`terrain_pass.rs:68`) is only ever
  looked up by the caller-supplied id order (`prepare` iterates `Frame::terrain`),
  never iterated for drawing; no `f32` sim state, no time-ordered iteration in frame
  preparation.
- `MeshId` carries no arena identity and `Scene::add` trusts it
  (`scene.rs:218-224`), but every id in the client is minted by the one arena of the
  renderer that draws it (part/solid/mech/model registration all take that renderer's
  arena; shots and benches build fresh registries per renderer) — the foreign-id case
  is unreachable in shipped paths. The same tracing clears `PreviewPass`'s
  bevel/LOD shortcuts: nothing calls `Scene::add_preview`, so the preview pass is
  dead code, not a player-visible mismatch.
- Skinning: bone indices and weight sums are validated at model load
  (`creeer_art::model` rejects bone indices ≥ the skin's joints and
  `model_check::weights` requires sums of one), so the shader's divide by the blend
  length (`shaders/skin.wgsl:74-76`) cannot hit an all-zero blend from shipped
  models; >64-character slot sharing is the documented behaviour
  (`skin_pass.rs:17-18,257`).
- Negative/zero instance scales, degenerate camera FOV/near, and out-of-range
  palette/token indices are all guarded or clamped by their callers (settings clamp
  FOV to 50–110°, scales are built from positive dimensions, palette indices are
  resolved and range-checked in `creeer_art::palette::build`).
- CPU/GPU mirrors that were compared line by line and agree: globals/AO/token
  struct layouts (`encode.rs:12-40` vs `globals.wgsl`, `ao_pass.rs:80-100` vs
  `ao_common.wgsl`, `palette.rs:10-26` vs `surface.wgsl:8-20`), `part_bevel_radius`
  vs `placed`, Castano taps (`shadow_filter.rs` vs `lighting.wgsl`), ground-pattern
  noise (`ground_pattern.rs` vs `ground.wgsl`, crest-for-crest at full detail),
  atmosphere CPU vs `atmosphere.wgsl` inscatter/transmittance, heatmap palettes
  (`heatmap.rs` vs `heatmap.wgsl`), and LOD error shares vs drawn geometry
  (`primitives_tests::level_errors_match_the_drawn_geometry`).

## Verification

Each finding was re-traced independently (callers, upstream guards, existing tests)
after the hunt above. No build was run, per the read-only brief; numeric claims were
recomputed from the builders' formulas.

| # | Verdict | Reason (one line, with file:line) |
|---|---|---|
| 1 | CONFIRMED | `push_range` flags pattern-10 plain vertices as tree cutout (`crates/creeer_render/src/mesh.rs:214-215`); the shadow partition sends them to the cutout list (`crates/creeer_render/src/renderer/mesh_pass.rs:263-265`) where `shadow_lod_discard(color.g)` discards whole casters (`crates/creeer_render/src/shaders/shadow.wgsl:54-55`, `foliage_cutout.wgsl:38-43`); plain instances carry rock linear green in `color.g` (`crates/creeer_client/src/part_view.rs:300-301`), e.g. gabbro 0.065–0.098 — always in a discard band, no upstream guard (scene/prepass plain paths are correct; only shadows misroute). |
| 2 | CONFIRMED | Cull bound is `ranges[0]` only (`crates/creeer_render/src/renderer/mesh_gather.rs:112`); recomputed builder bounds exceed it — tier 0.6905 at 32 segments vs 0.6774 at 6 (`crates/creeer_render/src/foliage.rs:162-188`), sack 0.6547 vs 0.6458 (`crates/creeer_render/src/parts.rs:95-126`) — and `levels::level` can select those finer levels (`crates/creeer_render/src/renderer/levels.rs:31-59`); no existing test compares cull bounds across levels. |
| 3 | CONFIRMED | `world` includes the morph displacement but `local` does not (`crates/creeer_render/src/shaders/terrain.wgsl:65` vs `:70`), and `local` is the sole pattern input (`:90-91`); the pattern is defined body-fixed (`crates/creeer_render/src/terrain.rs:136-149`), and the existing geomorph test uses `morph = 0.0` (`crates/creeer_render/tests/gpu_terrain.rs:196`), so the offset is neither guarded nor covered. |
| 4 | CONFIRMED | `LightBasis::new` switches reference axis at `|to_sun.y| >= 0.99` (`crates/creeer_render/src/shadow.rs:81-85`), flipping `right`/`up` discontinuously (dot ≈ 0 or −1 across the switch); reachable via the sun-elevation slider to 90° (`crates/creeer_client/src/app/sandbox_ui.rs:71`) and zenith noon; existing basis test checks orthonormality only (`crates/creeer_render/src/shadow.rs:222-237`). |

Correction to finding 1's marble wording, from the re-trace: marble casts only when
its per-thing tone exceeds ≈0.99, i.e. roughly half of marble instances (tone is
0.9–1.1) cast no shadow and half do — the tone-dependent inconsistency between
identical neighbours is the player-visible symptom; gabbro, peridotite and porphyry
copper ore cast in no case.

CONFIRMED findings ranked by what a player would notice first:

1. **Finding 1** — coarse-grained blocks and lumps (gabbro, peridotite, porphyry,
   much marble/schist/gneiss depending on tone) visibly cast no shadow on sunny
   ground, inconsistently between identical neighbours.
2. **Finding 2** — a foliage/sack tip pops at the exact screen edge when the drawn
   level is a finer one whose bound exceeds the coarsest level's (rare, ≤2% of the
   instance's scale).
3. **Finding 3** — ground layer pattern offset by the morph distance inside the
   LOD morph band, disagreeing with CPU-placed cover (subtle, continuous).
4. **Finding 4** — a one-frame, sub-texel shadow-grid step when the sun crosses
   ≈81.9° elevation near the zenith (rarest and subtlest).

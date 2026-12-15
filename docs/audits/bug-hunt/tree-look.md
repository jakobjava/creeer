# Bug hunt — tree-look (tree skeleton, pith and end-grain rings: `trees/skeleton*.rs` + `stem_profile.rs` + `felled.rs`, client `solid_meshes.rs`/`solid_end_grain.rs`/`tree_canopy.rs`, server `world/trees.rs` + `contact_standing.rs`)

Scope per brief. Not repeated (known/deferred or deleted by wave 3):
the rendered-bow-vs-physics-bow deferral (`docs/future-improvements.md:93`,
still the `load_at` approximation, not re-reported), the felled-crown
whole-mesh slicing deferral (`future-improvements.md:268`), the F9
`Placing.key` foliage-seed reshuffle (already the live item in
`docs/plans/W3-11-one-generator.md:33`), and everything in
`contact_standing_tree`/`try_limb_or_buck_crowned`/trunk statics, which
ARCHITECTURE §5 deletes (W3-7/8/9).

## 1. Every solid-mesh rebuild appends to the GPU arena forever; nothing is ever freed — leak, confidence high

- **Where:** `crates/creeer_client/src/solid_view.rs:151-166` (`build_cached`
  registers three fresh meshes per rebuild via `arena.add`);
  `crates/creeer_render/src/mesh.rs:183-195,210-242` (`MeshArena::add` only
  appends ranges/vertices/indices; the arena has no remove/replace API);
  rebuild trigger `solid_view.rs:74-82,109-116` (any spec-byte change —
  i.e. every blow on a standing tree and every cut on a felled log);
  the arena is the persistent `self.renderer.meshes`
  (`crates/creeer_client/src/app/planet.rs:188-192`).
- **Failure:** fell one tree (~30 blows, each changing the standing-stem
  spec) and buck the log into pieces (~20 more cuts): ~150 dead meshes
  (bark+cut+natural per rebuild) stay in the GPU buffers for the whole
  session, and a long building session accumulates megabytes of unreachable
  vertex/index data plus an ever-growing ranges table — eventually tripping
  the arena's `expect("arena too large")` at `mesh.rs:226`. Should: a
  replaced cache entry frees (or overwrites) its ranges; arena memory tracks
  live solids, not lifetime cut count.
- **Fix sketch:** give `MeshArena` a replace/remove for a `MeshId` (free-list
  ranges, or rebuild the arena segment), or have `SolidView` keep `MeshData`
  and re-upload through a small owned buffer per solid instead of the shared
  append-only arena.
- **Test:** `rebuilding_a_solid_mesh_does_not_grow_the_arena_without_bound` —
  build the same entity's cached mesh, change its spec, build again;
  assert `arena.len()` (ranges) does not increase by the dead meshes (or
  that total registered vertices stay within one mesh of the live set).

## 2. End-grain outer radius collapses toward zero on edited/fragment stems — rings drawn at the wrong radius — minor, confidence high

- **Where:** `crates/creeer_client/src/solid_end_grain.rs:35-57` (derived
  radii for non-recipe stems: per pith point, max perpendicular vertex
  distance within a ±0.3 m along-grain band, else a `0.008` m floor);
  fragments keep the *parent's whole* pith polyline
  (`crates/creeer_sim/src/solid/bonds.rs:165-167` in `components`);
  consumption at `crates/creeer_client/src/solid_meshes.rs:130-148`
  (`heart_r = outer_r − sapwood`, so a floored outer radius crushes the
  heartwood). Pith points sit on trunk-ring heights, metres apart above the
  flare (9 segments over the whole trunk limb, `skeleton_grow.rs:154-160`).
- **Failure:** sever a promoted stem midway between two ring heights
  (≥0.3 m from both pith points — the common case, spacing ≈2.6 m on a
  25 m spruce). For each fragment, the pith point just outside *its* span
  has no cells inside its ±0.3 m band, so its radius floors at 0.008 m;
  `frame.at(sever)` interpolates between that floor and the real radius, so
  the cut face's heart radius comes out at roughly 40–60% of the true value
  (the existing test's sever at z = 3.0 on species 0 lands 65% toward a
  floored point on the lower fragment: outer ≈0.058 m against a true
  ≈0.145 m, and ≈0.09 m on the upper — it passes only because the assert
  is `outer_r > 0.05`). Both sides of the cut draw their rings about the
  right centre at the wrong radius, and the two sides disagree with each
  other. Should: the radius at a height is the
  stem's surface radius there (recipe rings interpolate it exactly — the
  derived path should recover the same, e.g. by clamping the fragment's
  pith polyline to the fragment's along-grain span in `components`, or by
  interpolating radii from the nearest pith points that have real cells
  instead of flooring to 0.008 m).
- **Fix sketch:** in `EndGrainFrame::new`'s derived path, replace
  no-band-points by interpolating/extrapolating from the nearest points
  with `best > 0`; better, subset the pith to the fragment span (plus
  bracketing ends) in `components()` so out-of-span points never arise.
- **Test:** `a_sever_between_ring_heights_keeps_the_true_outer_radius` —
  cut a promoted stem at the midpoint between two ring heights, take both
  fragments, assert each `frame.at(sever).1` equals
  `tree.surface_radius(z)` within 10% (today: ~40–60% low, and the two
  sides differ).

## 3. Felled canopy synthesizes its own forks and foliage instead of drawing the skeleton's — forks and leaves jump at the fall — minor, confidence medium

- **Where:** synthesized forks/foliage in
  `crates/creeer_client/src/tree_canopy.rs:214-255` (fork base at
  `branch_at(tb, 0.48)`, direction `tangent*0.78 ± side*spread + Z*0.25`,
  length `0.56*l`; foliage hung at 0.68 along the branch); the skeleton's
  own forks in `crates/creeer_sim/src/trees/skeleton_crown.rs:176-232`
  (base at bough node 2 or 3, direction from tip tangent with its own
  spread, length 0.38–0.58 × bough) and crown anchors there at
  `:106-119,226-231`, which the standing mesh draws verbatim
  (`crates/creeer_render/src/tree_mesh.rs:155-177` sweeps order-3 branches
  at LOD0; foliage builder consumes `skel.anchors`). `tree_canopy` draws
  order-2 tubes from the skeleton (`:186-199`) but never the order-3
  branches or the order-2 anchors (only leader anchors, `:153-169`).
- **Failure:** fell a forked broadleaf at close range (standing LOD0).
  The skeleton forks the player was looking at vanish and differently
  placed/radiused fork rods appear; each bough's two anchor clusters
  (mid + tip) are replaced by one synthesized cluster at 0.68 along plus
  fork-tip clusters — leaves visibly reshuffle and fork wood pops,
  exactly what the one-skeleton work was meant to end (LAWS 4). Order-3
  skeleton branches follow their parent bough in `Skeleton.branches`
  (pushed immediately after it in `add_crown`/`add_forks`), and crown
  anchors are pushed in the same walk, so the correspondence is available.
- **Fix sketch:** in `branches()`, walk skeleton branches in order: draw
  each kept order-2 branch's following order-3 branches as rods (scaled
  nodes, like the order-2 tubes), and hang foliage at that branch's
  skeleton anchors, dropping anchors whose branch is cut off.
- **Test:** extend `felled_split_crown_keeps_its_leaders`-style coverage:
  `a_felled_crown_draws_the_skeletons_own_forks_and_anchors` — for a whole
  felled tree, assert every in-span order-3 segment has a rod within
  0.08 m of its midpoint and every in-span crown anchor has foliage
  within 0.35 m (today both fail for forked species).

## 4. Felled-part mass centre and inertia ignore the stem's bow — the falling part pivots about the wrong point — wrong physics, confidence medium

- **Where:** `crates/creeer_sim/src/trees/grow.rs:239-280` (`stem` slices
  discs at `(0,0,z)`; `stem_exact`'s centre is `(0, 0, z̄)` by construction)
  and `:284-293` (`branch` bases at `(0,0,node.z)` on the straight chord);
  consumed by `felled.rs:77-84` (`part_mass`), then
  `crates/creeer_server/src/world/felling.rs:361-376` (body inertia and
  node at that centre) and `:74` (`above` for the hinge fallback).
  The drawn/hull stem follows `centreline_at` (`felled.rs:87-106`), whose
  bow is capped at 0.65 m (`skeleton_grow.rs:44`) plus a gnarl wiggle.
- **Failure:** fell a high-curve oak (trunk_curve 0.03): the part's COM
  used for its hinge joint, fall dynamics and inertia sits on the straight
  axis, up to a few decimetres from the bowed stem's true mass centre
  (mass-weighted bow). The tree tips earlier/later and rotates about a
  point its drawn wood is not centred on. (Branch centres on the straight
  chord are the documented approximation at `grow.rs:120`; the stem discs
  carry no such note, and `bow_factor` in `load_at` shows the load law
  already compensates the bow it prices.) Should: slice the stem on
  `centreline_at(z)` (the discs are already a 48-slice integration; their
  centres just need the centreline point), keeping `stem_exact`'s exact
  mass.
- **Fix sketch:** in `stem()`, place slice `k` at `centreline_at(z_k)`
  instead of `(0,0,z_k)`, and report the mass-weighted centre from those
  slices (rescaled to `stem_exact`'s mass as today); branch bases likewise
  at `centreline_at(node.z)`.
- **Test:** `a_felled_parts_centre_follows_the_centreline_bow` — for the
  highest-curve species, assert `part_mass` centre xy matches the
  mass-weighted `centreline_at` over the span within a few cm (today it
  is 0 for a branchless span while the centreline bows ~0.5 m), and that
  `part_mass` still equals `above` (mass) as `tests_cut.rs:294` pins.

## 5. A felled part's hull rings every 3 m cut the bow's corners by centimetres — drawn stem pokes outside its collision — minor, confidence medium

- **Where:** `crates/creeer_sim/src/trees/felled.rs:13-15,87-106`
  (`RINGS_EVERY = 3.0` m, hull = convex hull of ring points on
  `centreline_at`); the drawn stem and the promoted solid ring at every
  stem-ring height instead (`tree_canopy.rs:48-54`, `stem_profile.rs:44-73`).
  Worst shipped params: gnarl 0.80 at dbh 0.9 m gives a wiggle amplitude
  ≈0.5 m over an ≈18 m wavelength (`skeleton_grow.rs:45-57`), i.e. a
  sagitta of several cm over a 3 m chord.
- **Failure:** a crowned felled part (pre-promotion) rolls or rests with
  its drawn bark up to ~5–8 cm outside the hull facets between rings on a
  gnarly species — visibly sunk into / floating over the ground and other
  logs where its collision hull chords across the bow. LAWS 4's stated
  tolerance for the standing trunk is 4 mm (`felled.rs:18-25`); no
  tolerance is stated for `part_hull`, and 3 m rings do not meet one on
  curved species. Should: ring spacing follows the same sagitta budget
  as `trunk_collision` (which already implements exactly that halving
  loop), or at minimum every stem-ring height (≤ ~2.6 m, usually far
  less).
- **Fix sketch:** build `part_hull` rings at the `stem_zs` heights (ends +
  every centreline ring between), reusing the segment-sizing idea from
  `trunk_collision` if a hard point budget is needed.
- **Test:** `a_part_hull_stays_within_tolerance_of_the_centreline` — for
  every species, sample `centreline_at(z) ± surface_radius(z)` at mid-ring
  heights and assert the point is inside the hull (distance to hull
  surface ≥ −4 mm) — today the gnarliest species breaks this between
  rings.

## 6. The forest's grown-tree cache clears wholesale at 512 entries and deep-clones on every hit — perf, confidence medium

- **Where:** `crates/creeer_sim/src/trees.rs:108-123` (`grow_keyed`:
  cache hit returns `tree.clone()` — a full `Skeleton` with all branches,
  anchors and nodes; insert at ≥512 entries does `cache.clear()`).
  Callers on hot paths: `trunk_shapes` every 10 ticks
  (`crates/creeer_server/src/world/trees.rs:167-171,275-278` — about to be
  deleted with trunk statics, but `standing()`/`grow_part` hits remain in
  strike and part paths today, and the cache itself stays).
- **Failure:** walking a forest, every 512th distinct tree grown wipes the
  cache, so the next trunk-laying (and any strike on a cached tree) regrows
  the whole neighbourhood's skeletons in one tick (~0.25 ms/tree,
  `docs/plans/W3-11-one-generator.md:102`) — a periodic hitch proportional
  to local tree count, plus a deep clone of every grown tree on every hit.
  Should: evict one entry (or a fraction), and hand out `Arc<Tree>` /
  cloned stem data only where a consumer truly needs ownership.
- **Fix sketch:** replace clear-all with single-entry eviction
  (`pop_first` on the BTreeMap) and store `Arc<Tree>` in the cache.
- **Test:** `the_grown_cache_survives_growing_past_its_capacity` — grow
  600 distinct trees, then re-grow the first and assert via a grow counter
  (or timing-free instrumentation) that it is still cached; assert a hit
  returns without re-running `skeleton::grow`.

## Checked and sound

- One scale law everywhere: `instance_scale`'s clamps (0.65–1.55 /
  0.70–1.45) are the same numbers the client's standing instancing applies
  (`tree_draw.rs:335-336`, heights from `height_at` on both sides), band
  thresholds agree across `band_of`/`variant_of`/`shape_of`, and
  `variant_skeleton`'s `(x,y,z)→(x,z,−y)` conversion is a proper rotation
  (det +1) with the documented lobe-angle quarter-turn — the
  mesh-vs-solid deviation tests in `solid_end_grain_tests.rs` cover the
  rendered fluting bound.
- `trunk_collision`'s halving loop terminates (step ≤ SEGMENT_MIN or
  within budget, `next` clamped to `top`) and its stated 4 mm tolerance
  is measured against `surface_radius` on the centreline.
- Leader handling in the canopy: `leader_anchors` slicing is correct
  today because trunk/roots add no anchors before `add_leaders`
  (`skeleton_grow.rs:78-91`) — flagged here only as fragile, not a bug;
  leader tube clipping to the part span and the split-crown test pass the
  geometry they assert.
- `stem_solid_rings`/`stem_pith_points` index alignment holds for all
  current callers (ring heights strictly rising after scaling; the dedup
  in `stem_solid_rings` cannot fire on real inputs, and the recipe path in
  `EndGrainFrame` falls back safely when lengths disagree).
- Bark welding in `solid_meshes.rs` (crease test, fan triangulation of
  convex faces) and the canonical grain turns for axis-aligned grains
  check out; the standing paint is rebuilt only on spec change, so its
  per-build skeleton grow is per-blow, not per-frame.

## Verification

Independently re-traced 2026-12-11 (read-only, no compiling). One finding is
already on record (#1); the rest are live today.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | KNOWN | Mechanism re-verified true: every spec-hash change rebuilds three fresh meshes into the persistent arena (`crates/creeer_client/src/solid_view.rs:74-82,109-116,151-166`; insert replaces the cache entry and orphans the old `MeshId`s), and `MeshArena` only appends — no remove/replace API exists (`crates/creeer_render/src/mesh.rs:183-247`), the arena being `renderer.meshes` for the session (`crates/creeer_client/src/app/planet.rs:183,190`). But this is already recorded verbatim as H9 in `docs/audits/review-7571bdc-a5c339e.md:357-380` ("arena.add on every spec-hash change and orphans the old MeshIds; MeshArena is append-only"), which the render hunt explicitly excluded as known. The `expect("arena too large")` (`mesh.rs:226-228`) is the theoretical endpoint; the practical symptom is unbounded session growth. |
| 2 | CONFIRMED | Fragments keep the parent's whole pith polyline (`crates/creeer_sim/src/solid/bonds.rs:165-167`); derived radii floor at 0.008 m for any pith point with no cell vertices in its ±0.3 m along-grain band (`crates/creeer_client/src/solid_end_grain.rs:35-57`); `frame.at` then interpolates the sever height between a real radius and that floor (`solid_end_grain.rs:70-92`), and `heart_r = outer_r − sapwood` consumes it (`crates/creeer_client/src/solid_meshes.rs:130-148`). Trunk pith points are metres apart above the flare (`crates/creeer_sim/src/trees/skeleton_grow.rs:153-160`), so a sever >0.3 m from the next outside pith point — the common case — crushes the outer radius toward half (centre stays right; only the radius floors). The existing sever test passes only on `outer_r > 0.05` (`crates/creeer_client/src/solid_end_grain_tests.rs:69-93`). Reachable on every severed promoted stem (bucking a log is ordinary play). The report's exact percentages (65%, 0.058 m) could not be re-measured without compiling; the interpolation arithmetic guarantees the direction and rough magnitude. |
| 3 | CONFIRMED | Felled `branches()` draws order-2 tubes from the skeleton (`crates/creeer_client/src/tree_canopy.rs:94-98,186-199`) but never order-3 branches or non-leader anchors: forks are synthesized at `branch_at(tb, 0.48)` with dir `tangent*0.78 ± side*spread + Z*0.25`, length `0.56·l`, always two (`tree_canopy.rs:214-243`), and foliage hangs at 0.68 along the branch plus fork-tip clusters (`tree_canopy.rs:245-255`). The skeleton's own forks (base at bough points 2/3, one fork below 2.2 m bough length, length 0.38–0.58×, own spread/lift terms) and its per-bough mid+tip anchors plus fork anchors are in `crates/creeer_sim/src/trees/skeleton_crown.rs:106-128,176-232`; the standing mesh sweeps order-3 at LOD0 (`crates/creeer_render/src/tree_mesh.rs:153-160`) and standing foliage is built from `skel.anchors` (`crates/creeer_render/src/tree_foliage.rs:56-75`). Felled draws only leader anchors (`tree_canopy.rs:153-168`). Reachable on forked non-cone species (oak `fork_spread` 0.66, birch 0.54: `data/flora/trees.ron:124,158`): at the fall the seen forks vanish and differently-placed rods/clusters appear (LAWS 4 pop). The order-3 branches follow their parent bough in `Skeleton.branches` (pushed in `add_forks` right after the bough, `skeleton_crown.rs:100-104,120-128,196`), so the correspondence the fix needs exists. (Tiered cone species take the whorl path at `tree_canopy.rs:210-212,260-286` instead — the finding's broadleaf scope is correct.) |
| 4 | CONFIRMED | `stem_exact`'s centre is `(0, 0, z̄)` by construction and the slices sit at `(0,0,z)` (`crates/creeer_sim/src/trees/grow.rs:239-280`); branch bases are `(0,0,node.z)` on the straight chord (`grow.rs:284-293`, the chord approximation is noted for branches at `grow.rs:118-120` but the stem discs carry no such note). `part_mass` combines these (`crates/creeer_sim/src/trees/felled.rs:77-84`) while the hull/drawn stem follow `centreline_at` (`felled.rs:87-106`, bow capped 0.65 m at `skeleton_grow.rs:44` plus gnarl wiggle `:56`), and the part body takes its node/inertia at that centre (`crates/creeer_server/src/world/felling.rs:361-376`; hinge fallback `above` centre at `:74-76`). So a bowed part pivots about a straight-axis point up to the mass-weighted bow (decimetres possible on high-curve species/partial spans, centimetres on mild ones) from where its drawn wood's mass actually is. Distinct from the recorded rendered-vs-physics bow deferral (`docs/future-improvements.md:93`, which is about standing `load_at` pricing): this is the felled body's own COM against its own hull. `part_mass` is live production code (felling, bucking, promotion centre). |
| 5 | CONFIRMED (minor) | `part_hull` rings at ≤3 m spacing (`RINGS_EVERY = 3.0`, `crates/creeer_sim/src/trees/felled.rs:13-15,87-106`) while the drawn/promoted stem rings at every stem-ring height (`crates/creeer_client/src/tree_canopy.rs:48-54`, `crates/creeer_sim/src/trees/stem_profile.rs:44-73`). The hull is the convex hull of those rings, so where a 3 m facet chords across a centreline knot the drawn bark sits outside the collision by the knot sagitta (and floats inside-hull on the inner bend by the same) — cm-scale on the gnarliest species (gnarl amp ≈0.5 m at dbh 0.9, wavelength ≈18 m: `skeleton_grow.rs:45-57`), versus the standing trunk's stated 4 mm tolerance (`felled.rs:18-25`, implemented by `trunk_collision`'s halving loop `:131-167`); no tolerance is stated for `part_hull`. One correction to the finding's framing: `centreline_at` is itself the piecewise-linear ring interpolation (`stem_profile.rs:12-25`), so the deviation is corner-cutting against the drawn polyline's knots, not against a smooth sine — same conclusion, slightly smaller worst case than the report's smooth-curve estimate. Affects crowned (pre-promotion) parts only, as the report scopes it. |
| 6 | CONFIRMED (perf) | `grow_keyed` deep-clones the whole `Tree` on every hit and `cache.clear()`s all ≥512 entries on insert (`crates/creeer_sim/src/trees.rs:108-123`; cache is a `BTreeMap` in an `RwLock`, `crates/creeer_sim/src/trees/place.rs:29`). Hot callers are live: trunk laying every 10 ticks (`crates/creeer_server/src/world/trees.rs:15,83,169,267-281`) and `standing()`/`grow_part` in strike/part paths (`trees.rs:68-75,288`). Walking a forest accumulates distinct (species, seed, dbh) keys past 512 as a matter of course; the clear then forces the next trunk-laying to regrow the neighbourhood in one tick — a hitch proportional to local tree count, plus a full skeleton clone per hit in between. Magnitude depends on near-tree count (no-compile verification; the 0.25 ms/tree figure is the hunt's cited plan estimate). |

### Confirmed, ranked by what a player notices first

1. **#2** — every severed log end drawn with the wrong heartwood radius (and the
   two sides disagreeing): visible the first time the player looks at a cut end
   (`solid_end_grain.rs:35-57` flooring, consumed at `solid_meshes.rs:134-135`).
2. **#3** — at the fall, fork wood and leaf clusters visibly reshuffle/replace
   themselves (`tree_canopy.rs:214-255` vs the skeleton's own forks/anchors).
3. **#4** — a bowed felled part pivots about the wrong point; felt as a subtly
   wrong fall/roll rather than seen (`grow.rs:239-293` vs `centreline_at` hull).
4. **#5** — cm-scale sink/float where a gnarly crowned part rests or rolls
   (`felled.rs:87-106` 3 m rings vs knot-spaced drawn stem).
5. **#6** — periodic one-tick hitch when the grown cache clears at 512, plus
   clone churn on every hit (`trees.rs:108-123`).

#1 is real but already recorded (H9, `docs/audits/review-7571bdc-a5c339e.md:357-380`);
it is excluded from the ranking above only because it duplicates that known item,
not because the mechanism was doubted.

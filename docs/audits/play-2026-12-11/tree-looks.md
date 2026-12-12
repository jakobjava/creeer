# Playtest 2026-12-11 — tree looks (symptoms 1, 2, 3), read-only audit

Base: `677f3c4` (g3). No code was run (read-only brief); every claim below is
traced in code with `file:line`. Symptoms are the user's words from
`play-1211-common.md`.

## One root cause behind all three symptoms

A tree has **three drawn/physical representations, switched at the first blow
and again at the fall**, instead of one shape that only loses wood:

1. **Uncut:** a GPU-instanced variant mesh (fluted 12-gon sweep, buried foot,
   surface roots, baked collar AO), instanced with a per-tree
   `Material::tree(tone, fade, variation)`.
2. **Struck (standing):** the lower stem (0 to `struck_stem_top`, ≤4 m) is
   swapped for a round 20-gon `SolidBody` meshed by `solid_meshes.rs`, the
   trunk above the seam and the whole crown are swapped for analytic rod
   segments and per-branch foliage clusters instanced with a plain white
   material, in the same frame the solid appears.
3. **Felled:** the notched solid is deleted outright; stump and falling part
   are redrawn as analytic rod spans (`Part { cut: Vec::new() }`), the part's
   body gets a synthetic 45° ramp hull, and the replication sends an empty
   solid.

The one-tree-look work (ADR-0046 addendum) unified centreline, taper radii,
bark token/tone and lean — so the swap no longer moves the trunk by decimetres.
What it did **not** unify is everything else that is visible at 1 m: fluting
and surface roots, the buried foot, the ring caps that `cell_frustum` tags
`CutWood`, the foliage instance material, and — at the fall — the solid's own
cut surfaces. Each symptom is one observable edge of that swap (LAWS 1, 4:
one kind of matter, what you see is what is simulated).

Already known and **not** re-reported as new: the fluted-vs-round tolerance
(ADR-0046 Limits, `docs/adr/0046-unified-solid-interactions.md:254-255`,
tested in `trees/tests_skeleton.rs:9-15`), the bark pattern *phase* seam at
the seam height (`docs/future-improvements.md:266`), felled foliage as
per-branch clusters rather than a slice of the crown mesh
(`future-improvements.md:268`; fork reshuffle in
`docs/audits/bug-hunt/tree-look.md` #3), and the wall of text at
`LAWS.md:169` ("A struck tree's lower trunk changes colour"). What is new
here: the *caps* and the *material encoding* are identified exactly, and
symptom 3 is shown to be a deletion in `fell()`, not a drawing oversight.

---

## Symptom 1 — at the first blow the trunk changes shape and cut-wood rings appear

### Trace

Uncut, `TreeView::draw` emits one instanced tree
(`crates/creeer_client/src/tree_view.rs:155-157` → `emit_standing_tree`
`tree_view.rs:316-362` → `tree_draw.rs:334-344`): variant mesh swept in
`crates/creeer_render/src/tree_mesh.rs:153-180` (LOD0 trunk: 12 radial
segments, `flute_radius` per azimuth `tree_mesh.rs:233-238`, per-node AO
including a flute-valley term `tree_mesh.rs:255-261`), trunk nodes from
**−0.45 m** (`crates/creeer_sim/src/trees/skeleton_grow.rs:153`), surface-root
branches (`skeleton_grow.rs:190-209`), no caps ("cap-free" sweep,
`tree_mesh.rs:198`).

The first qualifying blow promotes the stem:
`contact_standing_tree` creates it on demand
(`crates/creeer_server/src/world/contact_standing.rs:49-54`) via
`standing_stem_solid` (`crates/creeer_server/src/world/spawn.rs:144-194`),
which builds `stem_solid_rings(0.0, cut_top, ZERO)` — **starting at z = 0**,
not −0.45 m (`spawn.rs:156`; `stem_profile.rs:44-73` only samples rings above
`from`). Once the server replicates a non-empty `TreeCut.solid`, the client
switches draws in the same frame (`tree_view.rs:154-164`): lower stem from
`SolidView::emit_standing_notches` (`solid_view.rs:92-126`), everything above
`struck_stem_top(cut.z, height)` (`chop.rs:138-140`) from rod segments
(`tree_draw.rs:225-255` `notched_tree_upper` → `felled_stem` →
`tree_canopy.rs:39-72` `stem_things`).

Differences at the swap, each visible at arm's length:

- **Round mean cylinder for a fluted trunk.** Solid rings carry
  `surface_radius` = mean fluted radius (`stem_profile.rs:27-39`), meshed as
  an area-scaled 20-gon: vertices at `r·√(π/((n/2)·sin(2π/n)))` ≈ 1.006·r,
  flats at ≈0.994·r (`solid/shapes.rs:72-87`). The uncut LOD0 sweep is a
  12-gon *inscribed* in the fluted surface (flats at ≈0.966·r before fluting).
  Flats therefore step outward ~3 % of the radius and flute valleys fill in
  entirely (birch: `root_flare 1.42`, `flute_depth 0.24`,
  `data/flora/trees.ron:117-130`; valley-to-mean ≈ 5–8 % of base radius in
  the collar). Surface roots (4 lobes on birch) do not exist in the solid at
  all. The collar AO valley term (`tree_mesh.rs:255-261`) has no counterpart
  in `solid_meshes.rs` bark vertices, which only take height AO
  (`solid_paint.rs:73-95`).
- **The foot is un-buried.** Uncut nodes start at −0.45 m (reference) and the
  mesh is buried into the terrain; the solid's first ring and first cell cap
  sit exactly at z = 0 (`spawn.rs:156`, `shapes.rs:94-99`). On any slope the
  downhill half of that cap plane is above the local terrain surface.
- **Every ring boundary is a `CutWood` face in the mesh.** `cell_frustum`
  tags *both* caps of every frustum cell `FaceSurface::CutWood`
  (`solid/shapes.rs:94-105`) — bottom cap, and two coincident caps at every
  interior ring. `solid_to_meshes` draws **every** cell face except a
  paint-flagged top cap (`solid_meshes.rs:96-110,134-168`; the flag is
  `open_top`, `solid_paint.rs:122-125`, added in 677f3c4 for the seam ring).
  Interior caps are normally occluded by the closed bark tube, but the tube
  is not closed at the places the user names: at the foot (no buried stem, no
  roots, terrain cutting the z = 0 plane), at the open seam (the top cap is
  merely *hidden* — the commit itself records its corners "stood a hair
  proud of the trunk above as a tan ring", and hiding the disc does not close
  the tube), and inside the notch, where wedge cuts split cells and expose
  clipped cap faces as horizontal end-grain ledges. That an *uncut* stem
  recipe already produces a non-empty end-grain cut mesh is pinned by the
  existing test `solid_view_tests.rs:97` (`assert!(!cut.indices.is_empty())`
  for `stem("…")` with no cuts applied): the cut-wood geometry is present
  before any blow; promotion is what puts it on screen.

### Root cause (one paragraph)

Promotion replaces the drawn trunk with a different surface built from the
same centreline: a round, area-scaled 20-gon on mean radii starting at
z = 0 with no roots or fluting, whose every cell boundary carries an
end-grain `CutWood` cap that the mesher emits unconditionally (only the top
cap is suppressed, by a paint flag). The slight shape change is the
12-gon-inscribed fluted sweep vs the 20-gon area-scaled round polygon plus
the lost roots/burial; the cut-wood bands are those caps where the tube is
open — foot, seam, notch interior — exactly where the user saw them.

### Fix a senior engineer would make (LAWS 4, 12; Principle 14)

One generic meshing rule, no standing-tree special case:

1. **`solid_meshes.rs`: cull coincident shared faces.** When meshing any
   solid, drop a face that has a coincident partner in a neighbouring cell
   (opposite normal, same plane, overlapping ring) — it is an internal bond
   face (`ARCHITECTURE.md:69`), never a surface. This deletes all interior
   caps for every solid (stems, boxes, lumps) and removes the need for the
   `open_top` paint hack and its top-plane search (`solid_meshes.rs:96-105`),
   except the one true exterior end cap of a stem recipe, which stays.
   Expose the pairing from sim (`components`/bonds already derive shared
   faces) or hash `(normal, offset)` pairs in the mesher — mesher-only is
   enough and generic.
2. **Bury the recipe, don't start at 0.** `stem_solid_rings` already samples
   the skeleton nodes below ground (`grow.rs:105-116` keeps the −0.45 m
   nodes); `spawn.rs:156` must pass `from` below 0 (e.g. first stem-ring
   centre) so the foot, its cap and the terrain intersection match the uncut
   buried sweep. The bottom cap then sits under terrain like the uncut mesh.
3. **Fluting/surface roots** are the recorded tolerance (ADR-0046 Limits) —
   do not paper over them in the mesher. The real fix is the born-solid
   rooted tree (ARCHITECTURE §1.4, W3-9), where fluted rings and root branch
   solids *are* the cells. Until then the stated tolerance stands; items 1–2
   remove the parts that read as *damage* (cut colour at the foot/seam), which
   is the user's actual complaint.

Deleted: `open_top` paint field + top search (replaced by shared-face
culling); the `from = 0.0` literal in `standing_stem_solid`.

**Test that fails today** (client, `solid_view_tests.rs`):
`an_uncut_stem_meshes_no_cut_wood` — build the test `stem()` recipe, mesh
with `standing_paint`, assert the cut mesh has **no interior-cap faces**
(every cut-mesh vertex normal is not ±grain, or cut indices empty). Today
the cut mesh is non-empty from caps alone (the existing test at line 97
asserts the opposite and must be changed with a first-principles comment:
an uncut stem has no cut faces; its recipe end caps are the only exterior
axial faces). Companion sim assertion in `tests_skeleton.rs`:
`stem_solid_rings(0.0, …)` first centre `z < 0` (buried) — today exactly 0.0.

**Risk:** shared-face culling must not eat a real severed face: after a
sever, the two sides are in *different* solids, so within one mesher call
coincident opposite faces are internal by construction. The mesher is used
for loose solids too — a box recipe's caps are exterior (no partner), so
they survive. Verify with the sever tests in `solid_end_grain_tests.rs`.

---

## Symptom 2 — felled birch leaves are super bright

### Trace

Standing, foliage is part of the instanced variant draw:
`draw_trees` instances wood **and** foliage with one material,
`Material::tree(tone, fade, variation)` (`tree_draw.rs:337-344`), where
`tone = standing_tone(seed) ∈ [0,1]`, `variation` is the species'
`color_variation` clamped to ≤0.35 (`tree_view.rs:324-325`; birch 0.22,
`data/flora/trees.ron:130`). `Material::tree` packs those three numbers into
`base_color` (`scene.rs:73-78`), and the foliage shader reads them back as
tone/fade/variation: `tree_tint` computes
`shift = (tone−0.5)·2·variation` and multiplies the leaf token colour by
`(1+1.15·shift, 1+0.75·shift, 1−0.45·shift)` (`foliage.wgsl:5-9,18`). For a
standing birch, `shift ∈ [−0.22, +0.22]`: warmth between (0.75, 0.84, 1.10)
and (1.25, 1.17, 0.90), tracking the tree's own tone.

Felled (and equally for the crown above a notch, via `branches()` →
`out.foliage`), foliage is drawn by `tree_draw::draw`
(`tree_draw.rs:348-369`) with **`Material::dielectric([1.0, 1.0, 1.0], 0.8)`**
for every cluster of every species (`tree_draw.rs:364`). Through the same
shader that is tone = 1, fade = 1, **variation = 1**: `shift = 1.0`, warmth =
**(2.15, 1.75, 0.55)**. The leaf token colour is multiplied by ~2 in red and
~1.75 in green before lighting — on birch's already pale yellow-green leaves
that is precisely "super bright", instantly, at the fall (and, by the same
path, at the first blow for the crown above the seam).

Secondary, smaller: felled clusters are `build_clusters` — the standing
builder with a synthetic one-anchor skeleton (`tree_foliage.rs:17-34`):
`crown_center = ZERO`, `crown_radius = 1`, reference height 2 m. Baked AO
and crown-radial normals are therefore computed about the cluster centre in
unit space, not about the tree's crown (`tree_foliage.rs:203-213` vs the
standing anchors in `tree_mesh`/`tree_foliage.rs:56-75`); and the single LOD
step from `lod_for_distance` (`tree_draw.rs:38-46`) replaces the standing
Bayer cross-fade (fade travels in the same material word that is now pinned
at 1). These flatten and pop the crown mildly; they do not explain the
brightness jump. The reshuffle of forks/anchors at the fall is the already
recorded tree-look #3 / `future-improvements.md:268` item and is not
re-reported here.

### Root cause (one paragraph)

The felled-crown draw path instances the *same* leaf cards with a plain
white dielectric material, but these materials are not colours — for
tree-bark/leaf grains the material word encodes (tone, fade, variation), and
(1, 1, 1) decodes in `tree_tint` as maximum warm shift, multiplying red by
2.15 and green by 1.75 relative to the standing tree's own tone/variation.
The cards, tokens and lights are identical; only the instance material
changed, at exactly the swap the user watched.

### Fix

`tree_draw::draw` must instance felled clusters with the tree's own
`Material::tree(standing_tone(seed), 1.0, species variation)` — the same
formula `emit_standing_tree` and `standing_paint` already share
(`tree_draw.rs:89-96`, `tree_view.rs:324-325`, `solid_view.rs:186-190`).
`Foliage` (`tree_draw.rs:25-32`) needs the seed (or the tone): `branches()`
already receives the `Part` (with `seed`) or, for the notched upper crown,
the standing tree. Carry `seed: u64` on `Foliage`, set it at the four push
sites in `tree_canopy.rs` (leader anchors `:160-167`, forks `:235-242`,
hanging clusters `:248-255`, whorls `:274-285`), and use it in `draw`.
One material law for standing, notched and felled crowns — no per-path
constant. The cluster-AO/crown-slice remainder stays recorded at
`future-improvements.md:268` (W3-7 born-solid crown removes it properly);
do not special-case AO in `draw`.

Deleted: the `[1.0; 3]` dielectric literal in `tree_draw::draw`.

**Test that fails today** (client): `a_felled_crown_wears_the_trees_own_tone`
— grow a birch `Tree`, build its felled `Part` + `branches()` output, run
`tree_draw::draw` into a `Scene`, and assert every foliage instance's
material equals `Material::tree(standing_tone(part.seed), 1.0, 0.22)`
(birch variation). Today it is `dielectric([1,1,1], 0.8)` for all instances.
(If `Scene` instances are not inspectable in tests, assert on a small
`foliage_material(seed, species)` helper extracted by the fix — the assertion
must still fail before the fix: helper returns the white dielectric today.)

**Risk:** low. Fade stays 1.0 (no cross-fade for felled clusters — the
existing behaviour, recorded above); tone/variation restore the standing
values, so any golden that pinned the bright crown must be re-approved by
the user, not silently kept.

---

## Symptom 3 — once it falls, the notch is gone: clean straight cut on stump and butt

### Trace

While standing, the notch is real geometry: blows remove wedges from the
promoted solid (`contact_standing.rs:83` `apply_contact`), chips logic and
all. The moment the section at the blow's height fails utilisation
(`contact_standing.rs:165-187`), the code does, in order:

1. `solids.standing.remove(&tree)` — **the notched solid is deleted**
   (`contact_standing.rs:183`).
2. `fell(tree, …, &cut_snap, hinge)` (`felling.rs:60-119`) builds an analytic
   `Part { from: cut.z, to: height, cut: Vec::new() }` (`felling.rs:67-74`;
   `Part.cut` counts *limbed branches* per node, `felled.rs:31-41` — there is
   no field anywhere for stem notch geometry), computes
   `hull = grown.notched_hull(&part, pivot, toward)` (`felling.rs:78`), lays
   chips from the legacy `Cut` summary volume (`felling.rs:84-86` — note the
   standing path lays no chips per blow except peel, so this summary is the
   only place the removed wood reappears; `contact_standing.rs:151-155`
   vs `contact_work.rs:154-166`), and spawns the falling body from
   `part_body` over that hull (`felling.rs:90-101`, `354-378`).
3. Replication tells clients `TreeCut { felled: true, notches: [], solid: [] }`
   (`trees.rs:218-225`).

`notched_hull` (`felled.rs:111-118`) takes the full-circle base ring of
`part_hull` (`felled.rs:87-106`, rings every 3 m) and lifts each base point
by `max(0, (p−pivot)·toward)·tan(OPENING)` — a single analytic 45° ramp from
the hinge pivot, independent of how deep, wide or multi-azimuth the played
notch actually was (wedge `half_angle` per blow is clamped 0.30–0.55 rad in
`sizing.rs:247-250`; several blows at different heights/azimuths since
677f3c4). The pivot/toward themselves are honestly computed from the played
solid's section (`section.rs:64-93`), and the hinge joint releases at the
hard-coded `OPENING` angle (`trees.rs:184-203`) — but both are then applied
to a fresh analytic span.

The drawing then removes even the ramp: the stump is drawn as plain rods
from −0.25 m to `cut.z` with a flat top cap (`tree_view.rs:167-179` →
`standing_cut_stem`, `tree_draw.rs:259-274`), and the falling stem as rods
from `part.from` with a flat perpendicular end cap (`tree_view.rs:212`,
`felled_stem` `tree_draw.rs:278-315`). So the player sees a clean horizontal
cut on the stump and a clean straight butt on the falling stem — the hull's
ramp exists only in physics, un-drawn (LAWS 4 inverted: drawn ≠ simulated),
and the notch wedges that were in the solid one tick earlier are in neither.

### Root cause (one paragraph)

Felling does not sever the solid the blows shaped; it deletes that solid and
substitutes two analytic spans meeting at a flat plane at the final blow's
height, with a synthetic 45° ramp hull for the physics. The notch surfaces
(`CutWood` wedge faces in the standing solid's cells) have no carrier across
the transition — `Part` cannot hold them, `TreeCut` sends an empty solid,
and both client draws are rod spans — so both faces of the cut come back
clean. This is the W3-7 row still open ("`try_limb_or_buck_crowned` …
`notched_hull` … not started", `docs/audits/w3-progress-2026-12-11.md:24`;
target deletion in `ARCHITECTURE.md:227`).

### Fix (the W3-7 shape, Principle 14: sever the matter, don't rebuild it)

`fell()` should take the standing solid it is handed, not remove it:

1. **Sever at the failing section.** At utilisation ≥ 1 the section at the
   blow height (`contact_standing.rs:95` `sec`, hinge from `section.rs:64`)
   already says where and which way it goes. Cut the solid with the
   ligament plane through the hinge line at that section (a bounded
   `SolidCut::Plane` across the remaining ligament, or `SolidCut::Sever` of
   the bonds crossing the section plane — the bond graph derives them,
   ADR-0059), then `components()` splits it: lower component stays as the
   stump solid, upper component becomes the falling body. The notch roof,
   floor, back wall and the hinge tear faces are the *same* `CutWood` faces
   the blows made, on both sides — which is what the user asked for.
2. **Bodies from the severed cells.** Replace `part_body`/`notched_hull` for
   this path: body hull/inertia from the upper component's cells (the
   existing solid→hull conversion used for promoted logs), hinge `Joint`
   unchanged in kind (world-anchored at the pivot, `felling.rs:107-118`),
   release condition from the actual notch closing angle instead of the
   constant `OPENING` if the severed faces provide it — otherwise keep the
   recorded hinge limit (`future-improvements.md:89`) and say so.
3. **Replicate both pieces as solids.** Stump: keep it in
   `solids.standing` (now keyed to a felled tree) and send its bytes in
   `TreeCut.solid` with `felled: true`; client draws the stump from the
   solid (delete the `standing_cut_stem` rod draw for felled trees,
   `tree_view.rs:167-179`). Falling stem: spawn as `Kind::Solid` so
   `SolidView::emit_entities` draws it and later blows promote nothing —
   delete the `felled_stem` rod draw for a part that *is* a solid span.
   Crown/branches above the severed stem solid remain the analytic `Part`
   until W3-7's born-solid crown lands; that hybrid must be one branch with
   the deletions above done in it (LAWS 12), not a new permanent path.
4. **Mass:** lay chips per blow in `contact_standing_tree` from
   `outcome.removed_m3` exactly as `contact_work.rs:154-166` does, and delete
   the summary-volume chip lay in `fell()` (`felling.rs:84-86`). Severing
   removes no material, so total mass is then conserved blow-by-blow from
   the solid itself, and the legacy `Cut` summary stops being load-bearing
   for mass (it remains only for save migration, `save/solids.rs`).

Deleted (same branch): `notched_hull` (`felled.rs:108-118`), the
`hull` argument path through `part_body` for falls, `solids.standing.remove`
at `contact_standing.rs:183`, the empty-solid felled `TreeCut`
(`trees.rs:218-225` shape), and the two rod draws named above for
solid-backed spans.

**Test that fails today** (server, in the style of
`strike_height_tests.rs`): `a_felled_tree_keeps_its_notch_on_stump_and_butt`
— notch a standing tree with several blows from one azimuth at z₁ (each
landing where aimed), then blow until it falls. Assert: (a) the felled
`TreeCut.solid` is non-empty and its cells contain `CutWood` faces with
vertices inside the notch wedge (depth > 0 at that azimuth, z < z₁ + wedge
extent); (b) the falling part's solid contains matching `CutWood` faces
(notch roof/floor) on its butt; (c) stump volume + butt volume + chips laid
= pre-fall solid volume + crown masses, to tolerance. Today (a) fails
immediately: felled solid bytes are empty (`trees.rs:224`) and the part is
an analytic `Kind::Tree`. The client half (`tree_view.rs` stump draw) gets
its pin from (a) plus deleting the rod draw: after the fix there is no
non-solid stump path to test.

**Risk:** medium-high, and it is the known W3-7 risk, not a new one:
sever-then-derive-components must agree with bond damage (a severed pair
derives `damage = 1` until the next geometric cut, `solid/mod.rs:132-135`);
the hinge joint currently anchors a hull body whose node is `part_mass`'s
straight-axis centre (`grow.rs:239-280`, tree-look #4) — a cell-derived
body changes that centre (correctly), so fall-timing goldens in
`lumberjack`/`trees_tests` will move and need first-principles justification,
not loosening. Save format: stump solids persist through the existing
standing-solids section (`save/solids.rs:25-26`, `persist.rs:99,208`) but
felled spans currently persist as `(id, z)`
(`save/trees.rs:15,66-67`) — a severed stump needs a migration rule in the
one migration place. Do not ship the hybrid without that rule.

---

## Verification and limits of this audit

Read-only per brief: no builds, tests, screenshots or benches were run.
Confidence: symptom 2 **high** (material-word arithmetic is exact in code);
symptom 3 **high** (deletion and empty replication are literal lines);
symptom 1 **high** for the geometry swap and for cap faces being emitted as
end-grain cut mesh (pinned by `solid_view_tests.rs:97`), **medium** for the
exact exposure path of any given interior ring in a given frame (foot and
seam exposures are geometrically certain; how much of a mid-trunk ring shows
through a notch opening depends on the frame, which only a screenshot —
forbidden here — could settle). Birch numbers use
`data/flora/trees.ron` as shipped; radii deviations are computed from the
stated laws, not measured.

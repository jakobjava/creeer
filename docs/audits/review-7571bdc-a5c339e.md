# Bug-hunting review: `a5c339e` (forest GPU perf, crooked-tree pop) and `7571bdc` (compound-convex solid engine)

- **Scope:** report only, no code changes. Method: `git show` for both commits plus full reads
  of touched code at HEAD (`7571bdc`). No cargo/build/test was run (read-only brief on a
  saturated machine), so every finding below is from static reading; items that need
  runtime confirmation are flagged as such.
- **Commits:** `a5c339e` “Phase 0-1: codify Principle 14, rescue forest GPU perf (4.5x),
  fix crooked-tree pop” (23 files, +741/−243); `7571bdc` “Phase 2-3: Option B
  compound-convex solid engine, real Item tools, unified ContactWork & cut-line preview”
  (86 files, +5097/−3325). Both sit on top of `ee50acb`.
- **Ranking:** player-notice-first. **Critical** = crash, permanent state loss, or a core
  verb silently does nothing. **High** = wrong behaviour in normal play. **Medium** =
  wrong in reachable edge cases / perf that degrades a session. **Low** = leftovers,
  latent traps, cosmetic.
- Triage note: several “verified correct” items are listed at the end so nobody
  re-litigates them (lean algebra, entity-codec split, atlas channel/layer mapping,
  section-modulus formulae all check out).

## Executive summary — why it *feels* buggy

The core `plan_cut`/`SolidBody` geometry is largely coherent (see Verified). The
player-visible bugs are almost all in the **integration around it**:

1. **Work is not saved.** Editable solids live only in memory; a save/load orphans
   physics bodies as uncuttable ghosts and heals/morphs standing-tree damage.
2. **The chalk-line preview systematically disagrees with the server** (different aim
   origin, different energy basis, hardcoded material/tool, synthetic geometry), so
   “the line lied” is the dominant feel.
3. **The deletion is half-done.** The commit message claims one unified `ContactWork`
   pipeline and real `Item` tools; in code, crowned logs, built members, the powered
   saw, and knapping still run through separate silos with different rules (saws blind,
   no wear, invisible progress), creative tools are still catalogue wields, and the
   auger bore is unreachable.
4. **Minimum-size clamps invent cuts** (and two of them can panic the server), while
   other clamps silently resurrect removed material — cuts are simultaneously too
   eager and, for small features, impossible.
5. **Perf was traded, not just rescued:** aim replays every solid spec from scratch,
   every cut resends the whole history to every viewer, the client mesh arena leaks,
   and the “4.5x” forest win bundles undisclosed shadow-quality cuts.

---

## Critical

### C1. Editable solids are not saved at all; `Save::VERSION` was not bumped

- `crates/creeer_sim/src/save.rs:84` — `VERSION` is still `15`, unchanged from the
  parent commit (verified against `7571bdc^`), despite a wire change to `Piece`
  (see C1b/M14) and the entire new solids state.
- `crates/creeer_server/src/world/persist.rs:54-70,127-139` — `from_save`/`to_save`
  restore only `items.bodies` + `saved_trees()`. `crates/creeer_sim/src/save.rs:94-125`
  (`Save`) has no solids section; `crates/creeer_server/src/world/trees.rs:316-332`
  (`SavedTrees`) has cuts/felled/parts/bucks/limbing — no solids, no `debarked`.
  `solids` restarts as `Default::default()` (`world.rs:168`).
- Promotion destroys the rebuild information: `world/solids.rs:153-158` removes the
  tree part/debark entry when a log becomes a solid; `solids.rs:244-246` removes the
  item entry for a promoted rod.

*Scenario:* cleave a log into two solids, save `planet_world.creeer`, reload. The
physics bodies survive in the world, but there is no `SolidBody` for them:
`world/looks.rs:118-125` falls through to `Thing`, `replicate.rs:67-72` emits an
empty-ish `Kind::Structure` (invisible but colliding), and the
`contact_work.rs:196-208` gate is false so strikes no-op. The log is a permanent
ghost: you can stand on it, never cut it again. A standing tree that was sawn,
peeled, or cleaved reloads with `TreeCut{solid: []}` (`trees.rs:232-237`); the client
then draws the whole uncut tree (`tree_view.rs:151-154`), and the next blow rebuilds
the stem wedge-only from the legacy `Cut{azimuth,volume}` (`contact_work.rs:363-387`)
— a 99%-sawn tree stands back up, a bark peel replays as a deep gouge that can fell
it. `blade_turned` (per-player, `solids.rs:26`) also silently resets. Pre-commit
saves hit the same standing-tree loss.

**C1b (related, lower severity).** `crates/creeer_sim/src/items/codec.rs:40-62` encodes
a piece with *both* `edge` and `working` as working-only; decode (`:83-113`) returns
`edge: None`. Latent today (no catalogue tool defines both, and `Tool::problems` at
`tools.rs:157-203` never checks `teeth` or the combo), but a future edge+teeth tool
loses its edge on save/network with no error. Also wrong error label at
`codec.rs:112` (“not a flag” for an unknown tag).

### C2. `f64::clamp(min, max)` panics on small solids — server strike path crash

- `crates/creeer_sim/src/solid/work.rs:183` — saw reach
  `clamp(0.06, length.min(bounds + 0.05))` panics when blade < 60 mm **or** the solid
  diagonal < 10 mm (`bounds+0.05 < 0.06`).
- `crates/creeer_sim/src/solid/work.rs:234` — cleave reach
  `clamp(0.25, bounds_span + 0.15)` panics when the diagonal < 100 mm.

*Scenario:* turn the blade along the grain and cleave an 80 mm kindling offcut
(diagonal ≈ 82 mm) → `clamp(0.25, 0.23)` panics in the server handler. Sawing a
≤10 mm splinter-solid with the bow saw panics the same way. This is a hard crash on
ordinary small-workpiece play, not an exotic input.

### C3. Dust-culled pieces resurrect the whole cell — small bores/nicks do nothing, ever

- `crates/creeer_sim/src/solid/ops.rs:161-172` (`subtract_convex`): `inside == None`
  is treated as “cell disjoint from K, keep unsplit”, but `split_cell` →
  `ConvexCell::from_mesh` (`clip.rs:69-70,306`) also returns `None` when the
  `K ∩ cell` piece is below `MIN_CELL_VOL` (5e-7 m³). All `outside_parts` are then
  discarded and the untouched cell is restored.

*Scenario:* a 6 mm auger (r = 3 mm) into a block removes ≈4.5e-7 m³ < MIN at the bore
end-plane, so `build_half` returns `None`, the original cell is restored, and the
bore does nothing at any depth on every repeat stroke. The same failure hits any
wedge nick < 0.5 cm³ and any wedge severing a < 0.5 cm³ web cell: the bridge cell
stays whole and the pieces never separate. (The ordinary-intersection partition
logic at `ops.rs:151-168` is otherwise correct — disjoint outside parts + inside
piece union to the cell.)

### C4. `apply_peel` shaves infinite planes and can delete whole cells

- `crates/creeer_sim/src/solid/ops.rs:195-210` selects targets by “any vertex within
  radius”, then `ops.rs:217-218` shaves with an *infinite* plane across the entire
  cell — not a local patch.
- `ops.rs:223-229`: any split result other than `(Some(kept), Some(_))` drops the
  cell, conflating “no-op, keep clone” `(Some, None)` with “fully removed”
  `(None, Some)`.

*Scenario A (overreach):* one 1 m frustum cell, peel point mid-log, radius 0.16 m,
depth 4 mm → the whole 1 m bark face is shaved (≈6× the intended patch volume).
The test at `tests.rs:167-176` uses exactly this geometry and only asserts
`removed > 0` + conservation (tautological, see T1), so it cannot catch this.
*Scenario B (deletion):* a 4 mm bark plate (half-x 2 mm) peeled on +X also targets
its −X face (centroid 4 mm away); that face’s 4 mm plane covers the whole plate →
`(None, Some)` → entire plate dropped. On a 6 mm-radius twig segment, a later
facet’s removable corner is a < MIN_CELL_VOL sliver → `(Some, None)` → the whole
remaining core is dropped.

### C5. Powered mech saw promotes *crowned* tree parts and deletes all branch/crown mass

- `crates/creeer_server/src/world/solids.rs:91-97` — `is_sawable_timber` returns
  `true` for any `trees.parts` entry, branches or not.
- `solids.rs:334-336` — `advance_saw_cuts` calls `ensure_solid(id)` unconditionally.
- `solids.rs:124-151` — promotion builds a stem-only `CurvedStem`; branch/foliage
  lumps are discarded and `parts`/`bucks`/`limbing` entries deleted (`:153-156`).

*Scenario:* feed a freshly felled, still-crowned trunk into the powered sawbench
before limbing. The first saw hit promotes it: the crown (30–50% of tree mass)
vanishes, branches disappear visually, limbing becomes impossible. The hand path
explicitly guards this (`contact_work.rs:188` limb/buck first; `felling.rs:157`
kept-branches check) — the saw path bypasses the guard entirely. This is both a
mass-conservation bug and a Principle-14 silo bypass.

### C6. Rod promotion permanently rotates the physics body on any *uncommitted* hit

- `crates/creeer_server/src/world/solids.rs:199-218` — a `Form::Rod` (along +X)
  becomes a stem along +Z via `align_rot = from_rotation_y(π/2)`.
- `solids.rs:239-246` — orientation is mutated in place (`orientation * align_rot`),
  the item entry removed, the solid inserted — **before any cut is committed**.
- Early returns that skip `commit_solid` (which would rebuild shapes): raycast miss
  (`contact_work.rs:218-220`), `plan_cut` Err for blunt tools (`:238-244`), saw
  `!res.changed` (`solids.rs:358-360`).

*Scenario:* tap a lying stick with bare hands or a pick. `plan_cut` says “nothing
sharp”, but the body orientation was already rotated 90° about Y: the replicated
spec still draws along the original axis while the physics prism now collides
broadside — phantom collision where the stick isn’t, walk-through where it is. If
carried, the grip point (`carry.rs:143`, local frame) also lands wrong. The
rotation direction itself is correct *at commit* (`solids.rs:270,299` rebuilds
shapes); the bug is persisting it without committing.

---

## High — wrong behaviour in normal play

### H1. The cut-line preview is not the server cut (the single biggest “feels buggy” driver)

Shared `plan_cut` is used, but almost every input differs. Each bullet is a concrete
lie the player sees:

- **Aim origin / plane (standing trees).** Client raycasts from the camera along
  `camera.forward()` (`solid_preview.rs:68-84`); server ignores camera aim, using
  avatar-centre→tree-axis in the leaned frame (`contact_work.rs:86-102`), and the
  strike sends only `(tree, z)` (`planet_view.rs:341`). Third-person orbit while
  looking tangentially: chalk line + “Peel bark” on the camera side, click notches
  the avatar side; server-side standing `Peel` (needs |aim·normal| < 0.42,
  `solid/work.rs:264`) can essentially never occur.
- **Energy (free bodies).** Preview uses full swing energy
  (`solid_preview.rs:198-203`); server uses reduced-mass collision energy
  (`strikes.rs:237-239`). On a light workpiece the preview promises saw-through,
  the server cuts a shallow kerf. (Standing trees match — both use full energy,
  `contact_work.rs:83`.)
- **Material.** Preview hardcodes `WorkMaterial::wood(4.0e6)`
  (`solid_preview.rs:155-156`); server uses the species/density `across`
  (`contact_work.rs:231-237`, spruce/pine ≈1.8e6). Depth/reach scale as
  `1/across` / `√(1/across)` (`work.rs:182-183,211-212`), so species flips
  Notch↔Cleave↔Saw-through verdicts. Standing preview correctly uses
  `species.across` (`solid_preview.rs:77`).
- **Hand-made tools.** Preview substring-matches `word.contains("axe"|"flake"|"adze"|"tool")`
  and hardcodes a 35° steel wedge, hardness 6.0e9 (`solid_preview.rs:194-218`); but
  `items::kit::word` returns only `"tool"` for every `Item::Made` — `"axe"`/`"adze"`
  can never occur. A crafted saw previews “Notch wood” while the server does a
  planar saw kerf; a crafted hammer previews a notch while the server only bruises;
  a crafted auger previews “Notch” instead of “Bore”. Server uses the real head
  profile/material (`contact_work.rs:28-58`).
- **Invented geometry.** Felled `Kind::Tree` preview is a constant-radius cylinder
  at `±len/2`, material `"wood"`/500 (`solid_preview.rs:98-119`); server promotion
  uses tapered `tree.radius(z) − centre` rings (`solids.rs:124-151`). On a 5–10 m
  crown log (`dbh` 0.4 m) the preview radius is 0.20 m vs a true ≈0.07 m at the
  top — the chalk line floats ~10 cm off the bark and bounds-driven thresholds are
  computed on the wrong span. Any `Kind::Body(Box)` < 250 kg also becomes synthetic
  wood (`solid_preview.rs:121-138`): a 25 kg granite block previews “Notch wood”
  while the server knaps/breaks it via `broken_by`. Stone solids (`grain.is_none()`
  → “Chip stone”, `solid_preview.rs:155-159`) preview a chip the server refuses
  (`contact_work.rs:196-208` admits only wood-workable bodies).
- **Mode blindness.** `solid_view.rs:65-88` draws the preview whenever walking,
  with no `builder.active()` / `mech.active()` / inventory / in-hands guard (the
  deleted `lumber_ui::draw_cut_guides` had all of them). In builder placement the
  line promises a cut; the click places a part.
- **Missing coverage the other way.** `Body(Hull)` rods, `Kind::Structure`, and
  loose items get no preview (`solid_preview.rs:90-92,121,139`) although the server
  promotes rods (`solids.rs:199-219`) and cuts built members (`unbuilding.rs:84-137`).
  Preview coverage follows replicated kind, not server workability — the root cause
  is the client re-special-casing each representation instead of one geometry source.

### H2. Minimum-cut clamps invent work; standing and free bodies use different energy bases

- `work.rs:131` bore depth ≥15 mm, `:159` chip ≥10 mm, `:183` saw reach ≥60 mm,
  `:234` cleave reach ≥250 mm, `:300` notch depth ≥18 mm — all `clamp(min, …)`
  applied after the energy budget, with no energy floor in the saw/auger/chip
  branches.
- Standing trees use full swing energy (`contact_work.rs:83`); free bodies use
  reduced-mass energy (`strikes.rs:237-239`).

*Scenario:* a 0.01 J brush of a bow saw computes reach ≈1.5 mm, clamped to a 60 mm
cut. A ≈5 J grain-aligned tap passes the wedge gate (`work.rs:211-215`) but cleave
reach clamps 32 mm → 250 mm, cutting ≈0.12 m² against an energy budget of
0.007 m² (~17×). Repeated micro-taps fell/split timber at zero energy cost; chips
are spawned from the removed volume so *mass* is conserved while *work* is
invented. The same swing also cuts deeper into a standing tree than into an
identical free log.

### H3. Crowned-log and built-member silos intercept before generic work — saws do nothing, no wear, invisible progress

- Precedence: `try_limb_or_buck_crowned`, then `cut_member`, then generic solid
  (`contact_work.rs:188-194`).
- `felling.rs:53-65` (`striking_edge`) returns the catalogue `edge`; a bow saw
  (teeth, no edge — `tools.rs:62-69`, `data/tools.ron:28`) and made toothed pieces
  return `None`; `felling.rs:168-172` then reports `Some(0.0)` “nothing sharp”.
  `unbuilding.rs:108-112` (`cut_member`) is identical. `felling.rs:147-284` is the
  deleted `bucking.rs` moved verbatim; teeth profile, `blade_turned`, and radial
  hit position are ignored (only stem-axis `z` + buck azimuth are used).
- Wear exists only in generic paths (`contact_work.rs:122-125,254-257`,
  `digging.rs:118-119`); limb/buck and member blows never call `wear_head`.

*Scenario:* bow-saw a crowned felled trunk or a built frame member — forever
“bruised”, although generic `plan_cut` Saw would work. You must limb everything
with an edged axe first. Limb 50 branches with a stone axe and its edge never
wears, while the same axe visibly wears on a clean log. Buck/limb progress is also
invisible (no notch geometry until split) — and, pre-existing in the moved code,
partial-limb volume vanishes into the progress counter while the severed branch
later spawns at full `b.mass()` (`felling.rs:250-270`): mass created. The crowned
buck kerf itself is mass-exact (bisection on `stem_exact`, `felling.rs:313-343`).

### H4. “Real Item tools” / unified pipeline claims that the code does not deliver

- `Tool::to_item` (`tools.rs:83-141`) has **no production callers** (grep: only
  `solid/tests.rs:320`), and even in tests it does not reproduce the catalogue tool:
  head centre at the farthest `strike` point (`:134`), `carry`/`gyration` ignored,
  haft radius clamped to [0.012, 0.025] after solving from mass (`:89-91`) — bow
  saw COM ≈0.36 m vs catalogue `carry` 0.092 m; shovel COM ≈1.20 m vs 0.964 m.
  (Mass totals *are* preserved; balance/gyration/reach are not. The clamp is
  inactive for the current four tools — r ≈0.016–0.024 — but is a trap for whoever
  wires it up.)
- Creative tools 1–4 are still catalogue `wields` (`looks.rs:135-158`,
  `strikes.rs:90-94`), not Items. `wield` selection while carrying a made tool
  leaves both hands occupied: `set_wield` never releases `carried` (grabbing does
  the inverse, `carry.rs:127-129`), and `binding_bears` (`making.rs:45-71`) inspects
  the *carried* item with no tool guard — catalogue blows can shake the other axe
  apart while the character is drawn holding both.
- `WorkingEnd::Auger` is never constructed anywhere (only codec/contact/work
  definitions), so the Bore branch (`work.rs:126-150`) is unreachable in gameplay;
  `Auger.pitch`, `Toothed.pitch/tip_radius`, `Blunt.tip_radius` are never read by
  `plan_cut`. The generic stone `Chip` path is likewise unreachable server-side
  (knapping stays in the `making.rs:76-146` silo), so any stone-chip preview would
  diverge.
- `blade_turned` is client-local and one-way: toggled locally, sent as an absolute
  bool (`planet_act.rs:70-73`, codec `command.rs:89-91,265-268`), stored server-side
  per player name (`solids.rs:26,59-76`), never echoed, never saved, never cleaned
  on disconnect. Rejoin / dropped command (5/s token bucket, `server.rs:266`) →
  client preview/HUD (`hud_seen.rs:144-145`) and server cleave/notch behaviour are
  inverted until the player toggles twice. It is also read at blow time, not swing
  start (`contact_work.rs:89,223` after `strikes.rs:143-177`), so pressing Y
  mid-swing flips the pending blow.

### H5. Notched-tree canopy vanishes beyond 16 m; first notch still straightens the trunk

- `tree_view.rs:155-160`: solid-notched trees use `self.grown.get(&id).unwrap_or(&stem)`,
  but `grown` is populated/pruned within `GROW_NEAR = 16.0` m of the camera
  (`tree_view.rs:28,103-114`), and `Tree::stem_only` has no nodes
  (`trees/grow.rs:156-166`). So `notched_tree_upper` (`tree_draw.rs:188-197`) draws
  a bare rod with no branches/foliage. Step back ~20 m (or pull the third-person
  camera past 16 m) and the canopy disappears; approach and it pops back.
- Bow: rendered instanced trunks bow via `tree_skeleton.rs:31-48` (variant-seed
  RNG, cap 0.65 m, plus `u²` term and gnarl wiggle); `world_spine`
  (`spine.rs:57-73`) is a *different* bow (per-tree hash, cap 0.45 m, no `u²`/wiggle)
  with **no callers**; aim raycast (`tree_view.rs:238-262`) and server/client
  collision (`trees.rs:279` → `felled.rs:112-127`, unleaned straight boxes) use
  straight cylinders; solid promotion rings sit on the straight leaned axis
  (`contact_work.rs:343-352`). Lean now matches everywhere (verified), bow does
  not: crosshair centred on the visible bowed mid-trunk can miss the invisible
  cylinder (offset up to ~0.65 m on crooked species, vs trunk radius), and the
  first notch swaps the bowed GPU trunk for a straight solid rod — a smaller pop
  than pre-`a5c339e`, but the ADR’s “identical curved geometry / zero pop” claim
  (`docs/adr/0046…:23`) is false; there is no `creeer_sim::trees::skeleton` module
  at HEAD. `tree_canopy.rs:31-36` `stem_bow` support exists but every caller passes
  `curved=false` — a third, dead bow formula (`tree_draw.rs:74-83`).

### H6. Felling hinge pivots at the centroid, not the hinge edge; notch wood double-counted; degenerate top deletes the crown

- `crates/creeer_sim/src/solid/section.rs:74-90` returns `(self.centroid, way)` as
  the hinge pivot (line 90). The caller documents/uses it as the middle of the
  hinge *edge* (`felling.rs:67`). For a 30 cm trunk notched to 50%, the remaining
  semicircle centroid sits ≈64 mm behind centre while the back support edge is
  150 mm behind — the joint anchor is 86 mm inside the section, and the falling
  part rotates about a point mid-stump, sweeping its base corner into the stump.
  (Hinge *direction* is correct: remaining-section centroid shifts away from the
  notch. The pivot point is wrong.)
- `felling.rs:78-97`: fallen mass comes from `part_mass` (full stem from `cut.z`),
  then chips add `cut.removed()·density` — the full wedge volume, whose upper half
  lay inside the part span. The standing solid is discarded
  (`contact_work.rs:169`). A 15 cm notch in a 30 cm spruce double-counts
  ~0.5–1 kg.
- `felling.rs:98-100`: if `part_body` returns `None` (degenerate hull), `fell`
  returns *after* marking felled and laying chips — the entire top (crown) mass
  vanishes. Fell very near the crown and only chips remain.

### H7. TurnBlade on a standing tree carves a longitudinal rip that can never fell

- `contact_work.rs:89-92`: turned ⇒ `edge_local = Z` for standing trees. Saw with a
  vertical edge gives a horizontal plane normal → vertical rip plane; wedge with a
  vertical edge takes the cleave branch before notch/peel. The felling check is
  the horizontal slice at `z` (`contact_work.rs:148-173`): a vertical slit removes
  ~1–2% of slice area, utilisation stays < 1 essentially forever, while the HUD
  still reports “notch: % through” by area (`contact_work.rs:152`).

*Scenario:* press Y, then axe/saw a standing tree — a growing slit, no fall, ever,
however deep. The player has no feedback that TurnBlade is meaningless vertically
on a standing stem.

### H8. Polygon promotion silently drops mass; peel bark mass mostly destroyed; species hardcoded

- `solids.rs:15-16` `STEM_SIDES = 10`, rod promotion `sides: 8` (`solids.rs:213`);
  frustum vertices lie *on* the circle (`shapes.rs:62-67`), so cell volume is the
  inscribed polygon: 10-gon ≈ 0.935 πr² (−6.5%), 8-gon ≈ 0.900 πr² (−10%). This
  replaces analytic πr² masses (`items.rs:34`, `trees/grow.rs:207-220`). First
  committed chop on a loose stick: body mass drops 10% instantly (momentum/carry
  sink); felled log loses 6.5% plus taper sampling on ≤5 ring segments
  (`solids.rs:131-141`). Chips are computed from the polygon solid, so the loss is
  systematic and invisible.
- Peel strips: `contact_work.rs:301-312` ignores the species (`_wood`), always
  emits `"spruce_bast"`, and caps strip volume at
  1.10·0.07·0.0015 ≈ 1.16e-4 m³ ≈ 0.052 kg (`making.rs:35` `BARK` = 1.5 mm).
  A large peel can remove ≈10⁻³ m³ ≈ 0.5 kg of bark — ~0.45 kg vanishes; small
  peels clamp *up* to 0.25 m and create mass. Contrast `making::strip`
  (`making.rs:149-186`), which is mass-exact: two bark systems, one lossy. The old
  `debark_nearest_log` progression is gone (see L2).

### H9. Perf: uncached aim replay, full-history resend per cut, leaking mesh arena

Three compounding per-frame/per-blow costs, all O(history) and growing forever:

- **Aim:** `client/aim_rays.rs:54-71` decodes the `SolidSpec` and replays *every*
  cut via `SolidBody::from_spec` on each call; `client/aim.rs:176-188` calls it for
  every `Kind::Solid` in `poses()` *before* any reach/along culling (the cached
  `AimShapes` path at `:192-206` exists precisely to avoid this; `reach_of(Solid)=4.0`
  at `:81` is dead code). Same uncached decode at `held_load.rs:44-49` (every frame
  per carrier) and `sounds_things.rs:182-197`. Ten cleaved logs × 30 cuts = 20 full
  replay+clip sequences per frame, for solids up to 600 m away.
- **Replication:** every commit pushes `changed` → Despawn + full-spec Spawn to
  every viewer (`solids.rs:276,306` → `server.rs:359-366` → `session.rs:139-145,197-208`);
  each spawn re-encodes from scratch (`looks.rs:118-120` → `solids.rs:51-55` →
  `codec.rs:226-233` clones base+cuts), because `SolidBody.revision` is never read
  and is dropped by `spec()`. The cut log also grows by a `Translate` per commit
  (`solids.rs:268,297`; `ops.rs:118` pushes every changing cut) and is never
  compacted. A 200-cut log (~18 KB) starves a client’s 32 000 B/s reliable queue
  (`channel.rs:24`) for ~0.5 s+ *per strike, per viewer*.
- **Client meshes:** `solid_view.rs:103-108,165-169` calls `arena.add(...)` on every
  spec-hash change and orphans the old `MeshId`s; `MeshArena` is append-only
  (`mesh.rs:185-242`) and `take_upload` re-uploads the *entire* buffers on any dirty
  flag (`mesh.rs:260-266`, `encode.rs:66-68`). Feeding a plank through the powered
  saw (new spec ~per tick) grows the arena unboundedly with progressive stutter.
  (Hash-gating itself is correct — unchanged solids don’t rebuild — but the hash is
  still O(spec) per frame.)

### H10. Foliage atlas: suspect mip uploads, coverage blobs at distance, undisclosed shadow cuts

- **Mip alignment (suspect — needs on-device validation).**
  `renderer/foliage_atlas.rs:79-95` writes `bytes_per_row: dim*4` for dims
  256…1, i.e. 1024, 512, 256, 128, 64, 32, 16, 8, 4. Levels ≤32×32 are not
  multiples of 256, unlike every other copy path in this renderer
  (`readback.rs:28` pads via `next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)`).
  If the backend enforces 256-byte texel-copy row alignment, levels 3–8 are
  rejected/zeroed; the shader selects them beyond ~15–30 m
  (`foliage_cutout.wgsl:52` LOD from footprint), so foliage could vanish at
  distance while trunks remain. Not proven by reading alone — check the validation
  log — but the code violates the renderer’s own convention.
- **Coverage rescale (verified logic risk).** `foliage_atlas.rs:140-156` binary-
  searches alpha scale for coverage ≥0.5 per mip, sequentially from the previous
  (already boosted/clamped) mip, floored at 0.5× (can never reduce coverage), with
  no rescale below 4×4; runtime keeps texels ≥0.45 (`foliage_cutout.wgsl:54`).
  Thin needle gaps fill in texel-by-texel: conifer/pine cards at ~20–40 px become
  solid fronds/blobs instead of the old SDF’s bounded dilation
  (`pad ≤ 0.095`). At 1×1 the card is all-or-nothing.
- **Seed collapse.** Bake seed is fixed (`foliage_atlas.rs:168`, `0.37`); runtime
  uses the per-card seed only as a mirror flip (`foliage_cutout.wgsl:50-51`).
  Every card of a species on every tree is the same silhouette or its mirror —
  obvious repetition in close crowns. (Also `leaf_hash` port differs from WGSL:
  Rust `fract()` truncates toward zero, so `abs(fract(n)) = 1 − fract_wgsl(n)` for
  negative sine — visual-only, but not the claimed faithful port; see D2.)
- **Undisclosed shadow regressions bundled into the “perf rescue”:**
  farthest cascade casts *no* foliage at all (`mesh_gather.rs:132-135` —
  contradicts ADR-0046’s “all four cascades”); caster sunward range clamped to
  ≥90 m while the ortho/depth range still spans `CASTER_RANGE = 500`
  (`shadow.rs:190-195` vs `:167-168`); default `ShadowQuality` moved
  High→Medium, halving default cascade resolution 4096²→2048²
  (`shadow.rs:20-29`). Any before/after `--play-bench fell` comparison conflates
  these with the atlas/Early-Z gains; ADR-0046 (lines 16, 21-22, 45-46) discloses
  none of them, nor the single-threaded startup bake cost (256²×4 layers×4
  subsamples ≈ 1.05M `eval_card` calls on the renderer thread,
  `foliage_atlas.rs:163-193` — plausibly 1–2 s+ release, worse in debug/debug-test
  harnesses that construct a renderer per test).

---

## Medium

### M1. Bore “radius” is the apothem; “full-through” cuts become infinite planes; partial extents arbitrarily rotated

- `ops.rs:332,338-341` (`bore_planes`): planes `dir·x ≤ dir·point + radius` put
  flats at `radius`, vertices at `radius/cos(π/n)`. For the 8-sided work-plan
  auger (`work.rs:130,140`) removed area is 3.31r² vs the πr² in the energy
  budget (+5.5%), corners 8% beyond bit radius; 5 sides is +15.6% area, 24%
  overshoot; a requested 4-sided bore silently becomes a pentagon (sides clamped
  5..12).
- Saw switches to `extent=None` at `reach ≥ 0.45·bounds_diag`, cleave at
  `0.22·bounds_diag` (`work.rs:184,235`), ignoring computed reach: a 95 J axe on a
  1.2 m log (reach 0.61 m ≥ 0.27 m) splits the full length (actual 0.288 m² vs
  0.134 m² budget). Partial extents use `any_orthonormal_vector(normal)`
  (`ops.rs:306-311`), so the square footprint is arbitrarily rotated in the cut
  plane — reach along `into` varies up to √2× plan and the preview guide line
  (`work.rs:201`) understates the footprint.

### M2. Wedge angle forced ≥45°, tool hardness ignored on wood, energy/geometry models disagree

- `work.rs:285-287`: `half_angle = (0.5·angle).clamp(0.30,0.55).max(π/8)` forces
  every wedge to ≥45° included: a 10° chisel carves a 45° trench (mouth
  ≈2·depth·tan22.5° vs 2·depth·tan5°), while `vol_budget` uses the *original*
  angle’s tan (`work.rs:211-212`) — geometry and energy model disagree.
- No wood branch compares `tool.hardness` to `mat.hardness` (only non-wood
  chip/auger do, `work.rs:127,155`): a soft wooden/lead wedge cuts oak identically
  to steel at equal energy/angle/radius. The `HARDNESS_RATIO=0.25` gate itself is
  correctly applied where used (`strikes.rs:247-248`, `making.rs:93-98`), but
  striker/rock fallbacks (3.5e7 / 1e9) operate on invented numbers when a material
  is missing from the density table (`contact_work.rs:46`, `making.rs:90-92`).

### M3. Severance tolerances misclassify real kerfs and strands

- `section.rs:16-18,232,251`: `TOUCH_EPS = 2e-4` m treats gaps ≤0.2 mm as
  connected; `MIN_LINK_AREA = 1e-6` m² (1 mm²) treats smaller shared faces as
  disconnected. `plane_slab` floors kerf at 0.2 mm (`ops.rs:299`).

*Scenario:* a log sawn with a 0.15 mm-kerf blade is geometrically severed but
`connected_components` returns one body — it stays rigid and floating. Conversely
a visible 0.8 mm² holding strand is dropped and the piece falls early.

### M4. Mech saw: stale accumulated depth, magic kerf/blade, per-tick entity churn

- `solids.rs:326-333`: `saw_cuts[id] += hit.cut_depth` never decays; reset only on
  split/removal. `solids.rs:346-356`: `through = depth ≥ span·0.45`, `kerf = 0.003`
  hardcoded; blade contributes only position/axis (radius ignored — a 10 cm blade
  “through-cuts” a 1 m log with an infinite plane). Hand-saw kerf is 0.0022 from
  data (`tools.rs:52-53`): two kerf constants, two through-criteria, separate from
  `plan_cut` Saw.
- `solids.rs:361-366` + `laid.rs:36-48`: chips `lay()` a **new entity every changed
  tick** (no heap merge, unlike digging’s `heap_on`); `ensure_solid` clones the
  whole `SolidBody` per hit and `commit_solid` rebuilds hulls/components per tick.

*Scenario:* graze a log 3 cm, walk away for a session, brush the saw once — depth
jumps past threshold and the log halves instantly. Feed continuously: ~60 new chip
entities/sec plus full hull rebuilds at tick rate.

### M5. Reach exemption accepts any interior point; generic raycast miss is silent after impulse

- `reach.rs:144-148`: `on_solid_notch = contains && dist <= ON+gone`; signed
  distance is negative inside, so *every* interior point (arbitrarily deep)
  passes for solids. A buggy/cheating client sending `at` = body centre is
  accepted; `contact_work.rs:218-220` then builds ray origins inside the solid
  and applies the cut at an exit face.
- `contact_work.rs:218-220`: two fixed back-offs (0.45/0.8 m) along the
  server-recomputed `way`; miss ⇒ `None`. Impulse was already applied
  (`strikes.rs:235`); `None` falls to `broken_by`, silent for non-brittle wood.
  A glancing strike on a curved log side (server `way` tangential) shoves the log
  with no chip, note, or wear — and the client’s aim direction is discarded
  server-side (only the point is sent), so the player cannot correct it.

### M6. Standing-solid frame mixing (bow, gravity, swing-start reach)

- Rings are straight `(0,0,h)` in the leaned frame (`contact_work.rs:341-352`);
  rendered spine bows up to ~0.45 m (`spine.rs:68-73` formula; mesh up to 0.65 m).
  First blow straightens the lower trunk by up to ~0.1–0.2 m at reachable heights.
- `load_at` is computed in the unleaned tree frame (`trees.rs:122-128`, wind=ZERO
  is correct — load is COM-derived) but consumed in leaned slice coordinates
  (`section.rs:178-182`) with gravity assumed along local Z. Gravity tilt
  (≤~3.6°, `spine.rs:38-43`) over ~7 m COM height mis-states eccentricity by up
  to ~0.4 m — a few % utilisation error, hinge-direction noise for near-straight
  trees. Legacy azimuth is likewise chopped leaned but hinged standing
  (`contact_work.rs:128,134` vs `:160-168`); numerically small (lean ≤0.064 rad).
- Swing-start reach uses the unleaned axis (`felling.rs:39-45`); contact re-checks
  leaned. Borderline swings are accepted then silently whiff (`strikes.rs:176-177`).

### M7. Standing solid is capped at the first strike’s height

- `contact_work.rs:94-98` creates the standing solid once (`or_insert_with`); its
  top is fixed from the first `z`: `cut_top = (z+1.3).min(height).max(2.2)`
  (`:341`, mirrored client-side `tree_draw.rs:176`). `TreeCut.z` is likewise frozen.

*Scenario:* notch at 0.8 m (top ≈2.2 m), then saw the same tree at 2 m — raycast
from `z=2` misses the 0..2.2 m solid → silent `None` (no note), preview likewise
blank.

### M8. Small-section maths: absolute thresholds return infinite utilisation

- `section.rs:54-57`: `det ≤ 1e-18` (m⁸) returns `INFINITY` regardless of load.
  For a disc, det≈I², I=πr⁴/4 → any r ≲5.9 mm section (or a 1 mm plank edge
  section) has utilisation ∞ even at weight 0. `hinge` (`:80-86`) has the analogous
  absolute `1e-24` fallback substituting `ecc` for `I⁻¹·ecc` on tiny sections.
- `clip.rs:152-161` (`raycast`): origin-inside (or zero direction) returns a
  phantom zero-distance hit with the nearest-infinite-plane normal instead of
  `None`; `plan_cut` then treats an interior point as a surface hit. Callers
  normally raycast from outside, hence medium not high.
- `ops.rs:306-311` partial-extent rotation is covered in M1.

### M9. Hull merging fills voids; cell growth and O(n²)/O(n³) costs per commit

- `mod.rs:256-280,319-327` (`physics_hulls` merge): pairwise cost is bounding-box
  volume, not hull volume, so cells around a bore/notch merge into a hull whose
  chord face partially plugs the hole in collision while the visual hole is open.
  (Mass is *not* double-counted — see Verified.)
- Cell count is only a soft cap (`ops.rs:115-117`); `coalesce_cells`
  (`shapes.rs:129-145`) merges only strictly-convex coplanar pairs, so a 60+-ring
  stem can never coalesce (ring kinks are non-convex) and pays the O(n³) >8-cell
  merge on every spawn/commit. `connected_components_raw`
  (`section.rs:105-113`) is O(n²·F²) with per-pair allocations plus full cell
  clones (`:125`). Repeated bores/wedges grow cells monotonically; all of this
  re-runs on every `commit_solid` strike — compounding H9/M4.

### M10. Two wear laws; trip-hammer energy uses a magic mass

- `contact_work.rs:123,255`: contact wear `E·1e-12 / max(H/1e9, 0.1)` ≡
  `1e-3·E/H` (clamped below H=1e8), with no target-hardness/abrasion factor —
  unlike the codebase’s Archard `dig::wear` (`dig.rs:103-127`, K=3e-3 scaled by
  mineral abrasion vs head hardness; steel-on-wood should be soft-abrasive
  ≈0.02×, `dig.rs:37-38`). Same order of magnitude, but a second inconsistent law;
  edge blunting via `worn_tip` diverges by material pairing. (Held-tool wear *is*
  persisted correctly — see Verified.)
- `mech.rs:311-313`: trip-hammer `energy = 0.5·j²/15.0` — implied reduced mass
  7.5 kg regardless of the cam’s `hammer_mass` (`mech.rs:51-59`), plus hardcoded
  striker hardness 6e9. Knapping success on the anvil is wrong by the
  hammer/reduced-mass ratio.

### M11. `trunks_at` static-collision cache can go stale

- `tree_view.rs:381-392` (from `a5c339e`): rebuild only if avatar moved >2 m
  (`length_squared() > 4.0`) from the *stored* position, or the felled *count*
  changed. Misses: trees entering the 12 m truncation while the avatar stays
  within 2 m (camera teleport/fly near a forest — you can walk through a newly
  loaded trunk for the first ≤2 m); felled-set identity swaps at constant count;
  cell regather on terrain edit (`update()` clears cells, `:90-93`). Notch-only
  changes legitimately need no rebuild (`trunk_shapes` keeps full height until
  felled). Cumulative movement does trigger correctly, hence medium-low.

### M12. Preview overhead: double target computation, per-frame tree clones, one-frame flicker

- `solid_view.rs:65-68` computes `planet_aim::target` (allocates loose-things Vec,
  scans kinds + all loaded trees), then `hud.rs:78` computes it again; preview
  runs before tool/mode checks. First-person eye-follow moves the camera between
  preview (`planet.rs:201`) and HUD (`:283`), so `planned` can describe last
  frame’s object while the prompt names the new one — one-frame verb flicker at
  object edges.
- `tree_view.rs:122-136` (`find_standing`) linear-scans and returns a *cloned*
  `Tree` (or `forest.grow()`s it past 16 m); `solid_view.rs:161` calls it every
  frame per notched tree and discards the value. Dozens of notched trees walked
  away from = dozens of full procedural `grow()`s per frame at 60 fps. Plus
  per-frame `.cloned()`s of standing/entity solids and `from_base` allocations in
  preview (`solid_preview.rs:47,97,101-137`).
- Assorted preview inaccuracies: 4.0 m cap from the *camera* (`solid_preview.rs:71,147`)
  starves pulled-back third-person targets in hand reach; `draw_plan_lines`
  (`:179-192`) lifts along the centre normal only, so tangent endpoints float/sink
  on curved bark (worst for peel cross-lines on thin trunks); body-preview `into`
  is camera-forward vs server swing-plane `way` (`strikes.rs:210-219`).
  (`plan_cut` itself does no clipping/allocation — preview planning is pure.)

### M13. Surface/matter double source of truth — carved wood simulates as steel

- Replication matter comes from the physics body (`replicate.rs:55-59,87-96`)
  while spec bytes carry their own material/density (`solid/codec.rs:248-283`).
  After `commit_solid`, `body_for_solid` (`solids.rs:39-46`) hardcodes
  friction/restitution and never sets `body.surface` — it stays `Surface::STEEL`
  (`creeer_physics/.../body.rs:91-93`). A carved spruce plank replicates and
  simulates with steel surface parameters. On promotion-without-commit, matter
  mass (old body) and spec mass (polygon approximation) also disagree (see H8);
  HUD uses `sol.matter.mass` (`hud_seen.rs:203-207`), sounds mix spec material
  with matter mass (`sounds_things.rs:189-195`).

---

## Low / leftovers (incl. half-removed deletion)

### L1. Dead and duplicated code kept for old saves/tests

- `tree_draw.rs:212-276`: `standing_cut_stem` notch branch unreachable — sole
  caller passes `None` (`tree_view.rs:175`). ADR-0046 line 32 lists
  `standing_cut_stem` as deleted; the stump path still uses the function, the
  notch construction (~65 lines) is dead. `a5c339e`’s `active_notch_marker` was
  deleted in `7571bdc`, so legacy notch-only trees (after save/load, C1) render
  intact while the HUD still says “notch N % through” (`tree_view.rs:289-296`) —
  the notch abruptly appears after the next blow.
- `world_spine` (`spine.rs:57-74`): no callers. `stem_bow`/`curved` branch
  (`tree_draw.rs:74-83`, `tree_canopy.rs:31-36,99-103`): both callers pass `false`.
- `SolidBody.revision` (`mod.rs:124-125`, bumped `ops.rs:119`, `section.rs:166`):
  never read, dropped by `spec()`; mesh rebuilds key on an FNV hash instead.
- `bark_fraction` (`mod.rs:202-214`): production-dead (only `tests.rs:164-175`)
  and itself counts internal ring-interface faces as CutWood, understating
  exterior bark (a 10-ring short stem reads ≈0.5 despite 100% bark exterior).
- `reach_of(Solid)` / `shape(Solid)` dead branches (`aim.rs:81,102`);
  `mech_view.rs` `custom: Option<MeshId>` plumbing always `None`
  (`mech_view.rs:132,150,158,174,208`); `WorkKind::Bore` preview label unreachable
  via catalogue profiles.
- Duplicate logic: `lay_chips` (`felling.rs:123-141`) vs `lay_wood_chips`
  (`contact_work.rs:284-298`) — same Bulk constants, different density source.
  Tool resolution triplicated with different `None` behaviour:
  `work_tool_of` (`contact_work.rs:28-58`), `striking_edge` (`felling.rs:53-65`),
  `digging_head` (`digging.rs:130-138`), swing (`strikes.rs:163-175`) — e.g. saw
  works in the first, is `None` in the second (H3).
- `trees.log` never drained (`trees.rs:32,209-216`; pushed per blow
  `contact_work.rs:136` and in `fell` `felling.rs:92`) — unbounded growth on a
  long-lived server (pre-existing; dedup only at read). `blade_turned` entries
  never removed (`solids.rs:26,59-61`) — a rejoining same-name player inherits
  stale orientation. `wields`/`looks` not saved (`save.rs:94-125`) — pre-existing,
  but now adjacent to unsaved `blade_turned`.
- `notch_tree` staging helper (`spawn.rs:63-83`) replaces any live standing solid
  with a legacy replay and ignores `z` mismatch for existing cuts — test-only but
  `pub` on `ServerWorld`.
- `capsule_ray` div-by-zero (`aim_rays.rs:42-46`) degrades
  NaN→`None`, no panic. `work_tool_of` unknown-index fallthrough
  (`contact_work.rs:29-37`) unreachable with current `set_wield` validation
  (`looks.rs:141-143`) but brittle if tools ever reload.

### L2. Debarking state is vestigial; draft “Carve” is a dead end; binding rename loses rebinds

- `trees.debarks` is never set any more (only carried on split, `felling.rs:288,306`,
  removed `trees.rs:260`); `TreePart.debarked` stays 0, was never in `SavedTrees`,
  and solid promotion therefore always sets `bark=true` (`solids.rs:129`). The
  field/codec remain (`entity.rs:170-171`, `entity_codec.rs:69,145` — correctly
  wired), HUD % prompt deleted (`hud_seen.rs:198-202`). Partial debark collapses
  to a whole-stem bool at promotion. Player presses Strip aiming at a felled log
  holding nothing → “hold a branch… or graze bark with an edged tool”
  (`making.rs:152`); top-of-log grazes notch instead of peeling.
- Draft paper “Carve” tool: `draft_ui/bars.rs:66,87-111`, `mod.rs:56-57`,
  `canvas.rs:155-156` still maintain `carve_pattern`, but its only consumer
  (“Clamp on Jig”) was removed and nothing else reads it; patterns aren’t in saved
  folios either. The player can draw a gear pattern that goes nowhere.
  (`draft_ui/carve_draw.rs` is a separate live paper renderer — not a leftover.)
- Binding id `cycle_lumber_op` → `turn_blade` at the same enum slot
  (`bindings.rs:57,179`) violates the “id never changed” invariant
  (`bindings.rs:90-91`): a custom CycleLumberOp rebind is dropped as unknown
  (`bindings.rs:331-349`) and default Y restored. Related: `action_wheel.rs:1-3`
  doc still says “Carving Jig”; sector subtitle `"(Y)"` (`:39`) is hardcoded,
  ignoring remapping — bindings are supposed to be the single source
  (`bindings.rs:1-9`).
- No other dangling `Lumber*`/`Woodworking`/`carve_ui`/`lumber_ui` references
  remain in `crates/` or `data/` (grep clean; only historical docs mention them).
  Note the brief’s premise that `mech_ui.rs` was deleted is wrong: it exists and
  is wired (`planet_view.rs:75,153`); `7571bdc` removed only its carved-tool pieces,
  cleanly (see Verified).

### L3. Codec laxity — corrupt specs become ghost solids instead of errors

- `crates/creeer_sim/src/solid/codec.rs:58-81,264-283`: decode checks finiteness
  but not geometry/mass sanity. Box/Lump accept zero/negative half-extents;
  `CurvedStem` accepts non-monotonic rings, any `sides`, negative radii;
  `SolidSpec.density` accepts ≤0. `from_spec` then silently yields an empty ghost
  solid (`mod.rs:295-317` `filter_map`s failed frustums — one bad ring drops both
  adjacent segments, leaving a gap) or a negative-mass body, instead of a
  `DecodeError`. Cuts with negative depth/kerf/radius are silently dropped by
  `apply` (`ops.rs:264,296-304`), so replayed cuts diverge from the decoded spec.
- Client consumers ignore trailing bytes (`solid_view.rs:207`,
  `aim_rays.rs:61-63`, `held_load.rs:45-47` use `.get().ok()?` with no `end()`
  check). Server-generated bytes are well-formed, so impact is corrupt/modded-
  server robustness only. Same-version hazards: play recordings
  (`play/record.rs:52`, VERSION=3 unchanged) — pre-commit recordings containing
  tag-31 `WorkLumber` fail the `end()` check; new v15 saves with Piece tags 2/3
  fail in old binaries as `Damaged("not a flag")` rather than a clean `Newer`
  refusal. No silent misdecode in these paths (length/`end()` checks catch them),
  but combined with C1 this means the save-version story was not thought through.

### L4. Incomplete `Kind::Solid` consumers

- Prediction: `predicted/nearby.rs:233` only predicts `Kind::Body`; solids are
  never predicted despite `replicate.rs:58` computing `predicted` for them — a
  rolling plank near the avatar lags/rubber-bands. `client/steered.rs:89-91`
  `turn_alpha` defaults to 60 for non-`Body` kinds, ignoring a held solid’s mass.
- HUD/placement: `hud_seen.rs:113-119` `kind_look` is `Body`-only → held solid
  reports wrong `hands_part`/`hands_pocketable`; `client/place.rs:259`
  `corners()` returns `None` for solids (no placement heading/support for a held
  plank).
- `people_ground.rs:221-225`: feet animation ignores solids — stand on a
  cleaved/sawn plank bridging a ditch and animated feet sink to terrain below
  (server physics stands fine).
- Powered mech saw has a placement ring but no feed-plane chalk line on the timber
  being sliced (`mech_preview.rs:81-104`, `mech_view.rs:211-223` — ring itself is
  correct).

### L5. Atlas/bake nits

- `hash_signed` uses only the low 16 bits (`spine.rs:18` and the duplicate in
  `tree_draw.rs:69`, `x & 0xFFFF`): 65 536 distinct outputs. Visually negligible
  (lean pair collision ~1/65536² per pair), but there are two copies and
  `tree_view.rs:327` still uses the client one for tone while lean/bow use the sim
  one — any future edit to one silently desyncs tone from lean. They are currently
  byte-identical.
- Derivatives recomputed after `discard` in the new `shade_opaque` split
  (`mesh.wgsl:190-219`): WGSL derivatives in non-uniform control flow (post-dither
  partial quads) are undefined; possible bark footprint artifacts on fading
  trunks. Flagged as spec risk, not a proven artifact on the dev driver.
- Bake startup cost and seed collapse are covered in H10. `foliage.wgsl` octave
  trim (3→2) and the `surface.wgsl:306-308` footprint gate are visual-only /
  essentially no-op respectively (every reachable bump frequency already fades by
  footprint ≈0.008). `mesh.wgsl:4,343` and `foliage_cutout.wgsl:2-3` comments are
  stale (entry-point names; “match bit-for-bit” — shadow derivatives are in shadow
  texel space, so silhouettes legitimately differ).

---

## Principle 14 assessment — what “unified” actually shipped

ADR-0046’s decision (§3) promises one `ContactWork` pipeline for “cutting, felling,
limbing, bucking, riving, hewing, sawing (hand and powered), bark peeling, rock
knapping, and trip-hammer strikes”. What exists at HEAD:

| Activity | Actual path | Unified? |
|---|---|---|
| Hand cut/saw/cleave/peel on clean logs & standing trees | `contact_work.rs` → `plan_cut` | Yes (modulo H1/H2/M2) |
| Limbing / bucking crowned logs | `felling.rs:147-343` (moved `bucking.rs`), precedence first | **No silo** — saw-blind, no wear, invisible progress (H3) |
| Built members | `unbuilding.rs:84-137` via `cut_member` | **No silo** — same defects (H3) |
| Powered saw | `solids.rs:313-379` separate kerf/threshold/chips | **No silo** (C5, M4) |
| Knapping / trip-hammer | `making.rs:76-146` + `mech.rs:313` | **No silo**; generic stone Chip unreachable (H4) |
| Bark peel (strike) vs strip (held) | two systems, one lossy (H8) | **No** |
| Client preview | per-representation special cases + name substring (H1) | **No** — and preview/server divergence is the player-visible symptom |
| Creative tools 1–4 | still catalogue `wields` | Claim false (H4) |

The deletions themselves are mostly clean (no dangling code/data references — L2),
but the replacements for limb/buck, member-cutting, mech-saw, and knapping were
*not* made; the old silos were moved or kept and the generic path was layered
underneath. That is exactly the “player reports it feels buggy” shape: the same
verb behaves differently depending on which invisible silo intercepts the blow
(saw works on a clean log, “bruised” on a crowned one; wear accrues on one, not
the other; TurnBlade ignored on crowned logs).

---

## Determinism

Overall clean in the reviewed sim/server paths — this is **not** a determinism
regression:

- No `f32`, `HashMap`, or `HashSet` in `solid/` (grep-verified); `BTreeMap` edge
  dedup (`clip.rs:217`), stable `sort_by` with `total_cmp`, `creeer_math::det`
  libm trig throughout (`clip.rs:334`, `section.rs:345-346`,
  `contact_work.rs:128`, `felling.rs:189`). `std::f64::consts::PI` uses
  (`work.rs:130`) are exact-constant multiplies, not trig. Codec `f64` decode
  enforces finiteness; cuts/rings/components keep Vec order; server registries
  are `BTreeMap`s, so spec bytes are a pure function of the solid.
- Nits (low): (D1) `DQuat::from_rotation_x/y/z` (`solids.rs:218`,
  `spine.rs:42,47,53`) goes through glam’s std sin/cos rather than
  `creeer_math::det` — pre-existing engine-wide pattern, 1-ulp cross-platform
  variance, quantised to clients; negligible impact but technically off-rule.
  (D2) Foliage atlas bake uses CPU `f32` `sin`/`sin_cos`/`powf`/`atan2`
  (`foliage_atlas.rs:196-198,214,222,277`): visual-only (never replicated), but
  near `leaf_hash` fract discontinuities a 1-ulp sine difference flips a hash by
  O(1), and with the single fixed seed (H10) that one baked pattern is everywhere.

---

## Physics-not-real summary

| Finding | Rule | Where |
|---|---|---|
| Min-size clamps cut regardless of energy | Work invented (~17× example) | H2 (`work.rs:131,159,183,234,300`) |
| Full-through → infinite plane | Area up to ~2× budget | M1, H2 |
| Bore apothem≠radius | +5.5% (8-sided) volume unpaid | M1 |
| Wedge angle forced ≥45°; hardness ignored on wood | Geometry≠energy model; soft tools = steel | M2 |
| Polygon promotion | −6.5% log / −10% rod mass at first cut | H8 |
| Peel strips | Up to ~0.45 kg destroyed; always spruce bast | H8 |
| Crowned-limb partial volume | Created at branch spawn | H3 |
| Felling | Notch upper half double-counted; degenerate top deleted | H6 |
| Mech saw | Crown mass deleted; stale depth halves logs | C5, M4 |
| Contact wear vs `dig::wear` | Second inconsistent wear law | M10 |
| Trip-hammer | Magic 7.5 kg reduced mass | M10 |
| Severance tolerances | 0.15 mm kerf “connected”; 0.8 mm² strand dropped | M3 |
| Surface defaults | Carved wood simulates as STEEL | M13 |

Correct physics worth keeping: section-modulus felling (`σ = M/W`, I-matrix
inverse, hinge direction toward notch — verified, modulo pivot point H6 and frame
mixing M6); crowned-buck kerf mass-exactness (`felling.rs:313-343`); held-tool
wear persistence (below).

---

## T1. Tests that mask the bugs above

`crates/creeer_sim/src/solid/tests.rs` and
`crates/creeer_server/src/world/contact_work_tests.rs` pass (presumably — not run
here) while asserting tautologies:

- “Exact mass conservation” (`tests.rs:94-95`) asserts
  `v0 == v_after + Σ removed_volume`, but `removed_volume` is *defined* as
  `before − after` (`ops.rs:120-124`) — any over/under-deletion satisfies it.
  This is the direct reason C4’s whole-face peel and H8’s polygon loss are
  invisible to the suite.
- Bore test (`tests.rs:205,211-218`) checks no expected hole volume/through-raycast;
  peel test (`:167-176`) uses the 1 m cell that exposes C4 and asserts only
  `removed > 0`; hull test (`:289-318`) only counts hulls with
  `about≈centroid≈0` (symmetric bores), so translation errors would pass; work
  tests assert only `WorkKind` enums, never depth/kerf/extent/line values — H2/M1/M2
  are untestable as written.
- Slice moments exercised only on a y-symmetric notch (`I_uv≈0`), so an `I_uv`
  sign error would pass; area asserted loosely (`tests.rs:55-56`, with a wrong
  “10-sided” comment for 12 sides). Genuinely independent checks exist only for
  box volume/inertia (`tests.rs:19-26`) and plane kerf volume (`:120-121`), plus a
  codec round-trip (`:128-140`, volume/cell-count equality — no trailing-byte or
  both-edge cases, L3/C1b).

---

## Verified correct (do not re-litigate)

- **Lean algebra:** `mesh_turn` (`spine.rs:46-48`) is algebraically identical to
  pre-`a5c339e` instanced lean (same hash inputs `seed^0x11/0x29`), and
  `leaned_stem_turn = mesh_turn * Rx(−90°)` (`spine.rs:52-53`) applied exactly
  once in every path checked (instanced, cut stem, aim, upper-trunk, server
  solid, preview, solid view). No double-lean, no sign/order regression. The
  mismatch is bow/collision only (H5).
- **Entity codec split is faithful:** `entity_codec.rs` preserves every wire
  tag/order of the old inline impl (Body 0/1/2 + matter order, Character 3,
  Structure 4 incl. `tenths`, Segment 5, Tree 6 incl. `debarked`, new Solid = 7
  appended, no renumbering). `TreeCut.solid` appended last; reused wire byte 31
  (`WorkLumber`→`TurnBlade(bool)`) and new Solid kind are gated by
  `PROTOCOL_VERSION 36→37` + renet `PROTOCOL_ID` + server equality — old/new
  clients cannot misinterpret. Endianness/field order in `SolidSpec`/`Piece`
  codecs matches structs; LEB128 counts bounded by remaining bytes
  (`creeer_math/codec.rs:287-293`).
- **Old-save piece tags 0/1 preserved** (`items/codec.rs:41-45,83-95`) — the C1
  breakage is missing solids state, not a misdecode of existing items.
- **Solid geometry core:** box/frustum winding CCW-outside (`shapes.rs:27-44,80-107`,
  frustum side quads planar under shear/taper); tetra-fan volume/centroid and
  `inertia_about` (`clip.rs:61-72,87-101`, matches physics `Hull::centre`);
  split cap orientation and right-handed `sort_cap_ring` (`clip.rs:200-201,295-304,334`);
  wedge/bore/slab plane signs (`ops.rs:271-281,301,342-343`); shoelace +
  second-moment + parallel-axis section maths (`section.rs:195-219`), 2×2 inverse
  (`:54-65`), half-open seam rule (`:312`); connectivity anti-parallel offset/reverse
  signs (`section.rs:232,249-250`); hull mapping `hull.about(about − centroid)`
  (`mod.rs:246,278` vs `hull.rs:90-91,192-196`) correct, and merged-hull volume
  does not double-count mass (server passes explicit mass/inertia from
  `mass_properties`); `shapes.rs:170-191` Hull→cell inverse correct.
- **Commit transfers:** rigid-body point velocity `v + ω×r` for kept/split
  fragments (`solids.rs:271-272,302-303`); holders released on split
  (`:285-293`); TreePart ring offset `−centre` matches part COM frame
  (`solids.rs:128,138` vs `felling.rs:353-362`); rod `Ry(+90°)` direction correct
  at commit (C6 is about uncommitted persistence).
- **Atlas wiring:** layer mapping kind 6/7/8/9→layers 0/1/2/3
  (`foliage_cutout.wgsl:49` vs bake `foliage_atlas.rs:290-368`); channels
  `(alpha, tone, is_twig, vein)` in RGBA read consistently
  (`foliage_cutout.wgsl:54` → `foliage.wgsl:19-36`); UV orientation no flip bug;
  shadow *and* prepass really sample the atlas (palette bind groups in
  `shadow_pass.rs:192-200,330-333`, `targets.rs:137`, `mesh_pass.rs:351-361`);
  fade≥0.995 solid routing thresholds agree CPU/GPU incl. sRGB round-trip
  (`mesh_gather.rs:113,166`, `foliage_cutout.wgsl:23,39`). `foliage_cutout.wgsl`
  is not dead — it now provides discard helpers + atlas lookup to all pipelines.
- **Wear persistence (held tools):** `wear_head` mutates the held piece
  (`digging.rs:145-159`), `wear`+`edge` codec-persisted
  (`codec.rs:38-44,82`), `items.bodies` saved (`persist.rs:128-130`). Catalogue
  tools exempt by design (`digging.rs:142`).
- **No dangling deleted-system references** in code/data (L2); `mech_ui.rs` was
  *not* deleted and remains wired (its carved-tool removals are clean);
  `draft_ui/carve_draw.rs` is a live separate renderer. Mech saw placement
  ring/plane math correct (`mech_preview.rs:81-104`). Sounds for `Kind::Solid`
  use decoded material/bounds (`sounds_things.rs:182-197`). Client solid mesh
  cache hash-gating prevents unchanged-rebuild churn (H9 caveat: arena leak +
  O(spec) hash/frame). Standing preview/server `cut_top` formula and
  `STEM_SIDES=10` agree (`tree_draw.rs:176` vs `contact_work.rs:341`).
  `7571bdc`’s `tree_mesh/tree_boughs/tree_foliage` changes are pure renames
  (`CrownOutline → CrownProfile`).

## Suggested fix order (for the lead; not implemented here)

1. **C1** — persist solids (bump `Save::VERSION`, add section + migration/refusal),
   and decide `blade_turned`/`debarked` save story. Until then every other fix
   evaporates on reload.
2. **C2** — replace `clamp(min, …)` with `min(max)`-safe helpers
   (`clamp` to a non-inverted range) in all five sites; add small-solid tests.
3. **C3/C4** — distinguish “disjoint” from “dust-culled” in `split_cell` results;
   bound peel by a local extent box and never drop a cell on `(Some, None)`.
4. **C5/C6** — gate mech-saw promotion on kept-branches like the hand path;
   stage rod promotion (rotate only inside `commit_solid`, or roll back on
   no-change).
5. **H1/H3** — either delete the limb/buck + member silos onto `plan_cut`
   (fixing saw-blindness/wear/visibility together) or wire preview through the
   *same* precedence and inputs the server uses (aim origin, reduced-mass
   energy, real material/profile/geometry). Fixing preview alone without the
   silos just makes the lie consistent in one more place.
6. **H2/M1/M2** — clamp minima must be energy-floored, not absolute; make
   full-through thresholds and bore radius area-exact; stop forcing wedge angle.
7. **H9/H10/M9** — cache aim solids by revision, delta/compact replication,
   arena eviction; then re-measure the forest bench with shadow quality held
   constant so the atlas win is honest. Validate mip uploads on-device (H10).
8. **T1** — replace tautological conservation asserts with analytic expected
   volumes (bore hole, peel patch, polygon areas) before trusting the suite as a
   gate for any of the above.

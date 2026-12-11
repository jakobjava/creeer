# Bug hunt — bond-graph (ADR-0059: `solid/bonds*.rs`, `solid/body.rs`, `solid/ops_planes.rs`, server `world/solids_sever.rs` + `world/solids.rs`, `save/solids.rs`)

Scope per brief: derived internal bonds, the structural tick, sever/commit on the
server, the `SOLI` save section and spec codec, and the plane builders in
`ops_planes.rs`. Not repeated (already recorded, `docs/future-improvements.md`
lines 69–75 and ADR-0059 Limits): 0/1-only damage with no cohesive softening,
scatter re-rolling after a clip renumbers cells, external bonds not partitioned
at a split, tick pricing bond-row stations only, and forest tick gating (the
16–39 ms/200-stem sweep). Tick wiring into `step` and hinge bonds are W3-9,
not reported as missing.

## 1. Severed-bond state is dropped by the spec, so a non-splitting sever resurrects across save/load and resync — desync, confidence medium

- **Where:** `crates/creeer_sim/src/solid/mod.rs:183-184` (`severed` "Transient …
  excluded from spec, cleared by cuts"); `crates/creeer_sim/src/solid/codec.rs:357-379`
  (`spec()` does not encode it, `from_spec` starts empty); server save path
  `crates/creeer_server/src/world/persist.rs:204-207,93-98` (save/load goes
  through `spec()`/`from_spec`); commit retaining the marks on the server:
  `crates/creeer_server/src/world/solids.rs:294-320` (single-component path
  stores the clone — `recenter()`/`translate_cells` in `solid/body.rs:66-87`
  never clears `severed`). The tick authors already treat exactly this
  divergence as a bug class (`bonds_tick.rs:28-32` discards non-splitting
  severance sets so "a caller applying them and committing one piece would keep
  server-side damage the spec drops"); the hole is a direct `SolidCut::Sever`
  applied and committed outside the tick, which that guard does not cover.
- **Failure:** four cells in a 2×2 block (each bonded to two neighbours). Apply
  `Sever{a,b}` for one shared face and commit: the graph stays one piece
  through the other path, so the server stores the solid with that bond at
  `damage = 1` (`structural_severances` then excludes it, `bonds_tick.rs:60`),
  and a `Sever` cut note tells clients the same. Save and reload (or a client
  rejoining/resyncing from spec): `from_spec` derives the bond intact. The same
  world now prices that face as load-bearing again — a load that severed before
  the save no longer does, and vice versa. Should: identical bond state after
  load (LAWS 10), i.e. either the severed set is part of the spec/save, or a
  non-splitting sever is refused/cleared at commit on every side at once.
  Today no production caller applies a bare `Sever` except the tick helper
  (`solids_sever.rs`, dead-code until W3-9, and the tick guarantees a split),
  so this is latent — but it is precisely the W3-9 hinge-bond path's state
  representation.
- **Fix sketch:** encode the severed set in `SolidSpec` (sorted pairs, trailing
  field with the v20/v21 version-gate pattern), or clear-and-refuse:
  `commit_solid` single-component path rejects a severed set that did not split.
- **Test:** `a_non_splitting_sever_survives_a_spec_round_trip` — 2×2 cell block,
  apply one `Sever`, assert `from_spec(solid.spec()).bonds(&law) == solid.bonds(&law)`
  (damages included); and the same through `to_save`/`from_save`.

## 2. `apply(SolidCut::Sever)` accepts pairs that share no face, yet reports a change and bumps revision — desync, confidence medium

- **Where:** `crates/creeer_sim/src/solid/ops.rs:32-40` (marks any sorted pair,
  `changed: true`, revision +1, no validation); `crates/creeer_sim/src/solid/bonds.rs:91-94`
  (`note_severed` inserts unconditionally). The server helper even asserts on
  the unconditional result: `crates/creeer_server/src/world/solids_sever.rs:45`
  (`debug_assert!(applied.changed …)`).
- **Failure:** apply `Sever{99,100}` (or a pair of cells that merely touch at an
  edge) to a two-cell stem. Result: `changed = true`, revision advances, the
  bogus key sits in `severed` until the next geometric cut — and, once finding
  1's state is ever persisted or a cell renumbering lands differently on a
  resynced client, that key can name a real face. Should: a sever of a
  non-bond is a no-op/refusal like a missed wedge (`ops_planes` returning
  `None` → `CutResult::default()`), preserving the revision chain.
- **Fix sketch:** in the `Sever` arm, check the pair against the derived bond
  list (it is already computed on every commit) and return no-change when
  absent; reuse that check in `solids_sever.rs` instead of the debug assert.
- **Test:** `sever_of_a_non_bond_is_no_change` — apply `Sever{0,99}` to a
  two-cell stem; assert `!changed && revision unchanged && bonds unchanged`.

## 3. A plane cut with a non-finite point (or negative kerf) deletes cells instead of refusing — wrong physics, confidence medium

- **Where:** `crates/creeer_sim/src/solid/ops_planes.rs:56-63` (`plane_slab`
  checks `n != ZERO` and `kerf.is_finite()`, but never `point`/`extent.center`
  finiteness, and `(kerf * 0.5).max(1e-6)` turns any negative kerf into a
  2 µm kerf); the NaN then flows into `subtract_k`/`split_cell`
  (`crates/creeer_sim/src/solid/subtract.rs:43-55`, `clip.rs:209-216`): NaN
  distances make `any_pos`/`any_neg` both false, so the "neg" half returns the
  whole cell as inside and the "outside" half `Empty` for every plane — the
  cell lands in `removed`, `kept` is empty. An unbounded plane (`extent:
  None`, `aabb: None`) tests every cell, so the whole solid is consumed and
  `removed_volume` (ops.rs:109-116) books the full volume as chips.
- **Failure:** `apply(SolidCut::Plane { point: DVec3::NAN, normal: DVec3::Z,
  kerf: 0.003, extent: None, .. })` on any solid → every cell deleted, solid
  empty, changed = true. Wedge/Bore/Peel with a NaN point instead silently do
  nothing (their NaN AABB makes `overlaps_box` false for all cells), so the
  four cut primitives disagree on invalid input. Today cuts are built
  server-side from finite ray hits (LAWS 2 data), which is why this is
  medium: it is reachable the moment any caller (W3-9 tick, mech contact,
  test/play code) computes a plane from a degenerate frame, and the failure
  mode is silent matter deletion rather than a refused cut.
- **Fix sketch:** in `plane_slab` (and symmetrically `wedge_planes`/
  `bore_planes`) require `point.is_finite()`, `extent.center.is_finite()` and
  `kerf > 0.0 && kerf.is_finite()` before building planes; return `None`
  otherwise (the existing no-change path).
- **Test:** `a_plane_with_a_non_finite_point_changes_nothing` — apply the NaN
  plane above to a stem; assert `!changed`, volume and cells unchanged; same
  for `kerf: -0.003`.

## 4. Cell count has no hard bound: bond derivation is quadratic per commit and cell keys wrap at 65536 — perf, confidence medium

- **Where:** `crates/creeer_sim/src/solid/bonds.rs:104-136` (every cell pair,
  every face pair, Sutherland–Hodgman per candidate, on every
  `components_with_law` in every `commit_solid`, `solids.rs:294`);
  `crates/creeer_sim/src/solid/mod.rs:47-48` ("Soft visual cell cap");
  `crates/creeer_sim/src/solid/shapes.rs:146-162` (`coalesce_cells` stops at
  48 only while convex merges succeed — nonconvex remainders stay);
  `crates/creeer_sim/src/solid/bonds.rs:112-113` (`i as u16` truncation) and
  the `Shape::Cells` decoder bound is bytes-only
  (`crates/creeer_sim/src/solid/codec.rs:328`, `count(64)`).
- **Failure:** a heavily worked solid whose remainder is nonconvex (repeated
  bores/peels, or a stem with many ring segments) keeps hundreds of cells:
  derivation cost grows ~n²·F² per commit (ADR-0059 measured 0.45 ms at the
  48-cell cap; 480 cells is ~100× the pair count in the same tick that also
  runs coalesce's own O(n²) merge attempts with a hull build per attempt,
  `shapes.rs:164-210`). Past 65535 cells the `u16` key wraps, so two different
  pairs derive the same scatter factor and a `Sever` can mark the wrong face.
  Should: a hard cell bound enforced at decode/apply (with the excess handled
  as the sliver rule already handles dust), keeping per-commit work inside the
  tick budget (LAWS 11).
- **Fix sketch:** cap cells at `Shape::Cells` decode and in `apply` (merge or
  dust-cull down to the cap, mass-conserved), and widen the bond key or assert
  the cap at `bonds_with_law`.
- **Test:** `bond_derivation_stays_bounded_over_a_worked_solid` — bore/peel a
  stem 200 times; assert `cells().len() <= CAP` and print/assert the
  derivation+components time stays under the ADR-0059 48-cell per-call budget
  shape; plus a decode test refusing a >CAP-cell spec.

## 5. A fragment whose hulls all fail to build is silently deleted at commit; its mass never becomes dust — leak, confidence medium

- **Where:** `crates/creeer_server/src/world/solids/build.rs:18-24`
  (`body_for_solid` returns `None` when mass ≤ 1e-4 kg or `physics_hulls`
  yields no hull); `crates/creeer_sim/src/solid/hulls.rs:19-23,50-54`
  (`filter_map` drops every cell whose `Hull::new` fails — e.g. `HullError::Flat`
  for a thin clip sliver, `creeer_physics/src/world/hull_build.rs:11`);
  `crates/creeer_server/src/world/solids.rs:343-347` (fragment loop `continue`s
  past a `None` body) and `:324-325` (single-fragment `None` removes the
  entity). Nothing lays `Bulk` for the dropped mass; the caller's chip laying
  only accounts the *cut's* `removed_volume`.
- **Failure:** sever a stem so one fragment is a single flat sliver cell
  (≥ `MIN_CELL_VOL` 0.5 cm³, so `settle_slivers` kept it, but flat enough that
  `Hull::new` rejects its vertices): the fragment spawns no entity and no
  dust — its mass leaves the world. At pack densities (lightest ≈420 kg/m³)
  one minimum cell is ~2×10⁻⁴ kg, above the 1e-4 kg mass gate, so the hull
  path is the reachable one; a made-up lighter material hits the mass gate
  directly. Should: mass is conserved (LAWS 3) — a fragment that cannot become
  a body becomes `Bulk` dust of the same material at its centroid, as rule (g)
  already does for slivers inside `apply`.
- **Fix sketch:** in the fragment loop (and the single path), on
  `body_for_solid == None` lay the fragment's mass as `Bulk` via the existing
  chip/dust path instead of `continue`/remove.
- **Test:** `a_fragment_without_a_hull_becomes_dust_not_nothing` — build a
  one-cell flat solid (volume ≥ `MIN_CELL_VOL`), commit a sever isolating it;
  assert total solid + bulk mass equals the pre-sever mass to 1e-9 kg.

## 6. The save crate's legacy stem replay is dead code that has already diverged from the runtime replay — minor, confidence high

- **Where:** `crates/creeer_sim/src/save/solids.rs:71-124`
  (`standing_stem_solid`: straight-axis rings at `(0,0,h)`, analytic
  `grown.radius(h)`, notch point on the straight axis) vs the runtime twin
  `crates/creeer_server/src/world/spawn.rs:144-194` (skeleton centreline
  rings, `surface_radius`, wedge point at `centreline_at(cut.z)`). A crate-wide
  search finds no caller of the sim/save function (the header comment at
  `save/solids.rs:10-11` calls it "the one live legacy replay", but runtime
  and restore both use the server twin or the saved `SOLI` spec directly).
- **Failure:** none today (unreachable). The risk is the documented intent:
  pre-v18 migration is supposed to live in this one site (ARCHITECTURE §4),
  and whoever wires it will replay notches onto a straight stem — decimetres
  off on a bowed trunk (LAWS 4) — instead of the skeleton rings every other
  path uses. Two implementations of one pinned replay will keep drifting.
- **Fix sketch:** delete the sim/save copy and keep the single server replay,
  or make the save copy delegate to the same ring builder the spawn path
  uses; keep the wedge angle pin (both use ½·45°) in that one place.
- **Test:** `legacy_replay_matches_the_runtime_replay` — for a bowed species,
  replay the same `Cut` through both entry points and assert identical cells
  (fails today on ring centres alone, proving the divergence).

## 7. `from_spec` trusts the decoded grain verbatim; a zero or non-unit grain silently re-prices every bond — minor, confidence medium

- **Where:** `crates/creeer_sim/src/solid/codec.rs:370-381` (grain copied as
  decoded) vs the constructors' `norm_grain`
  (`crates/creeer_sim/src/solid/mod.rs:221,241,300-304`); consumer
  `crates/creeer_sim/src/solid/bonds.rs:231-239` (`cos = |n·g|` clamped —
  a zero grain gives cos = 0 for every face, i.e. perpendicular strength
  `f_t_perp` and split energy `g_split` everywhere; a half-unit grain halves
  every cos).
- **Failure:** a spec carrying `grain = Some(ZERO)` (corrupt/foreign save, or
  any future writer that skips the constructors) decodes into a solid whose
  bonds all price as cross-grain splits. Server-generated specs are always
  normalized today, hence minor/medium. Should: decode applies the same
  `norm_grain` the constructors do (zero → `None`, isotropic).
- **Fix sketch:** run `spec.grain` through `norm_grain` in `from_spec`.
- **Test:** `a_zero_grain_spec_decodes_as_isotropic` — round-trip a spec with
  `grain: Some(DVec3::ZERO)`; assert the body's bonds use `f_t_par`/`g_cross`
  (the isotropic branch), matching a `grain: None` twin.

## Checked and sound

- Bond maths: Hankinson angle/limits and the `(n·g)²` `g_c` lerp endpoints
  (`bonds.rs:224-240`) match the tests' analytics; scatter CoV algebra
  (uniform width `2·0.25·√3`) is right; overlap area/centroid signs
  (`bonds.rs:288-332`) are correct for either subject orientation.
- Tick: station slicing, centred-cell `crosses` (EPS straddle), tension-side
  ordering (`grad` uses the `[[i_vv,i_uv],[i_uv,i_uu]]` inertia convention
  consistently with `section.rs:41-55`), the split-guarantee final check, and
  the hinge mapping back to body-local are all coherent; `weight_n ≤ 0`/NaN
  and zero axis refuse rather than sever.
- Wire/save versions: `Reader::new` carries `u32::MAX` (`creeer_math/codec.rs:131-137`),
  so network specs always read external+pith; SOLI gating at v20/v21 is
  consistent between `spec_codec.rs:134-146` and its tests, including the
  pre-v20 truncated-bytes refusal.
- Commit/revision chain: the cut note carries the post-cut revision and the
  client applies at `expected = revision − 1` (`client/receive.rs:215`) —
  consecutive, with whole-shape resync on a gap; single-fragment commits of a
  staged promotion correctly fall back to `changed` (whole spec) when
  `was_solid` is false.
- `apply` volume accounting is exact-delta with sliver dust inside it
  (`ops.rs:109-116`, `settle_slivers` 255-280), severing moves no volume, and
  geometric cuts clear the severed set before renumbering matters.

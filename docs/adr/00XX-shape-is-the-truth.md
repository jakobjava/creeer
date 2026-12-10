# ADR-00XX: The object's current shape is the truth; a cut is only a message

- **Status:** Accepted (branch `agent/w3-shape-truth`, 2026-12-10; implements ARCHITECTURE.md §1.1, §4, row W3-0; amends ADR-0046 where noted). Builds on ADR-0046 (compound-convex solids), ADR-0048 (calibrated tool work), ADR-00XX solid-engine audit fixes (dust-aware subtraction). Code: `crates/creeer_sim/src/solid/`, `crates/creeer_sim/src/save/solids.rs`.
- **Context:** A `SolidBody` was its recipe plus a replayed log of cuts (`base + cuts`), and its cells were a third, derived copy. Every network send, every aim raycast and every save/load replayed the log from scratch, so load time grew with the number of cuts and bit-identical cells depended on history rather than on the object. Severed fragments kept the parent's full base and log plus a `KeepComponent` cut to select their cells — a fragment was a filter over its parent, not an object. Edited solids were not saved at all: after load an orphan physics hull remained that could no longer be cut (audit §1.9). The user decided (2026-12-10): the object is the truth, a cut is only a message.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **BSP trees** (Quake, Carmack 1996-97) | The built tree *is* the level: final convex regions and faces, no construction history | **Taken as the model.** `Shape::Cells` is the solid; history is not stored |
| **Parametric CAD feature trees** (FreeCAD/OpenCASCADE B-rep history) | A part is a recipe plus an ordered feature list, replayed to rebuild geometry; robust for parameter edits, cost grows with feature count and every feature must be re-executable | **Rejected as the stored form.** Replay cost per load/aim/send is exactly the growth this branch removes; fragments-as-filters (`KeepComponent`) are its known smell |
| **Event sourcing** (Fowler, 2005) | State is a projection of an append-only event log; snapshots are taken to bound replay | **Adapted, inverted.** Cuts remain events on the wire/in memory (`SolidCut` message, applied by one function), but the persisted/replicated state is the snapshot itself — there is no log to project |
| **Voxel destruction** (Teardown) | The voxel grid is mutated in place by each strike; the grid is the truth | **Taken in spirit.** Our cells are exact convex polyhedra instead of voxels, but the storage rule is the same: mutate the current shape, keep no history |
| **Compound bodies** (PhysX `PxRigidDynamic` with multiple shapes; MuJoCo geom lists) | A body is its current list of collision shapes; no edit history exists in the engine | **Taken.** `Shape::Cells(Vec<ConvexCell>)` mirrors this; physics hulls stay a derived ≤8-hull view |
| **Sliver elements in mesh generation** (standard FEM practice, e.g. Gmsh's element improvement) | Degenerate/sliver elements are merged into neighbours or removed during generation, never carried as independent elements | **Taken as rule (g).** After a change, sub-threshold cells merge into a face-neighbour when the union is convex, else leave as dust — mass conserved through the removed-volume accounting |

## Decision

1. **`SolidBody { shape: Shape, material, density, grain, revision }`** with `enum Shape { Recipe(SolidBase), Cells(Vec<ConvexCell>) }`. An untouched solid is its recipe (cheapest exact description); the first changing cut materialises its cells and the solid is `Cells` from then on. No cut log is kept anywhere in the new format.
2. **A cut is a message.** `SolidCut` keeps its geometric variants (`Wedge`, `Plane`, `Peel`, `Bore`) and is applied by the same `SolidBody::apply` on server and client. `apply_message(expected_revision, cut)` applies only when the receiver's revision follows; otherwise the caller resyncs from the whole current shape. The wire already re-sends the whole shape when a solid changes (`Kind::Solid` spawn re-tell); its `revision` now travels in `SolidEntity` so a gap is detectable rather than silent.
3. **Fragments own their cells.** `KeepComponent` and `Translate` are deleted. `connected_components` returns independent `SolidBody`s built from their own cell groups (`from_cells`); recentering shifts cells directly. A chip is a small object with the parent's material, never a view into the parent.
4. **Per-face surface tags live on the stored cells** (`FaceSurface::Bark / CutWood / Natural`), so a stored solid still draws round: bark faces keep the smooth species bark shader, fresh faces the round-grain cut token (client `solid_meshes.rs`, unchanged look). Finer sub-tags (split-along-grain, knapped) are produced where cuts are planned (`solid/work.rs`, W3-1/W3-2 territory); the stored-face mechanism already carries them when they land — recorded in `docs/future-improvements.md`.
5. **Sliver rule (g).** After a changing cut, cells under `SLIVER_VOL` (2 cm³ ≈ 12.6 mm cube; below `MIN_CELL_VOL` dust is already culled by clipping) merge into a convex face-neighbour if one exists, else leave as dust. The dropped volume is inside the returned `removed_volume`, so chips conserve mass exactly. A one-cell solid is never slivered away: a small chip is an object, not dust. The threshold is per-material pack data in the target design (W3-1's `MatterLaw`); until then it is one named constant in `solid/ops.rs`.
6. **`CurvedStem.gen`** (generator version, `= 1`): saved recipe rings are stable whatever the tree generator becomes; bumping `gen` requires a new save fixture (ARCHITECTURE.md §3).
7. **Save v18: new `SOLI` section** — per solid entity and per carved standing stem, its current `SolidSpec` (recipe if untouched, else tagged cells), material, grain and revision. Poses stay in `WRLD`. `PEOP` gains each person's `hurt` and `blade_turned`, replicated today but lost on load. Protocol 40.
8. **Migration lives in one place** (`save/solids.rs`): pre-v18 `SolidSpec` bytes (base + cut log, including legacy `KeepComponent`/`Translate` and the pre-ADR-00XX scalar plane extents) decode and replay **once** into current cells there, and nowhere else. Pre-v18 saves held no solid shapes at all (the orphan-hull loss): their `WRLD` bodies stay as they were — geometry is never fabricated — and carved standing stems rebuild from the `TREE` cut summary through the same `standing_stem_solid` replay, now housed in `save/solids.rs`.

## Measured and rejected

| Experiment | Measured / reason | Verdict |
|---|---|---|
| Keep replay, but snapshot cells in the spec alongside the log "for speed" | Two truths that can disagree; spec bytes grow with both | **Rejected.** One truth: cells (or recipe). |
| Load time of a 500-cut log vs a 1-cut log through the new codec | Measured (`shape_truth_load_time_independent_of_cut_count`, best of 20 decodes): 1-cut spec (4 cells) 4 µs; 500-cut spec (840 cells) 1.08 ms — about 1.3 µs per cell either way. The old replay paid a clip per cut on every load/aim/send; the new decode pays per stored cell only | **Taken.** The test asserts per-cell decode parity and a millisecond bound, not byte equality of two different solids |
| Sliver threshold by minimum cell dimension instead of volume | A long thin splinter and a compact chip of equal volume need opposite fates; dimension tests misjudge the splinter's mass | **Rejected for now.** Volume threshold + convex-merge attempt; recorded as a limit |
| Per-cut wire messages emitted by the server in this branch | The existing re-tell already sends the whole shape on change; emitting both would double-apply unless the re-tell is suppressed per entity kind, and sever/recenter move the pose in the same commit | **Deferred.** `apply_message` + revision in `SolidEntity` land now (proven bit-identical in tests); per-cut emission replaces the re-tell with the bond work (W3-2) — see `docs/future-improvements.md` |

## Validation

- `shape_truth_tests` (in `crates/creeer_sim/src/solid/tests.rs` and `crates/creeer_sim/src/save/` tests): edited solid round-trips through `SOLI` and is cuttable after load (orphan regression); render inputs (cell vertices/faces/tags) identical before and after a store/load round trip; client replica applying the same 200 cut messages is bit-identical to the server solid, and a revision gap is refused for whole-shape resync; load time independent of prior cut count; slivers merge or dust with mass conserved; legacy v17-format spec bytes migrate to the same cells the old replay produced.
- Fixtures v5–v17 read as before (references renewed for v18 + `PEOP` additions); a v18 fixture is added.
- Suites: `cargo xtask fast` (see report for the one pre-existing unrelated failure reproduced on the base).

## Cost

- An untouched solid costs its recipe (rings/box/lump), as before. An edited solid's spec is its cells (≤ `MAX_VISUAL_CELLS` after coalescing) instead of base + log: larger than a short log, smaller than a long one, and O(1) to load in the number of cuts made. A 200-blow log's cells are ≈48 convex cells ≈ 15 KB on the wire per change — the same order the old log had reached.

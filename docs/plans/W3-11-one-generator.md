# W3-11 `one-generator` — implementation plan (remainder only)

Row: `ARCHITECTURE.md` §5 W3-11 (merge 9, F9), after W3-9. Laws 4, 9, 11, 12.
Line refs at g3 tip `8aff694`; re-grep at start (step 0 is load-bearing — W3-9 lands first).

## 1. Goal (3 lines)

Finish what `one-tree-look` started: exactly one generator decides every tree's rings, and no
client path falls back to a second, straighter stem when its cache is cold. The player notices
the last pops gone — a far tree aimed at before it is grown aims at the visible bowed trunk, and
foliage does not reshuffle a centimetre when a stem severs.

## 2. What `one-tree-look` already delivered (do NOT redo)

Merged `cf752c5`; verified present at tip:

| Item | Site |
|---|---|
| `trees::skeleton::{Skeleton, BranchData, StemRingData, AnchorData, BranchRecord, LobeData}` + `skeleton_grow::grow`, `skeleton_crown`, `stem_profile` | `sim/src/trees/skeleton.rs:89`, `skeleton_grow.rs:14` |
| `Tree::grow` = archetype skeleton scaled (`instance_scale`), lean per-seed only | `sim/src/trees/grow.rs:98` |
| render `tree_skeleton.rs` + `tree_boughs.rs` **deleted**; `SkeletonData` mirrors sim; `TreeSpec` shape-free (tokens/traits only) | `render/src/tree_mesh.rs:29-87` |
| `spine::world_spine`/`bow_max` **deleted**; spine keeps lean+variant only | `sim/src/trees/spine.rs:5-6` (comment) |
| `SolidBase::CurvedStem.gen` field + `STEM_GEN = 1` (ARCH's `TREES_GEN_VERSION`) | `sim/src/solid/mod.rs:50,73-75` |
| grown-tree memoised cache | `Forest` (one-tree-look `ebde90b`); client `view.grown` |
| aim along centreline rings; trunk collision follows centreline | `client/src/tree_view.rs:221-…` `aim_points`/`segment_hit`; `trees_collision_tests.rs` |
| cut-face growth rings (render-only, `FaceSurface::CutWood` origin) | `client/src/solid_end_grain.rs` |
| `standing_cut_stem` notch branch (ARCH §3 deletion) | already gone — current fn draws one flared stem span, `client/src/tree_draw.rs:259-274` |

## 3. Current code map (what remains)

| Symbol | Site | Problem |
|---|---|---|
| `Placing.key` — standing `t.id`, felled `u64::from(id.0) << 20` | `client/src/tree_view.rs:~176` (standing/notched, `key: t.id`), `:210` (felled parts) | **F9 live:** branch *geometry* is continuous (skeleton records, both sides), but every hash keyed by `Placing.key` jumps at sever: foliage seeds `tree_canopy.rs:69,114,182,232`, twist `tree_canopy.rs:272`. Leaves reshuffle; bases don't move |
| `Tree::stem_only` straight reference stem + 5 client fallbacks | `sim/src/trees/grow.rs:176`; callers `client/src/tree_view.rs:160,167,238`, `client/src/tree_view_member.rs:20,67` | second (straight) stem generator reached whenever `view.grown` misses — aim at a cold-cache bowed tree targets the straight line the mesh doesn't show (LAWS 4; F9 bow 2–19 cm) |
| `hash_signed` duplicate | `client/src/tree_draw.rs:79` vs `sim/src/trees/spine.rs:11` | two hash fns for tone/jitter; audit §3.3 class |
| `variant_skeleton` conversion | `client/src/tree_draw.rs:136` | sim `Skeleton` → render `SkeletonData` frame conversion. **Not** a generator — keep, but pin with §5a equality |
| `Tree::radius(z)` analytic + `load_at` disc section | `sim/src/trees/grow.rs`, `trees.rs:208,228` | second radius law beside `stem_rings`. Consumers die with the standing handler in W3-9 — step 0 verifies what's left |
| `Tree{nodes, skeleton, stem_rings, spine_points, bow, tilt}` | `sim/src/trees/grow.rs:66-…` | shape+mass bundle; `nodes` derived from `Skeleton.records` in `grow()`. Keep (mass law ≠ shape law) unless W3-9's branch solids make `nodes` spawn-only — verify, don't churn |

## 4. Steps in order (each commit: `cargo xtask fast` green)

0. **Re-baseline after W3-9.** Confirm: standing trees are rooted solid entities (does
   `tree_view` still draw standing trees via `Placing`, or only unmaterialised far trees?);
   which `stem_only`/`radius(z)`/`Placing.key` sites survive. Record `--play-bench fell` numbers
   and a standing→notched→felled screenshot series (evidence for §5c). ADR addendum to 0046:
   Prior work = one-tree-look merge + interaction audit F9; decision D1 (key choice, below).
1. **One branch key (F9).** Single derivation used on both sides of a sever, keyed by
   (tree identity, node) per ARCH §3. Options, pick by what step 0 finds:
   **D1a (preferred if W3-9 landed):** stem entity id — the branch solid's root bond carries it,
   client `Placing.key = stem_entity.0` for standing and felled alike.
   **D1b (fallback, pre-W3-9 shapes):** `Standing.seed` both sides (felled `Part` carries
   `seed`; collisions only reshuffle foliage jitter, never physics). If D1b, record the
   collision argument in the ADR. Delete the `<< 20` derivation either way; `tree_canopy` seeds
   become `key·4096 + node` uniformly (already the shape at `tree_canopy.rs:114,182`).
2. **Kill the straight-stem fallback.** Replace the 5 client `stem_only` fallbacks with
   `Tree::grow(species, seed, dbh)` through the existing grown cache (memoised; budget in §6).
   Then delete `Tree::stem_only` if step 0 shows no remaining prod caller — its one test caller
   (`sim/src/trees/tests_hinge.rs:17`) re-points to `Tree::grow(…, seed)` and any changed hinge
   numbers get first-principles justification in the test comment (bow moves the load line; the
   ADR-0047 block is the arbiter, not the old straight numbers). If a prod caller must stay
   (trunk boxes for far LOD?), keep `stem_only` but rename/document it as the *reference* stem
   and file the residue in `docs/future-improvements.md` — never a silent second generator.
3. **One hash.** Delete `tree_draw::hash_signed` (line 79), call `creeer_sim::trees::spine::hash_signed`.
   First verify the two algorithms agree on sampled seeds; if they differ, re-pin `standing_tone`
   expectations (tone is display-only; say so). One commit, grep-proven single definition after.
4. **Generator-version discipline.** ARCH §3's `TREES_GEN_VERSION` is `STEM_GEN`
   (`sim/src/solid/mod.rs:50`). This branch should change **no** generator maths
   (`skeleton_grow.rs`/`skeleton_crown.rs`/`stem_profile.rs` untouched) → no bump, no fixture.
   If step 0–3 uncover a maths bug that must change: bump `STEM_GEN` 1→2, regenerate the newest
   save fixture (v23 today), and assert in §5a that v<2 fixtures still load (saved rings are the
   truth; gen only stamps new growth). Record the bump decision in the ADR either way.
5. **Close-out.** Sweep docs (`future-improvements.md` tree-generator entry, ADR-0046 addendum
   table row), bench `fell` + screenshot series re-taken: standing→notched→felled shapes
   pixel-stable except the notch/fall itself.

## 5. Deletion list

| Gone | Site | Allowlist |
|---|---|---|
| `key: u64::from(id.0) << 20` derivation | `client/src/tree_view.rs:210` | — |
| `Tree::stem_only` (if step 2 confirms) | `sim/src/trees/grow.rs:176-…` | — |
| `tree_draw::hash_signed` | `client/src/tree_draw.rs:79` | — |
| tests/fallbacks re-pointed: `tests_hinge.rs:17` stem_only use; cold-cache aim test | `sim/src/trees/tests_hinge.rs`, `client/src/tree_view*` tests | — |

This branch deletes little net code (est. −80…−150); its product is the *absence* of a second
stem and a second key. Say that in the commit/ADR rather than padding deletions.

## 6. Tests (physical fact + numbers)

a. **Rings equality (the row's proof).** For every species × girth band × both archetypes:
   `Tree::grow` `stem_rings` == scaled `skeleton::variant` rings == `variant_skeleton` output
   (render frame) to 1e-6 m, and == the rings a promoted stem solid carries (spawn path).
   Extend `sim/src/trees/tests_skeleton.rs` (291 lines today) rather than a new file.
b. **Aim hits the drawn trunk.** Cold-cache tree (cache cleared), bow maximal species/band:
   `TreeView::aim` hit point lies within the centreline radius of the skeleton rings at that
   height (pre-fix failure witness: straight fallback misses by the bow, 2–19 cm at z=0.7–2 m
   per interaction-audit F9 table — recompute for the tested species in the test comment).
c. **Sever continuity.** Scripted fell (play-bench `fell`): branch-base world positions the tick
   before/after sever differ by < 1 mm (geometry) and foliage anchor set identical (same keys →
   same seeds; assert `branch_key(standing) == branch_key(felled)` directly as a unit fact).
d. **Cache budget.** Growing every tree in the aim range (12 m) cold costs within the step-0
   worst-tick budget (one-tree-look measured skeleton ≈0.25 ms/tree, `trees.rs:69` comment —
   re-measure on the bench machine, record numbers).

## 7. Risks and early detection

- **W3-9 reshapes the problem:** if rooted-tree lands first, standing `Placing` may vanish and
  F9 reduces to far-tree instancing vs felled draws — step 0 decides D1a/D1b and whether §4.1
  still exists. Detect by the step-0 grep, not by discovering it mid-branch.
- **Cache perf:** `Tree::grow` on every cold aim could spike first-frame cost in a forest —
  §6d bench at step 2, before deletion (step 2 keeps both paths behind the cache until measured).
- **Hinge test numbers move** when `stem_only`→`grow` (bow enters): §4.2 requires the
  first-principles note; detect by running `tests_hinge` at the re-point commit and comparing
  against ADR-0047's closed forms, not against the old literals.
- **Save stability:** any accidental skeleton maths touch invalidates saved-ring assumptions —
  §4.4 gate: diff must not touch `skeleton_grow/skeleton_crown/stem_profile`, or bump+fixture.

## 8. Dependencies on in-flight branches

- **W3-9 `rooted-tree` (must land first; ARCH §5):** assumes it delivers stem/branch solids +
  bonds, deletes `TreeView::aim` for materialised trees (its plan §4 leaves the cylinder aim to
  W3-12 only if aim-by-body didn't land), and makes the felled part's tree identity available
  (D1a). W3-11 plans only the residue §3 lists; step 0 re-derives the list from W3-9's tip.
- **W3-8 `legacy-delete`:** assumes `trees::Section`/`load_at` disc model gone or W3-9-consumed;
  if `Tree::radius(z)` still has prod readers after both, they are listed in step 0 and either
  re-pointed here (skeleton rings) or filed — not silently kept.
- **Nothing from `agent/w3-stone-chip`** beyond its merge into g3 (already assumed at tip).

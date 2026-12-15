# ADR-0091: Art validator guards — non-finite vertex data, unbounded ground ranges, cyclic node graphs, manifest levels, deterministic facet reports

- **Status:** Proposed (fix-audit-art-minors branch; number assigned at merge). Fixes the
  confirmed art-validator minors m22–m27 of `docs/audits/audit-render-audio-ui.md` at merge
  base `5713d4e1`. Render/audio majors and minors m1–m21, m28–m30 are out of scope.
  No save or protocol change (g3 save 30 / protocol 53 untouched): every fix is in the
  load-time validator or the glTF reader, so shipped packs validate exactly as before.
- **Builds on:** ADR-0026 (models, manifest, style checks in `model_check`), ADR-0040
  (ground layers and decoratives), ADR-0080 (finite guards: negated range tests so a NaN
  fails instead of evading).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| glTF 2.0 specification (node hierarchy) | The scene node graph is acyclic; a file whose nodes point back at an ancestor is malformed | **Taken (m24).** The reader now refuses a cycle by name instead of trusting the file; the parser does no reachability pass of its own. |
| IEEE 754 / Rust `f32::min`/`max` semantics | `max(NaN, x)` returns the other operand: extrema taken this way silently drop NaN inputs | **Taken (m22).** Bounds propagate NaN explicitly, and every validator predicate is a negated "within range" test, which NaN fails. |
| Indexed triangle-mesh topology (the mesh as indexed) | An edge is a vertex pair; a manifold edge is shared by exactly two triangles of the indexed mesh | **Taken (m27).** Non-manifold counting uses exact vertex pairs. Counting by the shading key instead was measured and rejected (below). |
| ADR-0080's finite guards at load | NaN evades `x < lo` / `x > hi` comparisons; negated range membership does not | **Generalised (m22, m25, m26).** The same negated-range shape now covers masks, weights, normals, degenerate areas, ground ranges and manifest levels. |
| Ordered maps for reporting (the validator already uses `BTreeMap` for per-level budgets) | Iteration order is a function of the keys alone, never of a per-process hash seed | **Taken (m27).** The facet scan iterates a `BTreeMap`; the tie rule itself is additionally spelled out (lexicographically smallest reported point) so the report does not depend on map order at all. |

## Shipped-loss bound table (m22, m23, m25, m26)

Bounds are sanity limits on crafted/mod data, with headroom over shipped data. Every shipped
row was re-validated after the change (`the_base_packs_models_read_and_keep_the_style`,
`the_base_ground_is_whole`): no shipped pack or row newly fails.

| Quantity | Shipped values | Chosen bound | Hostile value now refused |
|---|---|---|---|
| Decorative `per_m2` (`data/ground/decoratives.ron`) | 8 (grass tuft), 5, 3 | finite, ≤ 1000 /m² (125× shipped max; denser than ~1000/m² means a spacing under ~3 cm, solid overlap, and cell generation loops `per_m2 × cell area` times) | 1e9 |
| Tuft width | ≤ 0.14 m | ≤ 0.5 m (3.6× shipped max; wider than this a clump of blades from one root is a plant of its own and hides what lies under it — the same reasoning as the existing 0.35 m height cap) | 60 m |
| Layer `slope` | 32°, 40°, 45° | finite, 0–90° (a slope is an angle to the horizontal; beyond 90° is an overhang) | −5°, ∞, NaN |
| Layer `latitude` (absolute) | ranges within 0–72° | both ends within 0–90° | (200, 300) |
| Layer `patch` | 1.0–3.0 m | finite and > 0 (existing lower bound kept; no upper bound invented) | ∞ |
| Layer `grain` | 0.006–0.025 m | finite and > 0 (as above) | ∞ |
| Baked masks (occlusion, wear, tone, height) | inside 0–1 (the bake stores clamped 0–1 values; `HEIGHT_RANGE` scaling) | each inside 0–1 | tone 1.7, occlusion −3 |
| Skin weights | each in 0–1, summing to 1 | each inside 0–1 and finite; sum within 1e-3 of 1 (existing) | NaN weight |
| Manifest `levels` | engineer (0.0, 0.0127, 0.0366) | each finite, ≥ 0, non-decreasing (a coarser level is never closer to the close-up one) | (0.0, −0.5, 0.0366) |

## Decision

- **m22 (non-finite vertex data).** `model_check::check` gains `finite_vertices`: positions
  and grain finite, weights finite, each baked mask inside 0–1 — all as negated range tests
  a NaN fails. The existing bounds, unit-normal, degenerate-area and weight-sum predicates
  are rewritten in the same negated form. `Model::bounds` propagates a NaN axis instead of
  letting `min`/`max` skip it. Reports name the field ("non-finite position", "baked mask
  outside 0-1", …).
- **m23 (decorative density/width).** `Ground::problems` refuses `per_m2` above
  `MOST_PER_M2` (1000) and tuft widths above `WIDEST_TUFT` (0.5 m), per the table. Pebble
  size is unchanged (already capped at 3 cm).
- **m24 (cyclic node graph).** `model_skin::worlds` is now a three-state walk (enter / exit
  markers on an explicit stack) returning `Result`: a node re-entered while still on the
  path from a root is a cycle and `Model::read` returns `Err` naming the node; a node
  re-entered after its subtree finished (a shared subtree in a DAG) is visited once, so a
  diamond terminates promptly instead of revisiting exponentially. For a shared node the
  first visit's transform stands (previously the last visit overwrote it; tree files, which
  is every shipped file, are unaffected). No iteration cap.
- **m25 (ground ranges).** Slope finite within 0–90°, absolute latitude within 0–90°, and
  `patch`/`grain` finite (keeping > 0), per the table. Existing range-order and share
  checks are unchanged.
- **m26 (manifest levels).** `check` validates `entry.levels` (finite, non-negative,
  non-decreasing) and reports any piece lacking a level some sibling piece has
  (`<piece> has no level <n>`): the runtime drops such a piece at that distance, silently.
  Runtime level choice in the renderer is untouched (not this slice's site).
- **m27 (deterministic reports, odd indices).**
  - `worst_facet` iterates a `BTreeMap` of edges. Among exactly equal excesses (compared by
    bit pattern) it reports the lexicographically smallest `at` point. Edge cases that tie
    in floating point now report the same place on every run and every machine.
  - Non-manifold edges (exact vertex pair shared by ≥ 3 triangles, close-up level) are
    reported by `check` instead of being skipped by the facet scan.
  - `Model::read` refuses a primitive whose index count is not divisible by 3. The
    truncating paths (`triangles()`, `canonical()`) and the origin-padding in
    `model_levels` are therefore unreachable for models the reader produces.
- **Complexity.** All new checks are O(vertices + triangles + parts) single passes at
  load/xtask time only; no per-tick or per-frame work is added.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red-first tests on base `5713d4e1` (commit `a01c7fb3`, `audit_fix_tests`) | 9 of 9 fail for their stated reasons: NaN vertex/masks/weights pass `check()` clean; `per_m2 = 1e9` and 60 m tuft width pass; cyclic glb does not return within 5 s (bounded by a timeout channel, so the red run finishes); slope −5 / patch ∞ / latitude (200, 300) pass; negative levels and missing level pass; worst-facet `at` takes all 8 distinct values across 32 runs on an exact-tie model; 4 indices read as triangles; three triangles on one edge unreported. (An earlier worst-facet draft used a 6-segment cylinder and passed on base — its maximum is unique in floating point — and was replaced by the exact-tie model before the red commit.) |
| After fixes (same tests) | 9 of 9 pass; full `creeer_art` suite 46 passed, including every shipped pack validating unchanged. |
| Counting non-manifold edges by shading key (1e-4 m / 1e-3 normal quantisation) | **Rejected.** The shipped engineer carries 4 such "edges": sliver triangles near the torso buttons put distinct vertices ~2e-5 m apart in one key, so one triangle counted twice against the same key edge. Counting by key newly fails a shipped pack, which this slice must not do. Exact vertex pairs count 0 such edges in the shipped engineer. |
| Capping `worlds()` iterations (m24) | **Rejected.** A cap turns a diamond into an arbitrary refusal and a deep legitimate tree into a false cycle. The path/done sets distinguish the two cases exactly. |
| `BTreeMap` order alone as the m27 tie fix | **Rejected as the whole fix.** It makes the winner stable but leaves the rule implicit in key order; the documented rule (smallest reported point among equal maxima) is what the test pins. |

## Residual / follow-ups

- **Quantised shading key (m27 residue, not claimed fixed).** `worst_facet` still groups
  vertices by the 1e-4 m / 1e-3 key: coincident vertices straddling a rounding boundary
  split into "hard" edges (missing a smooth-edge check), and distinct vertices closer than
  the key merge (the shipped engineer's slivers, above). Fixing this needs a tolerance
  scheme for coincident-vertex welding that this slice does not attempt.
- **Manifold counting by exact index** misses a junction formed only by coincident
  duplicated vertices (a seam the file split). No shipped model has one by this count;
  revisit together with the key residue if the export pipeline ever welds vertices.
- `Model` values built by hand in Rust (tests, tools) can still carry an odd index count;
  `triangles()`/`canonical()` truncation then still applies. The reader is the one
  consistent gate, per the brief.

## Validation

- Red-first commit `a01c7fb3`: the 9 tests in `crates/creeer_art/src/audit_fix_tests.rs`
  fail on base `5713d4e1` (8 in the first run; `worst_facet_stable_across_runs` after its
  exact-tie redesign, run separately).
- After fixes: `cargo test -p creeer_art --release` — 46 passed, 0 failed, including
  `the_base_packs_models_read_and_keep_the_style` and `the_base_ground_is_whole` over the
  real shipped data.
- `cargo xtask fast` is run once at the end of the slice; its result is recorded in
  `AGENT_REPORT.md`.

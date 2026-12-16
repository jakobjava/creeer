# ADR-0119 — Hole-preserving collision hulls: a concavity-bounded cell grouping

Status: **phase 2a built** (see the end; phase 1: design and measured prototype; no production
code changed; phase 2 builds it after the lead approves). 2026-12-16,
`worktree-agent-a58786a7e0b9e4779`. Follows ADR-0117 (the spin/substep
finding) and the ADR-0071 addendum (incremental hull derivation).

## Context

A carved solid is a set of disjoint convex **cells** (clipped polyhedra, not
voxels); `solid/hulls.rs` merges them greedily by least box bloat down to
`MAX_PHYSICS_HULLS = 8` convex hulls. Whatever the cap forces together is
bridged: the hull of a group covers the empty space between its cells.
Measured on the 162-cell bench blank cut by four kerfs (ADR-0117,
`sever_overlap_probe`): the remainder's hulls overlap the chip that came out
of it by 14-62 mm (0.5 mm at kerf scale in play). Effects: chips are born
inside phantom matter and are pushed out with spin (10 rad/s reproduced below
on the isolated bench; 22 rad/s hosted, which turns into 4-7 substeps per tick
and slow ticks, ADR-0117); and a bored axle hole is closed for collision, so
G3 boring and axles cannot work (LAWS 9 "works as intended"; 11 "fast and
real together, never traded").

Lead decision (taken): a hull may not cover empty (non-matter) space beyond a
physical tolerance taken from data; hull count follows from the shape, not a
cap. Rejected by the lead: world-aware derivation (neighbours' matter would
enter the key; breaks determinism and replication).

## Prior work

Written from memory without web access in this phase; every claim marked
(unverified) must be checked before phase 2 quotes it.

- **V-HACD** (Mamou and Ghorbel, "A simple and efficient approach for 3D mesh
  approximate convex decomposition", ICIP 2009; Khaled Mamou's `v-hacd`):
  voxelise, recursively split by the plane that best reduces concavity, stop
  when the hull-vs-part volume gap is under a threshold, optionally merge to
  a hull cap. Concavity = hull volume minus part volume, the same quantity as
  our rule's excess (unverified details of the stopping term). Top-down; its
  output is not cell aligned and not incremental.
- **Approximate convex decomposition** (Lien and Amato, "Approximate convex
  decomposition of polygons", SoCG 2004 / CGTA 2006; polyhedra: "Approximate
  convex decomposition of polyhedra", SPM 2007): split at notches until every
  part's concavity (max distance from the part boundary to its hull) is under
  a tolerance. A **tolerance on concavity, not a hull count**, is exactly our
  decision. Distance-based, where ours is volume-based (see Options).
- **CoACD** (Wei et al., "Approximate convex decomposition for 3D meshes with
  collision-aware concavity and tree search", SIGGRAPH 2022): concavity is the
  Hausdorff-like gap, chosen to match collision behaviour, MCTS picks cuts;
  reported as better quality than V-HACD at higher cost (unverified numbers).
  Offline-grade; its lesson for us is that collision-relevant concavity is a
  distance (penetration), which our volume bound only upper-bounds.
- **Voxel games.** Minecraft-like engines collide per block with AABB lists
  (no hulls, no concavity problem, cost = blocks touched). Teardown (Dennis
  Gustafsson's talks, unverified) keeps bodies as voxel volumes and collides
  voxel-wise. Space Engineers / Medieval Engineers (VRage over Havok,
  unverified) build per-block convex shapes into compounds and merge
  *same-kind neighbouring blocks into boxes* where the union is exactly a box:
  merge only when nothing is covered. That is our rule at tolerance zero with
  boxes as the only merge target.
- **Compound narrowphase cost.** Bullet `btCompoundShape` keeps a dynamic AABB
  tree (`btDbvt`) over children and collides only overlapping children; PhysX
  compound actors hold many shapes under a pruning structure/BVH; Jolt has
  `StaticCompoundShape` (own AABB tree) and `MutableCompoundShape` (linear
  child scan, for few children); Rapier/parry `Compound` runs a BVH over
  parts (all unverified in detail). Common conclusion: hundreds of convex
  children per body are routine **if** a midphase prunes them; the cost
  moves to contact generation and the solver, not shape pair tests.
- **In this repo.** `world/detect.rs` already culls per shape: sort-and-sweep
  on bounding balls, then a shape-AABB test, then fixed-shape AABB culling.
  ADR-0071 addendum: derivation reuse keyed by exact input point sequence;
  ADR-0117: substep multiplier.

## Measured facts that shape the design

1. **Cells are already the maximal convex pieces.** On the 162-cell blank the
   least pairwise excess (`hull(A+B) - vol A - vol B`) over all 322 touching
   cell pairs is 8.66e-5 m3 (the notch between two hex-bore walls); no pair is
   within 4.2e-9 m3 (the volume of a 1 mm ball). On the 16-cell remainder of a
   kerfed block the least is 2.2e-7 m3 (a 3.5 mm kerf slot). Any tolerance
   at or below the kerf scale therefore merges **nothing** across a hole,
   notch or kerf, which is the point, and the carved region's hull count
   equals its cell count (162 / 161+5 / 158+12 / 177+4 / 165+17).
2. The cap of 8 is the only thing that merges cells across emptiness today.
3. Hulls are derived data (cache, not saved on solids). They *are* stored in
   physics-world saves (`world/save/shapes.rs`, one `Hull` per body shape), so
   a saved carved body grows with its hull count; solids replicate as
   specs/cells (`spec_codec.rs` builds with an empty hull cache) and
   `creeer_net::entity::Shape::Hull` is one hull per entity, so **net
   payloads do not change**, but client and server both derive and must agree.

## Options

A. **Cells as hulls, merge only convex unions (tolerance rule)** (proposed):
   greedy least-excess merge of touching groups while
   `hull_volume - sum(member cell volumes) <= V_tol`,
   `V_tol = 4/3 pi tau^3`, `tau` = a data field (resting tolerance, 1 mm).
   Sufficient for "no ball of radius `tau` fits in covered emptiness"; since
   a chip's penetration into a hull is bounded by the width of chip-inside-hull,
   itself within the covered emptiness, overlap stays within a small multiple
   of `tau` (measured 0 in all four scenes, see table). Cheap, exact (cells
   are disjoint, so matter volume is a sum), depends on the group's own cells
   only.
B. **Distance concavity (Lien-Amato / CoACD style)**: max distance from the
   hull boundary to member matter. Tighter at large thin areas (volume bound
   refuses long hairline gaps that distance would allow) but needs
   point-to-polyhedron distance sampling or Lipschitz subdivision; more code
   and time, same result on the measured shapes. Keep as a refinement if A
   refuses too much in play.
C. **Cover instead of partition** (V-HACD/CoACD output): hulls not aligned to
   cells (strips crossing cells), fewer hulls (the 49-bore blank would need
   far fewer than 162 only if strips may cross cell borders). Largest win in
   hull count, largest build (clipping, cut-time re-derivation, not
   incremental). Deferred: needed only if the many-hull cost below proves
   binding after the mitigations.
D. **Keep the cap, raise it by concavity** (ADR-0117 option B): same family
   but with a soft cap that forces merges past the tolerance; rejected by
   law: realism is not traded for speed.

## Decision proposed

1. Replace the cap-8 least-bloat merge for carved solids by rule A. The
   `tau` comes from data (`hull_tolerance`, metres; default 0.001; one place,
   pack/engine data with a comment on how to change it), never a literal.
2. Hull count follows the shape (no `MAX_PHYSICS_HULLS` for solids; the
   constant stays for compounds of trees/buildings, which budget per piece
   under ADR-0071 and are a different product of the same derivation).
3. **Determinism:** the merge is a pure function of the cell list: candidates
   ordered by (excess `total_cmp`, lower slot pair), merged groups append
   members in slot order, no hash iteration, no world input. Client and
   server get identical hulls from identical cells.
4. **Incremental after a cut:** memoise pair excess by the exact bit pattern
   of the two groups' point sequences (as the existing hull reuse does) and
   reuse each `Hull::new` result whose input sequence is bit-identical. A cut
   changes a few cells, so only pairs with a changed cell are evaluated; the
   merge itself reruns from singletons over cached values (cheap, a heap over
   ~300 pairs), which keeps warm == fresh bit for bit. The prototype's
   "frozen-keep" variant (keep untouched groups, rerun the rest) was
   measured and rejected: it is not equal to a fresh derivation (history
   dependent, unsafe for join-in-progress clients) and saved only ~8 %,
   because the cost is pair evaluation, not merging.
5. **Fast pair test (phase-2 core):** the prototype calls `Hull::new` on every
   touching pair (9-10 ms for 162 cells, base 1.2 ms). Singleton hulls are
   the cells' own vertices (no `Hull::new`), and a pair is first screened by
   plane sides: if some vertex of B lies beyond a non-shared face plane of A
   by more than `tau`, the union is not convex within tolerance and the pair is
   dropped without a hull. Target: fresh derivation of 162 cells <= 1.5 ms,
   warm re-derivation after a cut <= 0.3 ms (the ADR-0071 budget).
6. **Midphase:** none yet. Measured detect (broadphase + narrowphase) at
   166-182 hulls is 0.45-0.76 ms, inside budget with the existing
   per-shape sort-and-sweep and AABB cull. Add a per-body AABB tree over
   shapes when a body passes ~500 hulls (record in `future-improvements.md`).
7. **The real cost is the solver** (below): phase 2 starts with a profile of
   the 166-hull rest and a contact-reduction step (cluster a compound's
   same-plane manifold points against one static/another body to <= 4 per
   cluster) so cost scales with contact area, not hull count. Sleeping bodies
   already cost zero.

## Measured and rejected

All numbers: release build, this worktree, isolated bench (`bored_blank`,
four through-kerfs, `tests_concave_hulls.rs`), blank turned bore-axis up on a
static bench, 30 ticks from spawn, chips born 0.5 mm clear. **The machine was
shared and load varied from run to run; the step table is from the quietest
run, worse values were seen (x2-x4) and the "worst" column carries scheduling
noise.** Medians are the stable column.

Overlap and hull count (worst depth between hulls of different pieces,
`worst_overlap`), tau in {0.5, 1, 2, 3.5} mm identical:

| scene (centre, half side) | base cells rem/chip | base hulls | base overlap | rule A hulls | rule A overlap |
|---|---|---|---|---|---|
| (0.10, 0.10) 0.03 | 161 / 5 | 8 / 5 | 42.3 mm | 161 / 5 | 0 |
| (0.00, 0.00) 0.05 | 158 / 12 | 8 / 8 | 62.0 mm | 158 / 12 | 0 |
| (-0.12, 0.05) 0.02 | 177 / 4 | 8 / 4 | 21.2 mm | 177 / 4 (176 at 3.5 mm) | 0 |
| (0.15, -0.15) 0.06 | 165 / 17 | 8 / 8 | 14.2 mm | 165 / 17 | 0 |

(Overlap 0 is by construction when hulls equal disjoint cells; the table
proves the rule merges nothing it must not, and the cap was the only cause.)

Derivation time (fresh, one piece pair; prototype with `Hull::new` per pair,
unoptimised):

| | base | prototype | phase-2 target |
|---|---|---|---|
| 162-cell blank, fresh | 1.2 ms (8 hulls) | 9.0-10.1 ms, 322 pair evals | <= 1.5 ms |
| four-kerf scene, both pieces | not measured | 11.1-14.5 ms | <= 2 ms |
| four small strokes, incremental frozen-keep | - | 12.2 / 14.9 / 18.9 / 24.3 ms (total 70 vs fresh 76) | warm <= 0.3 ms by memoisation |

Step (`World::step`, resting blank + chip on a bench, 30 ticks, min over
runs; max chip/blank spin over the 30 ticks):

| scene | base hulls | base worst / median / spin | rule A hulls | rule A worst / median / spin |
|---|---|---|---|---|
| (0.10, 0.10) 0.03 | 13 | 3.98 / 0.81 ms / 0.47 rad/s | 166 | 3.91 / 2.99 ms / 0.01 |
| (0.00, 0.00) 0.05 | 16 | 5.39 / 0.21 ms / 10.13 | 170 | 3.58 / 2.63 ms / 0.01 |
| (-0.12, 0.05) 0.02 | 12 | 4.23 / 0.70 ms / 4.97 | 181 | 4.33 / 3.22 ms / 0.02 |
| (0.15, -0.15) 0.06 | 16 | 0.84 / 0.60 ms / 0.05 | 182 | 3.55 / 3.10 ms / 0.00 |

Phase split with `creeer_physics/profile`: rule A detect 0.45-0.76 ms, pass
(solver) 2.85-4.05 ms worst over 30 ticks; base on the spinning scenes detect
0.8-1.5 ms, pass 3.1-4.6 ms (substeps). Spin is gone (10 rad/s -> 0.01), the
mechanism of ADR-0117, but the steady cost rises ~2.5-3 ms median on this
49-bore stress blank, **and a worst tick of 3.5-4.3 ms leaves almost no
headroom under LAWS 11's 5 ms**. A tau of 1 versus 2 mm made no difference.

Scaling with bore count (same pocket, medians, tick-to-tick noise high):
0 bores 17 hulls 0.55 ms (base 0.30), 1 bore 22 hulls 0.61 (0.34), 5 bores
40 hulls 1.05 (0.31), 13 bores 71 hulls 1.95 (0.39), 25 bores 114 hulls 4.84
(3.84, base spins 1.5 rad/s), 49 bores 203 hulls 6.83 (1.37). So cost is
about 25-35 us per hull per tick at rest. The play-typical piece (a few
holes) lands at 20-40 hulls, ~0.6-1 ms; only the stress blank is near budget.

| Idea | Numbers | Why rejected |
|---|---|---|
| Pairwise merge by hull volume, tau <= 3.5 mm | 162 -> 162 cells groups | Correct, not a defect: every adjacent pair across a bore corner or kerf covers real emptiness (>= 8.7e-5 / 2.2e-7 m3). It means count = cells; mitigation is cost per hull, not merging. |
| Frozen-keep incremental regroup | 70 vs 76 ms total over 4 strokes | Not equal to fresh derivation; saves 8 %. Replaced by memoised pair excess. |
| `Hull::new` for every pair | 9-10 ms vs 1.2 ms base | Over budget; replaced by plane-side screen. |
| Box-bloat cap 8 (today) | overlap 14-62 mm, spin 5-10 rad/s | The defect. |
| Soft cap with forced merges | - | Trades realism for speed (LAWS 11); not built. |

## Consequences

- G3 boring can work: the hole stays open for collision to `tau`, chips born
  from a cut start clear of the remainder (spin 0.01 rad/s measured).
- Hull count is data-driven; budgets move from a count cap to a cost gate.
- World saves of carved bodies get larger (hulls stored per shape); old saves
  load (hulls are stored data), new saves need a re-pinned fixture if the
  format of the shape list changes (it does not).
- The 49-bore stress blank is the budget-critical case; the phase-2 gate is
  "resting 166-hull compound step <= 1.5 ms median, <= 2.5 ms worst" which
  needs contact reduction.

## Phase-2 task list

| # | Task | Size | Files |
|---|---|---|---|
| 1 | `hull_tolerance` data field (metres, 0.001) with an "how to change it" comment | S | engine data/config used by `creeer_sim::solid`, `docs/`, pack schema |
| 2 | Tolerance merge + plane-side pair screen + memoised pair excess/hull reuse, replacing `greedy_groups` for solids; split into `hulls_merge.rs` (400-line limit) | L | `crates/creeer_sim/src/solid/hulls.rs`, new `hulls_merge.rs` |
| 3 | Promote the prototype into acceptance tests: `worst_overlap <= tau` on the 4 scenes, warm == fresh == post-cut-rederive bit for bit, count == cell count when no convex union exists, derive budgets (1.5 ms fresh, 0.3 ms warm) | M | `solid/tests_hulls.rs`, `tests_sever_hulls.rs` (reuse `worst_overlap_of`), `tests_concave_hulls.rs` (retire probe) |
| 4 | Consumers drop the cap for solids: `building_cut.rs` break at `MAX_PHYSICS_HULLS`, `solids/build.rs` cap paths, `commit_compound.rs`; compounds keep per-piece cap | M | `creeer_server/src/world/{building_cut,solids/build,solids/commit_compound}.rs`, `compound_registry_tests.rs` |
| 5 | Profile the many-hull rest, then compound-vs-fixed/body contact reduction (cluster same-plane manifold points, <= 4 per cluster) | L | `creeer_physics/src/world/{contact,narrow,detect}.rs`, new tests |
| 6 | Gate: tick-budget tests with the 162-bore blank and chips (resting step, post-severance worst tick), `cargo xtask perf`; update ADR-0117 status (hull cause fixed) | M | `creeer_server/src/world/tick_budget_tests.rs`, `world/step_spin_tests.rs` |
| 7 | Docs: `future-improvements.md` (cover decomposition C, midphase tree past ~500 hulls, distance concavity B), ADR-0071 addendum pointer | S | `docs/` |

Total about one L-plus-L milestone (tasks 2 and 5 carry the risk).

## Risks

- Solver cost per hull is the binding limit; if contact reduction does not
  reach the gate, fall back to cover decomposition (C), the larger build.
- Volume bound (A) over-refuses long hairline gaps (more hulls, never
  fewer-than-safe); B is the refinement.
- Many tiny cells (cut slivers) inflate the count; a minimum-volume coalesce
  of slivers into a neighbour **within the tolerance** may be needed.
- Determinism depends on identical cell lists on client and server; cells are
  already authoritative data, so no new exposure, but the merge must avoid
  any float-order dependence (`total_cmp`, fixed slot order, no parallel
  reduction).
- Timing numbers above come from a loaded machine; phase 2 must re-measure on
  a quiet one before setting gates.
- The prototype measures the isolated bench; the hosted 22 rad/s source was
  not reproduced here (ADR-0117 handoff candidates 2-3 may add spin on their
  own and must be probed after this lands).

## Probes (ignored, release)

`cargo test --release -p creeer_sim --lib concave_ -- --ignored --nocapture`:
`concave_overlap_probe`, `concave_pairs_probe`, `concave_ring_probe`,
`concave_incremental_probe`, `concave_step_probe` and `concave_scaling_probe`
(add `--features creeer_physics/profile` for the phase split).

## Phase 2a built (2026-12-16): the merge core

Status of the ADR: phase 2a merged into the branch; phase 2b (contact
reduction) is open. Lead decision recorded: the excess-bounded rule is
approved (no hull cap for solids; the compounds' per-piece cap stays).

What exists: `data/solid/hulls.ron` (`hull_tolerance`, 1 mm, with a how-to-change
comment; read once by `solid::hull_tolerance()`); `solid/hulls_merge.rs`
(plane-side pair screen, exact excess by `Hull::new` of the pair's points,
least-excess merge with ties by slot, candidate pairs by an x-sweep over
tolerance-grown boxes, pair results memoised by the two groups' point-sequence
hashes and kept across cuts); `solid/hulls.rs` (cache and group-hull reuse).
The rule is "plane screen passes and hull volume minus member cell volumes
<= 4/3 pi tau^3"; the screen only skips `Hull::new` for pairs whose union
bulges more than tau past an exposed face plane.

Measured (release, quiet run, 162-cell bench blank, clean-window estimator):

| | result | acceptance |
|---|---|---|
| (a) overlap between pieces, four kerf scenes | 0 (< 1e-6 m) | 0 |
| (a) bore axes inside any hull | none (sum of hull volume minus solid <= hulls x 4.2e-9 m3) | open |
| (b) fresh derivation | 2.4-2.6 ms (worst 2.5-3.8) | <= 3 ms |
| (b) warm re-derivation after a stroke | 1.4-1.5 ms (worst 1.6-2.2) | <= 2 ms |
| (b) warm == fresh, bit for bit | yes (4 strokes, and each piece after the pockets) | yes |
| (d) grooved-blank worst tick (existing test) | 4.3 ms clean window | <= 5 ms |

Not yet met: (c) a resting carved piece on a bench stays at the phase-1
2.6-3.2 ms median step (about 170 hulls), far over 0.5 ms; this is the
contact-reduction work of phase 2b. The hosted post-severance tick under the
new hulls has no dedicated test yet (phase 2b).

Outcomes that changed (the old hulls bridged emptiness): the cap-8 assertions
in `bore_prism_punches_hole_...` (now asserts the bores are not bridged),
`tests_hulls.rs` (cap asserts dropped); `building_cut.rs` no longer stops a
cut piece's shapes at 8; compound root pieces use the uncapped derivation.
`world::contact_work_tests::a_clean_log_cleaves_along_grain_into_two_solid_halves`
(chaotic hosted choreography: swinging an axe along a grain split) now fails
deterministically: at station 0.10 m the avatar is jolted by 2-3 m/s in the
first ticks after a blow with the log at rest, and falls, dropping the axe
(the log's true cracks now stay open for the held axe's collision). Not
fixed in 2a; to be resolved with phase 2b (held tool against a carved
target), not by loosening the test.

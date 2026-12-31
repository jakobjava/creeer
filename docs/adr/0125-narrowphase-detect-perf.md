# Narrowphase detection without per-pair allocations

Status: proposed. Asked for by track `physics-detect-perf`: narrowphase `detect` is 20–30 % of
`World::step` on slab/fragment scenes and the dominant cost on 100-piece compound landing ticks;
eliminate hot-path heap allocations and redundant geometry while keeping contact manifolds
bit-exact (or proven ≤ 1e-12 equivalent). Code: `crates/creeer_physics/src/world/scratch.rs`,
`hull_sat.rs`, `hull_sat/sweep.rs`, `sat.rs`, `hull_narrow.rs`, `narrow.rs`. Tests:
`crates/creeer_physics/src/world/contact/reuse_tests.rs`.

## Prior work

Surveyed from the local checkout (no network in this worktree); the engine's own records are the
closest prior art for this codebase.

- **This engine, ADR-0017 "What did pay: the faces' laws without allocation (bit for bit)"**: the
  pile's partly pressed triangles allocated their polygons twice each; polygons on the stack, found
  once for both integrals, kept every golden hash unchanged. **Taken as the pattern**: stack or
  reused buffers with identical arithmetic, verified bit for bit.
- **This engine, ADR-0024 "Measured and rejected"**: buffers kept from one iteration to the next for
  the joint system measured *slower* (cache effects), while a state's contact geometry memo
  (`contact/geometry.rs`, "reuses work, never re-decides") paid 3.5 %. **Taken as a caution**: reuse
  per pair within a step rather than per iteration across the solver, and verify by differential
  test, not by assumption.
- **Gregorius, "The Separating Axis Test between Convex Polyhedra", GDC 2013** (already the basis of
  `hull_sat.rs` and `sat.rs`): face clipping builds a candidate polygon per face per side plane.
  The published form allocates freely; nothing in it requires a fresh buffer per clip.
  **Adapted**: same clipping, reused buffers.
- **Jolt / PhysX contact manifolds** (from prior ADRs' surveys, e.g. ADR-0005): persistent manifolds
  keep per-pair scratch across ticks. This engine re-detects every tick; per-pair scratch within one
  detect call is the adaptation that fits law 12's one-path rule.

## Decision

Thread-local scratch buffers (`world/scratch.rs`) reused across the pairs one thread tests, cleared
before every fill and read only within it, so a reused buffer never carries a stale value. The Vec
code is unchanged line for line (same pushes, same order, same capacity growth via `reserve` before
the fills); only the storage is reused, so the arithmetic is bit-identical by construction.

Where the buffers went:

- `hull_sat::edge_query`: both hulls' per-edge quantities (`edges`) were two fresh Vecs per pair.
- `hull_sat::pressing`: the incident faces' order, the `found` list, each candidate face's ring
  (`Placed::ring_into`) and the clip ping-pong (`clip_by_into` into `poly0`/`poly1`, alternating
  sides as the old `polygon = clip_by(&polygon, …)` did).
- `hull_sat::clip` / `hull_narrow::domain_into`: the domain's points Vec per patch per pair.
- `sat::clip_to_in`: the box-box clip's four side-plane buffers ping-pong the same way, and the
  domain points fill the scratch.
- `hull_narrow::closest_on_hull` / `nearest_surface`: each face's ring Vec per face per ball-hull
  pair fills the scratch ring.
- `hull_plane`: per-face ring and domain points reuse the scratch.

Early-out pruning, exact:

- `hull_sat::face_query` breaks as soon as one face axis alone separates the pair past the margin:
  the pair is rejected either way, and the old scan paid every face of both hulls before the edge
  test. While no axis separates past the margin the scan is the full old scan, ties included, so a
  kept pair's chosen face is unchanged.

Not taken (measured and rejected below): caching box shapes as hull surfaces per item (lifetime of
the borrowed `Surface`), per-iteration solver buffers (ADR-0024 measured slower), fresh
per-pair scratch owned by `World` (racy under the rayon pair loop).

## Measured and rejected

| Candidate | Why not taken |
|---|---|
| Box items cached as `SurfCache` hull surfaces so box-hull pairs skip `Placed::new` per pair | `Surface::Outer(&'a Hull)` borrows the item; an owned `Arc<Hull>` cannot back it without `unsafe`, which law 12 forbids |
| One `Scratch` owned by `World::detect` passed down | the pair loop runs under rayon; a shared buffer races, a per-task buffer allocates per item |
| Reusing `Contacts`-owned buffers across Newton iterations | ADR-0024 measured iteration-to-iteration reuse slower; detection scratch is per pair within one call |
| Box-box `consider` early-out on a separating axis | the 15-axis loop is short and the bias tie-break makes an early exit delicate; face_query's early-out already prunes the expensive hull path |

## Validation

- `cargo test --release -p creeer_physics`: 278 passed, 0 failed, 4 ignored (the same four slow
  probes ignored on the base commit), against 277 passed at base plus the new differential test.
- `world::contact::reuse_tests::reused_scratch_matches_fresh_buffers_bit_for_bit`: every pair
  (box-box, box-hull, hull-hull cuboid, 40-segment faceted cylinder, sphere) at several poses gives
  bit-identical contacts (points, normals, radii, features, patch, follows) with reused buffers and
  with fresh-per-call buffers (`set_fresh(true)` replays the old allocation pattern).
- `world::step_perf_tests::slab_and_fragments_poses_pin_to_base` passes bit for bit (the pins were
  measured on the base commit and reproduced by the step-perf optimisation; unchanged here).
- Allocations eliminated per hull-hull pair-surface: two edge-bit Vecs, one order Vec, one found
  Vec, one ring Vec per candidate face, one clip Vec per side plane per candidate face, one domain
  points Vec per patch — reused buffers replace them; a many-faced pair paid hundreds per call.
  Reported as counts, not wall-clock: the container is shared, so timings are not claimed.

## Cost

No new budget: detection keeps its existing per-step cost model; the change removes per-pair
allocator calls on the hot path. File lengths stay under 400 lines.

## Limits

- `Placed::new` per box-hull pair remains (box items have no surface cache; see rejected).
- Per-state contact geometry (`contact/measure.rs`, `contact/normal.rs`) still allocates its owned
  output Vecs; they are consumed by `Arc` per unique state (memoized per state in
  `contact/geometry.rs`), so reuse would clone what it saves. Audited, left as is.

## Addendum: multi-shape compound broadphase, BVH cull & ground sample dedup

Code: `crates/creeer_physics/src/world/shape_cull.rs`, `shape_bvh.rs`, `detect.rs`,
`hull_sat/sweep.rs`, `ground.rs`, `ground/projection.rs`, `ground_sample.rs`, `ground_hull.rs`.
Tests: `crates/creeer_physics/src/world/detect_cull_tests.rs`.

### Changes (all strictly conservative, zero missed contacts, exact ordering preserved)

1. **Sleeping-body emit cull (`shape_cull::active_bodies`)**: sleeping bodies whose conservative
   cached-`bounding_radius` AABB (expanded by `SKIN`) overlaps no awake body's conservative AABB
   are skipped before shape bounds, sorting, `SurfCache`, or pair iteration.
2. **Same-body single-node skip & body/BVH pair broadphase (`shape_cull::candidate_pairs`,
   `shape_bvh::ShapeBvh`)**:
   - Single-node bodies never emit self-pairs (`a.node == b.node` unconditionally skips in
     `meet_within`).
   - Bodies with `>= 4` shapes (`MULTI_THRESHOLD`) get a conservative union AABB check against
     other bodies, statics, and `ground::estimate` before per-shape checks.
   - Bodies with `>= 16` shapes (`BVH_THRESHOLD`) get a deterministic flat binary AABB BVH
     (leaf size 4, longest-axis midpoint split with index tie-break, planet-scale ULP pad
     `4 * f64::EPSILON * (scale + margin)` so planet-radius coordinates at `6.371e6 m` miss zero
     contacts). Partner indices are sorted ascending to preserve exact contact order.
3. **Lazy `SurfCache` (`hull_sat::surf_caches_masked`)**: `Placed` surfaces are built only for hull
   items entering at least one hull-hull candidate pair (0 built on terrain-only compounds).
4. **Single-pass shape bounds/ball & no duplicate ground check (`shape_bounds_and_ball`,
   `ground::contacts_kept_near`)**: computes world AABB and local bounding ball in one pass over
   hull vertices and reuses that check instead of re-scanning and re-querying `ground::estimate`
   inside `contacts_kept`.
5. **Ground sample dedup & lazy corner gaps (`projection::project_from`, `Feet::seed`,
   `ground_hull::hull_contacts`)**: reuses raw `(density, gradient)` samples from vertex `gaps`
   and `measure_face` midpoint checks as step 0 of `onto()`, and defers rectangle `corner_gaps`
   and `face_gap` until a sampled point can actually emit a bump (`kept(p).is_some() || gap < margin`).

### Check-reduction counts (`detect_cull_tests`, exact match to exhaustive `O(N*M)`)

- Two 100-piece compounds (400 hulls) + bumpy terrain + 3 statics (`4,120` contacts, exact match):
  - `naive_pairs`: `79,800` → `body_pair_candidates`: `16` (**99.98 % eliminated**)
  - `same_single_node_skipped`: `39,800`
  - `surf_caches_built`: `17`, `surf_caches_skipped`: `383` (**95.75 % eliminated**)
  - `static_shapes_tested`: `43`, `static_shapes_culled`: `1,157` (**96.42 % eliminated**)
  - `ground_shapes_tested`: `288`, `ground_shapes_culled`: `112` (**28.0 % eliminated**)
- Sleeping + airborne 100-piece compounds: `ground_body_culled = 200`, `ground_shapes_tested = 0`,
  `surf_caches_built = 0`.
- Planet-radius (`6,371,000 m`) compound pair and 20-node folded structure self-contact: exact
  match with exhaustive detection (zero missed contacts).
- `slab_and_fragments_poses_pin_to_base`: green (`drift = 1.047e-10 m` vs base `1.05e-10 m`).

### `compound_bench` measurements (`--release --features creeer_physics/profile`, shared host)

Shared-machine caveat: concurrent sibling builds/workers run on this host, so wall-clock jitter
appears on individual ticks (e.g. `pass` spiked to `0.361 ms` on tick 52 in the final run vs
`0.084 ms` on tick 90 in the intermediate run). Unprofiled baseline on base `15c92c8e`: 2-piece
p50 0.04 ms / worst 0.84 ms; 100-piece p50 0.26 ms / worst 1.58 ms (build 8.5 ms).

| Scene (`asleep`: 2-piece tick 84, 100-piece tick 112) | BEFORE (`15c92c8e`) | Phase 1 (cull + BVH + sleep + lazy surf) | Phase 2 (+ ground dedup) | Change |
|---|---:|---:|---:|---:|
| 2-piece p50 / p99 / worst | 0.08 / 0.59 / 0.96 ms | 0.04 / 0.46 / 0.74 ms | 0.04 / 0.44 / 0.61 ms | p50 −50 %, worst −36 % |
| 2-piece mean `detect` | 0.025 ms/tick | 0.019 ms/tick | 0.016 ms/tick | −36 % |
| 100-piece p50 / p99 / worst | 0.27 / 1.45 / 1.91 ms | 0.05 / 1.24 / 1.47 ms | 0.05 / 1.18 / 1.65 ms | p50 −81 %, p99 −19 % |
| 100-piece mean `detect` | 0.280 ms/tick | 0.118 ms/tick | 0.086 ms/tick | **−69 % (3.26×)** |
| 100-piece worst-tick `detect` | 0.810 ms (tick 54) | 0.840 ms (tick 90) | 0.541 ms (tick 52) | **−33 %** |

### Remaining limit

While awake on flat ground, the 100-piece compound's 198 horizontal side hulls sit ~13 cm above
the ground with ~0.30 m half-lengths, so `ground_hull::hull_contacts` still runs on them because
their sphere bound (`local_radius`) exceeds their height clearance. Further reduction on arbitrary
`Ground` fields needs a tighter conservative ground-distance bound without missing thin bumps or
dug rims.


## Addendum 2026-12-29: the forge pad handling ticks, measured (task: handling things on the forge's stone pad under 5 ms worst tick)

Measured on this container, single-threaded (`RAYON_NUM_THREADS=1`), release, the forge scene played
by hand (`forge_play_tests.rs`): carrying the striker over the pad, worst tick 9.0 ms with the
default threads, 11.5 ms single-threaded; `the_player_lights_the_tinder...` prints worst tick while
her hands work 12.82 ms single-threaded. Ratios, not wall-clock: the container is shared.

### Why one group solves with what moves

Bodies are grouped by union-find over the found contacts (`world/pass.rs::roots`). The pad (world
body 0) touches the ground statics with 9 contacts and carries 19 bodies, each flat face on the pad
as a 4-corner patch: 76 contacts of the 114 found (28 pairs). The player's body touches the hearth
floor, a wall and the charcoal bed. Anything the hands move joins the pad's group through the
contact chain, and `detect_awake` wakes every sleeper that touches an awake body until nothing new
wakes, so all 27 bodies are awake and stepped as one group of 26 rigid bodies plus the mover.

### How the group's cost splits (worst tick, profile feature on)

- detect slot 3.3-4.4 ms of a 8.3-10.4 ms tick; pass setup 0.28-0.31 ms; after 0.07-0.08 ms.
- group world (the TGS rigid step itself) 4.2-5.25 ms.
- factorise 13-21 us over 52 factorisations: the structure path is not the cost here; world steps 7,
  turn redos 1.

Micro-timed inside the big group's worst step (26 bodies, 126 contacts), summed over its 4 substeps:
normal solves 542-585 us, friction solves 476-565 us (together ~1.1 ms of ~1.3-1.5 ms timed),
manifold build 71-170 us, prepare_substep 50-61 us, warm start 20-31 us, position sweeps 114-117 us,
jitter settle 6-12 us. The velocity sweeps are the cost, and within them the contact loops.

### Why the sweeps run to their cap

`vel_iters = VEL_ITERS.max(len*2).min(64)` is 52 for 26 bodies. The sweep breaks when every body's
velocity changed by less than `VEL_EPS = 1e-5` since the previous sweep. While the hands drive a
body, its velocity keeps changing by 1e-5..1e-3 per sweep, and the resting bodies on the pad
micro-jitter at 1e-5..1e-4 m/s (friction stick-slip against the 4-corner patches), so the break
never fires: all 4 substeps run all 52 sweeps, 208 sweeps x 126 contacts. 48 of 356 big-group steps
in one run exceeded 60 sweeps total; the median converged step costs 20 sweeps (5 per substep).
Without a mover the group converges in 5 sweeps per substep.

### Measured and rejected

See target/agent-tmp/NOTES.md for the raw runs. Synthetic pad scene (20 boxes on a heavy pad, one
driven mover, 120 ticks, single-threaded release): baseline worst 3.32 ms median 2.08 ms.

| Candidate | Result |
|---|---|
| Skip normal+friction solves for contacts with both sides at rest (< 1e-3 m/s) while they stay so | worst 2.80 ms (-16 %) but the resting boxes slide: end-state hash 1.80 vs 2.65 (32 % off). Physics broken, rejected |
| ... normal solves only | worst 2.87 ms (-14 %), hash drift 0.05 %: still not bit-equal, gain too small, rejected |
| Exclude the hand-held body from the convergence delta check (`Body::held`) | no sweep reduction (the rest still jitter above VEL_EPS), worst tick no better, rejected |
| Exclude bodies faster than 0.05 m/s from the convergence delta | worst 2.28 ms (-31 %), median 0.90 ms, hash drift 0.27 %: a magic speed threshold that also excuses a struck body mid-impact from convergence (truncates blows). Rejected: no speed thresholds, converge don't truncate |

None of the brief's candidates survived measurement with the physics unchanged. The remaining honest
levers (fewer contact points for a flat face on a flat face, the pad as a support held by the ground)
change the patch model or wake physics itself and need a lead decision with the comparison tests the
brief asks for; nothing half done was committed to production code.

**Since found (2026-12-31, [ADR-0165](0165-fewer-solver-rounds-in-a-cut-step.md)):** the ticks over 5 ms are those cut into six substeps for something turning fast. What was tried against it is set aside.

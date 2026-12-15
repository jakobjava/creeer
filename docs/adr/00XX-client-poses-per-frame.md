# ADR-00XX: Poses, loose things and the drawn snapshot sampled once per frame

Status: accepted at merge (number assigned by the lead). Source:
`docs/audits/audit-client.md` §M3 and §m14 (minus (c)). Scope: the walking
frame's per-frame sampling only. No save or protocol change (base save 31 /
protocol 54 unchanged): pure in-process caching, drawn values identical.

## Prior work

- The poses *sample* was already memoised once per frame stamp
  (`client/draw.rs`: one interpolation sample and steered-draw step per
  variant per stamp, bumped by every entry point that moves what is drawn).
  M3 is the residual on top of it: the memo handed every caller its own
  *clone* of that one sample, ~15× a walking frame, and `aim` re-cloned
  again per ray. This change shares the sample itself.
- Build-once-share-the-`Arc` is the house pattern: the terrain log is
  `RwLock<Arc<Edits>>` share-on-write (ADR-0083), a held load's hull corners
  are one shared `Arc` per entity (`held_load::shared_points`), the drafting
  slots are one shared `Arc<Vec<WorldSlot>>` (`draft_site::SlotsCache`), and
  `planet_aim::AimCache` already computes the crosshair target once per
  camera pose and tick for every consumer. The caches below key on the same
  kind of frame stamp.
- `aim` already caches decoded shapes per entity (`aim.rs` `AimShapes`):
  rays were never re-decoding, only re-cloning the pose map and re-testing
  shapes. The ray sweeps themselves are left alone (see disposition).

## M3 — one shared pose map per stamp

Root cause: `Connection::poses()` returned an owned clone of the whole
sampled map per caller, and `Connection::aim` cloned it again on every ray
(boom 5 rays plus the crosshair's camera and eye rays). Cost scaled with
replicated entity count × subsystem count.

Fix (`creeer_server/src/client/draw.rs`): the memo cache now stores each
variant's sample behind one `Arc<BTreeMap<EntityId, Pose>>`.
`poses_shared()` returns that `Arc` (a hit is a lock + refcount bump);
`poses()` is unchanged in signature and values — it clones out of the same
shared sample. Migrated walking-frame callers, all reading identical values:
the snapshot build in `planet_net` (including `fallen_bones`, which cloned
the whole map *per fallen character* and now takes the shared map), `mech_view`,
`ground_cover`, `people_ground`, `crossings`, `hud_seen`, and server-side
`aim` (the sweep reads the shared map in place; ray semantics untouched).
`mech_view_parts.rs` has no `poses()` call of its own (it takes the map as a
parameter) and needed no change.

Server cost: a miss wraps the already-sampled map in an `Arc` (previously
the miss cloned the map into the cache; now it stores an `Arc` clone) — one
sampled map per stamp per variant, as before, and strictly less cloning on
the miss path. A hit is O(1). The 5 ms server tick budget is unaffected.

Unmigrated clone-API callers (kept on `poses()`, by whitelist or by slice
scope): `solid_view` (via `solid_pieces`), `tree_view`, `stress_view`,
`planet_camera::own_head` and the boom's own lookup, `held_load::predict_own`,
`draft_site::draw_world`, `draft_snap`, the sound paths, `fastening`, and the
bench/script/shot/test callers. Each still pays one map clone per ask; they
are the sequel's migration list, in the order the audit named them.

Aim disposition: sweeps unchanged, map source only. An exact-ray memo
(origin, direction, length, stamp) was considered and rejected on the bench
evidence below: the aim phase is the smallest phase measured, the rays of
one frame are distinct (the boom's five, then the crosshair's camera and
eye rays), and the crosshair target is already computed once per frame by
`planet_aim::AimCache` — identical-ray repeats are approximately none, so a
memo would buy keying cost, not hits. Correctness of the shared-source
change is pinned by the 19 existing server aim tests (unchanged) and by
shared-vs-clone value equality in the new draw test.

## m14(a) — loose things built once per frame stamp

`LooseView::things` rebuilt the whole drawn Vec at the snapshot draw, the
crosshair aim and the ground cover (~3×/frame). It now caches behind the
existing signature, keyed on the frame stamp (`update` bumps a version once
a frame, before any ask), fingerprints of the taken set and of the laid
things the build reads (id, place, turn, size, colour, mass, word), and the
rock table's identity. A hit returns a clone of the cached Vec (Copy
elements); a changed stamp or set rebuilds with identical contents, order
included. `held_load`'s loose lookup shares the build without a signature
change.

## m14(b) — the drawn snapshot built once per frame stamp

`PlanetSession::snapshot` built fresh Vecs (and cloned each character's
source `look`/`parts`) on every ask. It now caches the built snapshot in the
session, keyed on the poses stamp plus the counts of the tables the build
walks (kinds, items, ages, broken, swing aims): a repeat ask in the stamp
returns the build without rebuilding; the next stamp refills the cached
vectors (clear + refill, capacities retained). The build moved to
`planet_net_snapshot.rs` (the 400-line limit). Two honest limits, both
forced by callers outside this slice's whitelist: the returned snapshot is
still owned (signature preserved for `planet_ui`, the play bench and the
shot callers, which mutate or hold it), so a hit clones the built snapshot
instead of re-running the build that precedes it; and `DrawnPerson.look`
(`Vec<String>` outfit, in `people.rs`/`creeer_net`) and `made` parts stay
owned values — sharing them by `Arc` would ripple into the renderer
consumers. What is eliminated is the *rebuild* work per extra ask:
poses sampling (now the shared map, and no per-fallen-character clone),
part generation, member coalescing, held-load bounds and the source
look/parts clones, which now happen once per stamp, on the build.

## m14(d) — draft refreshed exactly once per fly frame

`draft.update` ran twice per fly frame (before the branch, with the
pre-move camera, and inside it). The pre-branch refresh now runs only when
walking (unchanged timing there); the fly branch refreshes once, after the
fly move, via `fly_move_and_draft_refresh` in `app/planet.rs` (the speed-by-
height move and the refresh, one call site). The tape's live end is thereby
aimed with the post-move camera, pinned by
`a_fly_frame_aims_the_tape_with_the_post_move_camera`.

## m14(c) — deferred

Solid spec hashing in `solid_view.rs` is **not** in this slice: that file
has committed edits on the running `g3-marks` branch and is a sequel after
marks merges. `solid_view`, `tree_view` and `stress_view` likewise keep the
clone API here.

## Bench evidence (before → after, `--play-bench <scene> --seconds 6 --gate`)

Both scenes failed the `OWN_GATE = 6.0 ms` worst-own-work gate before *and*
after on this machine, under heavy multi-agent contention (render p50
12–49 ms, server thread p50 up to 8.6 ms, single-frame spikes in every
phase incl. `session`): the gate failure is the machine, not the phases
this slice touches, and is reported as measured rather than claimed green.

| phase p50 (ms) | fell before | fell after | fell after (rerun) | bridge before | bridge after |
|---|---|---|---|---|---|
| snapshot | 1.43 | 1.45 | 1.46 | 1.26 | 1.33 |
| aim | 0.26 | 0.26 | 0.22 | 0.27 | 0.20 |
| scene | 1.23 | 1.31 | 1.24 | 1.20 | 1.32 |
| own-work worst (gate 6.0) | 20.81 | 63.65 | 42.88 | 78.82 | 100.87 |

At bench entity densities the eliminated clones are sub-millisecond and the
p50 phases are unchanged within the contention noise; the multiplicity
removal is proven structurally by the counting tests (one shared build and
one sample per frame across snapshot + people-ground + crossings + aim;
one things build per stamp across the three patterns; one snapshot build
per stamp), and scales with entity count where the bench scenes do not.

Tests: `a_walking_frame_samples_poses_once`, `shared_poses_are_one_arc_...`
(server), `things_are_built_once_per_frame_stamp`,
`snapshot_is_built_once_per_frame_stamp`,
`a_fly_frame_aims_the_tape_with_the_post_move_camera` — written first, red
for the missing seams, then green. `cargo xtask fast`: file-length, banned
words, fmt and clippy pass; release tests pass except one wall-clock assert
in untouched `creeer_sim` (`a_mounted_crank_pin_reciprocates_a_built_frame`:
worst tick 14.17 ms against its 5 ms assert under the same contention,
physics error 0.0; passes isolated; this branch's diff to `creeer_sim` and
its physics/math/mech/net dependencies is empty, so the failure is the
loaded machine, not this slice).

## Measured and rejected

| Experiment | Verdict |
|---|---|
| Exact-ray memo in `aim` | Rejected: aim p50 0.20–0.27 ms (smallest phase) before and after; a frame's rays are distinct and the crosshair target is already deduped by `AimCache`. No identical-ray repeats to buy. Prescription allows a memo only on that attribution; it is not made. |
| `Arc<PhysicsSnapshot>` / `Arc<[Thing]>` returns | Rejected: ripples into non-whitelisted callers (`planet_ui`, play bench, shots, `held_load`) that take owned snapshots and vectors. Caches stay internal behind the existing signatures. |
| Deleting `poses()` once migrated | Rejected this slice: unmigrated callers in forbidden files still need the owned map; the clone API stays until the sequel migrates them. |

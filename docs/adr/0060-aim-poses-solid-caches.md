# ADR-0060: decode each solid once, sample poses once a frame, free rebuilt solid meshes

Status: accepted (bug-fix branch, 2026-12-11 playtest symptom 4, `docs/audits/play-2026-12-11/tool-perf.md`).
LAWS 10/11 (respond at once; fast and real together). Generic caches keyed by shape, never by activity (Principle 14).

## Decision

1. **Aim decodes each solid once.** `AimShapes` (server `client/aim.rs`) caches a decoded
   `SolidBody` per entity under its spec key (revision + byte length; a cut bumps the
   revision with its new bytes, a respawn forgets the entry). A solid not yet decoded is
   **not culled at all** — its true radius is unknown until decoded, and any blind reach
   missed long trunk solids on a first aim across them (review finding 1, addendum below);
   once decoded it is culled by its own bounds radius about its pose origin on every aim.
   `aim_rays::solid_ray` no longer decodes.
2. **Held bounds decode once.** `held_load::solid_bounds` caches `(centre, half)` by spec
   fingerprint, like `shared_points` already did for hull corners.
3. **One poses sample per frame.** `Connection::poses`/`server_poses` share a stamped memo:
   the stamp mixes a generation bumped by every moving entry point (`update`, `input`,
   told messages, `set_hold`, `set_statics`, solid cuts) with the drawn tick, newest
   snapshot, predicted tick and time-since-tick, and the steered hold's stamp. Equal stamps
   are the same sample, so each variant is sampled (and the aimed hold re-stepped) once per
   frame for every caller — snapshot, aims, HUD, holding.
4. **Solid meshes are freed on rebuild.** `MeshArena::replace` reuses the mesh id and
   `remove` frees the slot for reuse; dead ranges are reclaimed by compaction once they
   outweigh the live ones. `SolidView` replaces in place on a spec-hash change and frees
   meshes of solids and standing stems that leave view. The discarded whole-`Tree` clone
   per notched tree per frame is gone (`TreeView::find_standing` deleted; the caller uses
   the copied `Standing` it already had).

## Prior work

- The body's aim shape cache (`AimShapes`, 2026-10-28) already decoded each hull once
  behind a reach cull; solids were the one kind bypassing it (`reach_of(Solid) = 4.0` was
  dead code). This extends that cache to solids rather than adding a parallel one.
- The steered probe already caches a carried solid's shapes keyed by kind equality
  (`steered.rs`, with the reason in its comment), and `SolidView` already rebuilt meshes
  only on a spec hash — both are the same "keyed by the shape's own bytes" pattern.
- `held_load::shared_points` already caches hull corners by an FNV fingerprint of the
  corners, bounded at 512 entries; the solid-bounds cache follows it exactly.
- Unity Netcode for Entities' interpolated ghosts (cited in `client/held.rs`) sample each
  ghost once per rendered frame into a component buffer consumers share; the poses memo is
  the same shape over our snapshot playback.

## Measured

- `aim_decodes_each_solid_once`: 120 aims over 3 solids decode only the squarely-aimed
  solid, once (before: every solid decoded every aim, counter 0 of the expected 1).
- `poses_are_sampled_once_until_the_frame_moves_on`: 5 asks = 1 sample per variant.
- `--play-bench aim` (new: first-person feller, axe held, target and aimed hold every
  frame, `SolidView` drawing the notched stem): aim phase p50 0.46 ms / p99 1.09 ms over
  460 frames with a tree felled; pose samples 467 (≈1 per frame, was one per caller —
  the audit's bridge bench counted 4,969 `poses()` calls in 12 s); aim shapes built 2.
  Machine was shared with parallel agents' builds, so phase times are indicative; the
  counters are exact.

## Measured and rejected

| Idea | Why rejected |
|---|---|
| Key the aim cache by revision alone | The spec bytes are the truth a client draws; revision follows the sender's cuts and a resync replaces bytes wholesale. Fingerprinting the bytes (cheap scan vs. replaying every cut) cannot disagree with what is drawn. |
| Memoize poses by drawn tick alone | The predicted avatar and the steered hold move between drawn ticks (time-since-tick, smoothing, live hold target). The stamp includes them; a tick-only key returned stale poses in the steered tests. |
| Free mesh arena space only at the tail | Ranges interleave (levels are contiguous ranges), so tail truncation frees almost nothing. Tombstones plus an in-place compaction that remaps live offsets reclaims regardless of order, and ids stay valid. |
| Lower the compaction threshold to keep buffers tiny | Compaction copies the live buffers; it only pays once dead space outweighs live space (then the copy is amortised by the dead bytes). 8192 dead vertices minimum keeps small arenas churn-free. |

## Addendum (review findings, 2026-12-11 branch review)

- Finding 1 (blocker): the original fixed 4 m pre-decode reach made striking a long
  trunk solid (one solid notch-to-top, >8 m on tall trees) history-dependent — a first
  aim across it >4 m from its centre passed through it. Fixed as decision 1 above;
  regression test `a_first_aim_at_a_long_solid_hits_across_its_whole_length`.
- Finding 2: the cache key is O(1) (revision + length); hashing whole spec bytes on
  every aim kept per-aim cost O(spec bytes). Sound under the protocol invariant in
  `aim.rs::solid_key` (bytes change only with a revision bump or a forgetting respawn).
- Findings 3/4: `MeshArena` compaction now renumbers live ranges (the vec shrinks too),
  and `MeshId` carries the slot's registration generation so a stale id cannot free the
  slot's new tenant (`a_stale_id_does_not_free_the_mesh_that_reused_its_slot`).

## Known limit

Still unrouted: `sounds_things` decodes a solid per sound event (rare, not per frame);
recorded in `docs/future-improvements.md`.

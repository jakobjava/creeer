# GS-9 — Standing trees materialise as rooted compounds (agent report)

Branch `agent/gs-9-standing-materialisation`, base `g3` @ 187c93e6 (+ mat-t12 merge).
Design: `docs/plans/generic-solids-tasks.md` GS-9 + ADR-0071 (addendum appended).

## What changed (commits)

- `73e577b0` GS-9 sim: delete `Tree::trunk_collision` + `chop::struck_stem_top`;
  save **VERSION 37 → 38** (trailing `TREE` roots; cuts written empty, trunks 0,
  standing specs empty); VERSION pins v25/v29/v30/v32/v34/v36 updated; decoded
  fixtures renewed via `write_decoded_references` and byte-verified (v36/v5:
  only the version-stamp byte differs; v11: stamp + trunks/roots bytes; no
  input `.bin` changed).
- `6a0000e7`+`08d99d8d`+`0b259c96`+`980b1e0a` client: prediction trunks built
  from the leaned centreline; deleted dead procedural branch-draw chain
  (`tree_canopy`, `Placing`/`rod`/`up_the_stem`, `Made::Log`, log mesh) whose
  last caller GS-9 removed; ADR-0071 addendum + future-improvements rows.
- Server commits (`6a0000e7` series): materialisation (below), deletions,
  test repointing, file splits for the 400-line gate, clippy/fmt fixes.

## Inventory (step 0, verified by grep on this base)

| Surface | Where it was | Fate |
|---|---|---|
| `lay_trunks{,_now}`, `trunk_shapes`, `Trees.trunks` | server `trees.rs`, `trees_sever.rs` | **Deleted** (scan now materialises) |
| `Tree::trunk_collision` | sim `trees/felled.rs` | **Deleted** |
| `Solids.standing` | server `solids.rs` | **Deleted** (rooted roots in `solids.bodies`) |
| `spawn::standing_stem_solid` (runtime) | server `spawn.rs` | **Deleted** (sim save-migration copy stays for GS-11) |
| `struck_stem_top` | sim `trees/chop.rs` + client `tree_draw` | **Deleted** (client `notched_tree_upper` deleted with it) |
| `Trees.cuts` writes + Cut mirror | `contact_standing.rs`, `spawn.rs`, `felling.rs` | **Deleted** (field remains, always empty, until GS-11) |
| `clear_of_trunks` | server `trees.rs` | **Kept** (GS-12), now measured in the leaned frame |

## Design (as built)

- Scan (12 m player / 4 m awake, every 10 ticks, 1 new stem/scan in id order):
  GS-1 stem piece `stem_solid(0,H)` at the `leaned_stem_turn` root pose +
  GS-8 `attach_branches` branch pieces/bonds, one GS-6 compound. Stem body
  first (8 branches), remaining branches paced 24/scan, stem-or-batch per
  scan; `ensure_rooted` (blow path) completes immediately.
- Clamp: `Support::Clamped` node masks (no joint group — measured ~16 ms/tick
  for a 42-tree stand as awake Fixed-joint groups vs 0.7 ms physics step with
  masks). Rooted body carries stem hulls only (exact compound mass/centre);
  branch hulls build at the fall via `body_for_compound`.
- Stem hulls: ≤3-cell contiguous spans, sampled ring points (first/mid/last
  cell, every 2nd vertex), cached per stem revision. Fresh stem build
  ~2.2 ms contended (vs ~17 ms `physics_hulls` grouping, ~13 ms full-span
  Quickhull — probes in ADR addendum).
- `contact_standing_tree` (kept for GS-10) works on `solids.bodies[root]` in
  piece frame, commits in place (frame-preserving rivet; compound commit only
  if the groove parts the stem). `go_over` severs the rooted stem (plane +
  `Sever` marks on plane-crossing bonds — the 2 µm kerf sliver otherwise
  settle-merges and rejoins the stem, measured), stump stays rooted,
  branches above transfer with their bonds. Severed pair `let_pass` so
  conjugate faces don't block hinge rotation.
- Dematerialise: untouched (all pieces at birth revision, bonds intact,
  nothing fastened) partial-or-complete compounds return to recipe in the
  scan and at save (`persist_save::to_save` filters them from WRLD/SOLI/TREE).
- Client: rooted roots never spawn as solids (session filter +
  `solid_drawn` guard); stumps draw via `TreeCut` bytes as before.
- Severance tick skips rooted roots (GS-10 owns rooted pricing); hot-site
  discovery skips rooted pieces (6,500 pieces cost ~19 ms/hot-step unfiltered).
- Sleep groups: already-asleep members count as settled
  (`creeer_physics/world/sleep.rs`) — resting on a permanently asleep rooted
  stem otherwise never sleeps.

## Tests

New (`trees_rooted_tests`): row-13 walk (≤ surface-radius penetration over
240 ticks vs rendered centreline, clamped pose holds <0.1 mm), payload
(1,171,095 spec bytes / 156 pieces, pinned <2 MiB), tick budget
(`materialisation_tick_budget_200_tree_stand`: 1096 trees grown in the ring,
paced scans sampled worst ≤5 ms in serial runs), dematerialise→re-materialise
spec hash equal (untouched), full-height birth + bonds count, no-solid-mesh.

Repointed (assertions kept, staging moved to the rooted stem): contact,
strike aim/height, trees b–g (ledgers scoped to the tree's matter via
`tree_matter_ids`), tree joints (leaned frame + rooted-body touches),
made-tools, hot-work, mech disc. Deleted with their subjects:
`the_standing_stem_solid_starts_below_ground` (replaced by full-height birth
asserts), `a_felled_crown_wears_the_trees_own_tone` (procedural branch draw
deleted), `trunk_collision_follows_the_curved_trunk` rewritten against the
rooted stem surface.

## Merge of g3 (2026-12-16)

`git merge g3` (110 commits): two conflicts only. `world.rs` (ages field
comment: took g3's shortened line; file kept at 400 lines by folding three
doc comments into trailing ones) and ADR-0071 (kept both addenda: GS-9 and
g3's fragment-step-perf). `session.rs` needed one comment merge for the
400-line gate. ADR `00XX-kind-gates-from-claims` was renumbered 0108 by g3.
No new ADR from this task (GS-9 addendum lives in ADR-0071).

Merge regressions found by the gate and fixed (all passed on g3):
- `lod_tests` (2): rooted stems' bounding balls joined crate islands, which
  then parked rooted bodies (extra 3 bodies; lost anchors). `regions.rs::park`
  now strips rooted roots from islands (clamped to the world, not parkable).
- `play_tests::in_typical_play...`: stale-pose loop indexed a rooted root the
  client never receives; skips it (as the in-view count above it already did).
- `mech_powered_tests::a_spinning_disc...`: world-wide solids mass included
  neighbouring trees materialising paced mid-test; now measures mass apart
  from standing trees' compounds (same 2e-3 tolerance).
- The earlier "pre-existing" failures listed in the first report no longer
  exist: g3's own run passes them; all were GS-9 interactions and are fixed.

## Acceptance (brief) — all met
- Walk-into-rooted-stem, payload bounded, tick-budget 200-tree stand,
  dematerialise hash equality: `trees_rooted_tests`, green in the gate.
- Deletions (lay_trunks, trunk_shapes, trunk_collision, Trees.trunks,
  runtime standing_stem_solid, struck_stem_top, Solids.standing, Cut mirror):
  done, see inventory.
- No solid mesh for rooted stems: session filter + test.
- ADR-0071 addendum, future-improvements rows: present after merge.

## Gate
`cargo xtask fast`: **all steps passed** (log target/agent-tmp/gate.log),
including the serial `tick_budget` lane; no budget loosened.

## Save / protocol verdict

Protocol: **unchanged** (no wire change; GS-10 owns it).
Save: **VERSION 37 → 38** as above (bytes change: cuts/trunks/standing now
written empty, trailing roots; old saves migrate at load in
`migrate_legacy_standing`).

## Could not verify / open questions

- Tick-budget worst-tick numbers are contention-sensitive on this shared PC
  (sampled paced ticks measured 2–6 ms contended; the serial-lane test passed
  standalone). The 5 ms budget itself was not moved.
- Conjugate-face hinge dynamics (GS-10 structural severance should revisit):
  a thick-hinge butt can creep-balance on face friction; see ADR addendum.
- Client notch visibility and prediction statics await GS-10's wire.
- `clear_of_trunks` kept per brief (both refusal paths coexist until GS-12).
- Stem foot cap at z=0 on slopes (GS-1 contract) — recorded limit.

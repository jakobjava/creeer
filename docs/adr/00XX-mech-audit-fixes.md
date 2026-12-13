# ADR-00XX: Mech audit fixes — cam energy, mixed-island freeze, incremental rebuilds, hooked joint, per-part gravity

- **Status:** Proposed (fix-audit-mech branch; renumber at merge). Fixes
  `docs/audits/audit-mech.md` findings M1, M2, M3, m1, m3, m4, m5 at HEAD
  `d95591d0`. m2/m7 were already merged (`c24d1d54`); m6 verified gone (below).
- **Builds on:** ADR-0045 (composable mechanical power), ADR-0046 (fundamental
  interactions), mech #1–#14 fixes in `crates/creeer_sim/src/mech_world`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Real trip-hammer / drop-cam geometry (snail cam with a steep drop face) | Hammer rides the rising flank, leaves the follower at the drop edge, and free-falls; driving the cam backwards lifts the hammer up the drop face and pays its potential. | **Taken (M1).** The follower contact is unilateral: conservative load while the cam lifts, no load while the hammer falls free along the flank, strike at the fall's end for exactly the lifted height. |
| Game physics engines' island freezing (Box2D/Unity islands sleep whole) | A connected island steps or sleeps as one body; members are never partially integrated. | **Taken (M2).** A mixed island freezes whole when any member host is absent — the coupling cannot turn one side only. |
| Rigid-body broadphase "relative pose" stamps (distance/projection invariants) | Relative geometry is tested by invariants unchanged under rigid motion, not by world-frame differences. | **Taken (m1).** `poses_stale` compares mate distance to the anchor and axis projections — exactly preserved by carrying *and turning* a rigid island. |
| Dense Schur-complement solves (creeer_mech `solve.rs`) | Constraint factorisation reused while grips/flows are unchanged. | **Kept (M3a).** Only the rebuild side changed: unchanged islands keep their factorisation through edits. Sparse factorisation is the remaining lever for M3(b) — see Residual. |

## Decision

- **M1 (cam energy).** `cam_phase` is now continuous: cosine rise on
  `[0, 0.82)`, cosine fall on `[0.82, 1)`. The old instant drop charged ~0 work
  on a backwards crossing, minting `m·g·h` per rock (≈41 J/cycle at the audit
  numbers; measured 782 J of strikes vs −173 J of shaft work over 20 rocking
  cycles in the red test). `cam_step` carries `cam_peak` (highest lift since
  the last drop): rise and backwards-traversed fall load conservatively
  (`−m·g·h·dlift/dθ`); forwards-traversed fall loads nothing (hammer free);
  the strike at the fall's end pays `m·g·h·cam_peak`. Rocking across the drop
  now emits no strike and pays on the backwards flank traverse. An honest
  forward revolution still pays full `m·g·h` and strikes full `m·g·h`.
  The rocking test books crank work at midpoint velocity (the drivetrain's
  own booking in `book.rs`) less final shaft KE — start-of-tick sampling
  misbooks each direction-flip tick by the speed change across it.
- **M2 (mixed island).** Pinned semantics from the lead: freeze the whole
  island when any member host is absent (generalising mech #1's all-absent
  rule). No per-node holding.
- **m1 (rotating island).** `poses_stale` uses rigid-motion invariants for
  multi-axle islands. Note the audit's sketch was insufficient alone: the
  anchor-relative *position vector* also rotates with a rigid island, so the
  position test rebuilt a yawing machine every tick too (measured: 119
  rebuilds in 119 ticks). Lone-axle absolute test unchanged.
- **m3 (second gear mesh).** Refused at attach: the gear that would complete
  a second mesh between an already-meshing axle pair returns `None` (visible
  to the caller/server error). First pair intact. A mesh formed purely by
  host motion into engagement is still deduped at discovery (one mesh per
  pair is the model) — refusing there has no caller to refuse to.
- **m4 (winch hooked joint).** `MechPart.hooked: Option<(entity, node)>`;
  `hook_winch` takes `(entity, node, node_pos)`; `BodyProbe` answers per
  node. The server resolves the hooked joint as the load joint nearest the
  drum (the wire command carries no aim point) and probes that joint.
  **Save 30** trails hooked node + M1's `cam_peak` per part; older saves
  default node 0 / peak 0 (previous behaviour, safe direction). **Protocol
  unchanged (53)**: the hook command shape did not change. m4 is pinned by a
  sim-level test (brief-allowed): the server command cannot name a joint,
  so joint-exact rope physics is pinned in `MechWorld`; server resolution
  is covered by the existing winch-hoist tests.
- **m5 (gravity sample).** `StepContext.part_gravity: Vec<(MechId, DVec3)>`
  (mirroring `rotor_flow`); cams and float/pocket rotors sample at their own
  part, falling back to the context gravity. The server samples the planet
  field at every part's pose. No save/protocol change.
- **M3(a) (worst tick on edit).** Edit-triggered rebuilds reuse any island
  whose axles, element keys, poses **and baked inertia** are unchanged
  (inertia stamp added to `Island`; attaching mass therefore still rebuilds
  that island fresh, state carried by key). Measured on a settled 200-axle
  gear chain (release): an unrelated mount builds ≤1 island (its own) and
  the best mount tick steps in 0.6 ms (budget 5 ms); mount ticks coinciding
  with a grip-flip refactor pay case (b)'s cost, measured separately below.
- **m6 verification.** `grep sea_radius` in `crates/creeer_sim/src/mech_world`
  returns nothing at HEAD: rotor-flow deleted it (`cb02ec7f`). Recorded only.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests at `d95591d0` (commit `d5df9053`) | M1: 782 J strikes vs −173 J shaft work (20 cycles). M2: parked axle driven. m1: 119 rebuilds/119 ticks. m3: second mesh attached `Some(5)`. m4: tension at node-0-side probe `[0,−4.72,0]` not hooked `[6,0,0]`. m5: distant cam strike dot 0.0. M3(a): 13.4 ms unrelated-mount step. |
| M1 torque-impulse charge on the reverse crossing (kept discontinuous profile, charge `m·g·h` over the crossing tick) | **Rejected.** The charge torque (~500 N·m for one tick at rocking speeds) reverses the shaft impulsively in the implicit solve; extracted work depends on the tick's midpoint velocity and either undershoots (creation remains) or overshoots into reversed spin. The continuous flank spreads the same work over the flank arc at bounded torque. |
| M1 continuous flank with conservative load in both directions + strike at fall end | **Rejected.** Forward fall returns `m·g·h` to the shaft *and* strikes `m·g·h`: paid twice, created once per revolution. The unilateral (free-fall) flank is what makes the strike honest. |
| M3(b) grip-flip refactor at 200 axles (brake toggle on a settled chain, release) | **Measured, residual stands:** 100 axles 7.9 ms, 200 axles 53.2 ms (ratio 6.73 < cubic 8). One forced flip can refactor repeatedly across active-set rounds of that step. Exceeds the 5 ms budget at 200 — per the brief, **STOP**: no island-size cap and no sparse-solver rewrite without a lead decision. Recorded here and in the test's printed samples. |

## Residual / follow-ups

- **M3(b) worst tick at large island sizes** (dense Schur refactor per grip
  flip): needs a lead decision — sparse factorisation, refactor amortisation
  off-tick, or an island-size policy. The incremental-rebuild half (M3a) is
  fixed and pinned; this half is measured above.
- **Rendered cam lobe** (`creeer_render::extrude_shapes::cam_lobe_contour`)
  still draws the old instant drop; the sim flank is now a smooth fall over
  `[0.82, 1)`. One-line contour update in the render crate (outside this
  branch's whitelist) should follow.
- Gyroscopic share still uses the island's first host spin (pre-existing,
  `docs/future-improvements.md`).

## Validation

- `cargo xtask fast` green apart from g3's known server failures (see
  AGENT_REPORT for the exact list and the base-commit comparison).
- New tests: `crank_rocking_across_cam_drop_creates_no_energy`,
  `honest_forward_cam_drop_pays_full_strike_energy`,
  `cam_closed_loop_load_work_plus_strikes_never_positive`,
  `belt_does_not_drive_parked_axle_in_mixed_island`,
  `rigidly_rotating_island_is_not_stale`,
  `second_gear_mesh_on_same_axle_pair_is_not_silently_dropped`,
  `winch_hook_uses_hooked_joint_not_node0`,
  `distant_machine_uses_local_gravity`,
  `large_island_rebuild_stays_in_tick_budget`,
  `the_version_30_fixture_keeps_its_hooked_joint_and_cam_peak`.

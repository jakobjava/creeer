# ADR-0077: Mech audit fixes — cam energy, mixed-island freeze, incremental rebuilds, hooked joint, per-part gravity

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
  branch's whitelist) should follow. (Round-1 item 7, record-only: no
  render code changed; LAWS 4 follow-up stands.)
- **m4 wire/render residual** (round-1 item 4, record-only): the server
  picks the hooked joint nearest the drum, not the aimed joint (the wire
  carries no aim point), and the client view carries the hooked entity
  only — so a rope can *render* to joint 0 while its tension acts at the
  far joint (LAWS 4). Pinned in the original brief as no-protocol-change;
  fixing it needs an aim point on the wire (protocol bump) and a client
  view field, both outside this branch's whitelist. Recorded, not changed.
- Gyroscopic share still uses the island's first host spin (pre-existing,
  `docs/future-improvements.md`).

## Round-1 addendum (2026-12-13 review fixes, items 1–8)

Review gate on round-0 HEAD `b0dc91a2` failed only via items 1–2 below
(server suite 271 passed there). Red-first commit `4ffa60be`; fixes in
`c47c969d` (item 1), `4e669953` (items 3+6), `405a028e` (item 5),
`d3088e44` (item 2). No save/protocol change this round (save 30,
protocol 53 already carried).

- **Item 1 (blocker, mixed-island gather).** Round-0's M2 freeze gated the
  drivetrain step but not external work: `gather_work` ran first and skipped
  only own-absent-host parts, so a world-host winch/saw/cam belted through a
  parked entity axle wound rope, cut and struck at frozen speed/angle, and
  the server applied it. Fix: island-active is computed before gather and
  frozen islands' member ids are passed in; `gather_work` skips every part
  they own. No `StepOutput`/protocol shape added — frozen islands simply
  emit nothing. Measured red: winch `rope_out` bits changed while parked;
  green: bit-unchanged with zero reactions/saw hits/strikes (winch + saw +
  cam preconditions all witnessed live before parking).
- **Item 2 (blocker, M3 test).** The round-0 wall-clock asserts flaked:
  full-suite ratio 8.08 (fail) vs 5.06 solo, and best-of-5 mount sampling
  masked worst ticks of 18.5 ms. Replaced per the review prescription with
  deterministic count pins (prescribed exception to no-weakening): mounts
  build ≤1 island at 200 axles; grip flips build 0 islands at 100 and 200.
  Timings are now *reported* (eprintln), never asserted: worst-of-5 mount
  ticks `[12.99, 12.95, 0.69, 0.69, 12.94]` ms — profiled with builds
  delta = 1 throughout, i.e. the ~13 ms ticks are big-island grip-flip
  dense refactors (case (b) residual), not rebuilds; the mount's own cost
  is the count pin. Grip-flip step reported 7.9 ms @100, 53.7 ms @200
  (ratio 6.76). **The M3(b) residual stands STOPped** as before; the
  worst mount tick exceeding 5 ms is that same residual, recorded here
  rather than masked by sampling choice.
- **Item 3 (m1 orbit hole).** Anchor-only invariants missed a mate orbiting
  the anchor at constant radius/axial offset (swing arm pivoted at the
  anchor axle): its mesh to a non-anchor mate breaks with every anchor
  invariant preserved (red: 0 rebuilds over 40 ticks of swing while C–B
  passed mesh tolerance). `poses_stale` now also stamps pairwise mate
  distances; the false "any relative motion breaks an invariant" comment
  is corrected. Rigid-carry test stays at 0 rebuilds.
- **Item 5 (cam sampling leak).** Tick-start sampling minted energy on
  adversarial walks (red: +17.108 J load work over 20 forward-jump/
  backward-walk cycles at slew ≤0.5 rad/tick, mgh = 41.19 J; the reviewer's
  single-walk measurement was ~+1.8 J). `cam_step` is now interval-exact:
  contact lift change over the tick's anticipated interval, segmented at
  flank boundaries (forward fall segment remains free; strike peak
  includes boundary candidates). Contact segments telescope over a
  prescribed angle path, and the peak follows the end-of-tick lift down
  on every backward contact tick — wrap-crossing ticks included
  (round-2 item 1 below; round-1's first version kept a stale peak
  there). Tests assert ≤1% of mgh at slew ≤0.5 rad/tick (walking net
  +17.1 J → ~0; wrap-crossing cycle +0.572 J/cycle → 0.0 over 20
  cycles); honest strikes and rocking unchanged. **Remaining slew
  bound (honest), corrected round-3:** round-2's "exactness above is
  for prescribed paths" was still overstated — the forward-overshoot
  double-pay (round-3 item 1 below) happens on a prescribed path
  itself, not via drivetrain anticipation. Current claim, scope-bound:
  at slew ≤0.5 rad/tick, walks net ≤1% of mgh over 20 cycles (measured
  ~0.0 J: contact segments telescope, backward peaks follow end lift,
  strikes pay the pre-wrap peak only with post-wrap end lift becoming
  the new peak). In the drivetrain the interval anticipates travel
  from the start-of-tick speed, so actual-vs-anticipated travel
  differs by the tick's speed change (second-order). Strikes are also
  capped at one per tick, so slews above one revolution per tick
  understate strike energy (safe direction: no creation). No
  unbounded-slew exactness is claimed.
- **Item 6 (gear-ratio stamp).** `ElemKey::Gear` is pair-only and gear
  inertia ignores teeth, so same-tick remove+replace at the same radius
  reused the stale ratio (red: ratio stayed −1.0 exactly after 12T→24T).
  `Island` now stamps baked gear ratios by axle pair; reuse requires them
  unchanged (green: −0.5).
- **Items 4, 7 (record-only):** see Residual bullets above; ADR text
  verified/added, no code changed.
- **Item 8 (this ADR's Validation).** Corrected below to the measured
  gate state.

## Round-2 addendum (2026-12-13 review fixes, items 1–2)

Review gate on round-1 HEAD `312ac021` was EXIT=0 with items 1–2 below
open. Red-first commit `bf38eb7a`; fixes `f20172ef` (item 1),
`1811a138` (item 2). No save/protocol change.

- **Item 1 (blocker, cam peak stale on backward wrap-crossing).** The
  round-1 peak-follows-down rule applied only when a backward tick
  crossed no boundary, so a backward wrap-crossing tick kept the
  traversed peak (0.0187) after lift fell (to 0.0048) and the next
  forward tick struck the stale height: the reviewer's continuous
  cycle `[+0.5, −0.5, +0.45, −0.5, +0.05]` rad at slew ≤0.5 rad/tick
  netted **+0.572 J per cycle** (+11.442 J over 20 cycles, unbounded
  on repeat). This falsified the round-1 text above ("walks telescope
  exactly / second-order residual only"), now corrected. Fix: on any
  backward tick `peak = lift(end)` — backward is always contact and
  the profile is continuous at both boundaries, so end lift is the net
  paid potential (backward across the wrap into the fall end: end lift
  is the interval maximum; backward up over the drop point and down
  the rise: recovered potential was returned to the shaft, so end lift,
  not the traversed peak). Measured after fix: **0.0 J net over 20
  cycles** (floating-point residue ~1e-15 J), peak back at 0 after
  every cycle; walking (≤1% mgh), honest-strike and rocking pins
  unchanged and green. Slew bound as corrected above.
- **Item 2 (minor, `poses_stale` pairwise cost).** The pairwise scan
  allocated a whole-stamp `Vec` per call. It now iterates the stamp
  directly (range after each mate, early return on first mismatch),
  no allocation. Bound stated at the site: O(n²) in island mate count
  per check, measured 0.72 ms at 200 axles (reviewer, 2026-12-13)
  against the 5 ms worst-tick budget. This is the accepted cost of the
  round-1 item-3 orbit catch — anchor invariants alone are O(n) but
  miss a mate orbiting the anchor. No behaviour change: rigid-motion
  (0 rebuilds) and orbit-rebuild pins unchanged and green.

## Round-3 addendum (2026-12-13 review fixes, items 1–2)

Review gate on round-2 HEAD `6488f695` was EXIT=0 (1507 passed / 0
failed; targeted cam_* 7 passed) with item 1 below open. Red-first
commit `9329fca0`; fix `279287e0`. No save/protocol change. Round-2
verified statements (backward contact ticks follow end lift down;
`poses_stale` pairwise bound) stand untouched — only the exactness
scope changes.

- **Item 1 (blocker, forward wrap overshoot).** On a forward tick,
  `peak_cand` included the post-wrap rise segment's end lift, so a
  tick crossing the wrap and landing on the rise struck that lift in
  the same tick the shaft paid contact work for it, reset peak to 0
  with the hammer still at that lift, and the next backward tick
  returned the same potential to the shaft: the reviewer's cycle
  `[(0,−0.05),(TAU−0.05,+0.5),(0.45,−0.45)]` rad ×20 netted **load
  −3.966 J + strikes 15.408 J = +11.442 J (+0.572 J/cycle)**. The
  round-2 backward-wrap test lands exactly on the wrap, so it never
  exercised the overshoot. Fix: the forward interval is segmented at
  the wrap — the strike pays the **pre-wrap peak only**, and after
  the strike `peak = lift(end)` (post-wrap end lift; 0 when landing
  exactly at the wrap, as before). Non-crossing forward ticks,
  the backward end-lift rule, strike threshold, zero-speed branch
  and free-fall handling are unchanged. Measured after fix: **0.0 J
  net over 20 cycles** for both the reviewer overshoot cycle and the
  round-2 backward-wrap cycle (fp residue ≤1e-13 J in replication;
  test bound ≤1% of mgh in total), peak 0 after every cycle.
  Walking, honest-strike (full mgh) and rocking (0 J) pins unchanged
  and green.
- **Item 2 (minor, exactness claim).** The round-2 text above
  (item 5) claimed prescribed-path exactness; that was false for
  forward-overshoot walks, where the double-pay happens on the
  prescribed path itself, not via drivetrain anticipation. Corrected
  in place: exactness is now claimed only at slew ≤0.5 rad/tick with
  the full bookkeeping (contact telescoping + backward end-lift +
  pre-wrap strike peak), measured ~0.0 J over 20 cycles on both
  reviewer cycles. Remaining bounds stated honestly: drivetrain
  anticipation is second-order in per-tick speed change, and slews
  above one revolution per tick understate strikes (safe direction).
  No unbounded-slew exactness is claimed.

## Validation

- `cargo xtask fast` passes all steps (file length, banned words,
  dependency direction, fmt, clippy −D warnings, release workspace lib
  tests including the server suite) at round-0 HEAD `b0dc91a2`
  (AGENT_REPORT round-0; reviewer run: server 271 passed, gate red only
  via the flaky M3 timing test, replaced by round-1 item 2 above).
  Round-1 gate result is recorded in AGENT_REPORT's round-1 section.
- New tests: `crank_rocking_across_cam_drop_creates_no_energy`,
  `honest_forward_cam_drop_pays_full_strike_energy`,
  `cam_closed_loop_load_work_plus_strikes_never_positive`,
  `belt_does_not_drive_parked_axle_in_mixed_island`,
  `rigidly_rotating_island_is_not_stale`,
  `second_gear_mesh_on_same_axle_pair_is_not_silently_dropped`,
  `winch_hook_uses_hooked_joint_not_node0`,
  `distant_machine_uses_local_gravity`,
  `large_island_rebuild_stays_in_tick_budget`,
  `the_version_30_fixture_keeps_its_hooked_joint_and_cam_peak`,
  `mixed_island_gathers_no_work_when_a_host_is_parked` (round-1),
  `swing_arm_orbiting_anchor_rebuilds_island` (round-1),
  `cam_walking_slew_mints_no_energy` (round-1),
  `gear_replace_same_radius_new_teeth_rebuilds_with_new_ratio` (round-1),
  `cam_wrap_crossing_cycle_mints_no_energy` (round-2),
  `cam_forward_wrap_overshoot_mints_no_energy` (round-3).

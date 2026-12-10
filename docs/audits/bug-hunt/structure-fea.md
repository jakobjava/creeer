# Bug hunt — structure-fea

Scope read in full: `creeer_physics/src/structure/` (element, section, plastic, flow,
fastened, buckling, split, grow, builder, statics, heat, save, solver/step/coupled as
needed), `creeer_world` apart/stepping callers, and `creeer_building`
(`law.rs`, `fasteners.rs`, `assembly.rs`, `soil.rs`, `hammering.rs`), plus the server
callers of `cut_at`/`come_apart`/`refasten`. No compiling (per brief). Checked against
LAWS.md known breaches, `docs/audits/*` and `docs/future-improvements.md`; none of the
below repeats a recorded item. Findings most severe first.

## 1. A structure falling apart in the player's hands leaves stale node references in the hands — **crash**, confidence high

- Where: `crates/creeer_physics/src/world/apart.rs:69-94` (`forget_nodes_of` renumbers
  world joints but never touches `World.grips`/`World.struts`);
  `crates/creeer_server/src/world/apart.rs:11-40` (`come_apart` never updates
  `carrying`); `crates/creeer_server/src/world/carry.rs:29-33` (`Carry { load, node }`);
  caller chain: `hands.rs:113` `l.position[c.node]` →
  `crates/creeer_server/src/world/step.rs:38` `come_apart()` → next tick
  `carry_before` (hands.rs:112-124). `World::renumber_grips`/`renumber_struts`
  (`world/membership.rs:54`, used for body removal) show the intended pattern that
  `fall_apart` skips. The `Apart` return type carries no node mapping.
- Failure scenario: the player holds a small nailed frame (two sticks, nail at the
  crossing) by a node of the far stick. The nail pulls out; `fall_apart` renumbers
  each piece's nodes compactly and the held piece gets a new entity. `Carry.node`
  still holds the old index in the unsplit structure: if it is past the first piece's
  node count, `hands.rs:113` panics (server thread dies); if still in range, the
  hands silently grip a different node. At the physics level the same stale
  `(body, node)` survives in persistent grips/struts (`Grip::pull` indexes it).
- Fix sketch: have `fall_apart` return the node mapping (`moved` already exists in
  `apart.rs:56-58`); renumber/drop grips and struts via it in `forget_nodes_of`, and
  remap `Carry { load, node }` (or let go if the held node left the entity) in
  `come_apart`.
- Test: `holding_a_frame_that_falls_apart_keeps_the_hands_on_its_piece` — hold a
  nailed frame by its last node, sever the joint, step the server world;
  assert no panic and the grip node is the renumbered held node in its piece.

## 2. `cut_at` pieces keep the wrong collision hulls — **wrong physics**, confidence high

- Where: `crates/creeer_building/src/assembly.rs:169-174` (each element gets two
  half-prism hulls: end node → element midpoint);
  `crates/creeer_physics/src/structure/split.rs:152-176` (`cut_at` splits the element
  but `Structure` owns no shapes);
  `crates/creeer_physics/src/world/apart.rs:41-43` (shapes filtered by node, never
  rebuilt); `crates/creeer_server/src/world/unbuilding.rs:122-133` (`cut_member`
  replaces the solver, never the shapes). Contrast buckling splits, which do push a
  sphere at the new node (`world/stepping.rs:114-117`) — and split at t=0.5, where
  the old hulls happen to be right.
- Failure scenario: saw a built beam's element through at t=0.25 of its length. The
  pieces come apart: piece A's end-node hull still extends to the element midpoint,
  protruding 0.25·L past its cut face and colliding with air; piece B's hull covers
  only the last half, so the first 0.25·L of B (from its cut face) has no collision
  shape at all — other bodies pass through the visible wood (LAWS 4: seen shape ≠
  simulated shape). Only t=0.5 is correct. The existing cut test
  (`split_pieces_tests.rs:49`) asserts mass/pieces but never shapes.
- Fix sketch: rebuild (or clip at the cut plane) the two cut elements' half-prisms
  when a cut piece is created — e.g. a `Body` helper used by `fall_apart`/
  `cut_member` that regenerates per-element hulls from each element's section, as
  `assemble` does. The target design (§1.5, re-sliced stations) needs the same.
- Test: `a_cut_piece_collides_only_with_its_own_wood` — assemble a beam, `cut_at` at
  0.25, `fall_apart`; assert piece A's hull support along the axis is ≈0.25·L (not
  0.5·L) and a ray/point query at 0.4·L hits piece B.

## 3. Buckling splits desync per-element records (`Built.woods`) — **desync**, confidence high

- Where: `crates/creeer_physics/src/structure/buckling.rs:151`
  (`split_compressed` appends the second half as a new element but returns only
  `(NodeId, radius)` — no parent element index);
  `crates/creeer_physics/src/world/stepping.rs:114-118` (only a sphere shape is added
  for the new node); `crates/creeer_server/src/world/building_parts.rs:169` (woods
  sized once at `make_built`); woods are only extended/resized in the fastening and
  post paths (`building_nails.rs:125`, `posts.rs:73`, `site.rs:249`…), never after a
  world step. Consumers: `unbuilding.rs:104` `woods.get(e)?`,
  `building_parts.rs:262` ("a joint is no part").
- Failure scenario: a wooden post carrying more than half its Euler load
  (e.g. ≈170 kN on a 3 m, 150 mm spruce pole) is split mid-step by buckling. Its
  second half is appended with no woods entry. Afterwards that half cannot be sawn
  (`cut_member` returns `None` silently — the blow does nothing) and cannot be nailed
  (`joint_law` refuses it as "a joint is no part"). If the structure later comes
  apart, that half's piece is recorded with `woods = [None, …]`
  (`world/apart.rs:31-36` in the server), breaking the attribution ARCHITECTURE §1.5
  requires to stay stable. Insert/cut paths push a wood correctly
  (`building_parts.rs:307`, `unbuilding.rs:133`) only while the vec is in sync.
- Fix sketch: return the parent element index alongside each new node from
  `split_compressed`, and extend per-element records with the parent's entry wherever
  elements are appended during stepping (physics world → server hook, same place the
  sphere shape is pushed).
- Test: `a_buckled_posts_second_half_keeps_its_wood` — compress a post past SPLIT,
  step once; assert `woods.len() == element_count` and the appended element's wood
  equals the parent's, and `cut_member`/`joint_law` accept it.

## 4. Re-nailing a drawn-out joint does not restore its hold — **wrong physics**, confidence medium

- Where: `crates/creeer_physics/src/structure/nails.rs:69-77` (`refasten` keeps
  `el.plastic` and `plastic_strain`, only swapping section/material/capacities);
  `crates/creeer_physics/src/structure/fastened.rs:169-191` (`pull_hold` /
  `drawn_share` from the kept `plastic[0]`);
  caller: `crates/creeer_server/src/world/building_nails.rs:150-155`.
- Failure scenario: a 4×100 nail (withdrawal 706 N, drawn out at 20 mm) has drawn
  15 mm under load. The player drives a second nail at the same crossing.
  `Fastened.withdrawal` doubles to 1412 N, but `pull_hold` is computed from the kept
  draw: 0.2·(1−15/20) = 0.05, so the joint now holds ≈70 N in pull and lets go after
  ≈5 mm more draw (`drawn_share` 0.75 → 1). Physically the old nail slides at
  ≈35 N and the fresh nail holds its full ≈706 N until it has drawn its own 20 mm
  (≈740 N total, another ~20 mm of travel). The same applies laterally: a joint
  slipped near its last slip breaks at the old slip despite the new nail.
  `nails_tests.rs:60` covers refasten only on an unloaded joint (plastic = 0).
- Fix sketch: an added fastener must not inherit the old fasteners' plastic state —
  e.g. append it as its own parallel joint element between the same nodes with
  plastic = 0 (forces sum naturally), instead of mutating the drawn element's law
  in place; or keep a per-group hold state weighted by fastener count.
- Test: `a_second_nail_at_a_drawn_joint_restores_its_hold` — pull a nail joint to
  15 mm drawn (slow-pull harness as in `withdrawal_tests.rs`), refasten with the
  two-nail law, keep pulling; assert the pull after refasten exceeds 0.8 × one
  nail's withdrawal (currently ≈0.1 ×).

## 5. `JointLaw::equivalent` panics on laws from unvalidated data packs — **crash**, confidence medium

- Where: `crates/creeer_physics/src/structure/fastened.rs:86-99` (asserts the law is
  physical); `crates/creeer_building/src/law.rs:211-222` (lashing with
  `pretension > 1` gives `lateral_yield > lateral_peak`),
  `law.rs:187-192` (inverted catalogue slips give `slip_at_failure < slip_at_peak`),
  `law.rs:134-140` (peg embedment `1 − 0.01·d` ≤ 0 for d ≥ 100 mm → NaN yields),
  wraps = 0 lashing (`law.rs:204-222`);
  `crates/creeer_building/src/fasteners.rs:209` (`problems()` would catch all of
  these, but is only run by `creeer_tools validate` via `content.rs:80`);
  `crates/creeer_server/src/world/building.rs:99` loads fasteners with no validation.
  The pre-checks (`would_hold`, `crossing_law`) call `Fastener::law` but never
  `equivalent`, so the panic surfaces inside `join` after the parts are merged.
- Failure scenario: a mod pack ships a lashing with `pretension: 1.5` (or a nail
  with peak slip > failure slip). Nobody runs the validator. The player fastens
  with it: the law builds fine, the structures merge, then `equivalent` asserts and
  the server thread dies. Zero-length joints (coincident nodes) panic the same way
  on the `length > 0` assert.
- Fix sketch: validate fasteners at server load (drop offending entries, log them),
  and make `dowels`/`lashing` refuse non-physical inputs with `Err` (their callers
  already propagate `Result`); keep the assert as an internal invariant only.
- Test: `a_lashing_drawn_past_its_strength_is_refused_not_a_panic` — build the
  pretension-1.5 lashing, assert `law()` (or the fasten path) returns `Err` and no
  panic occurs.

## 6. `statics::linear` ignores thermal strain and plastic initial strain — **minor**, confidence high

- Where: `crates/creeer_physics/src/structure/statics.rs:19-39` — it assembles the
  rest-shape stiffness and solves `K·u = f_ext` with external loads only. The
  measures at rest are `−plastic − thermal` (element.rs:229-230), whose internal
  force `BᵀK·s_rest` belongs on the right-hand side.
- Failure scenario: a free cantilever heated to 600 °C. Dynamically it lengthens
  by the thermal strain; `linear` reports zero thermal tip displacement. A
  plastically bent member likewise shows only load displacement, missing its
  permanent set. No production caller uses `linear` today (tests/tools only) —
  which is how the heat test at `heat_tests.rs:107` can be named
  "softens_and_lengthens" yet only assert the deflection ratio: the lengthening is
  invisible to its oracle.
- Fix sketch: add the initial-force term, `K·u = f_ext − Σ BᵀK·s_rest` (s_rest from
  `kinematics` at the rest shape, joints included), keeping the existing solve.
- Test: `linear_sees_thermal_expansion` — heated free bar (heat_tests harness);
  assert tip displacement equals `expansion.integral × L` within 1e-6 relative.

## 7. Buckling-split history: new joint's previous orientation misses the kink turn — **minor**, confidence medium

- Where: `crates/creeer_physics/src/structure/buckling.rs:205-223` — previous
  positions of new joints are corrected by their kink offset from the chord
  (lines 219-223), but `previous_q` for a new joint is just the slerp mean of the
  ends' previous orientations (line 211), without the rotation that `split_member`
  applied (`from_rotation_arc(mean·axis, tangent)`, buckling.rs:82) or the settle
  turn. Old nodes get their settle turn applied (line 208); the new joint does not.
- Failure scenario: under BDF2 (any contact group), a bent member splits. Next
  step's `q_hat = exp(log(q·q_prev⁻¹)/3)·q` (step.rs:306) uses a `q_prev` missing
  the kink rotation, so the new joint's angular velocity jumps by roughly
  `kink_angle/(3β)` for one step — a spurious kick at every buckling joint that
  appears mid-collapse, precisely when several joints split at once.
- Fix sketch: carry the same correction for orientations as for positions:
  `previous_q[m] = Δm · slerp(previous_q[a], previous_q[b])` with `Δm` the new
  joint's rotation relative to the ends' mean (kink × settle turn).
- Test: `a_split_joint_starts_with_its_ends_mean_spin` — bend a column, step under
  BDF2 until it splits, step once more; assert the new joint's angular velocity is
  within tolerance of the ends' mean spin (currently off by ~kink/(3β)).

## 8. Heating treats fastened joints as physical members — **minor** (latent), confidence medium

- Where: `crates/creeer_physics/src/structure/heat.rs:22-36`
  (`set_temperature` overwrites `e.material` and recomputes stiffness for any
  element, joints included) and `heat.rs:41-46` (`member_geometry` returns joints
  as zero-mass thermal members; the joint's section perimeter is 0).
- Failure scenario: no current caller heats a jointed structure (`MemberHeat` is
  only applied to beam-only scenes/tests), so this is latent. If one did (a house
  fire over a built frame is the obvious future case): a nail joint's equivalent
  material (E_eq ≈ 7 GPa in the worked example) is replaced by the heating
  material's (steel E = 210 GPa), multiplying its axial/lateral stiffness by
  ~30–60× and its capacities with it — joints silently become far stronger than
  their law — while the joint element also appears in the thermal network as a
  zero-heat-capacity node throttling conduction at every joint.
- Fix sketch: skip joints in both places (`set_temperature` returns 1.0 for a
  joint, as it does for broken elements; `member_geometry` excludes them, joints
  being conduction points via their end nodes, not members).
- Test: `heating_a_joint_leaves_its_law_alone` — jointed structure,
  `set_temperature` on the joint element; assert its material/stiffness are
  bit-identical afterwards.

## 9. `fall_apart` can report an apart with zero pieces and orphan the body — **minor**, confidence medium

- Where: `crates/creeer_physics/src/world/apart.rs:36-39,62` — pieces that are
  element-less and held fast are dropped; if *every* piece is dropped,
  `kept_pieces` stays empty, the old body is never replaced, yet `(i, [])` is still
  pushed to the result. `forget_nodes_of(i, &[])` then drops world joints to that
  body every tick. Server side: `crates/creeer_server/src/world/apart.rs:17`
  removes the `Built` record before iterating the (empty) pieces, so the entity
  survives in the world with no record.
- Failure scenario (physics API level): two clamped nodes joined by one beam;
  sever the beam. Both pieces are single held-fast nodes with no elements — both
  dropped, `fall_apart` returns `[(i, [])]`, the broken body stays in the world
  forever (retrying each tick), and its `Built` record is deleted: it can no
  longer be cut, nailed or salvaged, but still renders and collides.
- Fix sketch: only report/replace when at least one piece is kept; if none is,
  either keep the first piece as the body (record intact) or remove the body and
  let the server remove the entity with it.
- Test: `two_clamped_nodes_whose_only_beam_breaks_do_not_vanish` — sever and call
  `fall_apart`; assert the returned list is empty **or** the body count/record
  match the pieces returned (currently: one entry, zero pieces, body present,
  record gone).

## Checked and found sound (no findings)

- Element kinematics/stiffness vs finite differences and the textbook 12×12
  Timoshenko frame element (`element_tests.rs`); rigid-motion invariance.
- `insert_node`/`split_member`/`cut_at` mass and linear-momentum conservation
  (verified algebraically and by `grow_tests`/`split_pieces_tests`); thermal and
  plastic-strain sharing on splits.
- Plastic split: coordinate-descent contraction for end-moment pairs, Cowper–Symonds
  increment balance to rounding (`plastic_tests.rs:145`), brittle modulus-of-rupture
  tests (static and struck).
- Johansen modes (a)–(f), embedment, withdrawal/head/rope effect and slip moduli
  against EN 1995-1-1 numbers in `creeer_building` tests; lashing clamp arithmetic.
- `pieces()` union-find ordering and `piece()` mass/momentum (split_pieces_tests).
- Save decoding bounds: finite checks, per-node length agreement, mass > 0,
  solver-history lengths (`save.rs`, `save/solver.rs`) — remaining gaps there need
  crafted-save inputs, not player actions.
- Soil spring (`soil.rs`): Broms ultimate pressures, β-method skin friction and
  Meyerhof tip factors spot-checked against the cited sources.

## Verification

Independently re-traced against callers, guards and tests (read-only, no compiling).
No finding is already recorded in `docs/audits/*`, `docs/future-improvements.md` or
the LAWS.md known breaches, except as noted for #4.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | CONFIRMED | Server `come_apart` (`crates/creeer_server/src/world/apart.rs:12-38`) never remaps `Carry { load, node }` (`crates/creeer_server/src/world/carry.rs:28-30`); physics `fall_apart` renumbers nodes per piece and `forget_nodes_of` touches only joints/anchors/contacts (`crates/creeer_physics/src/world/apart.rs:34-58,69-94`); next tick `crates/creeer_server/src/world/hands.rs:112-113` indexes `l.position[c.node]` — panic if out of range, wrong node/body otherwise. The physics-level grip/strut sub-claim is unreachable in the server: grips are cleared in `carry_after` (`hands.rs:349`) and struts in character release before `come_apart` (`crates/creeer_server/src/world/step.rs:21-38`). |
| 2 | CONFIRMED | `assemble` gives each element two half-prisms, end node → midpoint (`crates/creeer_building/src/assembly.rs:164-175`); `cut_at` splits at arbitrary `t` and `Structure` owns no shapes (`crates/creeer_physics/src/structure/split.rs:152-176`); `fall_apart` only filters shapes by node, never rebuilds (`crates/creeer_physics/src/world/apart.rs:41-44`) and `cut_member` only replaces the solver (`crates/creeer_server/src/world/unbuilding.rs:122-133`), with `t` clamped to 0.05–0.95 from the strike point (`unbuilding.rs:99`). Only `t=0.5` tiles correctly. |
| 3 | CONFIRMED | Buckling `split_member` appends the second half as the last element (`crates/creeer_physics/src/structure/buckling.rs:141-142`); `split_compressed` returns only `(NodeId, radius)`, discarding the parent (`buckling.rs:151,166-167`); stepping only pushes a sphere (`crates/creeer_physics/src/world/stepping.rs:114-117`). `Built.woods` is sized once at `make_built` (`crates/creeer_server/src/world/building_parts.rs:169`) and resized only in fastening/post paths, never after a world step, so the appended element has no wood: `cut_member` returns `None` (`crates/creeer_server/src/world/unbuilding.rs:104`) and `joint_law` refuses it as “a joint is no part” (`building_parts.rs:262`). |
| 4 | CONFIRMED | `refasten` swaps only section/material/`Fastened`, keeping `el.plastic` and `el.plastic_strain` (`crates/creeer_physics/src/structure/nails.rs:69-77`); `pull_hold`/`drawn_share` derive from the kept `plastic[0]` (`crates/creeer_physics/src/structure/fastened.rs:169-186`), so a second nail at a drawn crossing inherits the old draw against the doubled withdrawal. Reachable via `drive` → `nail_joint` → `refasten` (`crates/creeer_server/src/world/building_nails.rs:150-155`). Distinct from the known red nominal-withdrawal test (`docs/audits/quality-map.md:120`, `building_crossing_tests.rs:125`), which checks an undrawn joint's capacity field, not effective hold after drawing. |
| 5 | CONFIRMED (pack-dependent) | `JointLaw::equivalent` asserts a physical law (`crates/creeer_physics/src/structure/fastened.rs:87-99`); lashing `pretension > 1` gives `lateral_yield > lateral_peak` (`crates/creeer_building/src/law.rs:211-212`), wraps=0 gives zero lateral values (`law.rs:205-212`), inverted slips can violate the failure-slip assert after the `.max()` terms (`law.rs:187-192,221-222`), and peg embedment `1 − 0.01·d ≤ 0` for `d ≥ 100 mm` (`law.rs:134-140`). `problems()` would catch the catalogue cases (`crates/creeer_building/src/fasteners.rs:209-264`) but runs only under the validator (`crates/creeer_sim/src/content.rs:77-80`); the server loads fasteners unvalidated (`crates/creeer_server/src/world/building.rs:97-105`) and the pre-checks compute a law without calling `equivalent` (`building_parts.rs:352-385`, `building_nails.rs:30-51`), so the panic surfaces in `join` after merging (`crates/creeer_physics/src/structure/grow.rs:114-117`). Base data is valid; an unvalidated pack is required. The separate zero-length-joint sub-claim was not established as reachable (member axes are normally separated). |
| 6 | CONFIRMED (minor; no production caller) | `linear` assembles rest-shape `K` (discarding the measures `s`, keeping only gradients `g`: `crates/creeer_physics/src/structure/assemble.rs:81-86`) and solves `K·u = f_ext` with external loads only (`crates/creeer_physics/src/structure/statics.rs:19-39`), omitting `−BᵀK·s_rest` where `s_rest = −plastic − thermal` (`crates/creeer_physics/src/structure/element.rs:229-230`). Callers found are tests only, e.g. `crates/creeer_sim/src/heat_tests.rs:105-110` (“softens_and_lengthens”) asserts only the deflection ratio, so the missing thermal tip displacement is invisible to its oracle; no server/gameplay caller uses `linear` today. |
| 7 | CONFIRMED (minor, one-step transient) | In `split_compressed`, old nodes get their settle turn in `previous_q` but a new joint's is only the slerp mean of its ends' previous orientations (`crates/creeer_physics/src/structure/buckling.rs:205-214`), missing both the `split_member` kink rotation (`buckling.rs:82`) and its settle turn, while its previous position is corrected for the offset (`buckling.rs:218-223`). The next BDF2 step uses `log(q·q_prev⁻¹)/3` (`crates/creeer_physics/src/structure/step.rs:306`); `previous_q` is overwritten every step (`step.rs:336`), so the spurious kick lasts one step. |
| 8 | UNREACHABLE | The code fault is real — `set_temperature` overwrites material/stiffness for any element including joints and `member_geometry` returns joints as zero-mass, zero-perimeter members (`crates/creeer_physics/src/structure/heat.rs:28-46`; joint section `perimeter: 0` at `fastened.rs:114-117`) — but no current caller heats a jointed structure: `MemberHeat` is used only by the client fire scene on a beam-only `space_frame` (`crates/creeer_client/src/physics_heat.rs:305-317`) and by beam-only cantilever tests (`crates/creeer_sim/src/heat_tests.rs:41,73,93`); the server never applies it to built structures. Latent only. |
| 9 | UNREACHABLE (physics API only) | `fall_apart` does drop element-less all-held-fast pieces and still pushes `(i, [])` when every piece is dropped (`crates/creeer_physics/src/world/apart.rs:36-39,61-62`), and server `come_apart` removes the `Built` record before iterating pieces (`crates/creeer_server/src/world/apart.rs:16-18`) — but all-dropped requires every piece to be element-less with all nodes held fast (a free singleton piece is kept: `apart.rs:36-39`). Server built bodies always contain free part nodes, and held ground/tree nodes are only ever joined to a free node (`crates/creeer_physics/src/structure/grow.rs:182-199`, `crates/creeer_server/src/world/posts.rs:62`); no all-held-fast server body construction was found. The both-clamped-bar scenario is constructible only through the physics API. |

### Confirmed findings, ranked by what a player would notice first

1. **#1 — crash when a held structure falls apart.** The server thread panics (or the
   hands silently grip the wrong piece) on the tick after a held built frame breaks.
2. **#2 — cut pieces keep the wrong hulls.** Every saw cut away from mid-element
   leaves one piece colliding with air past its cut face and the other pass-through
   for part of its visible wood.
3. **#4 — a second nail at a drawn joint does not restore its hold.** The player
   repairs a drawn joint and it still pulls out after a few millimetres.
4. **#3 — a buckled post's second half loses its wood record.** That half silently
   cannot be sawn or nailed afterwards.
5. **#5 — fastening with an unvalidated pack panics.** Crash on an ordinary fasten
   action, but only with a bad data pack (base data validates clean).
6. **#7 — one-step spin kick at a buckling split.** Subtle transient at the new
   joint during a collapse; self-corrects next step.
7. **#6 — `statics::linear` misses thermal/plastic displacement.** Wrong results
   only for test/tool callers today; no gameplay path reaches it.

## Fixes (agent/fix-structure-fea, 2026-12-10)

| # | Outcome |
|---|---|
| 1 | FIXED dfd5957, told follow-up 47bf356 — `Apart` carries the node mapping; physics renumbers grips/struts/joints in `forget_nodes_of`; server `come_apart` remaps `Carry` (lets go where the node dropped) and retakes `Carry.told` for the piece. Test: `holding_a_frame_that_comes_apart_keeps_the_hands_on_its_piece` (panicked at `hands.rs:113` before; told load stale before 47bf356). |
| 2 | FIXED a5c0f3e (server compile fix in 9b7a5ef) — cut members' hulls clipped at the cut plane in `fall_apart` and `Body::recut_shapes` (called from `cut_member`). Tests: `a_cut_piece_collides_only_with_its_own_wood` (hull reached 0.5 m, not 0.25 m, before) and `a_frame_member_cut_before_its_joint_clips_its_own_hull` (11bb171: sort-bounded `cut_pairs`, station-matched hulls). Residual: `docs/future-improvements.md`. |
| 3 | FIXED 9b7a5ef — `split_compressed` returns the parent element; server `sync_woods` after each world step gives appended halves their parent's wood (allocates nothing on an in-sync tick, 367eb42). Tests: `a_split_posts_second_half_keeps_its_wood` (`woods.len()=2 < 3` before), parent asserted in `a_split_keeps_momentum_and_never_adds_energy`. |
| 4 | FIXED 11b3d22 — per-batch withdrawal (`Fastened::batches`, save v19 after the `g3` merges renumbered it from v17 (solid-bugs) then v18 (shape-truth `SOLI`); g3's v18 fixture kept, ours regenerated as v19): a batch driven into a drawn joint is undrawn. Test: `a_second_nail_at_a_drawn_joint_restores_its_hold` (held 70 N before; ≈741 N peak and out at ≈35 mm drawn after). Lateral remainder: `docs/future-improvements.md`. |
| 5 | FIXED 38a83d8 — `law::dowels`/`law::lashing` refuse non-physical inputs and check the finished law; server drops `problems()`-condemned fasteners at load. Test: `a_lashing_drawn_past_its_strength_is_refused_not_a_panic` (lashing pretension 1.5, 120 mm peg, inverted slips). |
| 6 | FIXED bed7a0c — `statics::linear` solves `K·u = f_ext − Σ BᵀK·s_rest`. Tests: `linear_sees_thermal_expansion`, `linear_sees_a_plastic_set` (tip 0 before). |
| 7 | FIXED 657bb4a, exact form 11bb171 — a split joint's `previous_q` carries its kink turn from its ends' mean (`mean_turn⁻¹ · q_m`), as its position carries its offset. Test: `a_split_joint_starts_with_its_ends_mean_spin` (off by 0.0430 rad ≈ kink 0.0436 before). |
| 8 | SKIPPED — verified UNREACHABLE above: no caller heats a jointed structure; latent code fault left for the caller that needs it. |
| 9 | SKIPPED — verified UNREACHABLE above at server level: every piece dropped needs an all-held-fast built body, which server construction never makes. |

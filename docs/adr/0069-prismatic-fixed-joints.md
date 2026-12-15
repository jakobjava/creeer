# ADR-0069: Prismatic and fixed joint kinds beside ball and hinge

- **Status:** Proposed (core-joints slice; number assigned by the lead at merge).
  Builds on ADR-0022 (joints as exact constraints), ADR-0024 (TGS solver), and
  `docs/research/core-future-needs.md` §1 (joints G6/G7/G8 will need, and the
  four places a new kind touches).
- **Context:** `creeer_physics::world::joint::Kind` had exactly `Ball` and
  `Hinge`. Vehicles need sliders (suspension travel, G6), automation needs
  pistons (G7), rockets need fixed docking joints (G8). Adding the kinds now,
  while no call site depends on them, is one small slice in each solver plus a
  save tag; adding them later means migrating every workaround call site.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0022 (this engine) | Ball/hinge as augmented-Lagrangian rows (`joint/rows.rs`), limits as one-sided scalars in `limits[0..1]`, exact rows verified by finite differences | **Taken.** Prismatic/fixed reuse the same `At` scalars (`point`, `axis`, `limits`), so the implicit solver's blocks, velocity projection and multiplier refresh apply unchanged. |
| ADR-0024 / TGS (this engine) | Rigid groups stepped by temporal Gauss-Seidel: a full 3×3 point block per joint, pivot-coupled angular solves (`pivot_ang_axis`/`pivot_ang_mat`), split-impulse position projection | **Taken, restricted.** Prismatic's point block is the point inverse mass restricted to the plane across its axis (`perp_inv_mass`, the same Schur idea); fixed/prismatic rotation is the pivot-coupled angular solve with the relative angular velocity driven to zero. |
| Box2D / Bullet prismatic & fixed joints (standard engines) | Prismatic: point constraint projected perpendicular to the axis, rotation fully constrained, travel limits as one-sided constraints on the along coordinate. Fixed: point and rotation fully constrained | **Taken (the equations).** Both Creëer solvers enforce exactly these, in their own idioms above. |
| Hinge axis cross + twist angle (this engine, `rows.rs` hinge/ball-twist) | Axis alignment as `axis_a × axis_b` (rank 2) plus a twist angle about the axis | **Rejected as the fixed/prismatic rotation scalar.** It is rank-deficient away from identity (the cross vanishes also anti-aligned; the twist angle is singular when B's reference nears A's axis). Twice the vector part of `fb·fa⁻¹` is zero exactly when the frames coincide, equals the relative rotation vector near identity, and has exact rows (derived in `rows.rs`). |

## Decision

1. **Two kinds, append-only.** `Kind::Prismatic { range: Option<(f64,f64)> }`
   (tag 2) and `Kind::Fixed` (tag 3) beside `Ball` (0) and `Hinge` (1). The
   frame's x-axis is the axis. With `gap = centre_b − centre_a` (world) and
   `R = fa⁻¹·fb`:
   - Prismatic: `gap` across A's axis = 0 (2), `R = identity` (3), the along
     component free within `range` (m) if given, as one-sided stops in
     `limits[0..1]` exactly as a hinge's range stops are.
   - Fixed: `gap = 0` (3), `R = identity` (3).
2. **Implicit rows (`joint/rows.rs`, `joint/group.rs`).** The point scalars
   become the across-axis gap `d − (d·a)·a` for prismatic (rows by the chain
   rule through the existing gap rows and A's axis turn); the axis scalars
   become the rotation error above for both kinds; the travel stops are
   `lo − s`, `s − hi` for `s = −d·a`, with the point stiffness (N/m) as their
   penalty — a hinge's stops are angles, so theirs is the rotational penalty.
   Damping, friction and drive keep their existing kind-independent arms.
   `limited()` is `range.is_some()` for prismatic, false for fixed.
3. **TGS (`tgs/joints.rs`, `tgs/joint_pos.rs`).** Velocity: prismatic's point
   block restricted across the axis (its restricted inverse is also its pivot
   coupling, impulses lying across the axis); fixed/prismatic relative angular
   velocity to zero at the pivot; travel stops taking outward along-axis motion
   out within 1 mm of a stop (the hinge stops' speculative zone, here metres),
   no Baumgarte kick. Position: prismatic points projected across the axis
   only, travel back within range by 9/10 of the excess per sweep, frames
   turned together about the relative rotation axis. The coupled point block
   (`solve_points_block`) is skipped for any group containing a prismatic
   joint — it solves full 3-D points — leaving its per-joint solves to iterate.
4. **RATTLE exclusion (v1).** A group with any prismatic or fixed joint does
   not take the RATTLE fast path (`rattle_eligible` in `tgs/joints.rs`, called
   from the one condition in `tgs/mod.rs`); it takes the general TGS path.
   Recorded in `docs/future-improvements.md`.
5. **No save bump.** Tags 0/1 are byte-for-byte unchanged; 2 reuses the hinge
   range codec, 3 has no payload. No content emits 2/3 yet, so old saves and
   fixtures are unchanged and the save suite passes unmodified.
6. **Limits' force units.** `Multipliers::limits` slots 0/1 for a prismatic
   joint are travel-stop forces (N along the axis), read as for a hinge's stop
   torques (N·m). `Joint::force()` remains the point force (across the axis
   for a prismatic joint); the travel-stop force is in `stop_torque(0|1)` on
   the implicit path and in the applied force on the TGS path, where travel
   impulses book into the point total. Unifying that bookkeeping is left as a
   recorded limit (below), not a second representation.

## Measured and rejected

| Experiment | Result |
|---|---|
| Rotation scalar as hinge cross + twist angle | **Rejected.** Rank-deficient away from identity (see Prior work); the quaternion vector part is zero exactly at coincidence and its rows are exact at every configuration the finite-difference test probes. |
| Prismatic point as two scalars in a rotating (u1, u2) basis across the axis | **Rejected.** The multipliers would be carried in a basis that turns with A between steps. The across-axis gap as three world scalars (rank 2) keeps `multipliers.point` a world vector, as every other kind. |
| Travel-stop penalty = rotational stiffness (as hinge stops) | **Rejected.** Dimensionally wrong for a length scalar and ~10³× too soft on the test bodies (inertia ≪ mass); the point stiffness is the same pattern for metres (N/m) as the rotational is for radians. |
| Keeping the coupled point block for prismatic groups | **Rejected.** It solves full 3-D point velocities; a prismatic joint would be held along its axis. Skipped when any prismatic joint is present; ball/hinge/fixed groups keep it bit-for-bit. |
| Admitting fixed joints to RATTLE (their point is full) | **Deferred, not rejected.** RATTLE's post-step projection is point-only; fixed rotation is enforced in the velocity iterations and position sweeps instead. Correctness first (see Limits). |

## Validation

- Failing-first: `joint/tests/prismatic.rs` plus the finite-difference rows
  test extended to both kinds was committed red (no such variants), then green.
- Rows are derivatives: every scalar (point, rotation, travel limits) for
  prismatic (`range = (−0.1, 0.25)`) and fixed matches finite differences.
- Behaviour (bands in the brief; measured values in the agent report):
  prismatic falls ½·g·t² along a vertical axis within 10% with sideways gap
  and turn ≤ 10⁻³; held sideways under gravity across a horizontal axis;
  travel stops hold ±0.1 m to 10⁻³ with no energy gain; a fixed pair holds
  its pose to 10⁻³ while drifting and turning; the same fixed and prismatic
  holds on the implicit solver (a deformable beam in the group).
- Save round-trip for prismatic (both ranges) and fixed; existing
  ball/hinge/save/skeleton tests pass unmodified.

## Limits

- Prismatic/fixed groups never take RATTLE (Decision 4); the general TGS path
  steps them. Lifting that needs the restricted point projection and a
  rotation projection in the RATTLE post-step, measured against the general
  path first (`docs/future-improvements.md`).
- The implicit path's `Joint::force()` excludes the prismatic travel-stop
  force (Decision 6).
- A fixed joint to a body turned ~180° from its joined pose: the rotation
  error's Jacobian degenerates at π (as every 3-scalar rotation error's
  does); the position solve still turns it the short way home.

## Round-1 fix (post-review, FIX FIRST round 1)

1. **Post-impulse frames in the TGS position solve (blocker).** Round 0 read
   the joint frames and points once, before the point position impulse, so
   every angular correction in the sweep acted on pre-impulse geometry (the
   impulse itself rotates offset-armed bodies), including the last sweep of
   the last substep. `solve_pos` now recomputes arms, points and frames
   immediately after the point impulse, before the hinge/ball/fixed-prismatic
   corrections — restoring g3's read order for Ball/Hinge and making the new
   kinds' corrections act on current geometry. Test
   `a_fixed_joint_settles_in_the_position_sweeps_it_is_measured_in`
   (0.21 m arms, 0.3 rad misalignment, one tick at stepping's own sweep
   count): stale version left 1.75e-3 rad, fixed version 5.3e-5 rad, band
   1e-3 rad/m as derived in the test.
2. **Skeleton JSON (minor).** The prismatic arm of the bones table now emits
   exactly `"kind": "prismatic"` with no `range`, as its comment always said
   (unreachable for today's all-Ball/Hinge skeleton, so committed output is
   unchanged; pinned by a unit test on the extracted `kind_json` helper).
3. **Implicit travel-stop test (minor).** Added end-to-end (beam group):
   prismatic `range = (−0.1, 0.1)` at 1 m/s holds `lo = −0.100000000` m with
   kinetic energy never above its start (0.5 J + 3e-15 relative) — passed
   unmodified, so the round-0 `kt` penalty wiring needed no fix.
4. **`force()` solver difference (minor, record-only).** Now a row in
   `docs/future-improvements.md` (Joints table): implicit `force()` is the
   point force only, TGS books travel impulses into it. Unify-or-document is
   deferred to the lead; semantics deliberately not changed this round.

# Bug hunt — physics-core (`creeer_physics::world`)

Read-only review (no compiling, per brief). Scope: hulls and mass properties, SAT/narrowphase,
contact manifolds, the TGS solver, joints, sleeping, broadphase, ray queries, frame changes,
membership and save decode — plus their callers in `creeer_sim`/`creeer_server` where a physics
contract is broken there. Code wave 3 deletes (ARCHITECTURE.md §5) is excluded; §6 material
(`world/contact`, `world/joint`, `world/tgs`, sparse manifolds) is the target design and is
reported on.

Excluded as already known (not repeated): `docs/future-improvements.md` Contacts/Solvers items
(frozen manifolds and contacts found anew, edge-vs-face disagreement, friction lag and stale
friction caps, crossed poles never sleeping, energy-guard trips at rest, `Coupling::owe_all`,
born-overlap limits, anchors loaded beyond sticking, terrain-as-concrete) and the LAWS.md
known-breaches table. The ball-twist-at-90° item (`future-improvements.md:60`) is also distinct
from finding 14.

15 findings, most severe first. Every line reference was traced in the code as read.

---

## 1. Save decode accepts geometrically impossible hulls and fixed shapes — panic, ghost bodies, NaN contacts — crash / wrong physics, confidence high

- **Where:** `crates/creeer_physics/src/world/hull.rs:230-272` (Hull decode checks only
  `n >= 4`, `faces >= 4`, ring length ≥ 3, indices in range, `volume > 0` at 254-263) and
  `crates/creeer_physics/src/world/save.rs:83-98` (StaticShape decode has no validation at
  all), contrasted with dynamic `Shape` decode at `save.rs:54-55`, which does reject
  `half.min_element() <= 0` / `radius <= 0`.
- **Failure scenario:** (a) A `StaticShape::Box` with `half = (0.5, 0.5, 0.0)` loads fine; the
  first tick a hull body comes near, `with_static` (`narrow.rs:100-108`) routes to the
  Hull-vs-Box arm (`narrow.rs:64-65`), which calls `Hull::cuboid(half)`; all 8 corners are
  coplanar, `tetrahedron()` returns `None`, and `hull.rs:102` panics on
  `.expect("a box has volume")`. A huge finite half (`1e308`) overflows the same way. (b) A
  hull face with a zero normal passes decode (normals are never checked unit/outward, rings
  never checked distinct/coplanar, rectangle never checked, `radius` at `hull.rs:253` only
  checked finite, `edges`/`spread` never checked). In `Placed::new` the zero normal gives
  separation exactly `0.0` for that face (`hull_narrow.rs:33-38`), which wins the maximum
  precisely when the hulls penetrate; `pressing()` then builds side planes from
  `(q-p).cross(0).normalize()` = NaN, the clip empties, and `hull_hull` returns **no contact
  at all** (`hull_sat.rs:74-77`): a rock falls through what it penetrates. A negative stored
  `radius` instead makes broadphase `reach` negative (`detect.rs:81-93`), so the body is
  never pair-tested. (c) A face whose stored rectangle corners are all equal makes `domain()`
  (`hull_narrow.rs:111-124`) divide by `u.length_squared() = 0`, producing NaN patch points.
  (d) A zero-normal `StaticShape::Plane` loads; boxes/hulls skip every face
  (`narrow.rs:127`) and spheres get a zero-normal contact with constant gap (`narrow.rs:76-92`)
  — both fall through the plane. Reachability is a corrupt/hand-edited save — exactly the
  threat model the existing fuzz test claims ("refused, never a crash",
  `save/tests.rs:120-150`), but that test only re-saves mutated worlds; it never steps them.
- **Fix sketch:** In Hull decode, reject unless every face normal is unit and outward
  (`n·(v − vertex-centroid) > 0`), ring vertices are consecutively distinct and
  coplanar/CCW within tolerance, the rectangle is a non-degenerate rectangle in the face
  plane, stored edges match `edges(&faces)` recomputed from the rings, `radius` equals
  max `|v| ≥ 0`, and `spread` is symmetric positive-definite. In StaticShape decode, apply
  the checks dynamic `Shape` decode already applies (`half.min_element() > 0`, unit plane
  normal).
- **Test:** `a_fixed_box_without_volume_is_refused` and `a_hull_with_a_zero_face_normal_is_refused`
  in `save/tests.rs`: rewrite one half-extent (or one face normal) to zero in encoded bytes,
  assert `World::from_bytes(&bytes).is_err()`. Today both decode `Ok`, then panic or lose
  the contact when stepped.

## 2. Zero/negative item dimensions reach hull builders' `expect()`s — panic on spawn, negative-mass bodies — crash, confidence high (decode trace) / medium (bark source)

- **Where:** `crates/creeer_sim/src/items/codec.rs:66-81` (Piece decode: density and all form
  dimensions only checked finite; `Form::valid()` at `items.rs:51-53` exists but is only
  consulted in kit creation) and `codec.rs:167-178` (Bulk: `mass`/`bulk_density` any finite
  sign). Panic sites: `crates/creeer_server/src/world/item_bodies.rs:44` (`prism`), `:62`
  (`lump`), `:78` (`heap`), `:105` (`made_hull`), reached unguarded from `body_of`
  (`item_bodies.rs:13-32`).
- **Failure scenario:** A stored `Piece::Rod { radius: 0.0, length: 1.0 }` loads; laying it
  calls `prism(0.0, 1.0)`: all points collinear → `Hull::new` returns `Flat` → panic at
  `item_bodies.rs:44`. `Lump { size: (0.2, 0.2, 0.0) }` puts every point in the `z = 0` plane
  → panic at `:62`. A `Bulk` with `mass = 0` gives `heap(0.0)`: all points zero → panic at
  `:78`; `bulk_density = 0` gives infinite volume → same panic. A `Made` assembly with zero
  parts (decode accepts count 0, `codec.rs:181`) gives an empty point list → panic at `:105`.
  Negative dimensions corrupt silently instead: `Block` size `(-0.2, 0.2, 0.2)` becomes a
  `Shape::Box` half with a negative component; `OrientedBox::radius` (`sat.rs:39-43`) then
  overestimates separation (missed contacts), and a negative `Ball` radius gives negative
  volume/mass into `Body::rigid` (`body.rs:49-52`) with no validation anywhere in the chain.
  In-game arithmetic source: `strip()` in `crates/creeer_sim/src/making.rs:127-129` computes
  the peeled radius as `(radius² − lost).sqrt()` where `lost = (bast_density/branch_density)·radius·BARK`;
  this is NaN whenever `radius < 0.0015 · bast_density/branch_density`, and the only guard is
  `radius < 0.006`. It breaks iff `branch_density < bast_density/4` (e.g. bast 600 vs a
  law-2 pack's 120 kg/m³ balsa branch at 6 mm: `36e-6 − 45e-6 < 0`; shipped packs are safe).
  A NaN radius then panics at `item_bodies.rs:44` on the next spawn.
- **Fix sketch:** Reject in Piece decode (`!form.valid()`, `density <= 0`, `wall < 0`) and
  Bulk decode (`mass < 0`, `bulk_density <= 0`); in `strip()`, return `None` when
  `radius² <= lost` or density/length are non-positive.
- **Test:** `a_rod_with_no_radius_is_refused_when_read` (encode `Rod { radius: 0.0, length: 1.0 }`,
  assert decode `Err`); `bark_does_not_peel_a_light_branch_to_nothing` (branch radius 0.006 at
  density 120, bast 600, assert `strip(...).is_none()` and the radius unchanged and finite).

## 3. TGS drops `AddedMass` entirely — submerged rigid bodies in contact/jointed groups lose water inertia — wrong physics, confidence high

- **Where:** `crates/creeer_physics/src/world/tgs/body.rs:79-116` (`TgsBody::from_body`
  clones `dashpots` at :112 but never reads `structure.added_mass`). Caller chain:
  `crates/creeer_sim/src/sea/couple.rs:100-104` sets `AddedMass` before the step →
  `world/pass.rs:170-174` → `world/stepping.rs:88` (any non-unconstrained rigid group) →
  `world/tgs/mod.rs:64`.
- **Failure scenario:** The only path honouring added mass is the implicit one, taken for a
  single unconstrained body (`stepping.rs:78-87`). The moment a floater touches the seabed,
  another floater, a crate, or is jointed (a lashed raft — pure-joint RATTLE path,
  `tgs/mod.rs:84`), it switches to TGS and its effective mass silently becomes the dry mass;
  the `(m·v+P)/(m+M)` momentum exchange with still water (`structure/added.rs:3-13`) is also
  dropped. For a light crate (10 kg displacing 0.2 m³, added ≈100 kg for a sphere-like
  floater) a contact impulse then changes velocity ~11× too much. The same field set by
  `sea/flood.rs:82-86` (internal water) is likewise ignored for rigid hulls in a group.
- **Fix sketch:** Clone the summed `AddedMass` (node 0) into `TgsBody`; use `(m·I+M)⁻¹` in
  place of `inv_mass·free_t` in `point_inv_mass_mat`/`inv_mass_along`/`apply_impulse`, and
  apply the momentum exchange once per outer step before the substep loop.
- **Test:** `added_mass_moves_with_a_rigid_body_in_a_collision` — two balls in free space
  (m=2 kg each, v₁=2 m/s, e=0), `AddedMass` 6 kg / 2 kg with zero momentum; assert both
  velocities ≈0.33 m/s ±0.05 (dry-mass TGS gives 1.0 m/s).

## 4. Sleeping body stays floating after the ragdoll segment under it is removed on rise/respawn — wrong physics, confidence high

- **Where:** `crates/creeer_server/src/world/people.rs:235-254` (`rise` replaces the pelvis
  and `retain_bodies` removes segments 1.. at :243, with no wake), called from the still
  path at :208-209 and the respawn path at :200-206. Physics side:
  `crates/creeer_physics/src/world/membership.rs:51-64` (`renumber` drops contacts/groups,
  wakes nobody) and `world/sleep.rs:68-80` (`wake_disturbed` fires only on velocity/load
  change).
- **Failure scenario:** A crate settles asleep on a fallen person's arm/leg segment (or on
  the torso, on the respawn path where the body teleports to spawn). `rise` removes that
  segment; the sleeper's velocity stays zero and its `load` vector is unchanged, so
  `wake_disturbed` never fires and gravity is never applied to an asleep body: it floats
  forever at segment height. (On the plain rise path a crate directly on the torso may be
  re-contacted by the new standing body and woken via `mod.rs:221-224`; a crate on a limb
  segment away from the standing footprint, and every respawn case, is not.) Other removal
  sites do this correctly — `items.rs:181` ("What it held up falls", `wake_near(at, 1.0)`)
  and `trees.rs:262` — `rise` is the one site that doesn't.
- **Fix sketch:** Call `world.wake_near(lying, ~1.0)` in `rise` after the retain (mirroring
  `remove_item`); better, wake sleepers within the removed bodies' bounding balls inside
  `membership::renumber` itself, so no caller can forget.
- **Test:** `a_crate_resting_on_a_fallen_person_falls_when_she_rises` — settle a crate asleep
  on a forearm, run past rise/respawn + 180 ticks, assert the crate's centre is at its
  resting height on the ground, not floating at forearm height.

## 5. LOD parking silently drops physics joints — only ragdolls are excluded — wrong physics (lost bond), confidence high (state loss) / medium (sole-support case)

- **Where:** `crates/creeer_server/src/world/regions.rs:84-88` (`park` retains only islands
  containing a ragdoll part) → `crates/creeer_physics/src/world/membership.rs:69-98`
  (`take_bodies`) → `world/joint.rs:331-341` (`renumber_joints` drops joints on taken
  bodies); `regions.rs:75-81` (`put_back` restores the `Body` only).
- **Failure scenario:** `felling.rs:112-119` adds a hinge-to-world joint and records the
  trunk in `trees.hinged`; a trunk caught leaning <45° (not yet released by
  `trees.rs:186-204`, which expects the joint to exist) falls asleep; the player moves
  >3 km away for ≥10 ticks; `park()` takes the island and the joint is dropped. On return
  the trunk is asleep with no hinge; `release_hinges` just clears the flag, and the next
  knock makes it slide/fall as a free body instead of pivoting on the hinge. The same loss
  applies to any jointed island (a hinged/mech body, a jointed pair parked together).
- **Fix sketch:** In `park()`, retain islands containing *any* jointed body (subsuming the
  ragdoll check), or carry the island's joints in its tag and re-join on `put_back` with
  index remapping.
- **Test:** `a_hinged_trunk_far_away_is_not_parked` — hinged trunk asleep beyond `PARK`;
  after `regions()`, assert `parked().0 == 0` and `world.joints().len()` unchanged (or, if
  joints are carried, assert the hinge is present and pivoting after unpark).

## 6. Multi-node, zero-element bodies are routed to the single-node TGS solver — every node but node 0 is frozen — wrong physics, confidence medium (latent API reachability)

- **Where:** `crates/creeer_physics/src/world/stepping.rs:74`
  (`let deformable = bodies.iter().any(|b| b.structure.element_count() > 0);`) — any group
  with no elements goes to `tgs::step` (:88). But `TgsBody::from_body` reads only node 0
  (`tgs/body.rs:80-112`) and `commit_bodies` writes only node 0 (`tgs/mod.rs:44-47`).
  Contrast the correct rigid test used elsewhere: `node_count() == 1 && element_count() == 0`
  (`pass.rs:220,243`, `structure/history.rs:59`).
- **Failure scenario:** A body built with `StructureBuilder` from two lumped nodes and no
  beams (permitted: the builder only asserts each node has mass/members), given shapes/joints
  on node 1, falls under gravity with a contact: node 0 is stepped rigidly about the origin
  while node 1's shape contacts are evaluated with node-1-local points applied to node 0's
  pose (`tgs/contact.rs:97-113` geometry) and node 1's position/velocity never advance — it
  floats mid-air or hangs penetrated while node 0 moves. A single unconstrained such body
  escapes via `stepping.rs:78-87`, so the bug needs a contact/joint — the common case once
  any caller builds a multi-node lumped body (e.g. a future two-point carried load).
- **Fix sketch:** Route on `element_count() > 0 || node_count() != 1` in `stepping::step`,
  matching `NodeState::of`/`group_joints`; optionally `debug_assert` single-node at
  `tgs::step` entry.
- **Test:** `every_node_of_a_two_node_body_without_members_is_stepped` — two sphere nodes
  1 m apart (node 1 starting 0.5 m above ground, node 0 resting); after 120 steps assert
  node 1's `y < 0.15` (currently frozen at its start height).

## 7. Pending (speculative) restitution fires with no closing velocity — phantom bounce — wrong physics (energy gain), confidence medium

- **Where:** `crates/creeer_physics/src/world/tgs/contact.rs:152-156`:
  `if self.pending_bounce > 0.0 && gap <= 2e-3 { bounce = restitution * pending_bounce }` —
  no `vn` sign/threshold check, unlike the other two branches (:157, :160). `pending_bounce`
  is stored at :165 when a touch is predicted in a non-last substep; `prepare_substep` runs
  per substep from `tgs/mod.rs:140-148`.
- **Failure scenario:** A ball/corner approaching at 4 m/s predicts a ground hit in substep 0
  (`pending_bounce = 4`), but a second contact (step edge, crate side, joint stop) stops or
  reverses it during substep 0's iterations, leaving it 1.5 mm above the ground with
  `vn ≥ 0` at substep 1. The pending branch fires anyway: `vel_bias = e·4` and `solve_normal`
  launches it upward at restitution speed from a surface it never reached, at a closing
  speed it no longer has. Energy appears from nothing; distinct from the known
  frozen-manifold issue.
- **Fix sketch:** Trigger the pending branch only while `vn < 0.0`; clear `pending_bounce`
  whenever `vn >= 0.0` at `prepare_substep` (the intended path still has `vn < 0` —
  speculatively braked — at touch).
- **Test:** `pending_bounce_clears_when_no_longer_closing` (unit, in `tgs/contact.rs`):
  contact with `pending_bounce = 3.0`, gap 1.5 mm, body separating at +0.5 m/s →
  `prepare_substep`, assert `vel_bias <= 0.0` (currently `+e·3`).

## 8. `closest_points` uses an absolute (m⁴) threshold and divides by zero-length segments — wrong contact points on mm edges, NaN points on degenerate edges — wrong physics, confidence high

- **Where:** `crates/creeer_physics/src/world/sat.rs:299-318`, callers `hull_sat.rs:54` and
  `sat.rs:137`.
- **Failure scenario:** The guard is `denom > 1e-12` where
  `denom = a·e − b² = (L₁·L₂·sinθ)²` has units m⁴. For two crossed 1 mm edges (the ~1 mm
  edges of a knapped flake's lump hull tumbling after a blow), `denom = 1e-12` exactly is
  *not* `> 1e-12`, so `s` is forced to 0: with p₁=(0,0,0), q₁=(0.001,0,0),
  p₂=(0.0005,−0.0005,0), q₂=(0.0005,0.0005,0) the expected closest point on segment 1 is
  (0.0005,0,0) but the code returns (0,0,0) — a 0.5 mm error in the contact point and hence
  in the applied torque, on both the box and hull paths (so the box-vs-hull equivalence
  test at `hull_contact_tests.rs:112-177` cannot see it). The threshold should be relative,
  like the parallel-edge skip in `hull_sat.rs:193` (`L₁·L₂·sinθ < 1e-6`, dimensionless).
  Separately, a zero-length segment (zero-thickness box edge, or coincident edge ends from
  finding 1) gives `t = (b·s+f)/e = 0/0 = NaN` at :309; neither branch fires and the
  returned point is NaN, entering the contact solver.
- **Fix sketch:** Replace the absolute test with `denom > 1e-12 * a * e` (i.e.
  `sin²θ > 1e-12`, matching the 1e-6 parallel threshold), and handle `a == 0` / `e == 0` as
  point-vs-segment cases before dividing.
- **Test:** `closest_points_meets_between_short_crossed_edges` in `sat.rs`: the 1 mm case
  above, assert `(point_a − (0.0005,0,0)).length() < 1e-12` (today: 5e-4). Companion:
  `closest_points_with_a_point_segment_is_finite` with p₁=q₁=(0,0,0), p₂=(1,1,0),
  q₂=(1,3,0), asserting both points finite (today `point_a` is NaN).

## 9. Ray origin inside a shape: sphere/ground hit at 0, box/hull/plane miss entirely; sphere centre gives a zero normal — wrong physics (aim/legs), confidence high

- **Where:** `crates/creeer_physics/src/world/ray.rs:51-53` (`hit_box` returns `None` if
  `near < 0`), `:87` (`hit_hull` requires `near >= 0`), `:182-186` (plane needs `t >= 0`),
  vs `:91-99` (`hit_ball` returns `(0, (o−centre).normalize_or_zero())` when inside — the
  zero vector at the centre) and `:267-268` (ground march returns `(0, gradient)` inside,
  intended per `ray/tests.rs:117-124`).
- **Failure scenario:** Behaviour depends on shape type for the same geometry: an eye/hip
  inside a box or hull passes the ray through it (aim strikes the thing behind a wall the
  eye is pressed into; legs find ground through a crate), while inside a sphere it reports
  a 0-distance hit whose normal is the radial direction at the origin point, not a surface
  normal — and exactly zero at the centre, violating the documented "outward normal"
  contract at `ray.rs:17`. Callers: leg rays from the hips (`character/footprint.rs:67`),
  ragdoll (`ragdoll.rs:179,197`), eye aim (`client/aim.rs:206`); rectangular members are
  boxes, capsule members hit at 0.
- **Fix sketch:** One contract for all shapes: origin inside → `Some((0, nearest-surface
  normal))` — box: axis of least penetration; hull: face with maximal plane value; sphere:
  radial (fallback `−direction` at centre); plane: its normal.
- **Test:** `a_ray_from_inside_a_shape_meets_it_at_once` — for Sphere/Box/Hull/static
  plane+box with origin inside, assert `distance == 0`, `normal.length() ≈ 1`, and normal ≈
  nearest face's outward normal.

## 10. `World::change_frame` does not transform world-side joints or world-frame joint multipliers — wrong physics, confidence high (latent today: the bubble caller currently has no joints)

- **Where:** `crates/creeer_physics/src/world/frame.rs:90-97` (only bodies transformed;
  contacts/groups/anchors cleared). World-side joint data is world coordinates:
  `world/joint.rs:121-127` (`at_b`/`frame_b` for `b == None`), and multipliers are
  world-axis vectors (`joint.rs:74-84`; gaps measured by world axis in
  `joint/rows.rs:63-80`). `frame.rs:77-80` shows loads/gravity *are* rotated per body,
  making the omission conspicuous. `Body::change_frame` also leaves `sleep.load` unrotated
  (harmless only because `wake()` follows).
- **Failure scenario:** After a rotating frame change (surface frame → inertial, the
  bubble's purpose), a joint-to-world pivot keeps its old coordinates — interpreted in the
  new frame it is a different physical point, so the body is yanked toward it — and
  `multipliers.point/axis` apply the old world-frame force components along new axes for
  the first step(s): a spurious impulse of weight magnitude in a wrong direction. Pending
  per-step struts/grips (world-coordinate inputs re-added each tick) are likewise left
  untransformed if a change lands mid-tick.
- **Fix sketch:** In `World::change_frame`: for `b == None` joints set
  `at_b = change.point(at_b)`, `frame_b = (rotation * frame_b).normalize()`; rotate
  `multipliers.point/axis` for all joints; clear pending struts/grips (owners re-add them
  next tick) or transform them.
- **Test:** `a_world_joint_keeps_its_pivot_across_a_frame_change` — pendulum on a world
  pivot, stepped 30 ticks (multipliers loaded), `change_frame` with 90° rotation +
  translation, step 60: assert joint gap < 1e-5 about the *transformed* pivot
  `change.point(old_at_b)`. Currently the bob is dragged to the untransformed point.

## 11. Sleep "still" time is counted per `step_found` call, not per second — substeps and non-60 Hz worlds sleep early — wrong physics / perf, confidence high

- **Where:** `crates/creeer_physics/src/world/sleep.rs:11-12` ("Still for this many steps
  (1 s at 60 Hz): asleep", threshold 60), `:101-112` (increments once per `update_sleep`
  call) · `world/mod.rs:276` (`update_sleep` inside every `step_found`) ·
  `world/turn.rs:239-242` (`step_in` sets `dt = h` and loops `step_once` n times — n
  increments per tick), mixed fast/slow tick at `turn.rs:89-97` (fast groups count n× per
  tick, slow groups 1× in the same tick).
- **Failure scenario:** Any world with dt ≠ 1/60 sleeps after 60·dt seconds (0.25 s at
  1/240 Hz — used by physics tests and e.g. `style_people.rs` at 1/120): a body creeping
  just under 1 mm/s under load, or slowly slumping on a joint, freezes mid-creep at a
  quarter of the intended still-time. Within a 60 Hz world the same defect makes
  turn-substepped groups accumulate still-time up to 6× faster than their neighbours in the
  same tick — a fast-spinning group can be put to sleep while its neighbour is still
  legally awake.
- **Fix sketch:** Accumulate still *duration* (`still += self.dt`, which is `h` during
  substeps) against a 1.0 s threshold; version-gate the `Sleep.still` field in
  `world/save.rs:131,153-157` (u32 steps → f64 seconds).
- **Test:** `sleeping_counts_seconds_not_substeps` — `World::new(1.0/240.0)`, box resting on
  a plane: assert still awake after 0.5 s (120 steps) and asleep by 1.5 s. Currently
  asleep at 0.25 s.

## 12. TGS never sets `unconverged`/`still_owed` and `commit_bodies` clears both — the born/owed machinery is dead for rigid groups — wrong physics, confidence high (code) / medium (impact)

- **Where:** `crates/creeer_physics/src/world/tgs/mod.rs:49-50` (unconditional clear in
  `commit_bodies`); no setter anywhere under `world/tgs/` (grep: the only assignments are
  the clears). Consumers it starves: `world/turn.rs:58-62`
  (`born = unconverged || (born && still_owed)`) and `world/mod.rs:280-284` (substep `born`
  marking). Contrast the implicit path: `structure/group.rs:364` (`v.unconverged |= !converged`)
  and `:243` (`still_owed`). `pass.rs:163` does call `contacts.set_born(...)`, but TGS never
  reads `owed_energy`.
- **Failure scenario:** Velocity iterations are hard-capped (`VEL_ITERS…64`,
  `tgs/mod.rs:138`), position sweeps capped (:139, `MAX_POS_CORR` per sweep). A rigid body
  squeezed between fixed geometry (spawned overlapping both walls), or a pile contact
  starved of iterations, ends the tick still penetrating / still approaching — yet both
  flags are cleared, `born` drops to false, and next tick the leftover overlap is treated
  as ordinary contact energy that may become motion, instead of being kept "owed" as the
  implicit path does. This bites in mixed groups: a loose crate touching a deformable
  structure steps through the implicit `Coupling` in that group (`stepping.rs:74`), where
  `born` is honoured (`contact/normal.rs:180-195`). Distinct from the documented
  `Coupling::owe_all` item, which covers only the Newton path.
- **Fix sketch:** Stop clearing the flags in `commit_bodies`; after the last substep measure
  residual penetration + joint point gaps + residual `vn`, and set `solver.unconverged`
  (and `still_owed` if `born` and penetration remains) before commit.
- **Test:** `a_squeezed_rigid_body_stays_born_until_resolved` — 1 m box spawned between two
  fixed planes 0.9 m apart; step once, assert `world.bodies[0].born` is still `true`
  (currently `false`).

## 13. Warm-start key bucket collisions: one stored force seeded into several manifold points, last-point-wins on write-back — perf / wrong physics (minor), confidence medium

- **Where:** `crates/creeer_physics/src/world/tgs/manifold.rs:8-18` (key =
  `(global_a, global_b, round(local_a·100))` — 1 cm buckets, no normal/feature/shape
  discrimination), `:168-176` (every manifold point in the bucket is seeded with the *full*
  stored force), `:195-200` (each point pushes its own entry; no aggregation). Caller:
  `world/pass.rs:187-193` inserts `warm_out` sequentially into the `HashMap`, so for a
  shared key the last point in manifold order silently wins.
- **Failure scenario:** Sampled-patch selection (`manifold.rs:83-135`) can pick neighbouring
  vertices a few mm apart (deepest-in-quadrant picks straddling the face centre on small
  faces, e.g. a 2 cm-wide pole face over curved ground). All points in one bucket are seeded
  with the same per-point force (total warm impulse multiplied by the bucket occupancy, up
  to 8×), and the value stored for next tick is whichever point happens to be last — not
  the bucket total or mean. Resting sampled faces get a spurious normal/friction kick each
  tick that the capped iterations must then undo, and the stored warm force is
  order-dependent rather than the force actually carried.
- **Fix sketch:** Aggregate by key in `write_back` (sum forces per bucket, store the sum)
  and divide by bucket occupancy when seeding in `build`; or include the manifold point's
  quantized *normal* in the key.
- **Test:** `warm_start_force_is_seeded_once_per_key_bucket` — fabricate a sampled patch
  whose two deepest picks fall in one bucket with `warm_in` force F; assert total seeded
  `jn == F·h` (currently `2·F·h`).

## 14. Hinge/twist limits compare a principal-value angle (−π, π] against the range — ranges crossing ±π break — wrong physics, confidence high (latent: production ranges stay within (−2.4, 2.5))

- **Where:** `crates/creeer_physics/src/world/joint/rows.rs:85-101` (`angle_about` = `atan2`,
  principal value), `:113-115` (`stops` compares directly), `:180-186,199-205`; TGS twin at
  `world/tgs/joints.rs:54-58` + `world/tgs/joint_pos.rs:255-274`. Distinct from the
  documented ball-twist-at-90° item in `future-improvements.md:60`. Production ragdoll ranges
  are within (−2.4, 2.5) (`crates/creeer_sim/src/character/ragdoll.rs:80-90`), so no shipped
  range crosses π today; `Joint::new` (`joint.rs:158-199`) validates only axis/reference
  perpendicularity, not the range.
- **Failure scenario:** A hinge with range (2.8, 3.5) resting at a true angle of 3.2 rad
  measures −3.08: the low stop sees a 5.9 rad violation and applies a huge penalty in the
  wrong rotational direction (spinning the long way through 2π to 0 instead of resting
  inside its range). The same jump-over occurs if a struck joint rotating toward a 2.5 rad
  stop crosses π within one step (a flung ragdoll limb at ~27 rad/s covers 0.45 rad/step —
  it can jump the branch in one tick).
- **Fix sketch:** Unwrap the measured angle by ±2π to the image closest to the range
  midpoint before computing stops (motion per step is ≪ π, so this is unambiguous), in both
  the deformable and TGS paths — or validate `range ⊆ [−π, π]` in `Joint::new`/decode and
  document it.
- **Test:** `a_hinge_whose_range_crosses_pi_rests_inside_it` — zero-gravity bob, hinge range
  (2.8, 3.5), bodies posed at 3.2 rad from the creation pose, step 120: assert the bob
  moved < 1e-3 m (currently the low-stop penalty winds it elsewhere).

## 15. Main TGS path ends substeps velocity-inconsistent: final normal-only pass after joints, no post-pose joint projection — wrong physics / perf (minor), confidence medium (mechanism certain, magnitude unmeasured)

- **Where:** `crates/creeer_physics/src/world/tgs/mod.rs:164-187` (iteration order
  … contacts → friction → joints, then a *normal-only* final pass :185-187) and `:244-267`
  (pose integration + position projection after the last joint solve, velocities untouched).
  Contrast the pure-joint RATTLE path in the same file (:122-131, post-pose
  `solve_points_block` + `project_point_vel`) and the implicit path (`structure/group.rs:367`,
  `coupling.project` after the step; `world/joint/project.rs` exists precisely to kill this
  drift).
- **Failure scenario:** In the last iteration, joint impulses satisfy the joint point
  velocity; the final normal pass then applies contact impulses at the foot that re-break
  it (an impulse at a different lever arm changes the joint point velocity), and if that
  pass *reduces* `jn`, the friction impulse `jt` is never re-clamped to the new `μ·jn` cap
  (release happens only at `jn == 0`, `tgs/contact.rs:224-232`). Pose integration then
  rotates both sides by different amounts and position projection moves them again — all
  without velocity correction — so a contacting ragdoll limb ends every tick with
  cm/s-scale joint point-velocity mismatch and possibly over-cap friction, which the next
  tick's first iterations must absorb.
- **Fix sketch:** After pose/position sweeps (at least on the last substep) run the
  RATTLE-style `solve_points_block(record=false)` + `project_point_vel`; and re-run
  `solve_friction` (or clamp `jt` to `μ·jn`) after the final normal pass.
- **Test:** `joint_velocity_holds_after_a_step_in_contact` — hinged bob swinging through its
  ground contact; after one step assert the joint point-velocity mismatch
  `|(va+ωa×arm_a) − (vb+ωb×arm_b) − target| < 2e-3 m/s`.

---

## Checked and found sound

- **Mass properties.** `Hull::centre` (`hull.rs:172-202`): fan-of-tetrahedra volume/moment/
  second-moment formulas verified symbolically and against analytic box/tetrahedron values
  in `hull_tests.rs:73-124`; parallel-axis shift correct. `Hull::inertia` trace form
  (`hull.rs:148-151`) and `Shape::Box`/`Sphere` inertia (`shape.rs:36-45`) correct.
  `Hull::about` (`hull.rs:108-120`) shifts vertices/offsets/rectangle consistently;
  `centroid` discarding at `Hull::new` callers (`solids.rs:31-48`, `felling.rs:347-368`,
  `assembly.rs:169-174`) is frame-correct, and the two sites that discard it
  (`predicted/nearby.rs:159`, `client/aim.rs:107`) have no current player path.
- **Hull construction** (`hull_build.rs`): relative eps `1e-9 · extent` (`hull.rs:63-79`)
  keeps nm-scale merge pinches unreachable at gameplay scales; flood-fill `visible_region`
  (:82-115) keeps horizons single loops; merge boundary starts at the smallest corner
  (:201-208) and HashMap use is membership-only, so output is deterministic.
- **Hull/box SAT** (`hull_sat.rs`, `sat.rs:82-296`): separations are true support gaps;
  `minkowski_face` (:211-216) matches Gregorius including the third sign condition; axis
  sign flip via the inside point (:197-199) is sound; parallel edges correctly left to face
  axes (:193). Covered by the 2,000-pose box-vs-hull equivalence test
  (`hull_contact_tests.rs:112-177`) — except for finding 8, which affects both paths alike.
- **Narrowphase glue** (`narrow.rs`, `hull_narrow.rs`): shape-pair dispatch, `flip()`,
  `hull_plane`, `sphere_hull`, `closest_on_hull`/`closest_on_face` sign- and frame-correct
  for genuine hulls.
- **Broadphase** (`detect.rs`): no persistent AABB — items rebuilt per step (:68-104);
  margin `0.005 + 2·speed·dt` including angular×radius (:82-84); x-sweep break correct
  against the sort (:111-130); sleeping pairs skipped only when both asleep (:131), with
  statics/ground added for the awake side (:143-168). Negative stored `radius` breaks this
  (finding 1), but in-memory construction cannot produce it.
- **TGS effective-mass algebra** (`tgs/body.rs`, `tgs/joint_pos.rs`): `point_inv_mass_mat`,
  `inv_mass_along`, the 2×2 coupled tangent inverse, `kn`, joint block-Cholesky signs and
  pivot Schur complement verified against Δv = −[r]×I⁻¹[r]×imp. Strut/grip formulations
  reduce at convergence to the original laws; `integrate_forces`/gyro/Coriolis terms match
  `structure/objective.rs:221-223` and `gravity.rs:135-137`.
- **Implicit contact laws** (`contact/law.rs`, `cap.rs`, `patch.rs`, `integrals.rs`,
  `coupling.rs`, `matrix.rs`, `dashpot.rs`, `twist.rs`): Hertz/cap energy–force–stiffness
  mutually consistent and C¹ at the joins; patch integrals and σ-Newton verified
  algebraically; friction Hessian and Lubkin lever units check out.
- **Joints (scalar rows):** gap rows, `angle_about` derivatives, hinge axis scalars and
  cone limit (`joint/rows.rs:63-198`) verified analytically and by the finite-difference
  test (`rows.rs:226-307`); damping/friction/drive conversions (`joint/group.rs:197-222`)
  correct; `Joint::new` frame conversion order (`joint.rs:170-181`) correct; joint
  save/replication (`joint/save.rs`) validates ranges/signs and round-trips bit-for-bit
  (`joint/tests.rs:302-340`).
- **Sleep wake paths (other than findings 4/11):** load/velocity disturbance
  (`sleep.rs:68-80`), joined/strutted wake (`joint.rs:303-317`, `strut.rs:158-172`) and the
  monotonic cascade in `detect_awake` (`mod.rs:206-234`) are sound; `wake_near`
  (`sleep.rs:85-96`) is correctly used at every other removal/edit site.
- **Rays outside the origin-inside case:** slab/box (`ray.rs:31-57`), hull planes (:60-88),
  ball (:91-99), culling vs `bounding_radius` (:207-215), deterministic first-wins
  tie-break (:167-177), ground march bracket (:250-291).
- **Determinism:** groups mutate disjoint bodies; `warm_in` is read-only during the parallel
  step; manifold sort is stable (`manifold.rs:167`); warm entries sorted before writing
  (`save.rs:245-246`); turn redo restores bodies, anchors, left energies, TGS-warm and
  joint multipliers (`turn.rs:99-149`). No run-to-run nondeterminism found in the world
  paths read (finding 13's last-wins is deterministic, just physically wrong).
- **Frame math:** point/velocity/inverse formulas (`frame.rs:27-63`) re-derived and match;
  per-body transform order (velocity uses pre-move position) correct; round-trip tests in
  `frame_tests.rs:20-87`. (Finding 10 is about what `World::change_frame` *omits*, not the
  per-body math.)
- **Save determinism/validation (other than finding 1):** anchors/left/joints written and
  TGS-warm sorted (`save.rs:228-258`); decode validates anchors (:289-297), left energies
  (:352-357), warm keys (:319-321) and joint body existence (:302-314); body sleep/held/
  crushing persisted (:118-137).

---

## Verification

Independent re-trace of every finding (callers, upstream guards, existing tests, and
`docs/future-improvements.md` / LAWS.md known breaches / sibling audits). No finding duplicates a
KNOWN item: in particular the implicit-side owed-overlap item
(`future-improvements.md:148`, `Coupling::owe_all`) and the ball-twist item
(`future-improvements.md:60`) are distinct from findings 12 and 14 respectively.
Verdicts: **CONFIRMED** = happens from reachable game state; **UNREACHABLE** = wrong in isolation
but guarded upstream or never constructed by any game path; **WRONG** = misreads the code;
**KNOWN** = already tracked.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | CONFIRMED | Hull decode checks only counts/ranges/`volume > 0` (`crates/creeer_physics/src/world/hull.rs:254-263`); `StaticShape` decode has no validation (`world/save.rs:83-98`) vs dynamic `Shape` (`save.rs:54-55`); Hull-vs-Box reaches `Hull::cuboid`'s `expect` (`hull.rs:102`, `narrow.rs:64-65`); the fuzz test never steps a mutated world (`world/save/tests.rs:144-148`). Zero-normal face → separation 0 wins in penetration, `pressing()` builds NaN side planes and returns no contact (`hull_sat.rs:74-77`, `hull_narrow.rs:33-38,111-124`). Reachable via corrupt/hand-edited save — the test's own stated threat model. |
| 2 | CONFIRMED | Piece/Bulk decode checks finite only (`crates/creeer_sim/src/items/codec.rs:66-123,167-179`); `Form::valid()` (`items.rs:51-53`) is consulted only in kit creation (`items/kit.rs:155`); `body_of` reaches the `expect()`s unguarded (`crates/creeer_server/src/world/item_bodies.rs:44,62,78,105`). Correction to the report: negative mass panics at the builder assert (`structure/builder.rs:124-127`) rather than corrupting silently — still a crash on spawn. The `strip()` NaN sub-case (`making.rs:127-129`) needs `branch_density < bast_density/4`; shipped packs are safe (bast 600 vs woods ≥420 kg/m³), so that sub-case is latent to custom packs. |
| 3 | CONFIRMED | `TgsBody::from_body` never reads `added_mass` (`world/tgs/body.rs:79-116`); the sea sets it each tick (`crates/creeer_sim/src/sea/couple.rs:100-104`, `sea/flood.rs:82-86`); only the single-unconstrained implicit path honours it (`world/stepping.rs:78-87`), every contact/joint rigid group goes to TGS (`stepping.rs:88`). |
| 4 | CONFIRMED | `rise` removes segments with no wake (`crates/creeer_server/src/world/people.rs:235-255`); `renumber` wakes nobody (`world/membership.rs:51-64`); `wake_disturbed` fires only on velocity/load change (`world/sleep.rs:68-80`), and a sleeper's velocity stays zero. Contrast the correct sites `world/items.rs:181` and `world/trees.rs:262`. A crate asleep on a limb segment (or anywhere on respawn) floats permanently. |
| 5 | CONFIRMED | `park` retains only ragdoll islands (`crates/creeer_server/src/world/regions.rs:84-88`); `take_bodies` → `renumber_joints` drops joints on taken bodies (`world/joint.rs:331-341`); `put_back` restores the body only (`world/membership.rs:103-106`). Production case: the hinged trunk (`world/felling.rs:112-119`) parked >3 km away returns hingeless while `release_hinges` still expects the joint (`world/trees.rs:186-204`). |
| 6 | UNREACHABLE | Routing is as stated (`world/stepping.rs:74` tests elements only), but no game path builds a multi-node zero-element body: assemblies always beam consecutive nodes (`crates/creeer_building/src/assembly.rs:164-168`), `fall_apart` multi-node pieces retain an unbroken element (`structure/split.rs:20-25,50-61`), and `rigid_body` is one node (`structure/builder.rs:41-46`). Latent API/corrupt-structure only. |
| 7 | CONFIRMED | Pending branch fires on gap alone with no `vn` check, unlike its neighbours (`world/tgs/contact.rs:153-156` vs `:157,160`); `pending_bounce` is stored at `:165`. A second contact arresting the body during substep 0 leaves `vn ≥ 0` at 1–2 mm gap in substep 1, and the bounce launches it anyway. No upstream guard. |
| 8 | CONFIRMED (minor) | Absolute `denom > 1e-12` in m⁴ units (`world/sat.rs:304`); the report's 1 mm crossed-edge arithmetic checks out (expected midpoint, code returns the endpoint). Callers `sat.rs:137`, `world/hull_sat.rs:54` — mm-scale lump-hull edges (knapped flakes) reach it. The NaN sub-case (`sat.rs:309`) needs a zero-length segment, reachable only via degenerate decoded hulls (finding 1). |
| 9 | CONFIRMED | Box returns `None` when `near < 0` (`world/ray.rs:51`), hull requires `near >= 0` (`:87`), plane requires `t >= 0` (`:182-186`), while the ball hits at 0 with `normalize_or_zero()` (`:98-99`) — a zero normal at the centre, violating the contract at `ray.rs:17-18`. Reachable: `ragdoll::standing` rays from the hip while the other segments still exist (`crates/creeer_sim/src/character/ragdoll.rs:179`; removed only afterwards, `people.rs:241-243`). |
| 10 | UNREACHABLE | `World::change_frame` indeed transforms bodies only (`world/frame.rs:90-97`) and world-side joint data is world-frame (`world/joint.rs:121-127`); but the sole production caller is the universe bubble (`crates/creeer_sim/src/universe/bubble.rs:220-236`), and `crates/creeer_sim/src/universe/` contains no `join`/`Joint::new` at all. Latent API bug, no current path. |
| 11 | UNREACHABLE | Per-call counting is real (`world/sleep.rs:11-12,101-112`), but every production world runs at 1/60 (`crates/creeer_server/src/world.rs:24`, `crates/creeer_net/src/channel.rs:20`; client `TICK_RATE_HZ = 60`, `crates/creeer_client/src/main.rs:198`); the report's `style_people` 1/120 detail is wrong (`style_people.rs:76` is 1/60). Within 60 Hz the all-members-still gate (`sleep.rs:113-126`) prevents early group sleep while a spinner is present. Only other-dt test harnesses show it. |
| 12 | UNREACHABLE | The code fact is true — TGS never sets the flags and `commit_bodies` clears them (`world/tgs/mod.rs:49-50`) — but the claimed energy path is guarded in the same solver: penetration gives `vel_bias = 0` (`world/tgs/contact.rs:169-175`), position correction is velocity-free (`contact.rs:310-329`), and the rigid born case is covered (`world/born_tests.rs:92-99`). |
| 13 | CONFIRMED (minor) | Key is a 1 cm local bucket (`world/tgs/manifold.rs:8-18`); every point in the bucket is seeded with the full stored force (`manifold.rs:168-176`); write-back pushes per point (`manifold.rs:195-200`) and the caller inserts sequentially, last-wins (`world/pass.rs:189-192`). Sampled-patch picks on small faces land in one bucket. |
| 14 | UNREACHABLE | Principal-value comparison is real (`world/joint/rows.rs:85-101,113-115`; TGS twin `world/tgs/joints.rs:54-58`), but production ranges stay within (−2.4, 2.5) (`crates/creeer_sim/src/character/ragdoll.rs:80-90`) and all other creators use `None`/small ranges; `Joint::new` (`world/joint.rs:158-199`) does not validate the range, so it is latent to API/corrupt-decode callers. The one-tick branch-jump sub-scenario also fails: TGS runs 4 substeps (needs >160 rad/s to jump in one) and the implicit path caps joint turn at 0.05 rad/substep (`world/stepping.rs:334-349`). |
| 15 | CONFIRMED (minor) | Final normal-only pass runs after joints (`world/tgs/mod.rs:164-187`); pose integration + position projection follow with no velocity correction (`tgs/mod.rs:244-267`), unlike the pure-joint path's post-pose projection (`:122-131`). Any non-zero final normal impulse leaves a joint point-velocity mismatch at tick end; magnitude unmeasured, mechanism certain. |

### CONFIRMED, ranked by what a player notices first

Ranked by reachability in normal play × visibility (crashes from corrupt saves rank last on
that criterion despite their severity):

1. **#4 — floating crate after rise/respawn.** Normal play (crate knocked onto a fallen player);
   the crate hangs in mid-air forever where the limb was.
2. **#3 — AddedMass dropped by TGS.** Every submerged rigid body on any contact or joint (raft
   grounding, crates colliding in water) silently uses dry mass; ~an order-of-magnitude wrong
   response for light floaters.
3. **#5 — lost hinge after LOD parking.** Leave a hinged trunk (or any jointed pair) asleep
   >3 km away, return: the bond is gone and the trunk slides/falls free instead of pivoting.
4. **#9 — ray origin-inside-sphere/box inconsistency.** Aim and leg/standing rays pass through a
   box the eye/hip is inside, but hit a sphere at distance 0 (zero normal at its centre).
5. **#7 — phantom pending bounce.** Occasional launch upward from a surface never reached, at
   step edges and piles; energy from nothing, but small.
6. **#15 — TGS final-pass velocity inconsistency.** Contacting ragdoll limbs end each tick with
   a small joint velocity mismatch the next tick must absorb; subtle drift/jitter.
7. **#13 — warm-start bucket double-seeding.** Resting sampled faces get a spurious kick each
   tick that iterations must undo; subtle physics/perf effect.
8. **#8 — `closest_points` absolute threshold.** Half-millimetre contact-point error on
   millimetre edges of knapped flakes; barely visible.
9. **#1 / #2 — corrupt-save crashes and ghost bodies.** Panic on cuboid/decode paths or bodies
   falling through penetrated hulls; catastrophic when triggered, but requires a
   corrupt/hand-edited save (or, for #2's bark sub-case, a custom pack with a branch lighter
   than a quarter of bast density).

## Fixes (agent/fix-physics-core, 2026-12-10)

- #1 FIXED c55ff34 — Hull decode requires a sound hull (unit outward normals, distinct
  coplanar CCW rings, sound face rectangles, edges matching the rings, radius/spread/volume
  agreeing with the corners); StaticShape decode requires a unit plane normal, a unit
  rotation and a positive bounded box half.
- #2 FIXED c8c6915 — Piece decode requires density > 0, a valid form and wall ≥ 0; Bulk
  decode requires mass > 0 and bulk_density > 0; Made decode requires a part; `strip()`
  returns None (branch unchanged) when the peeled area would exceed the rod's section.
- #3 FIXED d215409 — TGS carries node-0 AddedMass: `(m·I+M)⁻¹` in place of dry inverse mass
  throughout, momentum shared with the water once per outer step, dry bodies bit-identical.
- #4 FIXED 7fcce75 — Removing bodies (`retain_bodies`/`take_bodies`/`remove_body`) wakes
  sleepers within the removed bodies' bounding balls, so what rested on them falls.
- #5 FIXED 24c5a17 — LOD parking retains islands touching any joint (struts/grips are
  per-step inputs their owners re-add, so they do not block parking).
- #6 SKIPPED — Verification verdict UNREACHABLE (no game path builds a multi-node
  zero-element body); latent API issue only, not fixed.
- #7 FIXED fec6878 — A pending bounce fires only while still closing (`vn < 0`) and is
  cleared whenever `vn ≥ 0` at `prepare_substep`.
- #8 FIXED ff902e5 — `closest_points` uses a relative parallel test (sin²θ > 1e-12) and
  handles zero-length segments as points (no NaN).
- #9 FIXED 826483b — One ray contract: origin inside any shape (sphere/box/hull/capsule/
  plane/static box/ground) hits at distance 0 with the nearest surface's unit outward
  normal, falling back to against-the-ray at a centre.
- #10 SKIPPED — Verification verdict UNREACHABLE (the bubble caller has no joints);
  latent API issue only, not fixed.
- #11 SKIPPED — Verification verdict UNREACHABLE (every production world runs at 1/60);
  not fixed.
- #12 SKIPPED — Verification verdict UNREACHABLE (the energy path is guarded in the same
  solver, `born_tests.rs` covers the rigid case); not fixed.
- #13 FIXED 2160531 — Warm-start forces are shared by bucket occupancy when seeded and
  summed per bucket on write-back (one entry per key, sorted).
- #14 SKIPPED — Verification verdict UNREACHABLE (production ranges stay within
  (−2.4, 2.5); substeps cannot jump the branch); not fixed.
- #15 FIXED b99284f (clamp restored after the g3 merge) — After the final normal
  pass friction is clamped to the new cap and the joints re-solved once; after
  pose/position sweeps joint point velocities are projected (block solve +
  per-joint projection, as the pure-joint RATTLE path does). Measured after the
  merge: dropping the clamp instead broke held-branch spin (10.2 rad/s), the
  frame-split hand node and tower rest, so the clamp stays; its undo impulse
  left last at tick end still jitters a resting pole across a trench at
  0.07 m/s (`two_poles_carried_and_laid_across_a_gap` speed gate) — the coupled
  block solve for that is recorded in docs/future-improvements.md.
- Planet hash pin updated in 327a0f5 for the corrected TGS physics (same hash every run).

## Re-merge onto the W3-7 tree (2026-12-15, e057370e)

Merged g3 (W3-7 compound crowns, save 31 / protocol 54) into this branch. Three
conflicts, resolved keeping both behaviours: TGS friction stays split into
`tgs/contact/friction.rs` with g3's `roll_bed` ported into the split; item decode
keeps g3's depth-bounded `decode_item` (save-27 phase fraction) with the #2
bulk/made refusals inside it; the planet hash was re-pinned at
0x6f78_8efd_8c4a_a37f (W3-7 solver changes plus the fixes above; same hash every
run). All 16 finding tests pass on the merged tree and every fix was re-grepped
in place. No fix is obsolete-by-W3-7: the compound crown did not remove any of
the paths above (the #5 hinge test still parks only via its joint, the #4 wake
still fires from body removal), and `world/solids/` is untouched by this branch.
One interaction needed a refinement: on the W3-7 tree #9's hit-at-0 answer made
support rays (the legs' ground search, the ragdoll fold) report the nearest face
of a crown piece containing the hips as the support, so a character standing in
a felled pile fell over (`a_blow_on_a_down_branch...`, lumberjack bucking).
Support queries now use `World::support_ray`, which passes through shapes
strictly containing the origin; `World::ray`/`Shape::ray` keep the #9 contract
for aim and direct shape queries. Both tests pass with it, as does #9's own.

## Round-1 review fixes (2026-12-15, trees lead)

- The `support_ray` split is **ratified** by the trees lead: one aim/shape ray
  contract keeping hit-at-0-from-inside (`World::ray`/`Shape::ray`), with
  `World::support_ray` as the generic support-finding opt-out (no activity silo).
  Remaining gaps — `capsule_ray` and the terrain ground march have no skip-inside
  mode — are recorded in `docs/future-improvements.md`, not implemented here.
- fix1: `hit_hull`'s inside branch now requires `far >= 0.0`, so a hull entirely
  behind the origin no longer answers `Some((0, face))` (reviewer probe:
  cuboid centre x=-0.5, origin 0, direction +X). `hit_box` already guarded
  `far < 0` before its inside branch; ball/cylinder/capsule require the origin
  inside or a non-negative entry parameter. Regression test
  `a_ray_away_from_a_shape_behind_the_origin_misses_it` failed first with exactly
  the probe result.
- fix2: hull `sound()` recomputes volume and spread from the corners with the
  same fan `Hull::new` builds them by (extracted as `mass_props`, used by both
  `centre()` and decode validation) and requires agreement (relative 1e-6, plus a
  1e-9·scale² floor for near-zero spread entries). Doubled-volume and
  doubled-spread encodings are refused; both tests failed first (accepted).
- fix5: `clamp_friction` has a direct unit test (above-cap clamped with the undo
  impulse applied, below-cap untouched, zero normal leaves no friction); the
  indirect joint-velocity regression test is unchanged.

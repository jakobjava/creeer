# ADR-0120 — The hinge fastener (G3 hinge tasks 1-4)

Status: accepted (hinge tasks 1-4).

## Context

A door, a lid or a bellows leaf is two parts that stay two bodies and turn about the line where
they meet. Every fastener so far merged the two parts into one structure (`fasten` appends one
into the other), so nothing could turn. Task 4 was written assuming that built bodies' hinge
joints were not saved ("save needs a list of hinges, a version bump").

## Prior work

`docs/research/g3-ignition-and-hinges.md` section 3 surveys three options. H-A, a new
`fasteners::Kind` whose fastening makes a physics `Joint` between two bodies that stay apart, is
the recommendation and what is built. H-B (a pin body in two bored holes) needs holes as geometry
and a solver stable under rotation about a pin. H-C (a contact-only knuckle) holds nothing. The
physics engine already had `Joint` with `Kind::Hinge { range }` (ADR-0022), used by felling and
by avatars, and `WRLD` already writes every joint (ADR-0022, version 8). Engines (Bullet, PhysX,
Jolt) leave jointed bodies non-colliding; the lead's rulings of 2026-12-16 (research section 7)
fix the range to come from geometry, not a data number.

## Decision

1. **Data.** `Kind::Hinge { friction, damping, strip }` in `creeer_building::fasteners`, row
   `bast_hinge`, a validator arm in `problems()`. A hinge has no slip law (`Fastener::law` refuses
   it); `is_hinge()` routes `fasten` to `building_hinge.rs`.
2. **Fastening.** Both parts become structures of their own and stay two bodies. The axis is the
   strip where they touch, found from the contact points between them (longest spread by power
   iteration on their covariance; refused where the contact is a point or shorter than `strip`
   times its width); the reference is the contact normal across it. The range is found once from
   the parts' own faces: the cross-sections across the axis (hulls of the nodes) swept in 360
   steps either side of rest, the first meeting bisected (flush planks give pi: their faces fold
   flat). The joint has `collide = false` (ruling 1). Each body gets a new `ImplicitSolver` for
   its new node before `world.join`, which resets solver history; `Built.woods` is resized.
3. **Tests (task 3).** Two planks hinged stay two bodies with one joint and do not drift at rest;
   a leaf the hands bring round the derived axis follows (turn 1.17 of 1.2 rad, the other plank
   moves under 1 mm, no member breaks), stops at the range, and a released leaf comes to rest.
4. **Save (task 4): nothing to add.** A hinge between built bodies is an ordinary world joint.
   `WRLD` writes it with body indices, node ids, frames, kind and range, damping, friction,
   drive and `collide`, and the bodies with their structures and solver history; the load
   rebuilds the solver's cache from that and `Built.woods` is saved with the built record (it was
   resized before the join). The hinge needed no list of its own, so **no section, no save version
   bump (stays 37), no migration, no fixture renewal**: the format did not change and the older
   fixtures read as they did. **Protocol:** unchanged. Clients are sent bodies, never joints
   (nothing in `creeer_net` or `replicate` reads `World::joints`); a hinged leaf is two bodies
   to them. The new test `building_hinge_save_tests.rs` pins the claim: a leaf let go from a
   swing and saved while it hangs loads to a hinge whose saved bytes equal the original's,
   bodies bit for bit, saves again to identical bytes, and swings on within 1e-4 m and 1e-3 rad
   of the world that was not saved (the solver matrix is rebuilt at load, so not to the bit, as
   for any world: `creeer_physics::world::save`).

## Measured and rejected

| What | Result |
| --- | --- |
| A list of hinges in a new save section, version 38 | Rejected: the joints are already saved; a second copy could disagree with `WRLD` and would renew every decoded fixture for nothing. |
| Joint friction 2 N·m (data estimate, `bast_hinge`) | An estimate of a leather or bast strap's drag, not measured. A 4.3 kg leaf's gravity torque at 1.0 rad is about 1.9 N·m, so a released leaf stays near 0.94 rad. In the save test it hangs there for about 45 ticks and then slips (the margin is that thin), at a tick that differs by a few ticks between the saved and loaded worlds. Left as is: lower it if a leaf should fall shut. |
| Bit-for-bit continuation after load | Rejected as a test: the solver matrix is rebuilt, so worlds agree to ~1e-5 m; the slip above amplifies that. The test compares the 40 ticks before it. |
| Comparing a saved world with one whose hands just let go | A leaf dropped from 0.5 rad shattered in the world not reloaded on impact (3 elements to 0) while the loaded one did not: a brittle fall onto the ground, not save related; the test uses the 1.0 rad drop that does not reach the ground in the window. |
| Setting node velocities to spin the leaf | The leaf did not turn (about 0.004 rad): the hinge and the ground hold it; the hands drive the swing as a player would. |

## Consequences

- Hinged built bodies survive save and load with no format change; a v37 save loads as before.
- A planks' fall after release can break them (observed once, at 0.5 rad drop, and for the 1.0 rad
  drop after about 380 ticks the original lost its leaf); not caused by saving, to be looked at
  with the friction estimate.
- `Unfasten` of a hinge is not handled (no withdrawal path for world joints).
- Hinge joints are not sent to clients; a client-side hinge visual would need a protocol field.


## Addendum — hinged boards as chamber matter (G3.2 forge-bellows, frame mapping)

A bellows built by the player hinges two planks with `bast_hinge`; each plank becomes its own
built structure whose truth is its `PartSolid` in `building.part_solids`, not a loose solid in
`solids.bodies`. The live chamber scan (`world/heat_live_form.rs`, ADR-0065 live-hook addendum)
now resolves each hinge side through `ServerWorld::board_view` (`world/heat_live_board.rs`):
a loose solid measures in its body node-0 frame as before; a single-part built structure measures
its exact `PartSolid` solid and maps it into the body node-0 frame. The mapping, from
`contact_work/resolve.rs`' built frame and `building_part_solid.rs`' local axes: PartSolid local
`+Z` grain from the part chain's start node along its chord, `+X` the member frame's y (the
section's width axis), `+Y` its z, origin the part's birth start (the start node back by
`origin_z` along the chord, the codebase convention `contact_work/resolve.rs`); then node-0
local by the node-0 turn.
Multi-part structures (fastened trusses, matter cut into several parts) measure as no single
board and form no chamber; a single-part severed piece keeps its birth coordinates offset by
`origin_z` back along the chord and measures correctly. Verified by the bellows end-to-end tests in `heat_live_bellows_tests.rs` (hinged built
boards form, pump by hand with positive nozzle flow, and unform when bag or nozzle go; unhinged
boards and a boreless stick nozzle form no chamber; a nailed truss measures as no single board
slab).

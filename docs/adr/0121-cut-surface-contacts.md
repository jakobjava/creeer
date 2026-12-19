# ADR-0121 — Collision through cut surfaces

Status — implemented for loose solids on g3. The unmerged ADR-0119 experiment stays separate.

## Problem

The 7 × 7 through-hole test block has 162 cells. Along the first hole's axis a
20 mm square shaft has at least 3.17 mm radial clearance (20 mm × cos 30° less
10 mm × √2). On 7a5b2136 the collision query reported 25.40 mm of penetration.
A convex envelope can cover absent material. A correct mass or a cap on envelope
count alone cannot establish that the shaft fits.

## Prior work

- [Wei et al., CoACD](https://arxiv.org/abs/2205.02961) measure errors in the
  interior as well as on boundaries. Test the clearance inside the cut.
- [Gottschalk et al., OBBTree](https://www.cs.cornell.edu/courses/cs667/2005sp/readings/gottschalk96.pdf)
  use bounding volumes to prune work before testing the underlying geometry.
  Here the existing envelope groups already provide one level of that hierarchy.
- [Teardown's developer on saving destructible matter](https://blog.voxagon.se/2020/11/18/teardown-quicksave.html)
  describes deriving a physics representation from the world's geometry.
  We can recover the polygons from SOLI without a second copy in a save.
- [Jolt's description of internal edges](https://github.com/jrouwe/JoltPhysics/blob/master/Docs/Architecture.md)
  explains why passing a clearance test does not establish smooth sliding over
  seams. [Newton's speculative contacts](https://newton-physics.github.io/newton/1.8.0/concepts/collisions.html)
  use relative motion in the contact direction. We bound travel for the entire
  polygon pair before asking the solver to handle an impending collision.

## Decision

Keep the existing least-bloat grouping, eight Hull limit, inertia and save bytes.
A group that merged cells keeps a read-only copy of their polygon data in the
original solid frame. Updating the centre moves the frame. A changed partition
refreshes these polygons even when the envelope can be reused. On load a loose
body with matching vertices recovers those polygons from the saved solid,
including in parked islands.

In body pairs the broad phase sees at most eight envelopes per loose solid.
Within a candidate pair, reject disjoint cell boxes and feed nearby polygons
through the same separating axes and clipping as a plain hull. The number of
cell pairs tested can exceed eight. This adds work, particularly for two detailed
surfaces close together. A ray takes the first entry and a ball uses the nearest
surface. Rigid contact against a flat half-space and sampled terrain still uses
the outer envelopes. Compound-piece approximations are unchanged.
Rebuilt structural members also still export their transformed outer vertices.

Use the tighter prediction only between two free, single-node rigid bodies
where at least one carries multiple shapes. Held, joined, anchored and
deformable bodies can change motion through their constraints. They keep
the original prediction, as do isolated single-shape pairs where there is
little work to prune. Both 5 mm skins and the two-step horizon remain.
Work in either body's rotating frame. For centre separation d, relative velocity
v, reference spin w and other spin u, a point at arm r moves at
`v − w × d + (u − w) × r` in that frame. Bound the total travel first.
Then use the best face separating axis in each frame. Over time T the magnitude
of relative acceleration is bounded by

`|w| (|v − w × d| + T |w × v|) + |w × v| + (|w| + |u|) |u − w| |r|`.

Subtract half this bound times time squared from the linear projection of
each vertex. The minimum over vertices of those concave lower bounds is
concave. If it clears both skins at both ends, it clears them throughout.
This assumes constant starting velocities and spins over the prediction
interval. Impulses from third bodies can change them during the solve.
No solver iteration count, physical limit or test threshold changed.

## Measured and rejected

All timings here are development measurements in release mode. The hosted
scenario runs ten actual server steps per window after ten successive cuts
on a 211-cell blank. The original cut-only timing and all outcome pins remain.

| Approach | Result | Reason |
|---|---|---|
| Merge and collide on the envelope alone | First opening −25.40 mm | Blocks empty space |
| Previous branch's uncapped hulls | ADR-0119 reports 16.4 ms | Removes the count limit and misses the time limit |
| Polygon refinement with the original predicted range | 17.17 ms | Too many speculative contacts |
| Subtract shared translation alone | 15.99 ms | One probed step had 3,253 of 4,126 points over 20 mm away |
| Bound speed in the other body's rotating frame | 8.21 ms | Still admits large tangential speeds |
| Further test a fixed world separating axis | 6.99 ms | Common rotation still sweeps both surfaces through the same plane |
| Rotating plane for merged groups only | 6.29 ms | Separated slices with few cells also generated contacts with one another |
| Also retest after clipping the patch | 6.21 ms | Little benefit and repeats the work on an already clipped domain |
| Use relative motion on every hull pair | 3.220 ms raw physics maximum, 5.494 ms raw for cut plus physics | Failed five server tests involving bench mass, forge chambers and charring |

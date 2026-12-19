# 0122 · Keeping material around a regular prism cut

Implemented for regular prism subtraction.

## Evidence

ADR-0048 prices the work and ADR-0057 covers the geometry. The
[Valve VBSP subtraction code](https://swarm.workshop.perforce.com/files/guest/knut_wikstrom/ValveSDKCodeutils/vbsp/csg.cpp)
illustrates how splitting order affects fragmentation. We retain our own
half-space clipper. Choosing the shorter fragment list alone cannot ensure
that a thin backing survives.

In the 52 mm slab regression, a 20 mm diameter cutter receives 34 J per
turn. Sequential side cuts broke through on turn 9. Cutting the caps first
restored turn 11 but still lost about 34.1 cm³ overall. The circular bore
would remove 16.34 cm³. Its inscribed 16-sided prism removes 15.92 cm³.

## Decision

When a regular prism split loses dust or leaves undersized pieces, try
another partition. Keep both ends intact. In the middle, assign each
outside point to the wall with greatest signed distance. Equal offsets
and evenly spaced normals make the two neighbouring bisectors sufficient.
This gives a convex piece per wall. Use this partition only if every
required split succeeds and every retained part clears the existing volume
floor. Otherwise retain the original result. No material or tool exceptions.

The extra geometry code isolates this retry from arbitrary convex cutters.
The regression checks removed volume and actual slab loss each turn.
The retry costs extra splits. Performance under repeated player strokes and
volume preservation for arbitrary off-centre cuts remain unproven.

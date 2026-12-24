# ADR-0137: The edge rides on the wood as it is, and what it takes is seen

- **Status:** Built, 2026-12-24. Not yet played by the user. The light on the low steps beside a strip: changed by ADR-0138.
- **Context:** the user on the knife (ADR-0130): "the texture of the plank disappears where you cut and then reappears sometimes randomly, and it feels like it isn't really removing any material". Both were true.

## What was wrong

1. A shaved strip was drawn as a flat pale patch without grain. The grain came back whenever the strips became real shape (a whole face covered, or a hollow cut out), which to the player was at random.
2. How deep a strip was did not show. A step came only at 0.8 mm, and not at all where cutting the cells would have left a thin lip.
3. Strips lying over each other added up, but a layer taken off was taken from each of them: work done was lost.
4. No shaving was thicker than 0.5 mm, a number with no reason behind it.
5. The edge felt the wood where it had just been, too. With strips as levels (below) it would have dug itself in within one stroke.
6. Nothing came off the blade.

## Prior work

- **Cutting with separation work** (Atkins 2009, as in ADR-0130): kept as it is. **New:** the push is shared out over what of the edge is on the wood.
- **Measured cutting forces.** One search (2026-12-24) found machine and laboratory cuts (saw teeth in maple; a 4 mm blade in spruce and beech; Porankiewicz and others in BioResources), none for a knife in the hand. **So the thicknesses below are the law's, not checked against a measurement.**
- **Drawing cut wood in games:** not surveyed again. Taking convex pieces out of a convex face is textbook clipping (Sutherland and Hodgman 1974; Cyrus and Beck 1978).

## Decision

1. **A strip is a level** (`solid/shaved.rs`): how deep below its face the edge went. Where strips lie over each other the deepest is the surface. A layer taken off the face then leaves exactly what is still owed.
2. **A straight edge rides on what stands highest** (`solid/shaved_edge.rs`, `work::Bite::goes`): the wood is felt at 32 places along it, ahead of where it has been. The push pays for parting and bending over the places it is on; as the high ones come off, more of it is on the wood. Ridges go first, and a face becomes even by itself.
3. **It dives no steeper than it is held** (5 degrees), unless it comes in over the wood's edge. At most 2 mm thick: past that a split would run ahead of the edge.
4. **A deep place becomes real shape at 1.5 mm, once its stroke is done** (`shaved_settle.rs`). No surface moves when it does (a test holds this).
5. **The face is drawn as it is** (`solid_shaved.rs`): floors at their true depth, walls between them, the same grain running through, a little paler where the edge has been.
6. **A line drawn on the wood is gone where it is shaved deeper than its groove** (0.15 mm).
7. **Shavings** (`shaving_fx.rs`): what the server took curls up over the blade, as long, wide and thick as it was, and drops when the stroke ends. Of end grain it breaks into crumbs. The blade pushes aside what lies before it. At most 80 lie about.

8. **What is kept is bounded.** Whether a strip is covered is asked only near the last stroke. A solid keeps 128 strips: past that the smallest goes for a new one, and the wood it had taken is there again.

**What the shavings are not:** things. Their matter is the server's, laid as chips below the work once a layer is off (as in ADR-0130). They cannot be picked up or burnt, and are gone when the game is closed.

## Measured

| | |
|---|---|
| Spruce along the grain, 200 N, edge on the wood over 90 / 45 / 20 / 5 mm | 0.28 / 0.57 / 1.30 / 2.00 mm thick |
| End grain, 22 mm | 0.33 mm (as before) |
| Ten strokes over a sawn end (test) | 3.7 mm off (3.2 before), one even face, one strip |
| 600 strokes every which way on one face (test) | a push 1.5 ms at worst; 31 ms before point 8 |
| Drawing 128 strips that all cross each other (test) | 5.4 ms, once a stroke changes them; 106 of them took 17 ms at first |
| The bench's tick while paring, four runs in turns with the build before | worst 4.0 to 4.3 ms; before 3.6 to 4.5. Other runs of the same build that evening read 5.7 to 7.4 ms, some before any paring: the machine's, and the margin is thin |

## Measured and rejected

| Tried | Result |
|---|---|
| Feeling the wood at the start of the step, too | the edge felt its own cut: 0.16, 0.53, 0.90, 1.06 mm deeper along one stroke |
| Walls lit as upright as they are | under a pixel high, they broke up into black dashes |
| Shavings wound tightly (2 mm inside) | looked like sticks |
| 512 strips kept | a push 7.8 ms at worst |
| 256 | a push 2.4 ms, but drawing them took 20 ms (other tests running beside it) |

## Left open

- The solid's mass goes down only when a layer or a deep place comes off, not with each shaving.
- On bark, a strip is still drawn a hair above the face: the bark is one smooth round.

# ADR-0155: A file lies flat on what it files

- **Status:** Built, 2026-12-28. Played by the user that day: "if i click and try to file it just continues to move the file around, it doesnt work" (point 7 is the answer), and after that: "It works". How it is laid and moved (2 to 5, and what was added below) is replaced by [ADR-0158](0158-a-file-is-held-in-the-hand.md), 2026-12-29.
- **Context:** the user, 2026-12-28, with a picture of the file standing on its narrow side in a sawn gap: "the orientation of the file does not make sense. it should not be held like a knife with the narrow side down (the flat and broad side should be facing the wood)". ADR-0151 had put the teeth on the 5 mm edge, and laid the file in a gap on that gap's floor only.

## Prior work

| Found | For us |
|---|---|
| A flat or hand file cuts with its two broad faces; its edges are for narrow places, and often one is left smooth, a "safe edge", so that a corner's other side is not cut ([File (tool)](https://www.wikipedia.org/wiki/File_(tool)); [hand and flat files](https://www.wonkeedonkeetools.co.uk/files/what-are-hand-and-flat-files)) | The broad face is the normal way, the edge a choice |
| Slots are the work of thin files with teeth on their edges (warding files; [RS hand files guide](https://uk.rs-online.com/web/content/discovery/ideas-and-advice/hand-files-guide)) | Turned on its edge ours goes into a gap of 5 mm |

## Decision

1. **The teeth's width is the broad side's**, 15 mm (`data/tools.ron`); how wide the edge files follows from the bar's thickness (`files_on_edge`). The same work goes over three times the width, so a stroke goes a third as deep.
2. **It lies flat on the face aimed at**: a tooth's side, a gap's floor, a slope, the top. The wood is felt under both its sides, and it lies on the line between them. Aimed at the piece's front it goes over the edge above, as before.
3. **On a side its wood is looked for from its own back only** (8 mm), by the client and the server: from farther off the gap's other side was met first.
4. **The mouse takes it over the face it is on**, up and down a side. It is lifted over its own groove's edge (4 mm) and stops at what stands higher, and at the corner.
5. **A key turns it onto its edge and back** (R, the key that stands things up). It never turns by itself: which side is right is the player's to choose. `Stroke::narrow` tells the server, which takes the width from its own block of the tool (protocol 79).
6. **The eyes go to the side they see the filed face from.** The left hand rests only on what its arm reaches; else it hangs.
7. **The button held, it strokes and stays where it was laid.** The hand draws it along itself as it lies on the screen, slantwise mostly, or straight up and down as a saw; across it does nothing. Before, only up and down drew it, and left and right slid it over the wood: on a tooth's open side a natural slanting stroke of 200 pixels moved it 44 mm off its place and hardly filed.
8. **Each stroke is seen to take something**: a file's cuts go from 0.15 mm on, a saw's from 0.4. Of twelve strokes four had shown.

Not found: with what force people file, or what a float takes a stroke. So the hand's 40 N stay, as with the saw: about 1 mm in six strokes on the broad side.

## Measured

| | Broad side | Edge |
|---|---|---|
| 150 strokes on a tooth's side: wood gone | 0.42 g | 0.43 g |
| Depth | 2.98 mm | 9.37 mm |
| Beside it, and on the gap's other side | under 0.1 mm | under 0.1 mm |
| Worst tick | 1.95 ms | 1.85 ms |

360 places aimed at in and beside a gap, 0 laid wrong; seven films of the game with the file on both sides of a gap, flat and on its edge.

Tests: `tick_budget_a_file_flat_on_a_tooths_side_files_that_side_only`, `aimed_at_a_gaps_side_a_file_lies_flat_on_it`, `aimed_anywhere_at_what_stands_in_the_vice_a_file_is_laid_across_it`, `the_left_hand_is_not_held_out_to_what_it_cannot_reach`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Left and right sliding the file aside while it files (ADR-0151) | On a floor between two teeth it could not go far; on an open side it only wandered. My films stroked straight up and down and did not show it |
| Stopping at anything in the way on the side, as the knock does | Its own groove's edge stopped it: once it had filed it could not be moved |
| Sliding it past the corner at the floor | It fell in behind the corner and was held there |

## Open

- Both edges have teeth; there is no safe edge.
- Flat on a face it files only that, in a corner too; on its edge only what is under the edge.
- Nothing stops the edge at a depth: filed on past the corner it goes on into the blank.

## Added 2026-12-29: into the corner at a side's foot

Two saw cuts that cross leave a gap that ends in a point, with no floor and no corners. Films from a player's commands: aimed anywhere in such a gap the file lay flat on one side, and turned onto its edge there (R) it sawed a slot sideways into the tooth, 5 mm high. Nobody wants that.

| Found | For us |
|---|---|
| Dovetail sockets: the end grain in the corners is cut with skew or fishtail chisels, then the walls are pared ([Fine Woodworking](https://www.finewoodworking.com/2020/05/12/a-quick-way-to-clean-up-half-blind-dovetails)); corners are cut from above and from the side, the flat back of the chisel riding on the finished face as its guide (both from the summary of a search; the pages were not opened) | The finished side guides the tool, which cuts at its foot |

Not found: anything on filing the foot of a wooden gear's tooth.

1. **On a side, R stands the file along it**: it is not turned in the hand, its broad face stays on the side, and its edge is pressed down into the corner. Flat again, it lies on that side; in its own slot, on the wall the player sees.
2. A side is what leans up to 53 degrees from upright: a piece stands turned in the vice, and one side of a gap slopes by 40.
3. On a floor or the top R turns it where it is, as before.
4. Pressed down a side, its wood is looked for from as far behind as is free, by the client and the server: the gap's other side leans over the corner.

| Measured | |
|---|---|
| 5 mm wide floors filed down both sides, from 43 to 66 mm deep | flat within 0.3 and 0.2 mm, right up to the side; the sides moved by under 0.02 mm; worst tick 2.0 ms |
| 13 places on both sides of a gap, one side sloping 37 degrees | goes along the side, comes down into the corner, and lies flat again |

Tests: `tick_budget_a_file_pressed_down_a_side_clears_the_corner_at_its_foot`, `aimed_anywhere_at_what_stands_in_the_vice_a_file_is_laid_across_it`.

| Tried | Why not |
|---|---|
| A side only up to 30 degrees from upright | The gap's other side slopes more in a piece turned in the vice: the slot into the tooth again |
| Flat again on the nearer wall | In its own slot both are as near: it took now one, now the other, and the eyes swung round |

## Added 2026-12-29: no slit beside it

The user, with a cog nearly done: "there is a cut that almost seems to take one of the teeth of the cog ... i do not want bugs where working on the piece can cause cuts like this". It was the file: on the floor of a gap narrower than its 15 mm it cut its whole width, level with the floor, into the teeth on both sides; from the next gap it did the rest.

**A file cuts only as wide as there is room for it** (`stroke_room.rs`): 2 mm over where it lies it is felt to both sides, all along the blade. What stands higher is a wall, and the cut ends at it. What is lower is filed from its top on down. A spike is filed off by aiming at it. Room for less than 0.3 mm: it does not go in. The price is that of what is cut.

A real file of that width would not go down there at all. That is for the file's next form, held in the hand and stopped by what it meets.

| Measured | As it was | Now |
|---|---|---|
| Two gaps of 10 mm, leant 20 degrees, 200 strokes on each floor: widest at the floor | 15.0 mm | 10.0 mm |

Test: `a_file_wider_than_its_gap_cuts_nothing_from_the_teeth`.

| Tried | Why not |
|---|---|
| A wall only from 8 mm up, where the file comes from | Beside a gap in the slope of the blank a tooth stood 7.8 mm high: it was filed from its top on down, 2.3 mm wide |

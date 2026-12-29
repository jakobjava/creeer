# ADR-0155: A file lies flat on what it files

- **Status:** Built, 2026-12-28. Played by the user that day: "if i click and try to file it just continues to move the file around, it doesnt work" (point 7 is the answer), and after that: "It works".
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
- Pushed into a corner it files only the face it lies on.

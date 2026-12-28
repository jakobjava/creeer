# ADR-0155: A file lies flat on what it files

- **Status:** Built, 2026-12-28. Not yet played by the user.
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

## Measured

| | Broad side | Edge |
|---|---|---|
| 150 strokes on a tooth's side: wood gone | 0.41 g | 0.43 g |
| Depth | 2.89 mm | 9.18 mm |
| Beside it, and on the gap's other side | under 0.1 mm | under 0.1 mm |
| Worst tick | 2.06 ms | 1.57 ms |

360 places aimed at in and beside a gap, 0 laid wrong; seven films of the game with the file on both sides of a gap, flat and on its edge.

Tests: `tick_budget_a_file_flat_on_a_tooths_side_files_that_side_only`, `aimed_at_a_gaps_side_a_file_lies_flat_on_it`, `aimed_anywhere_at_what_stands_in_the_vice_a_file_is_laid_across_it`, `the_left_hand_is_not_held_out_to_what_it_cannot_reach`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Stopping at anything in the way on the side, as the knock does | Its own groove's edge stopped it: once it had filed it could not be moved |
| Sliding it past the corner at the floor | It fell in behind the corner and was held there |

## Open

- Both edges have teeth; there is no safe edge.
- Pushed into a corner it files only the face it lies on.

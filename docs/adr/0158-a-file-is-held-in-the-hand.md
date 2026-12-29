# ADR-0158: A file is held in the hand, not laid by the wood

- **Status:** Built, 2026-12-29; not played by the user yet. Replaces points 2, 3, 4 and 5 of [ADR-0155](0155-a-file-lies-flat.md) and its two addenda.
- **Context:** the user, 2026-12-29: "the file orients and seems to be defined in its position by the workpiece itself ... that means i becomes difficult to remove things like spikes. the file should be independent of the piece (and the controls should not be relative to the piece)". ADR-0155 felt the wood under both sides of the file and laid it flat on that: over a spike it lay on the spike's slope, and the mouse took it up and down whatever face that was.

## Prior work

| Found | For us |
|---|---|
| A thing held in the hand is kept out of solids by a stand-in that follows the hand, stops at surfaces and slides along them; the way from the stand-in to the hand is the push. Pushing out by how deep one is in goes through thin things (Zilles and Salisbury 1995, the "god-object"; Ruspini 1997, the "virtual proxy"; from the summary of a search, the papers were not opened: [Zilles 1995](https://cs277.stanford.edu/resources/papers/Zilles1995.pdf), [Ruspini 1997](https://cs277.stanford.edu/resources/papers/Ruspini1997.pdf)) | The same, with a bar in place of a point, met exactly on its way |
| Filing, the angle is held by the hands; rocking gives an angled cut, and the other hand guides the file at each stroke (the same: [filing techniques](https://www.wonkeedonkeetools.co.uk/files/what-are-the-different-filing-techniques), [Bob Vila](https://www.bobvila.com/articles/2100-filing-techniques/)) | The angle is the player's, and stays as it is through a stroke |

Not found: how near to an angle a hand holds a file.

## Decision

1. **It is where the hand has it, at the angle the hand has it** (`work_held.rs`). The mouse moves it right, left, up and down as it is seen. The wheel rolls it about its own length, two degrees a notch, and R a quarter over. No wood turns it, and it is held at the same angle at the next place.
2. **It runs level, across the piece.** That way is the body's, which stands square to its work, not the file's to choose yet.
3. **What it meets stops it, and it slides along that** (`solid/bar.rs`). Seen along the file every cell of wood its length passes is a convex outline, and the file a rectangle; where they meet is worked out, not sampled, so the thinnest spike stops it. Rolled where there is no room it gives way up to 4 mm a frame, or is not rolled.
4. **It is pressed with the side it was last pushed against something with**, broad side or edge. So to take a spike off, push the file's edge against its foot and stroke; to take its tip off, set the file on top. The button held, it goes to and fro as before (ADR-0155, 7).
5. **What it was on gone, it goes no farther than 2.2 mm** until the button is pressed anew: it would go on into what is below, as the saw did (ADR-0150). That is two bites: a stroke takes 1 mm at most, or as deep as makes a crumb of 2 mm³ (the solids know none under 1 mm³).
6. **The server takes what is under that side and no more** (`stroke_file.rs`, `solid/column.rs`): cut out of the cells exactly and paid for by its volume. What stands over 2 mm higher beside it is a wall, and the cut ends there; wood more than 3 mm farther than the file was told is not touched.
7. **Shown:** both edges of the pressed side on the wood before it, 8 mm down the piece's near face, and the line across there. The slant of that line is the file's, to be held against the pencil line.
8. **It is felt 0.3 mm narrower than it cuts**, each side: a cut leaves a thinner strip be (`subtract.rs`), which would hold it up for ever.

## A tooth came off a filed blank

Filing a spike, a tooth of 112 g fell off the blank whole. Each nick of half a millimetre into its foot parts it all along at the floor (`slab` keeps what is under a cut), so it stood on a stack of thin layers. After a cut small cells are made one with a neighbour where the two are convex to 10 µm; but faces hold together only to 1 µm. A crumb left 9 µm over the new floor raised the whole foot by that, and what stood on the foot let go. Two cells are now made one only if all that hung on either still hangs on it (`shapes.rs`, `merged`), after every cut of every tool, and as cells are coalesced or pared. (The slit the user saw across a cog's tooth was the file's own width, ADR-0155; whether this had a part in it is not known.)

## Measured

| | |
|---|---|
| A spike 3 mm wide and 12 mm high, filed off at its foot from the side | 0.7 m of strokes; 0.4 mm of it left, as high as the file was held; floor and teeth moved by under 0.1 mm; worst tick 3.9 ms with all file tests |
| Two gaps of 10 mm, 200 strokes on each floor with the 15 mm side | walls 10.00 mm apart as before |
| 4000 bars thrown at 4000 outlines | none in one on its way, each stopped where it touches |

| Laid at 360 places of a gapped blank, from three places to stand | at the angle it was held each time, out of the wood, seen from before and above |
| Pushed about and rolled 600 times in the gap | never more than a thousandth of a millimetre in the wood |
| Sloppy strokes, 25% aslant | moved aside by under 0.01 mm |
| Rolled all round, sixteen angles, three heights, a whole stroke | no joint of the arm past a person's; the hand 1.9 mm off its handle at most |

Tests: `a_file_is_where_the_hand_has_it_whatever_the_wood_is_like`, `tick_budget_a_spike_is_filed_off_from_the_side`, `a_bar_stops_where_it_touches`, `the_thinnest_spike_is_met_and_nothing_past_the_ends`, `it_goes_as_deep_as_its_volume`, `on_its_corner_a_file_goes_down_a_bite_at_a_time`, `what_hangs_on_a_cell_hangs_on_it_merged`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Feeling the wood at five places across the file's width (ADR-0151) | They are 3 mm apart: a spike of 2 mm stood between them unseen |
| The eyes changing to the side the file is pressed away from, as before it was rebuilt; or going straight over it, or a little to that side (filmed side by side) | The view swings each time another side is pressed on, and the player's own sleeve comes before the gap. They stay to the left of it, as with a saw |
| No limit to a bite, and 1.2 mm to go free | In a notch only the file's corners lie on, and one stroke paid for 3.2 mm of that little wood: the file hung over its own cut and filed no more (3 strokes told of 16; filmed) |
| Drawing it by sixteen times what it lacks each second, whatever the frame lasts | A frame of 0.28 s threw it past the end of its stroke and out of the wood; there it sank, and its end met the wood on the way back: nothing was filed any more (filmed). It is never drawn past where the hand is, and is lifted over what is no higher than 4 mm |

## Open

- It cannot be swung aside from square to the piece, nor tipped along its length.
- No force from the mouse: pressed is pressed, 40 N.
- Both edges have teeth; there is no safe edge.

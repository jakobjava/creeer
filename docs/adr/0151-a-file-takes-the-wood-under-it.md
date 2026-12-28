# ADR-0151: A file takes the wood that is under it

- **Status:** Built, 2026-12-26. Not yet played by the user.
- **Amended by:** ADR-0155: the teeth are on its broad side, which lies flat on the face aimed at.
- **Context:** the user, 2026-12-26, on a gap sawn after ADR-0150, with a picture of a thin spike left standing at its bottom: "feels pretty good, i want to continue for now. we also need some way of knocking little pieces like here (or a file)". Two saw cuts leant to each other cross a little before both are done, and what is between them stays as a spike or a loose wedge. The file comes first: it also cleans floors and sides. Knocking off comes next.

## Prior work

| Found | For us |
|---|---|
| Wooden clock wheels: the teeth are sawn, the saw blade's side serves as a file for the gap's base, then files ([Walters](https://woodgears.ca/reader/walters/gear_cutting.html)) | The very job: saw, then file the floor |
| Planemakers' floats: flat steel bars with coarse single-cut teeth, for the insides of mortises and beds. 8 teeth an inch, 1 inch wide by 3 3/8 ([Popular Woodworking](https://www.popularwoodworking.com/tools/tool-test-lie-nielsen-floats/), [Lee Valley](https://www.leevalley.com/en-us/tools/files-and-rasps/floats)); home-made with about 3/16 inch ([CRAFTS of New Jersey](https://craftsofnj.org/the-planemaker-float), [Fine Woodworking](https://finewoodworking.com/?p=77543)) | 200 x 15 x 5 mm of steel, teeth 3.2 mm apart (8 an inch), on the thin side, to go into a gap |

Not found: how much wood a rasp or a float takes per stroke, measured. Ours follows from the saw's law.

## Decision

1. **A file is a saw whose teeth stand wider than they are apart** (`ContactProfile::files`): no new kind of tool. It is a row in `data/tools.ron` with `teeth: (5 mm wide, 3.2 mm apart, 20 cm)`, its handle in line with it. The work it takes is the saw's: the same force, the energy of cutting that wood, over all the wood that is under it (`stroke.rs`).
2. **Two differences follow from its width.** No kerf guides it, so it goes where the hand goes, sideways too. And its wood is felt over its width, not only under its middle: over a cleft or a seam it files both sides.
3. **It goes to the floor of the gap it is aimed into** (`work_standing.rs::over`), across the piece, also when a gap's slanting side is what is aimed at. Both its edges are drawn as dashed lines on the wood. Which way it goes is the player's; nothing snaps to a drawn line.
4. **A cut takes nothing beside or under itself** (`solid/subtract.rs`, `solid/settle.rs`). Three faults of the solids, found with the file, that the saw had too:
   - A cut whose side came within a film (0.1 mm) of an older one split that film off, and it went as dust, though a whole tooth stood on it. No such film is made now, and one on which wood hangs is kept.
   - A thin leftover was put before the walls if it was *small*; now only if it is *fuzz*, thin and small. On a wedge's edge the floor of the cut parted a 0.4 mm layer off the whole wedge, and that went as fuzz: **31 times** the wood under the file.
   - The file reaches over a seam to wood that its middle does not touch.
5. **The knife is felt for by the middle of the places on its way** (`pare.rs`; amends ADR-0150). It took the first of those with the most wood under them. With its tip a hair up on the ledge where the last push had ended, a whole part of a push went over the wood in the air and took nothing: 0.070 g for 0.100, in some positions of the bench and not in others.
6. **A vice stays on its bench with nobody near** (`regions.rs::park`). Regions nobody is in are parked, and what holds a thing in a vice was not known there: it fell off its bench for good. Seen in one film of six, when joining was slow; walking away far enough did it too.
7. **The eyes stay on one side of a tool with nothing over it** (`work_standing.rs::clears`). They go round to the right to see past a bow saw's frame. With a file that did nothing but cramp the shoulder: the hand was 5 mm off the handle, now 1.5.

## Measured

| | |
|---|---|
| A spike 15 mm high on a gap's floor | gone after 10.3 m of strokes, 1.37 g, the floor flat within about 1 mm; the neighbouring teeth moved less than 1 um |
| A cut 0.8 or 1.4 mm over a small piece's edge, 2.2 or 5 mm wide | takes 1.00 of what is under it (was 31) |
| 40 pushes of the knife anywhere on a tooth's side | 4.20 g (was 3.17 with one more thing on the bench, 3.70 without) |
| Worst tick, alone: file, tooth side, paring, sawing, vice, an end cut off | 1.80 / 1.64 / 1.76 / 1.21 / 1.06 / 4.5 to 5.0 ms (the last after ADR-0152) |
| The arm, 27 places of a stroke, level and leant 20 degrees either way | no joint past a person's; the hand at most 1.5 mm off |

Tests: `file_tests.rs`, `a_file_parts_nothing_beside_or_under_what_it_files`, `a_cut_at_the_edge_leaves_the_layer_beside_it`, `a_vice_stays_on_its_bench_with_nobody_near`, `aimed_at_a_gaps_side_a_file_is_laid_across_it_on_its_floor`, `filing_no_joint_of_an_arm_goes_past_a_persons`. Seen in films from a player's commands only: two cuts, the wedge lifted out, the file taken, the gap's floor filed (1.3 and 1.5 g).

## Measured and rejected

| Tried | Result |
|---|---|
| The floor of a wide cut before its walls | the tooth still came off on its film |
| The file's place on the scene's bench moved until the knife's test passed | it only hid the knife's fault (5): with the file 16 cm farther off the same push took 0.085 g. Mended in the knife's law instead |

## Not good yet

- What a file is laid on is chosen by where it is aimed; pressed against a tooth's side it does not lean on that side.
- Its teeth cut both ways and are not drawn as teeth.
- If the piece sits low in the vice, a steep first cut meets the bench before it is deep enough, and the two cuts do not cross. The game says "something is in the way of the blade beside the piece"; the piece has to be set higher.
- Nothing is knocked off with a blow yet: next.

## Added 2026-12-28: laid across the piece wherever it is aimed

Played three times over, the file was once laid flat on the piece's face, the player's own arm before their eyes, and filed nothing. How thick a standing piece is was felt in one place each way (`work_standing.rs`): at its lowest, where a piece on its corner is thin the wrong way; from 10 cm beside it, which is within the wood; and just under its edge, where a cut may be open right through. Now it is felt from outside, at five heights, and below an open cut. 2,700 aims at six really sawn gaps: 0 wrong, for up to 51 of 450 before. `aimed_anywhere_at_what_stands_in_the_vice_a_file_is_laid_across_it` keeps 360 of them (6 wrong before).

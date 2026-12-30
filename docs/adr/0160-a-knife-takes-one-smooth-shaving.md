# ADR-0160: A knife takes one smooth shaving

- **Status:** Built, 2026-12-30; the user: "feels pretty good (we are really getting there!!!) but the knife kinda slipped and made a big big cut", mended the same day (below). For a knife whose edge lies across a piece that stands. Pushed over the middle of a broad face it is still as in [ADR-0130](0130-an-edge-pushed-takes-a-shaving.md) and [ADR-0137](0137-the-edge-rides-on-the-wood-as-it-is.md).
- **Context:** the user, 2026-12-29: "how the knife works is absolutely horrible. it seems to get stuck all the time (it jumps around with a smooth mouse input). the way it removes wood creates weird jaggered pattern (not smooth)". Asked, they chose: one smooth shaving, the wheel setting the depth.
- **Builds on:** [ADR-0158](0158-a-file-is-held-in-the-hand.md), and the force an edge needs ([ADR-0130](0130-an-edge-pushed-takes-a-shaving.md), `work/shave.rs`).

## Prior work

| Found | For us |
|---|---|
| Whittling: the push cut takes long thin shavings, the depth is the angle the blade is held at ([a guide](https://www.artofmanliness.com/skills/craftsmanship/a-beginners-guide-to-whittling/)) | The wheel tilts the blade: nine thicknesses from 0.1 to 2 mm |
| A plane's sole rides on the high places, so it takes them first and leaves a flat | The edge goes a set depth under a smooth line that rests on what stands highest |
| A stand-in for the hand stops at surfaces and slides on (ADR-0158) | The same while nothing is cut |

## Decision

1. **The edge is where the hand has it** (`work_carving.rs`), stopped only by wood. Near the wood it lies along that, facing the way the hand goes; its back is raised for the thickness the wheel has set, or as much more as there is room for.
2. **The button held and pushed on, it bites, and the whole shaving is laid out then** (`solid/glide.rs`): the way the hand pushes, dives in no steeper than it is held, runs a set depth under the smooth line, ends at a wall or the end of the wood, and comes up where the hand stops. The hand only says how far along it the edge is. So a smooth mouse is a smooth blade: nothing on the way can stop it.
3. **The server lays out the same shaving from the same wood** (`world/peel.rs`) and cuts the piece as it was when the shaving began, anew each time the edge has gone on. What it leaves is one face, however often it is told. It takes no thicker one than 150 N push through that wood across that width.
4. **What it leaves is exact.** The floor is not mended by the crumb rules of other cuts: films on it are held all over and stay (`settle_shaving`). Whether a cell stands over a part of the way is asked of its shape, not its volume, so that a film is cut as well; what hangs on by an edge alone falls.
5. **What it takes lies under the bench as shavings**, to the gram: told of less than before, the server takes the difference off the heap again.
6. **Shown:** where it would bite, and on the near face the way it would go and how deep.

## The knife that slipped (2026-12-30)

The user's picture: beside a sawn gap a thin slit into the solid wood, with a small box at its end. Tried in wood with teeth and saw cuts, from anywhere, any way, four faults:

| Fault | Of so many shavings | Now |
|---|---|---|
| **It began off the hand.** Pushed aslant at a tooth's side, that was taken for a ramp up to the tooth's top; the smooth line rested on the top, and the edge began up to 9 mm away in the middle of the tooth: a slit | 286 of 4928 left a slit | What rises more steeply than 45 degrees is a wall, and a shaving that would begin more than 1 mm over the hand is laid out shorter, or not at all |
| **It took what stood over against it.** All wood up to 6 mm over the way went, the next tooth's in a narrow gap too | 283 of 2410 went over 1 mm too deep | Each part of the way takes only as high as the wood was found to stand there (`Shaving::stands`) |
| **It went on down the side** where the wood fell off before it, away from the hand and into the next tooth | 54 of 4475 | Wood that falls off more steeply than 45 degrees is not its way on |
| **Films gone from between two parts** left gaps of 0.01 mm: what lay over them fell with the next shaving, a pit up to 4.5 mm deep | 3 of 16 runs of 300 | A film others lie on stays, however small (`lies_between`) |

Now 0 of 4389 go deeper than they are held to, and the longest slit is 0.1 mm. Played with a player's own commands, 110 fast sloppy strokes in and about a gap sawn by hand: before, 5.9 mm deep with the second stroke; now no shaving over 0.95 mm. Tests: `among_teeth_it_goes_no_deeper_than_it_is_held_to`, `a_knife_that_slips_at_a_gap_takes_no_more_than_a_shaving`.

## The knife that stayed (2026-12-30)

The played test of the slip (`work_slip_tests.rs`), run eleven at once, found a knife that stayed at one spot for up to 70 strokes, however it was pushed.

- Sawn right, the wedge of a gap lies loose in it. A shaving off the blank went on through that piece, and the edge was in the middle of it at its end. **A shaving ends where its edge meets another piece** (`Held::stops`).
- An edge in the wood was lifted out one way only, toward the open side of what it last lay along, and no farther than 5 mm. **Now it comes out the shortest of 24 ways** if that one is not near. In a corner it still lies still when pushed into that; pushed the right one of eight ways it comes out (tested).
- Shavings of 0 to 0.5 mm before a wall were begun one after the other: shorter than 1 mm none is.
- Begun anew at once, the rest of the last shaving, up to 4.5 mm, was never cut. The server cuts it first.
- The nearest surface was asked at one spot of each edge, a fiftieth of its length in from its end, whether other wood lies on it: 6 mm off on a blank. Faces open to the hand were passed over, and the test's own ruler told 4.65 mm for a shaving 1 mm thick. Now the open stretch of each edge is asked (`Profile::open`).
- The way was told with more corners than it needs. From each as far on as one line does, within the same 0.06 mm: over 16 rows of 300 shavings 71 parts at the most for 88, 50 for 62 in the mean, and the worst tick of forty shavings 3.85 ms for 4.69.

66 played runs of it under full load since: none stays, none deeper than 1.2 mm.

## Measured

| | |
|---|---|
| Down the end of a blank, 450 frames of a smooth mouse, button up and held | no jump; nothing of the hand's way lost but where it is pushed into the wood |
| A tooth's side shaved five times | gone back evenly, no steps |
| 300 shavings from anywhere, any way, in one piece | one piece, few cells, no slit under the edge's way |
| The wheel from thinnest to thickest | thicker by more than three times |

Tests: `a_knife_goes_as_the_hand_goes`, `the_wheel_says_how_thick_a_knifes_shaving_is`, `a_shaving_leaves_no_steps`, `it_flattens_what_is_rough`, `shaved_all_over_it_stays_one_piece_of_few_cells`, `a_tooths_side_shaved_down_is_smooth`, `it_takes_no_more_than_the_hand_parts`, `tick_budget_a_tooths_side_shaved_anyhow`, `shaved_along_a_square_billets_corners_go_toward_round`.

## Measured and rejected

| Tried | Why not |
|---|---|
| The edge riding on the wood near it, stroke by stroke | It followed the steps it had left: they grew |
| Cutting columns straight down to the edge's way | A slit down beside it wherever the way was steep |
| What is thinner than 0.1 mm made dust, as after other cuts | The floor lost its films in patches: steps of 0.1 mm |
| One bend of 80 mm radius for the line it rests on | It bridged a hollow, and the knife cut air there |
| Asking by volume whether wood stands over a part of the way | A film with less than 1 mm3 over each part was there for none: it stood 0.3 mm over the floor as a step |
| Films that stand out over the floor falling by a rule of their own | It took those that lay on the floor too, or missed the ones that did not |
| A shaving begun just where the edge is set down, at an end too | Set down 0.1 mm in from the end it left that skin standing, 7 mm high in the end. Within 1.5 mm of an end it comes in from there now |
| Every crumb beside the way kept, down to 0.01 mm3 | Twice to fourteen times the cells; now only those thicker than 0.05 mm |
| Calling every two cells joined that touch at all | Flakes touched along an edge, with no area: moving the piece to its new middle let go of them, and it was in two |
| A dragged wedge for hewing a square billet's corners off (before the shaving) | It scores a groove along its way, as it should, and grooves 10 mm apart leave the ridges between them. The old test for it passed only because one stroke broke 239 g of the 840 off, by the fault mended in ADR-0158. (Switched off by the user's decision, 2026-12-30; `corner_shaving_tests.rs` asks the same of the shaving.) Biting where the ray meets the wood: 194 g gone, in three pieces. Opening no farther back than the way in is free: no change. Strokes set closer: it passes only as the billet falls to pieces, 0.6 kg gone |
| Taking a knife as stuck when four pushes leave it where it is (the test) | In a corner it rightly stays while it is pushed into that |
| Beginning at the floor and asking there whether there is wood | Beside an end there was none, and it did not bite |

| Ending the way after 3 mm of air, not 6 | The wood stayed in more and smaller parts, 98 for 70 |
| Joining all parts anew after each shaving | The same count, and longer |
| Asking that what hangs on two parts hangs on them as one by half as much at least | No change: the gaps came from films, not from joining |

## Open

- Over the middle of a broad face, or a board that lies flat, it is pushed as before (measured on the flat blank: no jumps, 13 frames of 360 behind the hand).
- It makes no sound yet.
- It does not follow the grain: no splitting ahead of the edge, no tear-out.

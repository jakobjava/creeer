# ADR-0159: A saw is held in the hand, and positions are told finer

- **Status:** Built, 2026-12-30; not played by the user yet. Replaces what [ADR-0149](0149-a-piece-stands-in-a-vice-and-is-sawn.md) and [ADR-0150](0150-a-cut-takes-what-it-went-over-and-is-seen.md) say of how a saw lies on a piece that stands. A saw on a board that lies flat is as before.
- **Context:** the user, 2026-12-29: "tools like the saw morph trough the piece or where the tools dont seem to understand the piece. then you have to 'reset' by stepping away and then start again". The saw was laid by the wood under it: moved sideways over an edge it went through the wood, and past an end it had nothing to lie on.
- **Builds on:** [ADR-0158](0158-a-file-is-held-in-the-hand.md) (the file held in the hand; `solid/bar.rs`).

## Prior work

The same as ADR-0158's: a stand-in that follows the hand, stops at surfaces and slides along them ([Zilles 1995](https://cs277.stanford.edu/resources/papers/Zilles1995.pdf)). Not found: how a game holds a saw in its kerf by the kerf's own walls.

## Decision

1. **A saw at a piece that stands is where the mouse has it, stopped by the wood** (`work_sawing.rs`), as a file is. The wheel leans it, a degree a notch, up to 60.
2. **Only its teeth cut, and it is pressed only down.** Its back and sides are stopped like any thing.
3. **Its kerf holds it by the walls.** With wall within 1 mm of both sides it goes nowhere but down and along. Pulled aside by 4 mm of the hand's way, or up by 15 mm, it is lifted out over them; less is forgotten in half a second. Set down within 1.5 mm of a kerf the teeth find it again.
4. **A cut begun on a slope is begun at its upper lip** (`stroke_under.rs`, `lip`). Leant 57 degrees, one side of the blade meets the wood up to 1.7 mm higher than its middle; that lip was left standing, and held the saw up out of its own cut.
5. **Positions are told to 1/16384 m** (`quant.rs`), not 1/1024. A kerf is 2 mm wide, the blade 1.6 mm: told to a millimetre, the piece as the player had it stood up to half a millimetre beside where the server had it, and a leant blade met the wall of its own kerf. The three of a vector are now written all as wide as the widest needs, that width first: a snapshot costs what it did, and one that stays costs one byte, not three. Protocol 82.

### Where the blade is, and a loose piece (2026-12-30)

The user: "sometimes the saw does not cut where the blade visually is", and "it is currently not really possible to continue sawing after a piece was cut off".

6. **It cuts where it is seen to be.** The server let a blade set down within 3 mm of its last line, and leant up to 20 degrees from it, go on in the old cut (`stroke.rs`, `Seat::goes_on`). Drawn on without a pause (a fifth of a second) the walls still guide a hand that shakes, up to 3 mm and 3.4 degrees; after a pause it goes on in the old cut only with the play a blade has there: 0.5 mm, half a degree. Pressed on, the teeth find a kerf 0.4 mm off at most; moved down with the button up still 1.5 mm, for that is seen before anything is cut.
7. **What it has sawn off does not hold it** (`work_sawing.rs`, `without_loose`). The wedge between two cuts settles on the blade; the blade was then "in the wood" both where it was and wherever it was drawn, so no stroke was drawn till the saw was set down anew. The last four pieces that came off it are passed by where they lie on the blade, and as it is lifted out. The blade does not push them aside: they are seen in it till they are taken or knocked away.

## Measured

| | |
|---|---|
| Moved at random over the edge, down the faces and through a gap, leant any way: 4000 frames, 10.6 m | never in the wood |
| A cut leant 57 degrees, 16 strokes | 121 mm deep, 6 mm by the least of them; it stuck half way through before |
| Sizes of a vector from nought to 10^14 steps | read back the same |
| Set down 2.8 mm beside an old cut, eight strokes | the old cut 49 mm deeper before, now 0; its own 40 mm deep |
| Eight strokes on in the same cut after a wedge fell, five wedges | 0 to 0.04 g before, now 0.78 to 0.86 g |

Tests: `a_saw_set_down_beside_its_old_cut_cuts_where_it_is` (and leant), `a_saw_goes_on_after_an_even_wedge_has_come_off` (slanted, wide), `a_saw_in_the_hand_never_goes_through_the_wood`, `a_saw_leant_over_cuts_on_to_the_end`, `a_gap_is_sawn_out_of_what_is_clamped_by_hand`, `a_vector_of_any_size_reads_back`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Positions as before, and the server putting each stroke from the pose the client drew to its own | The pose told is the rounded one: it knew no better, and a leant saw still met its kerf's wall |
| 0.5 mm of play while it is drawn too | A hand that shakes by a millimetre began a new cut at each stroke, and cut nothing (`the_kerf_guides_the_blade_and_another_line_starts_another`) |
| Three varints for the finer positions | A byte more for each body that moved a centimetre |

## Open

- It runs level and square across the piece; it is not swung aside, nor tipped along its length.
- On a board that lies flat a saw is still laid by the wood ([ADR-0129](0129-the-mouse-moves-the-tool.md)).

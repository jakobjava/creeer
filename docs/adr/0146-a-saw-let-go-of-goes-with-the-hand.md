# ADR-0146: A saw let go of goes with the hand

- **Status:** Built 2026-12-25; **played and approved by the user 2026-12-26** ("feels right"). Amends ADR-0129 (its line "gone while cutting", its kerf that "guides the blade").
- **Context:** the user, 2026-12-25: "after you saw once the red dashed line disappears and the hand gets weirdly stuck". Two causes, both seen in the real game:
  1. **Sawn through**, a board is two new solids. The line was that of the old one, which was no more: it never came back, wherever the saw was held.
  2. **Sawn in part**, the kerf held the blade with the button up too: along the kerf the mouse did nothing, across it nothing for 12 mm, and then those 12 mm were lost. No line was drawn. The hand stayed at the far end of its stroke, over the board.

## Prior work

None looked up: a fault in what ADR-0129 decided, not a new design. The wood of a kerf does hold a real blade; what was wrong is that lifting it out was neither shown nor followed.

## Decision (`client/work_kerf.rs`)

1. **With the button up the blade rests on the highest wood under it**, whatever solid that is now; the line is on that solid, and on others as high (3 mm).
2. **A kerf holds the blade for 4 mm of the hand**, then the blade is where the hand is, those 4 mm included. A kerf is where the same wood stands higher 3 mm to both sides: not a gap between two pieces, nor the bench beside a board.
3. **Brought back to within 2.5 mm, turned less than 1 degree, it goes into its kerf again**, to go on with that cut.
4. **The line shows over the kerf too** while the button is up. Drawn, there is none, as before.
5. **Let go outside a kerf, the hand comes back** to the middle of its stroke (0.7 m/s) and is off the board.

The stroke itself, its speeds and its cutting are untouched.

## Measured

| | Before | Now |
|---|---|---|
| Line after a cut in part; after one right through (dashes' strokes, 60 before the cut) | 0; 0 | 50; 70 |
| Blade off the hand, 11 and 22 mm aside, back into the kerf, 22 mm to the other side | up to 12 mm | 0.0 mm |

Tests: `a_saw_let_go_of_goes_with_the_hand_and_shows_its_line`, `what_is_left_of_a_board_sawn_through_is_sawn_again` (`work_stance_tests.rs`), both seen failing before.

## Left open

Only the kerf last left takes the blade in from beside; another one does when the blade comes to lie right over it.

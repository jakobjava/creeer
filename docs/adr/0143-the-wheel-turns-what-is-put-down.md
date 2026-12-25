# ADR-0143: The wheel turns what is put down

- **Status:** Built, 2026-12-25. Played by the user the same day and found unusable: "i cant seem to rotate it at all (it says i have to move)". Decision 2 (it stops where the arm does) is replaced by [ADR-0144](0144-a-tool-turns-all-the-way-round.md); the rest stands.
- **Context:** the user, 2026-12-24, on putting things down: they want to choose "how to put something down (in which orientation)". ADR-0139 left it open: a thing was laid as the arm has it easiest.

## Prior work

- People take a handle so that they end comfortably, even if they begin awkwardly ([end-state comfort](https://weisslab.la.psu.edu/files/2021/08/cognition_action_and_object_manipulation.pdf), Rosenbaum 1990), and keep the arm in the middle of its range as they turn a thing. So the grip and the trunk are chosen for how it is to lie, not for how it hangs.
- Games turn a held thing by the wheel, in fixed steps or smoothly; set at once, it swings round the hold and [throws the physics off](https://forums.unrealengine.com/t/rotating-grabbed-object-relative-to-player/432738). Coarse steps alone are [felt as imprecise](https://itch.io/post/4413959). Here: 15° a notch, 3° with Ctrl, and the hand turns it there at a hand's speed.

## Decision

1. **G held, it hangs 3 cm over its place, and the wheel turns it there.** Let go, it is set down as it hangs. Tapped, G does what it did.
2. **An arm turns it, or it does not turn.** For each notch the roll of the handle in the fingers and the turn of the trunk (up to 34°) are sought that leave every joint within a person's range. Where there is none it stops, and the prompt says so: "your arm turns it no farther: walk round". A short thing is swung over to the next way round an arm has it; a long one is not (a saw passed before the eyes).
3. **What has no handle turns all the way round** in the hands.
4. **It is aimed from where the eyes were as G was pressed.** The head goes out over the thing; the view is tipped to stay on the place and never turned.
5. **It follows the crosshair as a hand carries it:** back towards the eyes from what it is over, across, and down.
6. **A board goes to its place as a tool does,** lifted clear first, if any of it hangs lower than its place.
7. **A gap a thing does not fit into is no wall.** It is laid over the gap. At the rim of a surface it lies level.
8. **After a hitch the hand goes on from where it was.** It does not catch up in one leap.
9. **The heavy end of a thing is no side to lie on.** A knife was stood on its butt.

## Measured

| | Before | Now |
|---|---|---|
| Turned in the hand before the body, a handle | not at all | 75 to 120° in one go, and up to 60° more pointing the other way |
| A board, by the wheel | not at all | all the way round |
| Lies as it was held turned | | within 0.5° |
| Board laid beside where it was aimed, the crosshair on a gap in the bench | 28 to 38 cm | under 6 cm |
| A board put down over the bench's hook, played by script | 2 of 2 laid wrong: 30 cm aside, and on the ground | 12 of 12 within 3 cm, nothing broken |
| View's sway as a turned thing is let go | about 6° | none seen |

Tests, each seen to fail without its part: `what_is_put_down_lies_as_the_wheel_turned_it`, `a_board_put_down_lies_as_the_wheel_turned_it` (both through the whole client and server), `an_arm_turns_what_it_puts_down_a_good_way_round`, `a_head_leant_over_what_is_put_down_keeps_the_view_on_its_place`, `a_head_gone_low_before_the_view_follows_moves_no_aim`, `a_thing_heavy_at_one_end_is_not_stood_on_it`, and what was added for `Laying::hovers`.

## Measured and rejected

| Tried | Result |
|---|---|
| Aimed from the eyes as they lean | the crosshair ran away before the thing, which left the hand and went off the far side |
| Aimed from the eyes a quarter of a second after G | a board's bearer had bent low by then: aimed through a gap to the ground, the board took the bench hook off |
| Following the crosshair in a straight line | a knife came up from under the bench's edge through its top (0.88 m within it in the test) and levered two boards apart |
| The next way round sought through the whole circle | the wheel jumped back to where it began |
| The view turned to stay on the place as the trunk turned | it swung left and right with every notch |
| The most level of four measured normals at a rim | rays that meet two surfaces tell of a slope that is not there: a board stood 27 cm aside |
| The elbow chosen first by whether a joint is past its range | no difference: weighing it with the grip and trunk is enough |

## Left open

- **Taking a board up** pulled it straight to the hip: in one play of about fifty its end broke the bench hook on the way. Mended (ADR-0144).
- A blade turned against something light pushes it: the knife moved the board 7 cm once.
- A step of a few centimetres is still a wall: aimed at its side, a thing is laid at its foot.
- A hand could take a handle from its other end, which would add the ways round now missing.

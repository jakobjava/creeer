# ADR-0144: A tool turns all the way round, on the ground too, and the view holds still

- **Status:** Built, 2026-12-25. Not yet played by the user.
- **Context:** the user on ADR-0143, 2026-12-25, with a recording: "the system is still troubled, i cant seem to rotate it at all (it says i have to move)"; "if i pick the saw of the ground it floats into my hand"; "the camera moves (and the head and eyes) even without any input from me"; "if i press g (not onto a table) the saw just drop to me feet randomly". All four were so. ADR-0143 had been filmed on the bench only, with a hand that never let go of the handle.

## Prior work

- People turn a thing farther than a wrist goes by setting it down and taking it by another place ([Rosenbaum 1990](https://weisslab.la.psu.edu/files/2021/08/cognition_action_and_object_manipulation.pdf) on grips chosen for how the hand ends; robots do the same and call it regrasping). They do not walk round it.
- What was lent from ADR-0128, 0139 and 0140: every pose within a person's joint range, one movement led by the hand, the view staying on the place.

## Decision

1. **A tool turns all the way round, everywhere it can be laid.** The hand turns it as far as a wrist goes. Then it rests, the hand opens, goes to another bar of it or to the other side of the same one, closes, and turns on. No message tells the player to walk. (`placing_grasps.rs`, `animate/regrip.rs`; other players are told the grip, `Laid::grip`, protocol 73.)
2. **They go down for what is low.** For what lies on the ground the knees bend and the hips go down; the hand gets there. Too far, or under their knees, they step first (`stepping_up.rs`).
3. **Small tools on the ground are taken by the hand too.** They are scenery until taken (ADR-0030) and had been left out of ADR-0140.
4. **G lays a tool down wherever it is pressed.** Aimed too far off, it is laid on the ground before the feet, or they step up to the place; never dropped.
5. **Nothing but the wheel moved, the view holds still.** The head goes with the body only when the player looks or walks.
6. **What has no handle is lifted, brought over, and only then let down** (`lifting.rs`), and turned it lies as it hung.
7. **The saw is laid across a long piece** unless the player looks nearly along it (15°), and from farther off than 0.6 m they walk to it first, eyes on the line, then lean in and saw. Clicked from the bench's other end it had been laid along the board, where it rubs and never cuts; and they stopped half-way, the saw going without a hand. The feel of the stroke is untouched.

## Found and mended on the way

- **Feet that never stopped stepping.** The player could stand "stopping" for good with the hips 45° off, or step again and again with the wrong foot. This is the old "the feet and the legs also keep moving" (2026-12-21).
- A tool hung at the hip until the server had read what was asked: up to 12 cm away from the hand.
- What is steered was led ahead in full from its first tick: a board leapt 9 to 17 cm in one frame.
- A crosshair on a gap between bench boards means the bench, not the ground under it: a board went 36 cm aside.

## Measured

| | ADR-0143 | Now |
|---|---|---|
| Ways round of 24 a saw can be laid before the player | 3 to 8 | 24, bench and ground |
| The view while only the wheel turns | sways with the head | still (under 1 mm and 0.001 rad) |
| Saw from the ground | floats to the hand | the hand goes to it; under 9 mm from the hand, 84 of 84 runs |
| Board picked up, the bench hook left whole | 30 of 32 | 64 of 64 |
| Leap of a board as it is picked up, one frame | 9 to 17 cm | 4 cm at most |
| Board sawn, clicked from the bench's other end | never cuts | cut through |

Tests, seen to fail without their part: the round tests in `laying_round_tests.rs` and `laying_ground_tests.rs`, `the_view_holds_still_while_only_the_wheel_turns`, two in `stop.rs`, and what was added to `sawing_what_is_looked_at_along_the_bench_leaves_the_bench_standing`.

## Measured and rejected

| Tried | Result |
|---|---|
| The handle only, better chosen | 3 to 8 ways of 24 |
| The handle, its other side, and the body turning | 14 to 17 of 24 |
| On the ground: hips 0.42 to 0.5 m down with the body forward, as kneeling | 0 to 14 of 24 |
| Stopping with a message | what the user rejected |
| A board lifted first but sinking as it crosses | broke the hook in 15 to 29 of 32 |
| The hold told only once asked | the saw moved without the hand 1 time in 30 |

Also tried and dropped as no better, without a number kept: raising only the place a board is carried at; always the grip that turns farthest; the trunk turned at the end of reach on the bench; an easy arm beside the thing before a strained one on it; steps by how far the hand is short, for low things.

## Left open

- The sleeve is torn open at the shoulder, an orange patch, where the arm goes far across. Looks, for later.
- Knees and shins cover part of what lies close before the feet.
- Lying tools are still labelled "tool".
- A blade turned against something light pushes it; a step of a few centimetres is a wall (ADR-0143).
- A board or a stone still comes to the hands without a reach.

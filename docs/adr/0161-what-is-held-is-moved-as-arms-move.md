# ADR-0161: What is held is moved as arms move it

- **Status:** Built, 2026-12-30; not played by the user yet.
- **Context:** the user, 2026-12-29: "the players grabbing and handling almost feels violent. it seems to yank things", and "the hands and wrist in particular still moves in ways not possible (twisting etc.)".
- **Builds on:** [ADR-0036](0036-holding-by-hand.md), [ADR-0128](0128-the-body-holds.md) (a person's range of motion), [ADR-0139](0139-a-thing-is-laid-down-by-the-hand.md), [ADR-0140](0140-a-thing-is-taken-up-by-the-hand.md), [ADR-0142](0142-they-stand-where-there-is-room.md).

## Prior work

| Found | For us |
|---|---|
| Reaching follows a bell-shaped speed, starting and stopping gently (Flash and Hogan 1985, minimum jerk; from memory) | What is held sets off and stops with a limited force |
| Animation blending by inertialization: the pose's leap is kept as an offset that dies away (Bollo, GDC 2018; from memory) | Used in `pose.rs` already; for the arms a plain top speed was enough |
| Shoulder and elbow peak at 200 to 450 degrees a second in quick reaching, wrist and forearm at about twice that | No joint of an arm goes faster than 690 |

## Decision

1. **Where a thing is to be may leap; the thing does not** (`gentle.rs`). It sets off with no more than 45 N beside its weight, 3.5 kg of arm going along, goes no faster than 1.3 m/s and 4 rad/s, and slows down before it is there. What already goes on steadily is followed without lag.
   - **One planner only.** What is put down, or drawn in from where it lay, was led there by an older one at a steady speed that ended at once; followed, it went on past it. Those now only tell the place, and this says how it gets there.
   - **How high it is, is steered apart from how far aside**: nothing it is swung round by takes the strength that stops it going up. On its way in it is not carried round with the body.
2. **Taking, laying down and lifting are slower**: a hand goes to a handle at 2.1 m/s at most (2.6), a tool is laid at 1.6 m/s (2.2) and turned at no more than 8 rad/s.
3. **At work they stand by the hand, not by the piece** (`work_stance.rs`). With a saw the hand works 22 cm before the shoulder's line and 13 to its right, all along its stroke; with a file they stand 29 cm behind the hand and lean in over it, the eyes 27 cm over the work and 20 back from it. They stood 62 cm from the piece whatever the tool, the arm straight out.
4. **The hand settles round the handle** as the arm has it easiest, standing at work too, not only leaning in.
5. **No joint of an arm turns faster than 12 rad/s** (`animate/rushing.rs`), as the last thing done to the pose. A blow of a tool is let be.
6. **A new drawing is put where the hands are.** It was lifted clear of what it touched, which was its drawer: it came up over their head, and the arm with it.
7. **At the vice** (ADR-0149): what is aimed at it stays meant there till aimed 3 cm off it; how high a piece stands is reckoned from its own corners, not its box's; 3 cm at least stand over the jaws.

## Measured

| | before | now |
|---|---|---|
| The blank (3 kg) taken off the bench: fastest, hardest | 5.2 m/s, 89 m/s² | 2.2 m/s, 23 m/s² |
| The fastest an arm's joint turned, a whole film | 1700°/s | 690 to 790°/s |
| A lump of 1 kg put down | 8 cm past the ground's height, at 1.3 m/s into it, 3 cm up again in 3 of 5 runs | down on it; at most 1 mm up in 15 of 15 |
| Picked up, how far past where it is carried | up to 12 cm (14 in the model) | under 2 mm, 0.1 to 25 kg |
| A block of 25 kg lifted by one who looks about | up to over their head, 36 cm off its place, a hand torn off it at 4.6 m/s | stops at the height it is carried; under 2.5 m/s |
| Sawing: elbow; wrist bent; wrist to its side | all but straight; at the end of its range | 54 to 117°; 20°; 14° |
| Pieces of a sawn blank put in the vice anywhere, any way | refused or flipped now and then | the small one 28 of 28 and 13 of 13, the blank 14 of 14 |

**In the hand at both ends of its way (2026-12-30).** Handled gently a thing is behind its plan, and the arm went by the plan's clock:

| | before | now |
|---|---|---|
| A saw taken up from close by, how far out of the hand as it comes to the side | 5 to 8 cm, each time; the arm hung while the saw was 30 cm from there | at most 2.4 cm in 10 runs |
| A scribe put down, how far behind the hand is as it rises from the side | up to 3.4 cm | at most 1.2 cm in 10 runs |
| A knife from the bench to the side | 1.78 to 1.81 s | 1.64 to 1.76 s |

The plan now goes on no sooner than the thing can follow (`Taking::follows`), and the hand goes no farther from the shoulder than it hangs. A test that failed now and then "under load" (`a_tool_is_taken_up_by_the_hand_that_has_gone_to_it`) showed it.

Tests: `a_heavy_piece_is_handled_gently`, `a_tool_is_handled_gently`, `it_sets_off_and_stops_gently_and_slower_the_heavier_it_is`, `what_goes_on_steadily_is_followed_without_lag`, `a_piece_sawn_aslant_is_clamped_wherever_one_aims`, `a_drawing_comes_where_the_hands_are`, those of `rushing_tests.rs`; `swung_about_on_its_way_up_it_goes_no_higher_than_asked`, `what_is_picked_up_is_not_drawn_past_where_it_is_carried`, `g_puts_a_thing_down_where_the_crosshair_is`, `looking_about_the_hands_move_no_faster_than_a_reach`, `filing_as_they_step_up_to_it_no_joint_goes_past_a_persons`.

## Measured and rejected

| Tried | Why not |
|---|---|
| 8 and 9 rad/s for the fastest a joint turns | The hand was 5 cm behind a saw as it was laid down |
| The arm slowed down hung from the trunk as it is drawn | Leaning in to work the shoulder comes along further than that: the left hand went at 26 m/s |
| A tool turned at 5 rad/s as it is laid | A small tool took 2.4 s to take up |
| A file's handle lying 41 degrees aslant in the fist, not 35 | 4 degrees less to the file's side, and a knife's grip 7 cm off as it was taken from the ground; its wrist bent 63 degrees |
| Going along with a place that is drawn in, slowed down at its end (squared, cubed) | Still 1 to 6 cm past it at 5 kg and more |
| What was just let go drawn clear of the ground as what is held is | It was pushed off its own copy in the prediction: 37 mm up |
| Standing 14 cm behind the hand with a file, the eyes 25 cm over the work | They no longer leaned in, and the hand was 5.3 mm off the handle at the near end of a stroke |
| The trunk bent no further than 50 degrees | The hand 8 cm off a saw on the ground |
| Lifting quicker alone | In time, but the saw farther out of the hand |
| The hand brought straight to where it hangs | On the tool, but at 3.4 m/s for 2.0: a yank |
| Put down, the hand let down from where it hangs onto the handle bit by bit | Drawn right, but the thing itself was up to 6 cm lower for a third of a second |

## Open

- Filing, the wrist is held 30 degrees to its side, the end of a common range: a level tool in line with the forearm does that to people too.
- The back is bent up to 11 degrees past its range while reaching for a tool across the bench.

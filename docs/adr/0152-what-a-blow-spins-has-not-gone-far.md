# ADR-0152: What a blow spins is not taken to have gone far

- **Status:** Built, 2026-12-26.
- **Context:** the file (ADR-0151) put a fifth loose thing on the scene's bench, and a tick after a blow on that bench took up to 23 ms (budget 5), wherever it was struck, if the file lay in some places, and 5 to 6 in others. The solver needed 33 to 68 rounds there; 8 to 13 is usual.

## Prior work

- **A several-step method goes on from its past, so after a sudden change that past has to be made anew** (Hairer, Norsett and Wanner, *Solving ODEs I*; ADR-0135). **Taken**: the past made up on going back from short steps to whole ones is now bounded by the way really gone, not by the speeds alone.
- **What keeps a whole Newton solve waiting is solved apart, inside it** (nonlinear elimination: Lanzkron, Rose and Wilkes 1996; Cai and Li 2011). Tried in ADR-0135 for another cause, and no use there. **Taken** now.
- **Contacts are looked for as far ahead as a body can get within the step** (speculative contacts: Box2D, Jolt, PhysX, Rapier). They take it from the body's own speed. **Taken further**: a joint of a structure is held, and gets no farther than what holds it lets it.

## What was wrong

A blow gives the one joint it hits its whole speed in an instant: with an 80 g scribe 122 rad/s. What the joint is fastened to stops it within the same tick; it turns by about 0.1 mrad.

1. **It was said to have come from a radian away.** A blow's tick is solved in two short steps. Going back to whole steps afterwards, the solver needs to know where everything was a step ago, and worked it out from the speeds: 122 rad/s before, none now, so it had braked evenly and turned by 1.02 rad. The next tick went on from that past: contacts near that joint were taken to be closing at metres a second, and their dampers held over 100 kJ that never was. The knife lying there was thrown about in the search, up to 14 rad, until it settled where it had been.
2. **It was said to reach a metre around it.** Contacts are looked for as far as a shape may sweep in the step. By the joint's own spin its board swept more than a metre and met everything on the bench: 40 faces and 166 contacts were in the tick's equations, and 13 faces pressed.
3. **What only might touch cost nearly as much as what did.** Each such contact's friction and stiffness was worked out every round, to nothing, and put into the matrix as empty blocks, factored like the others. And what never changes in a search was summed up again each round.

## Decision

1. **An acceleration is carried on only as far as both the speeds and the way gone allow** (`structure/history.rs::as_it_went`), for moves and turns, on going to other steps and back.
2. **How far a joint may turn on through a step is no more than what holds it turns** (`world/turn.rs::HeldSpins`). The rule was there for the number of short steps (ADR-0133); looking for contacts uses it now too. A joint nothing holds turns as it does, and what a step really turned is still checked after it and the step redone if it was too much.
3. **What adds nothing is left out** (`contact/coupling.rs`, `contact/nodes.rs`, `structure/coupled.rs`): no friction stiffness without friction, no empty blocks in the matrix, and what lasts through a search is summed once.
4. **One light thing that alone still moves finds its place by itself** (`structure/alone.rs`), by its own six equations, the rest held; then all go on together, and only a round of all of them ends the step. In the worst tick after an end is sawn off, 22 rounds moved only the off-cut, 35 mm, and everything else by less than the tolerance (0.3 um) in every one of them. Such a round costs 35 to 50 us, one of all 110 to 240.
5. **Bark is found wherever a blow lands on it** (`solid/ops.rs::face_near`): by a face's middle line at the height struck, no longer by its middle point and its corners. On a pole 1.6 m long a blow between them found none, and an axe took nothing: the test that has an axe cut a pole through passed because the nail worked loose, and with the solver's change the nail held. Now the axe barks the pole and takes 4 to 15 cm3 of wood a blow, and the test passes as it was.

## Measured

Rounds in the two ticks after a blow, at 8 places of the bench, for 12 places of the file:

| The file lies | Before | Now |
|---|---|---|
| in any of 5 places clear of the saw | 8 to 16, then **30 to 68** | 8 to 14, then **5 or 6** |
| in any of 7 places where it leans on, or near, the saw | 11 to 33, then 8 to 18 | 16 to 36, then 9 to 20 |

In the second row the saw tilts, the knife lies across its edge and rocks when the bench is struck. That is a real pile, and takes real rounds; it is not better than before.

| Worst tick alone, ms | An end sawn off lands on the leg | The bench struck with a scribe |
|---|---|---|
| before, eight runs in the afternoon | 4.7 to 5.7 | 5.2 to 6.1, up to 23 with the file elsewhere |
| 1 to 3, then | 4.8 to 5.2 | 4.4 to 4.8 |
| 1 to 3, six runs in the evening, the same machine a fifth slower | 5.1 to 5.9 | 4.9 to 5.5 |
| 1 to 4, in turns with those | **4.5 to 5.0** | **4.8 to 5.2** |

Tests: `a_struck_joint_that_stopped_at_once_went_nowhere`, `an_instants_acceleration_is_not_a_whole_steps`, `tick_budget_a_bench_struck_with_things_on_it`, `a_poles_bark_is_peeled_anywhere_along_it`.

## Measured and rejected

| Tried | Result |
|---|---|
| The file moved to a place on the bench where the test passed | it hid the fault: 13 ms with it elsewhere |
| A loose body's own block without the part from its pushes turning, where that makes it not positive | still 32 to 68 rounds, and 19 to 24 where it was 13 to 17 |
| The physics compiled in one piece (`codegen-units = 1`) | 2 % faster, and every build much longer |
| A face on one joint put into the matrix in four products, not sixteen | no faster in 4 runs each; out again |
| **A blow borne by both joints beside it, by how near each is** (`0152-a-blow-borne-by-both-joints.patch`) | Right, and wanted: today one joint takes it alone, so a 2.5 kg pole struck between its joints weighs 60 g and an axe's blow has 9 J there for 82. But all of it comes in one instant, and then a scribe's tap loads the bench's joints to 0.18 of what breaks them (the test allows 0.1), and the tick took 5.4 ms. It needs the blow spread over the millisecond it lasts. The patch also holds two savings it needs: the search goes on from the draft of ADR-0135 when that is good, and a joint's holder counts only as far as it is held itself |
| The structure's own energy and its contacts' worked out beside each other on two threads | 4.4 to 4.9 for 4.8 to 5.2 in the afternoon, 5.8 to 6.5 for 5.0 to 6.1 in the evening: it hangs on how fast a sleeping thread wakes |
| All light things that still move, not one, by themselves | the struck bench 5.7 to 7.0 for 4.8 to 5.2: they touch each other |
| One thread, or two, four, eight, for all of it | one is slower (6.9 ms for 5.6), the others alike |

## Found on the way

- **The holdfast holds a blank far too weakly.** Pushed evenly, from sixteen settlings, the blank gives way at a median of 27 N upwards, 25 east and 49 against the batten (before this change 24, 22 and 33). A real one holds hundreds. The tests of it push in jerks of 5 mm and read the pull a tick apart; they pass by luck: up 7 of 16 settlings (before 3), against the batten 7 (before 12), east 14 (before 16).
- **`the_blank_does_not_lift_off_the_jaw` fails now** (22 N read, 98 in the next tick, 100 asked), left as it is: to be mended with the holdfast, not by its limit.

## Not good yet

- **A blow is taken by one joint alone** (see the patch above).
- **The struck bench has little to spare** (above): two or three things rattle against each other there, and are solved with the whole bench.

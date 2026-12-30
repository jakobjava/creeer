# ADR-0142: They stand where there is room, a shoulder back for the knife

- **Status:** Built, 2026-12-25. Approved by the user, 2026-12-25 ("nailed it!").
- **Context:** the user, 2026-12-24, on the knife: "why is the hand joint bend like that"; and earlier "the hands and the arm block the view sometimes a bit too much". The bench thrown over was found in our own film of the saw.

## What was wrong

1. **The wrist.** The trunk leant over the work square to it. With the handle pointing right or nearer the wrist was bent up to 65° there.
2. **The view.** With nothing beside the blade for the left hand to lie on (a board's end), that arm stayed hanging where the body stood while the head leant down past it: the eyes were in its sleeve.
3. **The bench.** The place to work from was 0.62 m straight back from the cut, the way it was looked at. Looking along the bench, that is in the bench: the player walked into it, threw it over and pulled its joints apart. It was so before; now that taking a tool up leads the player along the bench (ADR-0140) it would have happened often.

## Prior work

Wrist strength and comfort fall off away from straight, and bending both ways at once leaves less of either; tables of working posture (RULA, McAtamney and Corlett 1993) give a wrist bent past 15° their worst step, and add to it when it goes sideways too. Placing a character for a task by testing the places round the target for room is usual in games ("smart object" slots; Unreal's environment queries).

## Decision

1. **The trunk turns its right shoulder back**, up to 34°, for a handle that points right or nearer (`animate/trunk.rs`), eased in over a third of a second.
2. **An arm hangs from the shoulders that lean in**, whether it has a place to lie or not (`animate/resting.rs`).
3. **Where they stand has room for a body** (`work_stance.rs`): straight back from the work if it fits, else as little round it or farther from it as does, the nearer side first. Nowhere, they stay. The steps there go round what is between.
4. **How uneasy a wrist is counts both its bends together** as an oval.

It asks only what is in the way of a body: any blade, any bench, any other thing.

## Measured

| | Before | Now |
|---|---|---|
| Wrist bent at the knife, over 26 ways the handle points | 65° at most, 22 to 23° on the whole | 54°, 18° |
| Cut hidden with nowhere for the left hand | all of it | 2 % at most |
| Left hand's fastest, coming to the board | 3.6 m/s | 2.4 m/s |
| Board moved as the saw is laid, from the bench's other end | 0.61 m, the bench over | 5 mm |

Tests: `the_wrist_is_not_wrung_to_the_knife`, `an_arm_with_nowhere_to_lie_stays_out_of_sight`, `sawing_what_is_looked_at_along_the_bench_leaves_the_bench_standing` (whole client and server). The last two fail without their mending.

## Measured and rejected

| Tried | Result |
|---|---|
| The wrist's bends weighed 2 to 4 times, more places round the handle, cheaper ones, shoulders lower or farther forward | 24 settings together: none better than the shoulder back alone |
| The oval as a hard limit on the wrist | a hand steadying a stone near the feet came 36 mm short of it (30 allowed) |
| The left arm swung back with the trunk, stiff | the hand came to the board at up to 29 m/s |
| Room for 0.2 m either side | the saw at the side dragged the bench 5 cm |

## Left open

- With the handle 30 to 50° nearer than right the wrist is still bent 45 to 54°: the forearm lies nearly along the handle there, and a grip has only one slant.
- Turning round close to the bench with the saw at the side nudges it a few millimetres.

**Amended 2026-12-30:** before a piece that stands they stand by where the hand works, not by the piece ([ADR-0161](0161-what-is-held-is-moved-as-arms-move.md)).

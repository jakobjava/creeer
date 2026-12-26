# ADR-0147: They brake for what they glide at, and what is let go inside the body is not thrown out

- **Status:** Built, 2026-12-26. Played by the user the same day: "it feels 10x better than before but isnt perfect yet. i would like to move on for now".
- **Context:** in about one film in eight the strip along the bench's front edge (the bench hook's batten) came off as a saw was taken up or put down: "a bench hook batten broke when struck". The user chose to have it mended.

## What was wrong

It looked like the saw's doing, and was not. Two things, each found by playing one break again step by step:

1. **The player broke it.** Walking up to the bench slantwise they caught themselves on the arms (ADR-0145), and the arms pushed on what was nearest: the end of the strip, a piece of 25 by 20 mm that stands out 0.16 m beyond its last nail and breaks at about 320 N. The arms gave it 1.2 kN.
   - The legs had not braked in time: they looked only the way the player *asked* to go. Along the bench, or to a stop with the key let go, the body still glided at the bench at over 1 m/s and nothing slowed it.
   - 4 cm before the bench the arms were put out after all, at their full push.
2. **A tool let go of inside the body was thrown out of it.** What the hands hold passes through its carrier's box (one box is no chest and arms). Laid down close before them, a saw's end is inside that box. Let go, the two collided again at once: the saw left at 11 m/s and the bench came to 26 pieces. One lay in 189.

## Prior work

- ADR-0145: how people brake, and what a wrist takes.
- Two bodies that begin inside each other are the classic burst of rigid body engines: they push them apart in one step. Common remedies are a limit on the speed they part with, and leaving the pair out of the collisions until they are apart. Here the second was already in use for a felled stem and its stump (`trees_sever.rs`), by time; it is now by whether they still touch.

## Decision

1. **The legs brake for what the body goes at**, not only for where it is asked to go (`character/brace.rs`, `before`). Both ways are looked along. Gliding with nothing asked for counts too.
2. **The body is as wide as it is there**: turned sideways it is 0.32 m across and not 0.48 m, slantwise more.
3. **The hands go to the sturdiest thing within reach**, the nearest of those if several are alike: the heaviest member, or what is fixed. To a table's top and not to the strip on its edge.
4. **What is let go passes its carrier until the two are apart** (`world/parting.rs`), then they collide as anything does. Seen anew when a world is loaded, so nothing more is saved.

The same for every character and thing. No strength and no limit was changed.

## Measured

| | Before | Now |
|---|---|---|
| Glides at the bench's edge at 0.9 to 1.6 m/s, all angles: the strip broke | 13 of 1672 | 0 of 5220 |
| The break recorded from the game, played again from its inputs | breaks | whole |
| A saw laid down at 187 places and turns | one bench in pieces | all whole |
| A saw taken up and put down in the game, over and over | about 1 in 100 rounds broke the strip | 0 of 291 |
| Speed at a thing glided at from 0.24 m off at 1.4 m/s | caught on the arms | 0.25 m/s, no arms |

Tests, each seen to fail without its part: `who_glides_at_a_thing_comes_to_it_slowly`, `the_arms_catch_on_the_sturdiest_thing_there` (`brace_tests.rs`), `who_glides_along_the_bench_does_not_break_its_strip`, `a_saw_let_go_of_half_inside_the_body_is_not_thrown_out_of_it` (`laying_tests.rs`).

## Measured and rejected

| Tried | Result |
|---|---|
| Looking for it in how the saw comes down | 189 lays by the server alone at the film's places: the saw's bar never broke the strip |
| Walking at the bench from afar, 179 ways, to find it | nothing broke, before or after: it needs the glide as the key is let go |

## Limits

- Put before the bench at 2 to 3.5 m/s, 10 cm from it, one still breaks the strip (about 1 time in 16; it was 1 in 4). Who runs there has braked long before; only a jump comes to it so.
- A thing let go of passes through the body until they are apart. Standing on at the bench, one can lean through the end of the saw that lies there.

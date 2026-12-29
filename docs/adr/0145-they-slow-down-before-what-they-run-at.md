# ADR-0145: They slow down before what they run at, and what is built stands on the screen too

- **Status:** Built, 2026-12-25. Not yet played by the user.
- **Context:** the user, 2026-12-25: "if i move with full speed into the table it collapes and the player can move anymore (even if he is not in the table but close to it, not touching it), it is like some invisible force is acting".

## What was wrong

Three things at once, played again from four sides of the bench:

1. **The screen's player ran through the bench.** The client's prediction held the ground, the trunks and the loose bodies near, but nothing built (a limit noted in ADR-0025). On the screen they were up to 1.2 m past the bench; the server's stood against it and drew them back. That was the invisible force.
2. **The server's player struck it like a crate.** The body is one rigid box; 105 kg at 4 m/s stopped in one step. 38 kN went through one joint, the bench came apart, and the runner was knocked down.
3. **Down, they stayed down for up to 10 s.** They rise once every limb has been still for 2 s; on loose boards some limb always rocked.

## Prior work

- People brake for what they see. Footballers slow down at up to 5.7 to 6.3 m/s² in matches ([Harper et al. 2022](https://link.springer.com/content/pdf/10.1007/s40279-022-01693-0.pdf)).
- People fall and stumble onto their hands: a wrist takes about 2.6 kN from a fall at standing height, after the model of Chiu and Robinovitch (J. Biomech. 31, 1998; as cited in [this review](https://pmc.ncbi.nlm.nih.gov/articles/PMC3471983)).
- Game characters are mostly massless capsules: they stop dead and push nothing, or push with a force set by hand. Here the body has its mass, so it must act as a body does.
- Fixed shapes for what others own, in a client's prediction, were already used for the trunks (ADR-0025).

## Decision

1. **The legs brake before a thing** (`character/brace.rs`). The way ahead is looked at with the body's own box, as far as a stop takes. Towards what stands there they go only as fast as they can still stop from at 4 m/s², arriving at 0.3 m/s; along it a little slower than asked, as rubbing past it. What is lighter than 10 kg, in the hands, under the body or beside the way does not slow them.
2. **They lean on it with 60 N**, a hip against a table. What is to be moved is taken in hand.
3. **The arms catch what the legs cannot**, a jump or a slide into something: a damper from the body to it, over 0.55 m, at most 2 kN.
4. **What is built near the player is in the prediction**: the members within 3.5 m as fixed boxes and cylinders, where the newest snapshot has them (`predicted/built.rs`).
5. **A fallen person rises once the trunk has lain for 3 s**, whatever a limb does (`world/people.rs`).

It is the same for every character, bench, wall, tree and crate.

## Measured

| | Before | Now |
|---|---|---|
| Run at the bench at 4 m/s, three sides and a corner | bench in pieces, player down | bench whole, nobody down |
| The board on it moves (server test) | falls off | 9 mm |
| Screen and server apart at the bench | up to 1.2 m | 6 cm |
| Change of speed at a wall, in one step | 4 m/s | 0.3 m/s |
| Down with a limb that keeps rocking | does not rise | 3.8 s |

Tests: `who_runs_into_the_bench_stops_there_on_both_sides` and `one_whose_foot_is_rocked_gets_up_all_the_same`, both seen to fail without their part; four in `brace_tests.rs`.

## Measured and rejected

| Tried | Result |
|---|---|
| The arms alone, 1.5 kN over 0.55 m | nobody down, but a bench of 49 kg shoved a metre and tipped over |
| Leaning with 250 N, and with 120 N | held for a second, the bench tips over (from about 110 N at its top) |
| The way out of the last thing touched, not of the one met most squarely | the bench's corners turned the lean aside: 630 N on it, and the player slid along it |
| Along the thing as fast as asked, nothing rubbed off | walking at a round trunk a little off its middle, they were led round it |
| Braking at 5 m/s² with the walk's 0.25 s to respond | at the bench at 1.4 to 1.8 m/s |
| Slowing down for whatever is near, by the slant of its face | a log to step over slowed a walker from 1.40 to 1.22 m/s; now by its height |

## Limits

- A heavy thing cannot be shoved by walking into it any more. On purpose, for now: hands move things.
- What hangs over the bench's end (a light board) is still pushed along by who runs into it.

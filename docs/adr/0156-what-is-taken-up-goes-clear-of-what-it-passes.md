# ADR-0156: What is taken up goes clear of what it passes

- **Status:** Built, 2026-12-29.
- **Context:** the strip along the bench's front edge (a batten 45 cm long that stands 2 cm proud; it bears about 320 N at its overhang) broke now and then while a blank was taken from the bench to the vice, in 2 of 24 films. With it the bench came apart into new bodies and the vice fell off it. What broke it was not known.

## How it was found

A recorder in the server told of every tick in which the strip bore more than 5 % of what breaks it, with what touched it and how hard; 36 films of the game were played with it. None broke it, but in 13 of them it bore 30 to 85 %, each time in the moment the blank (0.95 kg, 32 cm square) was taken up. Four faults were behind it, all in how the hands are asked to bring a thing to the body:

| Fault | Seen |
|---|---|
| After a stutter of 0.2 to 0.3 s (the first frame of what is new) the hold went on by all that time at once: 22 cm and 70° in two frames | the hands came after at 2 to 3.7 m/s |
| It turned from lying to upright 12 cm over the bench, where its corner hung 19 cm down | the corner struck the strip with up to 198 N |
| In the first 6 ticks, before the player's game had heard that it held anything, the server drew it to the body by itself | 0.9 m/s, 36 N at the strip |
| How high it had to be was told by rays 6 cm apart, which now met an edge and now did not: 5 to 10 cm up and down from frame to frame | 336 N, 98 % of what breaks it |

And beside it: who walked into the vice did not slow down for it, since what weighs under 10 kg was taken to go along (its screw weighs 0.9 kg and stands fast).

## Prior work

| Found | For us |
|---|---|
| Carrying a thing over an obstacle, the hand moves in two humps, up and over first and then to where it goes, and slows down for longer ([Grimme, Lipinski and Schöner 2012](https://www.ini.rub.de/upload/file/1470692849_323088388a906dcab4eb/GrimmeLipinskiSchoner2012.pdf) and work on lifting over obstacles) | Up first, then over and round |
| The least way out of an overlap is told by the nearest face, which for a thin thing may be any of its sides; so it is asked with the last answer at hand ([incremental penetration depth](https://arxiv.org/html/2304.07357v2)) | Not asked from inside: the height is looked for from above, where it is clear |
| Engines say how far and which way out only where shapes overlap ([Unity, ComputePenetration](https://docs.unity.com/en-us/engine/6000.7/script-reference/unityengine/physics/computepenetration)) | Our touches tell of gaps too, so 3 cm of air can be asked for |

## Decision

1. **It comes no farther in a long frame than in a short one** (`comes`): the way to the body takes 0.2 s at least, and a frame counts for 1/30 s at most.
2. **It turns only as far as it is high enough for already.** Each frame asks how high it has to be for the next bit of its way; until it is there it goes up only.
3. **What is built tells of itself by its own shapes** (`Connection::rises`): the piece's outline is tried against the prediction's world, which has the bench since ADR-0145, for the lowest place 3 cm clear. Rays go on telling of what lies about loose. The outline and not each cell: a cog with many cells costs the same.
4. **On its way it is never asked to go lower again** (`keeps`); there, it sinks at 0.4 m/s as before.
5. **It is held where it lay until the player leads it**, all that is taken and not only tools (ADR-0140), for 26 ticks at most: the first 6 for everyone, the rest for who has said which way they face. The player's game says so from when it reaches for a thing, not only once it hears that it has it.
6. **What stands fast is slowed down for, however light it is**, and the arms take it for as sturdy as it is.

## Measured

| | Before | After |
|---|---|---|
| Films of taking up the blank in which the strip bore over 30 % | 13 of 36 | 0 of 15 |
| The three worst of them, played again | 85, 82, 71 % | under 5 % each |
| Nine long films, each five times out of the vice and in again: the most it bore | 98 % (with points 1, 2 and 5 only) | 25 % |
| The blank over the strip as it is taken up, at the least | touched it | 2.5 cm |
| 270 walks into the vice at up to 1.9 m/s: the hardest blow, over a tick | 6.0 kN | 4.1 kN |
| A light thing that stands fast, walked into at 1.5 m/s: the jolt | 0.85 m/s | 0.17 m/s |
| Asking how high it has to be, a frame (client) | under 0.2 ms | 0.4 ms |

That a break seen in the first films had this cause is likely, not shown: none broke with the recorder on.

Tests: `the_blank_is_taken_up_over_the_strip` (the whole client and server), `it_does_not_bob_on_its_way`, `after_a_long_frame_it_goes_on_from_where_it_was`, `a_light_thing_that_stands_fast_is_not_walked_into`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Walking into the bench and the vice as the cause: 450 walks on the server | The strip bore 3 % at most |
| Playing the recorded inputs again on the server alone | The same up to the wedge; then a grab was refused, and it went another way |
| Rays 2.5 cm apart in place of 6 | 0.4 cm clear, for 0.6 ms a frame: a corner still passes between them |
| Raising it by what the touches say it lacks, up to four times | 7 cm clear where 3 were asked: a corner's face goes on past the corner |
| A test that near places ask for near heights | They do not: an edge 0.5 mm farther over the vice's jaw asks for 10 cm more, and rightly |

## Open

- Taken from 0.9 m off, at the end of the arms, the first pull is still 2.5 m/s: the strip bore 15 to 25 %.
- Walking into the vice still gives 4.1 kN at the worst, aslant past its screw.
- When a bench does break, its vice falls off: the vice is bound to the body the bench was.

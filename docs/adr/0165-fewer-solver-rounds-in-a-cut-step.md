# ADR-0165: Fewer solver rounds in a step cut for something that turns: tried, set aside

- **Status:** Rejected, 2026-12-31. No code changed; the trial is [beside this](0165-fewer-solver-rounds-in-a-cut-step.patch).
- **Context:** handling things on the forge's stone pad costs 9 to 10 ms in its worst ticks, of the 5 ms one may take. An earlier study ([ADR-0125](0125-narrowphase-detect-perf.md), addendum of 2026-12-29) put it down to the solver's sweeps running to their cap in a group of 26 bodies.

## Prior work

- **Smaller steps do more than more rounds** of the same step, and contact points need not be found anew in each (Catto, [Solver2D](https://box2d.org/posts/2024/02/solver2d/), 2024). Tried here: it holds for a pile, and was not enough for our scenes.
- **Stepping only the struck part finely**, the rest coarsely, coupled at the seam (Gravouil and Combescure, 2001; considered in [ADR-0017](0017-fast-ticks-solver-redesign.md)). Not tried yet.

## What was found

Every tick over 5 ms is one the world has cut into 6 substeps because something turns fast: a tool in the hand, or a chip off the flint at 200 rad/s. A tick that is not cut costs 0.4 ms. The solver cuts each of the 6 in 4 again, so the whole group on the pad is solved 24 times a tick.

## Measured and rejected

Flint struck, tinder lit and laid on the charcoal by a player's commands (`forge_play_tests.rs`), release, the agents paused:

| Tried | Worst tick | Over 5 ms | Why not |
|---|---|---|---|
| As it is | 9.7 ms | 22 | |
| 1. Turning reaches no farther than a thing is wide (a 17 mm chip counted as reaching 57 mm) | 10.0 | 19 | All tests pass, and no gain to speak of |
| 1 and 2. What hardly moves keeps its contacts with the ground through the substeps | 9.3 | 36 | No gain, and a blank jammed on the bench gives way at 20 N, not 100 |
| 1, 2 and 3. One solver round for each of the 6, not 4 | 6.9 | 1 | **Breaks play**: the crank no longer saws a cant through in 150 s (87 s), the bellows' boards are lashed elsewhere, a shaft's stack does not stand as laid |
| The same with 3 rounds | 7.2 | 22 | Too little gain |

- Which tests fail changes with 1, 2 or 3 rounds, and with small things beside them. They are sensitive to the least difference, but the sawmill fails with 1 and with 2, however the rest is set.
- The solver's settling (speeds under 5 mm/s are taken down by 15% a round) acts 24 times in a cut tick and 4 in a whole one. Made equal over a tick, the lashing works again with one round; the sawmill does not.

## What is left

- Find why the sawmill needs the rounds, before fewer are tried again.
- Solve finely only what turns, and the rest of its group once.

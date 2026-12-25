# ADR-0131: What lies on a bench is solved with it, turns and all

- **Status:** Built, 2026-12-24. Corrects ADR-0130 ("Left open").
- **Context:** with a saw and a knife lying on the bench, a step of the physics took 8 ms at rest and up to 12 while paring, 7 while sawing, 23 after it (budget 5). ADR-0130 guessed that a contact's turning of a bench joint was missing from the solver's matrix. That was part of it.

## Prior work

- **The whole second derivative of a contact, on both sides it touches**, is what implicit contact solvers assemble (Li et al., *Incremental Potential Contact*, 2020). **Taken**: ours had it whole for loose bodies only.
- **Changing the step length of a two-step method** needs a history that belongs to the new length (Hairer, Norsett, Wanner, *Solving ODEs I*, ch. III.5: interpolate what was, do not extrapolate). **Taken** as a bound.
- **Taking a step the energy cannot tell from none** (Hager and Zhang, *Approximate Wolfe*, 2005). **Tried, rejected** below.

(From what is known of these works, not from pages checked again.)

## What was wrong

1. **Half of every face's push was missing.** A face pressing on a bench's joint was in the loose body's matrix and in the one between the two, but not in the joint's own (`node_blocks` gave a face's corners nothing there). Checked against differences of the true forces in the real scene, 102,255 joints: the entries were off by 51 % (median) and 92 % (one in ten). Now by 0.001 % and 0.09 %, turns by 0.07 %.
2. **An instant's acceleration was carried on as a whole step's.** After a knock is stepped in short steps, the history for the next whole step was made from the last short step's acceleration. A bench joint that quivered at 17,700 m/s2 for an instant "had come" 2.5 m, and the bench was given 10 MJ. The old solver has such steps too (9.9 kJ in the same scene). The better matrix only made one bad enough to see: everything on the bench hung still in the air.

## Decision

1. **Joints move and turn in the solve** (`structure/coupled.rs`, six unknowns a joint). The coupling gives each joint's whole block (`world/contact/nodes.rs`); what the bench's own factor already holds of contacts is taken off.
2. **An acceleration is carried on only as far as it lasted** (`structure/history.rs`): no more than the true change of velocity over the time it stands for. In both places that split steps (`stepping.rs`, `turn.rs`), going in and coming out.

## Measured

Each run alone, release. Budget 5 ms.

| Step (ms) | before: median / 9 of 10 under / worst | now |
|---|---|---|
| The bench as it comes, saw and knife on it | 8.0 / 8.2 / 8.6 | 1.1 / 2.5 / 3.2 |
| Paring | 2.2 / 9.8 / 11.9 | 1.2 / 2.8 / 3.8 |
| Sawing | 1.4 / 4.1 / 7.3 | 0.8 / 1.5 / 2.1 |
| **After sawing: the end cut off lands beside the bench** | 1.6 / 10.3 / 22.7 | 1.7 / 4.8 / **17.4** |

Three boards on a small bench, the top one pushed to and fro for two seconds: 907 rounds of the solver, 1,713 before, the board at the same place (`bench_tests.rs`).

A test of chopping a board now waits until the board lies still. It began half a second after dropping it, while it rocked by a degree, and passed by which way it leaned just then. Lying still, it takes the same 5 blows with the old solver, with the new matrix and with the new history.

## Measured and rejected

All against the last row above (rounds in the 150 ticks after sawing: 902).

| Tried | Result |
|---|---|
| The learned correction (L-BFGS) dropped at each new matrix | 1,318 rounds, paring's worst 5.4 ms |
| The matrix made again to the very end | 772, but paring's worst 9.3 ms |
| Both | 721; worst 15 ms: not enough to matter, and more work a round |
| A last tiny step taken though it rises by less than the energy's rounding | 1,170: the bench's own steps never get below 0.4 to 0.6 um (rounding of places on a planet), the aim is 0.3 |
| Such a step read as "arrived" | 921 to 1,026, worst 17 to 31 ms |

## Left open

**Closed by ADR-0135**: 4 ms. As it was then: **The end cut off, landing against the bench's leg**, joins the whole bench's group and rattles for half a second: about twenty steps over 5 ms, one of 17. That one is solved four times: it turns more than its steps allow and is done again in shorter ones. Its test is there, ignored (`tick_budget_an_end_cut_off_falls_beside_the_bench`). To try: tell the turn during the first solve, not after it.

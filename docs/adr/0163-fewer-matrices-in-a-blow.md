# ADR-0163: Fewer matrices in a blow

- **Status:** Tried and set aside, 2026-12-30. The code is `0163-fewer-matrices.patch` beside this; the solver is as it was.
- **Context:** the worst ticks at the bench are close to the 5 ms they may take. On a quiet PC, all 28 timed server tests pass, twice in a row: a bench struck with a scribe 4.55 and 4.71 ms, 200 trees 4.43 and 4.56, a sawn-off end falling beside the bench 4.03 and 4.11. With anything else running they go over.
- **Builds on:** [ADR-0135](0135-a-blow-on-a-laden-bench-in-five-milliseconds.md), `structure/minimise.rs`.

## Prior work

Not looked up for this: each is a way of doing the same sums less often. Keeping a matrix while the contacts change little is what the solver did before.

## Where the time goes

The worst tick of the struck bench: two half-steps. The first is searched twice side by side (about 1.9 ms), the second takes 2.2 ms in 10 rounds of 0.15 ms: contacts 28 µs, the joint matrix put together 14 and factored 28, the direction 19, the search along it 36.

## Tried

| Tried | Won | Why it is set aside |
|---|---|---|
| A joint that has come apart is taken into the joint solve, not a new matrix made for it (`let_go`) | Setting up the second half-step: 570 to 167 µs | With the next, 0.1 to 0.3 ms of 4.9; but see below |
| Each contact patch remembers its last two results, not one | Its law: 118 to 63 µs in a half-step | The same |
| The matrix's memory used again | Little; not one bit of a result changes | Not worth its lines alone (done for all large arrays since, with a gain: [ADR-0164](0164-memory-kept-and-nothing-made-twice.md)) |
| The whole step tried first along the direction | 9 % fewer trials where an end is cut off, none where the bench is struck | **Wrong:** the blank on the bench ended 27 mm from its place, and slipped past the hook at 34 N |

**What stands against the first two:** with either, `the_blank_does_not_lift_off_the_jaw` fails, 20 N held where it asks 100. That test takes the highest pull while the blank has gone less than 2 mm. The hands' aim goes on in jumps of 5 mm, and just as one comes the blank has gone 2 mm but for some hundredths, or a little more: then the pull of that jump counts, or it does not. (Pushed east it is the other way round: 2 N before, 110 with the change.) Pushed evenly it holds as before with both; but with one joint at most let into the joint solve, not four, that test failed as well. So nothing here proves the change sound, and a test is not made easier to let it pass.

## Next

- Prove the change by the steps' own errors: the same states solved both ways to a tolerance far finer.
- The first half-step searched twice is the largest single part.

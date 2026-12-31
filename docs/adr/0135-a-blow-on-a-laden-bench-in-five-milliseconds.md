# ADR-0135: A blow on a laden bench is solved within the tick

- **Status:** Built, 2026-12-25. Closes what ADR-0133 and ADR-0131 left open.
- **Context:** two ticks were far over the budget of 5 ms: the bench with a board, a saw and a knife on it struck with an 80 g scribe (22 ms on a quiet machine, 35 on a busy one), and the end sawn off a board landing against the bench's leg (16 ms). In both a few light things rattle on a structure, and the solver ran to its limit of 25 rounds, two to four times a tick.

## Prior work

- **Implicit contact solvers use Newton's method with the energy's whole second derivative, and refresh friction's normal forces from outside it** (Li et al., *Incremental Potential Contact*, 2020). **Taken**: ours had pieces missing. The refreshing is **taken further**: twice before the end as well.
- **One bad unknown can hold up a whole Newton solve**; the cure in the literature is to solve the few bad ones apart, inside each round (Lanzkron, Rose and Wilkes 1996; Cai and Li 2011; Gong and Cai 2019). **Tried, rejected** below: with the second derivative right there was no bad one left.
- **Near a minimum an energy's rounding is larger than what is left to win** (Hager and Zhang, 2005, on line searches). Large worlds avoid it by working near their own origin (Godot's and PhysX's shifted origins). **Taken**: the search has its own origin.
- **After a sudden change a two-step method starts again with a one-step one** (Hairer, Norsett and Wanner, *Solving ODEs I*). **Tried, rejected** below: it damps a blow that the two-step method carries well.

## What was wrong

The solver was not slow at a hard problem. It was given wrong or missing slopes, and could not finish.

1. **Contacts that were not there.** Two edges almost in line have a crossing that swings wildly: a joint turned by 0.7 mrad put a contact 46 cm deep, holding 40 kJ.
2. **Rounding.** On the planet a place is known to 6e-11 m, and the step's energy came out up to 1e-9 J different a hair beside. The last rounds went back and forth on that.
3. **Friction turned the second body about the wrong point**, so the force was not the slope of the energy, and the search went for a place that is no minimum.
4. **The structure's matrix was made for another step length** (backward Euler's step solved with BDF2's matrix: steps 1.8 times too long).
5. **The forces' own part of the second derivative was missing.** 5 N at 10 cm outweigh what keeps a 100 g knife from turning.
6. **On the bench the step after a blow is solved by BDF2, gains energy, is refused by the energy guard, and is solved again** by backward Euler. The first solve ran to its last digit only to be thrown away.
7. **The search stopped at every contact that closes**, however little it pushes, and took the first lower place it found: a thing sliding to a stop crept there in steps of a tenth. And once arrived it looked twelve times for a lower place a hundred-millionth of a metre away.
8. **Friction's forces were solved to the last digit before each refresh**, which then moved everything on by a hundred times as much.
9. **The first round used the matrix forecast at the step's start**, and later rounds mixed the right matrix with corrections learnt from older ones.
10. **Two structures against each other** (hinged planks, nailed poles, a deck on its beams) were each solved with their own matrix, as if the other were not there.
11. **Each round cost 250 us**, most of it an unsymmetric dense matrix that is really symmetric and mostly empty.
12. **The bench's matrix was made five times in the tick of a blow, and two of them were never used**: once on going over to the blow's shorter steps, once on going back.

## Decision

The energy that is minimised, its limits, tolerances and the rule for stopping are as they were (but for 1 and 3, which were errors in it). What changed is how fast its minimum is found.

1. Edges that cross at less than a sine of 0.1 keep their normal for the step (`contact/turning.rs`).
2. The search runs near its own origin, whole metres off, without rounding (`structure/local.rs`).
3. Friction acts on each body where its slip is measured (`contact/coupling.rs`; `contact/slope_tests.rs` compares force with slope).
4. The matrix is made for the step's own scheme (`structure/factor.rs`). Saves say which one it was, by a new tag; old saves read as before.
5. The turning forces are in the matrix (`contact/bending.rs`).
6. In the step after a blow BDF2 is first solved roughly, on a copy, beside backward Euler's full solve (`structure/draft.rs`). If the rough one already gains a hundred times the energy the guard allows, the guard's answer is there. If not, the step is solved as always, from the start. The guard and its limit are the same, and so is the step it would choose. The next step is BDF2's again, and takes over the matrix the rough solve made.
7. The line search goes on past a closing contact while it gets lower, and looks between a lower and a higher place (`structure/line_search.rs`). In a joint solve a step shorter than the tolerance is taken or not, but no longer cut into ever smaller ones: the search has arrived, and rounding hides what is left.
8. Friction is refreshed up to twice early, once within 3 mm of the end. The refreshes at the end stay, all three.
9. Where loose things lie on a structure, the matrix is made where the search begins, and made again near the end if the last step showed it does not serve. For ten rounds what L-BFGS learnt from older matrices is dropped at each new one: with the right matrix, Newton's method needs no more. After that it is kept: then the matrix lacks something (it knows neither how far a structure's members have turned nor that they yield), and only L-BFGS learns it.
10. Structures that touch are solved together, as loose things on them were (`structure/coupled.rs`), also from the middle of a search on. Where the turning forces of 5 make the joint matrix point uphill, the round is done again without them (`structure/direction.rs`).
11. Three loose bodies or more with a structure may take 60 rounds, not 25: more work allowed, not less. Newton's method ends long before. Piles without a structure keep 25.
12. The joint solve is symmetric, in blocks of six, and skips empty ones (`structure/blocks.rs`), with AVX2 where there is one, to the same bits. The structure's answers are solved twelve at a time (`sparse/many.rs`), on several cores where there are many.
13. When a blow wakes what slept, contacts are looked for only where something woke, not everywhere again (`world/detect_seen.rs`; a test compares it with a fresh search).
14. When the length of the step changes, what the structure's matrix is to be made from is noted, and the matrix is made when a solve first asks for it (`structure/factor.rs`; a test compares it with one made at once, to the bit).

## Found on the way

**A loose compound of pieces (a felled stem with its branches) landed otherwise after a load than before it.** The ground under it is judged by its pieces' hulls, which are kept in memory and were not made again by a load. A test let the two drift 1 mm apart, and passed by luck. Loading now makes them (`solids/load.rs`), and the test asks for the same place to the bit.

## Measured

Release, each test alone, the old and the new build in turn, ten runs each, nothing else compiling: the middle one, and from the best to the worst.

| | before | now |
|---|---|---|
| Struck bench, worst tick | 22.7 ms (21.7 to 29.5) | 4.2 (4.1 to 4.5) |
| ... rounds in that tick, eight places struck | 43 (25 to 78) | 14.5 (13 to 18) |
| End cut off, worst tick | 16.4 ms (15.7 to 17.6) | 4.2 (3.9 to 5.6) |
| ... rounds in that tick, eight falls | 68 (64 to 71) | 20 |
| Paring, worst | 4.0 ms | 1.6 |
| Sawing, worst | 1.9 ms | 1.0 |
| All 564 server tests: rounds of groups with a structure | 1,241,000 | 886,000 |
| ... steps not solved within their rounds | 7,721 | 177 |
| ... steps stopped far from the minimum (`stalled`) | 35,200 | 263 |
| Bridge under load, most rounds in a tick (ceiling 350) | 172 | 176 |
| Frame in a fire, the same (ceiling 242) | 156 | 140 |
| Two planks being hinged, worst step | 20 ms | 8 |
| Two nailed poles pulled apart, worst step | 9.6 ms | 6.5 |
| A person stepping on a loose deck, worst step | 54 ms | 54 |

No server test has more unsolved steps than before. The other scenes of the physics bench take the rounds they took, and no other tick budget got slower.

While something else compiles, everything here takes up to half as long again, the older timing tests too. Over one night of measuring with other builds coming and going, the blow read over 5 ms in 6 runs of 40 and the landing in 8, up to 6.4 ms; the old build was over in all of them. Before 14, the rough solve's matrix in 6 and the end of the search in 7, the blow's middle was 5.5 ms, and the full check had passed by luck.

**The bench's hold.** `bench_holding_tests` measures the hands' pull in the one tick in which their aim jumps by 5 mm. That number hangs on how the jam settled just before: pushed up it comes out near 25 or near 140 N, and hardly ever between. Nudged before settling and pushed at 48 different moments, each test held:

| | bar | before | now | friction refreshed until nothing changes |
|---|---|---|---|---|
| Up | 100 N | 30 of 48 | 16 | 12 |
| South | 75 N | 26 | 37 | 14 |
| East | 40 N | 48 | 48 | 48 |

The last column is the exact answer to the same equations (up to 40 refreshes in place of 3, 400 rounds in place of 60). So the hold up and south was never as good as the two tests say: friction not yet settled holds more, and without the early refreshes of 8 it was 35 and 39. **As they stand the tests pass (141 N up, 91 south), and that is partly by choice**: 3 mm in 8 was taken for its rounds, but among settings that pass them, as are 2, 6 and 15 mm. A later change to the solver may tip "up" without anything being wrong. The bars are untouched.

## Measured and rejected

Counted at different stages of the work, so to be read each for itself.

| Tried | Result |
|---|---|
| The loose things solved alone between the rounds (ADR-0133's idea) | No fewer rounds: they were held up by wrong slopes, not by each other |
| The contacts' whole second derivative before 2 and 3 were mended | The last rounds still went back and forth |
| Only 1 (no false contacts) | The blow is sound, but still runs to its limit |
| A structure's own joints pushing on each other in the matrix | No fewer rounds |
| The slope of a face's push for bent faces, not levelled out | The matrix stops being positive; more rounds |
| Early refreshes counted among the three at the end | The blow 16 rounds, but the bench held 60 N south, not 91 |
| No early refreshes | Blow 17 rounds, landing 20 (then 14 and 20 with them) |
| Early refreshes from 30, 100, 300 or 1,000 tolerances, not 10,000 | The blow 19 to 24 rounds in the end, not 14: Newton's last steps leap over so small a window |
| ... from 50,000 | 21 |
| Three early refreshes, not two | The blow 18, and the bench held 24 N up |
| 25 rounds at most, as before, with a structure | The bench held in 42 pushes of 72, where the old solver held in 46 |
| Friction's stiffness taken as when it sticks, after a shortened step | Whole steps, but tiny ones, and every second one shortened again |
| The joint solve's contacts left out of the structure's own matrix | It is made again as often: for the bench's feet, and as the scheme changes |
| What L-BFGS learnt dropped at every new matrix, to the end | A frame in a fire ran to its last round, 500. **And a pole hauled at with 2.5 kN was unsolved for tick after tick, so its nail never broke**: what is not solved may break nothing (ADR-0131). Found only by the full check |
| ... but kept where a member yields and the search turns back | The fire is well, the pole is not: it does not yield |
| ... kept wherever a member yields | The blow 20 rounds, and the bench held 22 N up |
| A joint solve only where things lie on a structure as the search begins | A step of the bridge took 233 rounds |
| Structures that touch left to their own matrices, with 2 done | Hinged planks 453 rounds in a step, not 288, and 31 ms, not 20: the old search had lost its way in the rounding and stopped short |
| ... solved together, but each alone where the matrix points uphill | Two nailed poles, let go: 500 rounds and not solved |
| Backward Euler at once after every blow | The blow 14 rounds and 3.9 ms, but it damps: a built pole that an axe cut through in 39 blows still stood after 240 |
| Backward Euler started where the refused step ended | As many rounds (20) |
| The rough solve before backward Euler, not beside it | 5.2 ms (4.4 beside it, both with the game open) |
| Two half steps made one | Not tried: less physical work |
| The noughts passed over in the unit columns' forward half (2026-12-29) | The same bits, and no faster: worst 5.6 ms in the middle of 14 runs, 5.5 without, with a browser taking a whole core |

## Left open

- **A thing flung at hundreds of metres a second into the bench makes energy from nothing** (300 to 600 m/s, up to 6 GJ, the bench in 71 to 91 pieces). The old solver does the same. No tool comes near it; a cannon would.
- **The margin is thin** (2026-12-31: wider by 0.8 ms, [ADR-0164](0164-memory-kept-and-nothing-made-twice.md)): 4.2 ms of 5 on a quiet machine, and over it now and then while others compile. The work is the same each time: in 94 runs every tick took the very same rounds, and the ticks that read 9 to 11 ms among them had a thread held up by the machine (34 ms once, in a full check). The two tests take the worst tick of a single run, so on a busy machine they fail now and then; the solids' tick budget takes the best of several windows, which these could too. (2026-12-29: with a browser playing on one core the processor runs at 4.2 to 4.6 GHz, not 5, and the blow reads 5.0 to 6.2 ms in every version, also those that had passed three full checks the same day.) What is left is spread out: about 0.25 ms finding contacts, 1.7 ms for the refused step and the guard's answer, 2 ms for the eleven rounds of the step after.
- **A joint that lets go or a person stepping on loose planks takes far more than a tick** (one step of 8 to 54 ms, as before or less): the structures' own matrices do not know how far their members have turned within the step.
- **The bars of `bench_holding_tests` up and south ask for more than the model gives** in most pushes (above): to be looked at with a hold that does not hang on one tick.
- **At rest on a bench many ticks are solved twice**, by BDF2 and then by backward Euler, because the first gains a little energy.

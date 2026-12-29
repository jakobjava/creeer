# ADR-0133: A blow does not tear what holds the struck joint

- **Status:** Built, 2026-12-24. Not yet played by the user.
- **Context:** the user, 2026-12-24: "when i hit the table with the scribe the table behaves completely weirdly (and if a drag it too it completely bugs)". Played again by script: an 80 g scribe tore a batten off the bench with "29.0 kN of pull", and the drawn bench swung metres aside and back.

## Prior work

- **Converge, don't truncate** (our ADR-0004): a step cut off early can hold energy that was never there. It was broken for piles (25 rounds at most with three or more loose things, G2), and that is where this came from.
- **Where an implicit step's search starts** is free, the minimum does not depend on it: position-based and projective solvers start from the free motion (Bouaziz et al., *Projective Dynamics*, 2014); incremental-potential solvers start from the last state, which cannot be torn apart (Li et al., *Incremental Potential Contact*, 2020). **Taken**: the second, where the first says nothing.

(From what is known of these works, not from pages checked again.)

## What was wrong

1. **A blow gives one joint its speed as if nothing held it.** At 2.5 m/s the solver's search began 4 cm away, torn from every nail, where the joint goes less than a tenth of a millimetre. With the board, the saw and the knife lying on the bench the search is cut off after 25 rounds: half way back. What was left in the joints (up to 35 kJ from a blow of 2 J) broke them. The same before ADR-0131.
2. **The struck joint's own spin (40 rad/s) had the whole bench stepped six times in the tick**, as if the bench turned so.
3. **The bench is drawn from its first joint**, a stub of 17 g. Flung about, it took the whole drawn bench along; and a piece come off was told to the players up to six ticks later.
4. **Holding the button on the bench with the scribe struck it again and again**, as an axe goes on chopping. That was the "drag".

## Decision

1. **After a blow the search starts where the step's energy is lower**: at the prediction or where the step began (`structure/start.rs`). So on in the steps after it, until one is solved to its end. All other motion is as it was, to the last bit.
2. **A joint's spin asks for shorter steps only as far as what holds it turns with it** (`world/turn.rs`). What did turn is still checked after the step.
3. **A piece come off is told in the same tick** (`replicate.rs`).
4. **A pointed tool held on something it can work no stroke on taps once.** Drawn on from there to a board, it marks the board.

## Measured

Eight places on the bench top struck with the scribe, the board and tools lying on it:

| | before | now |
|---|---|---|
| Most a joint carried | 90 kN | 13 N |
| Pieces come off | up to 2 | none |
| Struck with 2 to 8 N s (up to 850 J; the scribe gives 0.4) | burst, into dozens of pieces at worst | whole |
| Struck with 12 and 20 N s (2 to 5 kJ into one spot) | the same | whole at three places, a top slab broken at the fourth |
| The tick of the blow, and the two after it (ms) | 80 / 40 / 6 | 19 to 35 / 14 / 4 |

## Measured and rejected

| Tried | Result |
|---|---|
| The better start in every step | A tumbling steel frame drifted 1.02 % in energy (limit 1 %), and a sagging board's rounds changed: smooth motion has the better start already |
| ... only where the prediction costs more than all the motion's energy | The same: in stiff steel every prediction does |
| ... only in the step of the blow | 0.2 J given became 24 J in the steps after, which were cut off too |
| ... in every step after one cut off, blow or not | The blank jammed against the bench hook slipped at another push (held 52 N, 92 before): nothing had struck it |
| Keeping what the plastic laws guessed at the torn place | A sound bench top broke, untouched |
| A step cut off that gained energy made again, whole | No better in the hard blows; up to 4 times the rounds; the holdfast's overlaps then drew nails (157 N left in a joint) |

## Left open

**Closed by ADR-0135**: 4 ms. As it was then: **The tick of a blow takes 19 to 35 ms (budget 5)**: the things on the bench rattle, and each of the four solves runs to its 25 rounds. Its test is there, ignored (`tick_budget_a_bench_struck_with_things_on_it`). To try: the rattling things solved apart from the bench in the step of the blow.

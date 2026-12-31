# ADR-0164: The solver keeps its memory and makes nothing twice

- **Status:** Built, 2026-12-31.
- **Context:** a blow on a bench with things on it took 4.6 to 5.3 ms of the 5 ms a tick may take, and went over it whenever anything else ran on the PC ([ADR-0135](0135-a-blow-on-a-laden-bench-in-five-milliseconds.md), "The margin is thin"). [ADR-0163](0163-fewer-matrices-in-a-blow.md) tried fewer matrices, and a bench test failed with it.
- **Rule for this work:** not one bit of the motion may change. A fingerprint of every body is compared after each of 1,686 ticks of the bench tests; the limit and what the tests do stay as they were.
- **Builds on:** `sparse/`, `structure/`, new `kept.rs`; `creeer_sim/src/items/kit.rs`.

## Prior work

Not looked up for this: keeping freed arrays for the next use (a pool), sharing what does not change and copying it only on writing, and starting a triangular solve at the first entry that is not zero are all long-known ways. What was to be found out was where the time goes here, by measuring.

## Where the time went

In the worst tick, two half-steps of 16 rounds in all:

- **Memory.** Some 700 large arrays, 6.2 MB. Windows gives a large block back as soon as it is freed and gets it anew page by page: 300 to 400 page faults in the tick, about 0.5 ms.
- **Things made and thrown away.** A system of the loose bodies' own was analysed and factored at each start, and dropped when the joint solve took them all. The structures' matrices were copied for the draft step though it only reads them. The whole table of materials was copied each tick for the heat (1,100 of 5,000 allocations).
- **Sums with zeros.** The answers to a unit push at a node were worked out from the first row, though all before that node's own is zero. A member's matrix was turned with all 36 places, though 10 of them can be other than zero.
- **Code the compiler did badly.** The same 6 by 6 product took twice as long in one caller as in another.

## Decision

1. **`kept.rs`:** arrays of 8 to 512 kB for matrices and their answers come from a store and go back to it, 64 of each kind at most. They come empty: nothing of what one held is seen by the next.
2. **A factored matrix is shared** (`Arc`) between a structure and its copies, and made new when it changes.
3. **The loose bodies' own system is made only if the joint solve does not take them.**
4. **The unit answers start at the first block that is not zero**, and flows and tables are built when first asked for.
5. **The 6 by 6 product is written out in four lanes and two.**
6. **`creeer_physics` is compiled as one unit in tests too**, as the shipped game is.

## Measured

Middle values of 12 runs by turns with the version before (which had point 6 already), agents paused, ms:

| | Before | Now |
|---|---|---|
| Worst tick | 5.05 | 4.23 |
| The next | 4.17 | 3.59 |
| All ticks of the test together | 94.9 | 79.9 |

The matrix of 19 joints that each round factors: 26 before, 14 microseconds now.

## Measured and rejected

| Tried | Result |
|---|---|
| Windows' newer heap (`SegmentHeap`, in the manifest) | No faster: 4.7 to 5.3 ms beside 4.7 to 6.8 |
| An allocator that never gives memory back, for the whole program | 0.2 to 0.5 ms won, but it hoards; `kept.rs` wins the same for the few arrays that matter |
| Arrays kept in each thread, or by each solver | The steps run on other threads each time, and copies held on to them: no gain in the worst tick |
| The 6 by 6 product in eight lanes, or with AVX-512 | Slower: 23 and 46 to 58 ns beside 14 to 16 |
| The inverse with its columns turned beforehand | 29 microseconds beside 26 |

## Next

- Finding contacts (0.2 ms) and setting up the search (0.4 ms, twice) are the largest single parts left.
- Contacts still make many small arrays in every round.

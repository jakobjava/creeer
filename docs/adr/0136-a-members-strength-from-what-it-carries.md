# ADR-0136: A member's strength comes from what it carries, not from a forecast

- **Status:** Built, 2026-12-24.
- **Context:** the bow saw laid down on the bench broke a sound top slab, "when struck (0.0 kN·m bending the moment before)", in about half of the plays of the real game. The builds before ADR-0133 did it too.

## Prior work

- EN 1993-1-1 §6.2.9 and our ADR-0005: what a member carries along itself lessens the bending it can take, by the force that is really in it.
- Lagged (semi-implicit) coupling, usual in plasticity codes: a quantity that couples two flows is held for the step at its value where the step began. **Taken**: it is what our own comments said was done.

(From what is known, not from pages checked again.)

## What was wrong

The lessening was worked out at x̂, the point the step measures its speeds from. That lies ahead of the step's start by a third of the last step's change. A nailed slab has ends 12.5 mm long. Ahead by 0.043 mm, such an end seems pressed with 230 kN, more than the 145 kN it can take at all: nothing is left for bending, and spruce, which breaks without bending first, broke under the first newton metre. In truth it carried 1.3 kN. The solve itself was sound: ended in 7 rounds, a few millijoules in the whole bench.

The pull a joint's nails hold, lessened by what they carry across, was worked out at x̂ too.

## Decision

Both come from the member's measures where the step began (`Work::s_start`, `StepFlows::start`). Dashpots go on measuring from x̂, as they must.

## Measured

| | before | now |
|---|---|---|
| The saw laid at 8 places among the board and tools: slabs broken | at 4 | none |
| A steel frame struck until it yields, against steps 64 times finer | 0.1 to 43.7 mm off, by the blow | the same within 0.4 mm |

The pinned state of a struck steel frame changed (`dynamics_tests.rs`); with x̂ the old value came back exactly.

## Measured and rejected

| Tried | Result |
|---|---|
| Looking for it in the solver (as in ADR-0133): cut-off solves, energy gained | Not there: the step it broke in had ended well and gained nothing |

## Left open

A force that rises from nothing to its full size within one step lessens the bending only from the next step on (1/60 s later).

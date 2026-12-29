# ADR-0138: A knife lies slantwise in the fist

- **Status:** Built, 2026-12-24. Not yet played by the user.
- **Context:** the user on the knife (ADR-0130): "the way the hand is 'holding' the knife looks really bad (it is just wrong)". Black dashes in the shaved wood were seen in the same picture.

## What was wrong

1. Every handle lay square across the fist, a hammer's hold. A knife then stands off the forearm like a branch.
2. To ease the arm the handle was tilted across the palm by up to 34 degrees, but the fingers stayed closed for a square one: it ran through them.
3. A round handle was drawn as a square block if its tool had a blade. Its corners came out between the fingers.
4. The low steps beside a shaved strip (ADR-0137), under a pixel high, were lit halfway as upright walls: nearly black against the wood.

5. Found on the way: at the far end of a saw's stroke the hand stopped up to 10 cm short of the handle, an empty fist beside it. The arm is not that long, and the body stood upright.

## Prior work

Looked up 2026-12-24, search summaries only.

- **Carving:** in the forehand grip all fingers curl round the handle, wrist and elbow firm, the push from the shoulder (Woodcarving Illustrated and others). Other holds lay the thumb on the blade's back; those are for short cuts, helped by the other hand.
- **Hands:** Napier (1956) parts power grips, the thing pressed into the palm, from precision ones. **No source found gives the angle at which a knife lies across the palm. The 35 degrees below are judged by eye from pictures of seven placements.**

## Decision

1. **`Hold::Slant`** (`animate/hands_slant.rs`): the handle goes from the heel of the palm out over the index finger's root, 35 degrees off square, its butt a little off the palm on the heel's pads. The fingers and thumb close on it as it lies there.
2. **The hand sits 2 cm back from the handle's middle**: the butt ends in the palm, and the blade and the cut line stay in sight.
3. **What decides it is the tool's shape**: all its parts in line with the handle (`people_held::carried`), at the work and carried. An axe or a hammer is held square, as before. A scribe is carried so, and drawn with as a pencil is held (ADR-0134).
4. **Round bars are drawn round in the hand**, whatever else the tool has.
5. **The arm looks for its ease only round the handle**, no more across the palm.
6. **Low steps are lit nearly as the face.**
7. **What the arm does not reach, the trunk leans after** (`working.rs`, `bent_after`): from the hips, only as far as needed, at most 34 degrees, with the shoulder's range counted. Drawing only: the eyes, the tool and the cut stay where they were.

TO ADD A TOOL: nothing here names one.

## Measured

| | |
|---|---|
| Sleeves over the cut (within 14 degrees), 26 ways of the handle, at worst | 2 %; 4 % before |
| Within 40 degrees, at worst | 15 %, as before |
| Joints of the arms past a person's range | none |
| Fingers on handles 22, 27 and 32 mm thick (test) | on it within 1 mm, the little one up to 2 mm short, bent as far as it goes; none in it |
| A saw's upright handle 25 to 65 cm ahead (test) | the hand within 1 mm; the trunk upright to 40 cm, then evenly to 29 degrees |

## Measured and rejected

| Tried | Result |
|---|---|
| The handle at the index finger's very root | no room to close: that finger pointed out along the blade |
| 26 degrees, 43 degrees | still a hammer's hold; the butt in the wrist |
| The hand at the handle's middle | butt through the glove's strap, half the blade hidden |
| Low steps lit wholly as the face | no black, but the cut's edge could not be seen |

## Left open

- With the handle over the board and the blade flat, the fingers under it are in the wood: a real hand would have to raise the handle or work beside the edge.
- Something set down on the far side of the bench is still out of reach: the hand stops short of it, by up to 23 cm in one play (41 cm before the lean).
- One hold only: no thumb on the blade's back, no pull cut.

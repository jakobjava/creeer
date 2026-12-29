# ADR-0132: The shoulders lean in with the eyes

- **Status:** Built, 2026-12-24. Not yet played by the user. The way the hand holds the handle, and the tilt of it across the palm: replaced by ADR-0138.
- **Context:** the user, with two pictures of the knife at work: "the hands and the arm block the view sometimes a bit too much (dont remove them completly, it is good for the immersion)". Seen from the board's end the sleeves filled half the picture and met over the cut. The eyes leant in to the work (ADR-0129, 0130), but the arms still came from a body standing upright: its shoulders were above the eyes and the sleeves came down past them.

## Prior work

- **Placing an elbow.** Tolani, Goswami and Badler 2000 (already ours, ADR-0128): the elbow goes round the line from shoulder to wrist to where the joints strain least. **Taken** a step further: the hand settles on its handle the same way.
- **First-person arms in games** are commonly drawn from a rig fixed to the camera, not from the body. **Half taken**: the shoulders go with the eyes, but the hands stay on the real tool and the real wood.

(From what is known, not from pages checked again.)

## Decision

1. **The shoulders come along** (`animate/working.rs::leant`): 12 cm under and 19 cm behind the eyes, the trunk bent over 40 degrees. The arms are reached from there and come in from the lower corners. Only the player's own view: seen from outside the body stands as it did.
2. **The hand settles on the handle**: how far round it, and how slantwise it lies across the palm, are chosen where the arm strains least with the elbow low. All places are tried at first, then a few a frame.
3. **The left hand keeps clear and keeps still** (`work_push.rs::steadies`): 12 cm from the blade, its forearm as far from the other hand. It stays where it holds the wood until the blade comes near or goes far.
4. **Turned far round, the knife is taken the other way round**: the wheel turns the edge freely, and when its handle would point away the hand takes it from the other side. The edge lies and faces as it did.
5. **The upper arms are drawn again** close to the work: the shoulder is behind the eyes, so no torn sleeve edge is seen.
6. The saw is as it was: only a blade that is pushed uses this.

TO ADD A TOOL: nothing here names one. What is worked close to the eyes sets `Work::leans`.

## Measured

`animate/working_tests.rs`, the handle pointing 26 ways:

| Hidden by the sleeves | Shoulders leant in | Body standing |
|---|---|---|
| Within 14 degrees of the cut, at worst | 4 % | 18 % |
| Within 40 degrees, at worst | 15 % | 24 % |

(The standing body there already has the new places for the hands; before, both arms crossed the cut as well.) No joint of the arms goes past a person's range.

## Measured and rejected

| Tried | Result |
|---|---|
| Shoulders 17 cm under and 14 cm behind the eyes | the sleeves small, but the wrist bent to its limit nearly everywhere, elbows 15 cm under the bench's top |
| Shoulders level with the eyes, 25 cm behind | easy wrists; the left sleeve filled a quarter of the picture again |
| The hand settling round the handle only | with the handle toward the player the forearm came straight across the board; weighing a high elbow up to four times more changed nothing: no other place was easy |
| All places tried every frame | about half a millisecond a frame |
| The left hand on the bench beside a narrow board | the client's wood under the hand is loose pieces only; it goes past the blade on the board instead |

## Left open

- With the handle straight toward the player the fist lies over part of the board's near edge.

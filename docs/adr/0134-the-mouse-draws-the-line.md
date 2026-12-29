# ADR-0134: The mouse draws the line

- **Status:** Built, 2026-12-24. Played 2026-12-25: "the thing you scribe (the line) disappears and then reappears", mended the same day (below).
- **Context:** a board is to be marked, then sawn along the mark. The scribe was still worked by turning the head (`app/drag_stream.rs`): no hand to be seen, the line where the look went. It is to go as the saw and the knife do (ADR-0129, 0130).

## Prior work

- **Holding a pencil.** The dynamic tripod: the handle against the side of the index finger's knuckle, thumb and index pads on it, the middle finger's side under it, the hand resting on its little finger's side. **Taken**, as a grip of the hand (`animate/hands_pinch.rs`).
- **Fewer points on a drawn path.** Reumann and Witkam's strip, and the "open window": go on from a point as long as all points passed lie near the straight way. **Taken** for what a client tells.
- **What a line lies on.** Cyrus and Beck's clipping of a line by a convex shape: used already for shavings (ADR-0130). **Taken** for the wood's edges, and for a line a cut crosses.

(From what is known, not from pages checked again.)

## Decision

1. **A point is an edge without length.** `Assembly::line_point` finds a point that draws lines, set in line with its handle and beyond it; `ItemLook::edge` tells the client, `Command::Stroke` carries where it went. No new message, no new save. An awl only pricks: it taps as before.
2. **The view** leans in as for the knife, but looks straight along the way the mouse goes, so a line drawn away from the player runs up the picture. It is still until the point is 5 cm off.
3. **Before it draws** a small thin cross lies on the wood where the tip will touch; gone while drawing. Not a line across the board: where the hand will go next is not known, and showing it would be a ruler nobody laid there (law 8).
4. **The line is where the tip went.** It starts when the tip is down, not before. The client tells it in parts nowhere more than 0.12 mm off the way, and draws it itself until the wood has it.
5. **On the server** (`world/drawn_on.rs`) each part is cut at the wood's own edges and kept as a mark. No matter goes, the bench is not woken, no farther at once than a hand goes.
6. **Two faults in the marks mended** (`solid/marks.rs`). A curve told in short parts became one straight line, up to centimetres off: now a mark goes on only while all of it stays within half a millimetre. A line that a cut crosses was kept or lost whole, by its middle: now each side keeps its own part. (This changes what `severed_fragments_inherit_only_the_marks_on_their_own_wood` expects: it held that the line is gone. The cut takes wood only from the line's middle, so its ends are still there.)
7. **Drawn 0.8 mm wide**, not 0.5: seen from the saw it was under a pixel and broke up into dashes.
8. **A tool of round bars only is drawn round and pointed in the hand**, as it is lying down. The saw and the knife, which have a blade, are drawn as before.
9. **What shows the place before leaning in, for the saw and the knife too, is worked out from where the eyes are in the picture** (`app/planet.rs`). It was worked out before the head had them: a cross lay a hand's breadth under the crosshair, on the board, while the bench was aimed at.

TO ADD A TOOL: a row in `data/tools.ron` with `mark` 0 or 2 and its head at the haft's end. Nothing here names one.

## Amended, 2026-12-25: a line never vanishes

Every part drawn was told with the whole board, within a budget of 32 kB a second. The more was on the board, the later a line came back: 3 ticks with 5 lines, 16 with 200, and on. The client drew its own for 20 ticks only, then nothing until the board came. It also let go of its own at the next line's beginning.

1. **Only the new marks are told** (`ServerMessage::Marks`, protocol 71), from the first new one on, for a shape revision; what does not follow is asked for whole. A line on a piece of something built comes too: it was never told before.
2. **What is told stays drawn until the wood has all of it** (`work_sent.rs`), and gives up only after 5 s, when it was refused.

| 640 parts drawn in 22 s, up to 216 lines on the board | Before | Now |
|---|---|---|
| A part is on the wood after | 3 to 16 ticks, rising with the lines | 2 to 7 ticks, however many |
| Bytes for one part | the board, 49 more for every line | about 120 at most |
| Told / on the wood | | 1219 / 1209 mm (corners under half a millimetre joined) |

## Measured

| | |
|---|---|
| Drawn from before the near edge to past the far one (test) | one mark, edge to edge within 0.5 mm |
| A curve of 4 cm radius (test) | nowhere more than 0.7 mm off, no gaps |
| Hidden by the sleeves within 14 degrees of the tip / within 40 (25 places) | none / 16 % at most (limits 5 and 17, the saw's). Before the eyes have come after a point 8.5 cm off: 5 and 17 % |
| The arms' joints past a person's range | none |
| Drawing for some seconds on the bench (test) | tick 0.3 ms, 0.9 at worst (limit 5); a part told 0.03 ms |

## Measured and rejected

| Tried | Result |
|---|---|
| Held in the fist, as the knife | not tried: nobody draws a line so |
| The hand's turn round the handle from the way the arm comes, as a blade's | near the board's near edge the arm comes along the handle: the hand turned over on top of it, thumb down in the bench |
| The eyes 10 cm to the left, looking at the tip | the picture stood 25 degrees askew: the mouse pushed up drew a line up and to the left |
| The fingers 2 and 4 cm behind the handle's front | the thumb hid the tip; at 5.5 cm it is seen |
| Its pieces drawn as boxes | a square post, its point a square peg |

## Left open

- **Straight only as the hand is.** No ruler, no snapping. A straight edge or a square laid on the board, which the point then runs along, is a thing to build.
- The mark is not felt by the saw: one saws along it by eye. Played so: marked, laid down, saw taken, cut a few millimetres beside the line, which stays in sight.
- **Upright faces** (a sawn end) lean in by the knife's rule and are tested as far as how the handle leans; no play has marked one.
- A press on the bench is one tap. A line begun there no longer goes on over the board (it did after ADR-0133).
- The dividers and the awl still go the old way (`app/drag_stream.rs`).
- One solid keeps 2048 marks; after that nothing more is drawn, and it is not said.

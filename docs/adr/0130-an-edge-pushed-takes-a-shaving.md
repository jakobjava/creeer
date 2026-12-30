# ADR-0130: An edge pushed over the wood takes a shaving

- **Status:** Built, 2026-12-24. How strips add up, how thick one gets and how they are drawn: changed by [ADR-0137](0137-the-edge-rides-on-the-wood-as-it-is.md).
- **Context:** the knife cut "completely random": every tick of a stroke was sized as a wedge driven in, a split of about 0.2 m. After the saw (ADR-0129, approved) the knife is next: *smooth the sawn end*. A push must take wood only where the edge goes, and show it at once.

## Prior work

- **Cutting with separation work.** Atkins, *The Science and Engineering of Cutting* (2009): the push over the engaged edge pays for new surface R and for the chip's shear on Merchant's plane (ch. 3); slid along itself as it is pushed, an edge needs less push (slice-push ratio, ch. 5). **Taken**, with R and the shear strength from the wood's own law, mixed by how much the face severs the fibres.
- **Games.** None found that sizes a shaving from a push; the ones looked at for ADR-0129 cut by a click.

(From what is known of the book, not from a page checked again.)

## Decision

1. **Which edge is pushed is the item's shape** (`items/assembly.rs::pushed_edge`): a blade set in line with its handle, wholly beyond it. An axe is not, and still swings. No tool is named. `DrawnEdge::pushed` tells the client.
2. **How thick** (`solid/work/shave.rs`): t = (F/w*Q - R)/(tau*gamma), with F = 200 N (`carry::PUSHED_FORCE`), w the edge's length on the wood, dullness in R, at most 0.5 mm. No push left over: no cut, and the hand is told to bite less.
3. **Where** (`solid/shaved.rs`): a stroke leaves a strip, where the edge was and how deep. The solid's cells do not change until a whole face has gone down 20 um or more (then the face is lowered), or a hollow is 0.8 mm deep. It never splits, and never parts the piece: a lip left standing stays on. Mass goes as shavings laid below. Saved (version 40).
4. **Told, not guessed.** `Stroke::swept` (protocol 70): how far the edge went since last told. The server caps it at a hand's speed and checks reach.
5. **A strip alone does not wake the bench**: no matter has gone, only the look of a face is new.
6. **In the hand** (`work_push.rs`): the blade lies 12 degrees off the face, its edge facing the way it is pushed; the start of a push says which way and the hand turns it over. Pushed back within a stroke it slides. A push goes on to where the hand went, also when the button is let go first. The edge is laid across the face's narrow way.
7. **On a face that stands upright** the mouse's up is up. The player steps up first, then looks from the left past the fist. With a pushed blade the chest is not drawn (`people.rs::shown_at_work`): it hid the wood. (The arms: ADR-0132.)

## Measured

| | |
|---|---|
| Spruce, 200 N, sharp: end grain 22 mm wide / 60 mm / 90 mm | 0.33 mm / none (0.08 sliced 1:1) / none |
| Face along the grain, 90 mm wide | 0.28 mm |
| Ten strokes over a sawn end (test) | 3.2 mm off, still one flat face, one piece |
| Twelve strokes in the real game | 3.7 g off, the end clean after the first |
| The whole job in the real game: saw through, lay the saw down, take the knife, six strokes over the sawn end | 1.5 g off, one piece, the end clean |
| Handling one push (test) | 0.2 ms at most |
| The step in which a layer comes off (test) | **26 ms at worst, over the 5 ms budget**: see below |

## Measured and rejected

| Tried | Result |
|---|---|
| A thin plane cut per pass | `SLIVER_VOL` (2 cm3) sweeps what is left of the layer away as dust |
| Every push told as a cut | woke the bench each time: 15 to 26 ms a step |
| A deep hollow lowered whatever is beside it | parted a 1 g lip; the board got a new identity in the middle of a stroke |
| Blade down, the fist above the board | the wrist cannot; the hand stopped beside the handle |
| Eyes low and close, the whole body drawn | inside the jacket; sleeves over the cut |
| Upper arms drawn, chest not | an open shoulder beside the eye (until the shoulders came along, ADR-0132) |
| Contact stiffness made again after every search step cut short (`minimise.rs`; [patch](0130/stiffness-again-after-a-cut-step.patch)) | knife on the bench: worst 9.4 to 8.8 ms, median 2.0 to 3.0; without it: worst 5.8 to 8.4. It moves the cost and does not mend the cause |
| The search's history dropped with it; the bench's matrix made again too | median 3.1 and 4.1 ms, worst 13 and 24 (each run beside the others) |

## Left open

Nothing. **What lies on a bench strained the solve**, and is mended in [ADR-0131](0131-what-lies-on-a-bench-is-solved-with-it.md). The cause guessed here (a joint's turns missing from the matrix) was the smaller half: half of every face's push was missing too. The step in which a layer comes off now takes under 5 ms.

## Amended 2026-12-25: held, it goes with the hand along itself too

The user: "if i click with the knife in my hand to cut the board the game freezes", "only during the click". The game ran on; the knife stood still. Held, it waited for the first 2.5 mm across itself, which say which way it is pushed. Moved along its own length it had 0.0 mm of the hand's way, and jumped 33 mm as the button was let go (from 5 of 6 places round the bench). Now it slides along itself at once, and only the way across waits; what it slid before a push is no part of the shaving. Test: `a_knife_held_down_goes_with_the_hand_along_itself_too`.

## Amended 2026-12-25: the blade is always with the hand

The user: "sometimes the knife and the hand moves very jittery if you do quick cuts, it almost feels like the hand is lagging". Letting go, the blade first finished its stroke while the hand's way back waited, or was thrown away; then it was made up for in one jump of 24 mm. After eight quick cuts it was 300 mm off. Now the blade follows the hand at every moment, pressed or not. As the button is let go, the rest of the stroke is told to the server at once, up to where the hand let go. The elbow no longer steps by 0.1 rad: the least strain between two places is found by a parabola (`animate/arms.rs`).

Measured over quick cuts of 55 mm: at most 8 mm behind the hand, 0 mm off at the end. Test: `a_knife_stays_with_a_quick_hand`.

**Amended 2026-12-30:** a knife whose edge lies across a piece that stands takes one shaving, laid out as it bites ([ADR-0160](0160-a-knife-takes-one-smooth-shaving.md)). This one holds for the middle of a broad face and for wood that lies flat.

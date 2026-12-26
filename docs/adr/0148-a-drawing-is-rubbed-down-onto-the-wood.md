# ADR-0148: A drawing is rubbed down onto the wood

- **Status:** Built, 2026-12-26. Approved by the user the same day ("great job, works perfectly").
- **Context:** the user, 2026-12-25: "havent you forgotten to integrate the pen and paper system to build things like cogs?" The pad (ADR-0044), the paper sheet and pricking through it (ADR-0105) were there, but did not make a way one could go. This is the first part of it: from the pad to the lines on the wood. Cutting out comes next.

## What was wrong

Played by script from the pad to the bench:

- The pad opened on a footbridge, grey under its own shade, the crosshair, prompts and panels lying over it.
- "Print" put the sheet where the crosshair happened to be, on the ground or the bench.
- The sheet looked like timber and was called "block", in the hand "flake", and one was offered to nail it. A column of eight prompts covered it.
- The lines came onto the wood only by pricking, point by point, with an awl still used the way the user had rejected.

## Prior work

How woodworkers bring a pattern onto wood ([Tools for Working Wood](https://toolsforworkingwood.com/store/blog/608/title/Transferring%20Patterns%20to%20Wood%20%20and%20Other%20News), [Rapid Resizer](https://www.rapidresizer.com/home/2018/10/26/updated-design-transfer-methods), [L. S. Irish](https://lsirish.com/working-with-your-patterns/transferring-the-pattern)):

| Way | For us |
|---|---|
| Charcoal or soft pencil on the paper, **rubbed down** onto the wood | Quick, needs nothing but the drawing, shows the whole outline. Chosen |
| Retrace over graphite paper | Each line drawn twice, and by a mouse less well the second time |
| Prick through | Exact points; kept as it was, right for centres |
| Glue the paper on and cut both | Needs glue and a sheet that is cut with the wood; the usual way for [gears](https://woodgears.ca/gear_cutting/template). Later, if wanted |

Marks on a solid, a stroke told by the client, the palm of a hand lying on something: ADR-0089, ADR-0134, ADR-0128.

## Decision

1. **The sheet comes into the hands** that drew it, lying square to them ("Take the sheet"). With full hands it lies at their feet. It is laid down as anything is, with G.
2. **It is drawn in soft charcoal** (a mark of its own, style 3): lines 1.6 mm wide, seen from standing height. The hole in the middle is on it too.
3. **An empty hand rubs it down.** A click on a sheet with lines on it, the hands empty, leans in; the palm goes where the mouse goes (`work_palm.rs`), the left hand holds the sheet. Button held, what of the lines the hand presses comes off onto what is beneath, there and nowhere else (`world/rub.rs`). It is `Command::Stroke` with nothing in hand: no new message.
4. **One sees what is done:** the lines smudge where they were rubbed (style 4), and stay so.
5. **General:** any thin sheet (at most 3 mm, by its shape), any lines on it, any solid under it. Nothing knows of gears or paper.
6. **The pad** has white paper and nothing over it; at a bench it opens on an empty page with the pen for parts in hand.
7. A bench with a blank 320 mm square: `creeer_client --drawing`.

The way the lines go through is made simple: they come off whichever side of the sheet is down, as if the charcoal struck through thin paper, and as often as one likes.

## Measured

| | |
|---|---|
| Rubbed all over: length of the lines on the wood against the drawing | within 1 % |
| Farthest a line lies from the drawn one | under 0.3 mm |
| Rubbed again: lines laid twice | none |
| A part of a stroke, at most | 0.2 ms of the 5 ms a tick has |
| Marks on the blank for a twelve-toothed cog, its hole and centre | about 110 of the 2048 it can carry |

Tests: `rub_tests.rs`, `solid/traced.rs`, `an_empty_hand_lies_flat_on_what_it_rubs`, and the whole way through client and server, `a_drawing_goes_from_the_pad_onto_the_wood`.

## Measured and rejected

| Tried | Result |
|---|---|
| Lines as wide as a scribe's (0.8 mm) | broke up into dashes on the wood from standing height |
| The drawing as it is, nothing seen of the rubbing | one had to lift the sheet to know what was done |
| Splitting the drawing's own lines where they were rubbed | parts no longer met those already on the wood; the smudge is laid over them instead |
| The sheet laid by the shortest turn to level | came to lie askew to the player, its corners off the blank |

## Limits

- The sheet does not slip under the hand, nor is it bent or torn: it is a stiff board 1 mm thick.
- Only parts drawn with Carve (gears, cams, wheels) can be taken off the pad; timbers drawn with the pen are staked out in the world.
- The sheet is made of nothing (creative servers only), as before: no paper is made yet.

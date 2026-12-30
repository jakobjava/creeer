# ADR-0129: The mouse moves the tool

- **Status:** Built for the saw, 2026-12-23; **played and approved by the user 2026-12-24** ("this feels exceptional"): the standard for every other tool. The knife: ADR-0130.
- **Context:** the user's recording, 2026-12-23: cuts "completely random", "absolutely no control", "the natural motion is not translated into some mouse motion, there is no visual feedback", the table "refused to pick something". Decided with them: the mouse moves the tool, the view leans in by itself, cuts only where the blade is, a line on the wood shows where it will cut, things stay in the hands, looks later. Plan: `docs/milestones/one-board-plan.md`.
- **Amends** principle 13 (no magic HUD knowledge) for the held tool only: the line is where its blade is.
- **Replaces** the streamed aim of a stroke (`app/drag_stream.rs`) for any tool with a straight cutting edge. The old bench view stays for tools without one.

## Prior work

- **Games.** *Woodwork Simulator* (prototype): the saw hovers over the board and projects a line where the cut will go; one click cuts. *Attach-Mend*: hold the right button to line up an overlay, click to cut. **Taken:** the line before the cut. Not taken: the cut made by a click; the user wants the motion.
- **Resistance without a force.** The speed of a cursor over an area is what most decides how resistant it feels (Kawabe, Ujitoko, Yokosaka and Kuroki, Front. Psychol. 2021, keys). Shown motion may differ from the hand's by 0.7 to 3.5 times unnoticed (Weiss et al., CHI 2023, for pressing on stiffness). Not used yet: the saw's weight is to be judged by the user first.
- **How people saw.** 2.0 (0.4) Hz whatever the condition (Starke and Baber, PLOS ONE 2017, e0173281).

(From search summaries and abstracts, not the full papers.)

## Decision

1. **The edge is the item's.** `items/assembly.rs::drawn_edge` finds the straight cutting edge of whatever is held and `ItemLook::edge` tells the client. No tool is named anywhere.
2. **Lean in.** A click on a solid with such a thing in hand: the body steps up, the eyes go close, the edge is laid on the wood (`work_view.rs`). The mouse says where, the wheel turns it, a walking key steps back.
3. **The line** is where the edge will go in, drawn on the wood, gone while cutting. (Amended by ADR-0146: with the button up it is there again.)
4. **A stroke is told, not guessed.** `Command::Stroke` (protocol 69) carries the edge's direction and how far it was drawn. The server caps the travel at a hand's speed (3 m/s) and pays the cut with 100 N along it (`carry::DRAWN_FORCE`; 100 W at 1 m/s), into the band of ADR-0126. The kerf then guides the blade.
5. **Taking and laying down.** A thing is taken anywhere within its outline (the hole of a bow saw too); a bench is never taken by mistake. A tool lying as high as the hip is lifted off before it is drawn to the side (`Carry.lift`) and laid flat where aimed by a hand's path: up, over, down (`client/laying.rs`), pressing with at most 40 N beyond its weight (`carry::LAID_WITH`).
6. **Nothing breaks on the solver's error** (`group.rs`, `plastic.rs`). In a step that ran out of iterations nothing yields or breaks. In one whose search ended over 100 tolerances short of the minimum (`STALLED`) brittle members, which can only break, are left alone; what can flow still flows. The motion is as before; what is truly overloaded breaks in the next step that is finished.

## Measured

| | Before | Now |
|---|---|---|
| Board sawn through (test) | ragged, at random | 3.1 m of strokes, one clean cut |
| A cut; the worst step while sawing (test, alone) | | 0.2 ms; 2.4 ms |
| Laying a saw on the bench and taking it again, three times over, five aims (real game) | bench broke in 4 of 5 runs; with the light hand alone in at least 3 of 20 | 0 of 18 |
| Taking the saw off the bench, eight places (test) | 2 caught on something | none |

## Measured and rejected

| Tried | Result |
|---|---|
| Yield and break on any step | a 0.78 kg board broke the bench: a 12 mm stub of plank past its nail turned 3 mrad by an unfinished solve |
| A nail near a plank's end moved to the end (no stubs) | worse: battens and planks broke in every run |
| Taking by a ring of rays round the crosshair | misses thin frames; the outline does not |
| The bench view opened by Take | took the bench or the view, not the saw |
| A tool steered by its haft | swung about for a second |
| A straight pull to the hip, or to the spot | caught on the bench: 0.46 and 0.94 m short |
| Laying down with an arm's full strength | broke the bench hook's batten |
| Nothing at all yielding in a stalled step | a pole let go by its felled tree was flung 5 m up instead of falling |
| Every tool lifted first when taken | for a second it stays turned as it lay, and a blow struck then goes in at that angle: six tests of cutting and pricking failed. Now only from as high as the hip |
| A failed line search retried in each body's own direction, and else called not converged (`minimise.rs`): 495 to 981 steps a run ended over 10 tolerances short of the minimum, some by more than 0.1 m | far fewer such steps, 286 physics tests passed, but four of play failed: a blank slid from the bench hook (1 N held), the bellows pumped nothing, legs pressed a deck with 1.8 times their weight. **The fault is real and open** |
| Eyes set off along the look | the hand left the handle; now along the blade |

## Left open

Marking; the saw's weight and sound; steps the solver calls finished too early (`docs/future-improvements.md`).

**Amended 2026-12-30:** at a piece that stands in a vice a saw is held in the hand and stopped by the wood, not laid by it ([ADR-0159](0159-a-saw-is-held-in-the-hand.md)).

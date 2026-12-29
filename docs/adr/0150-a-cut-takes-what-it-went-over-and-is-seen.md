# ADR-0150: A cut takes what it went over, no more and no less, and is seen

- **Status:** Built, 2026-12-26. Played the same day: "feels pretty good, i want to continue for now". Amended by ADR-0151 (points 1 and 5).
- **Context:** the user, 2026-12-26, on the first gap sawn in the vice (ADR-0149): "feels pretty good but the tool feels needs some work (and the logic of where it cuts). the saw cuts way to quick and it feels like if there is only a bit left until a piece gets seperated it jumps to that place and the piece comes off. this is like a teleportation and it sometimes ruins what you are working on. the knife seems to struggle when cutting something which is not horiztontal (like a side of a cog tooth). the line which is suppose to show where it cuts disappears, you cant move the hand around freely (it gets stuck) and i dont think any material is removed. please make the system better at handling the creation of complex parts and the camera should always be in a position wher you can see what one is doing."

## Prior work

| Found | For us |
|---|---|
| A good hand saw is through 38 mm of softwood in under 20 s ([Testix](https://testix.co.uk/test/best-hand-saw)); long, easy strokes ([Fine Homebuilding](https://www.finehomebuilding.com/project-guides/framing/cutting-with-a-handsaw)) | Our 12 cm by 22 mm board took 3 s. Now 12 to 15 s |
| Paring: light slices, the blade flat on the face, one hand guides it ([Woodcraft](https://www.woodcraft.com/blogs/woodcarving/using-chisels), [Lee Valley](https://www.leevalley.com/en-us/discover/woodworking/2020/may/using-a-bench-chisel), [Fine Woodworking](https://finewoodworking.com/1987/06/01/paring-chisel-basics)) | A push takes about 0.3 mm off a tooth's side, all along its way |
| Slivers are merged into neighbours in meshing (ADR-0057, rule g) | Merged, yes; never taken away while something hangs on them |

Not found: the force of a hand on a bow saw's blade in newtons, measured. Ours is set by the pace.

## Decision

1. **Wood goes only where a blade was** (`solid/settle.rs`; amends rule g of ADR-0057 for a kerf and a push, `SolidCut::Kerf` and `pared`). A cell under 2 cm3 is merged with a neighbour if they make one, else it **stays**, down to 1 mm3. Only a film under 0.1 mm thick is dust, and fuzz under 0.5 mm that nothing hangs on. Before, everything under 2 cm3 was dropped: the last bit that held a piece went by itself, which was the saw's "teleportation". Blows, bores, hollows and castings keep the old rule, but they leave alone what was small before them. A **built member** keeps it too, under any saw (`settle_member`): its structure is as strong all along as its thinnest place, so hanging by 3 cm2 it twisted right round.
2. **The saw's pace**: `DRAWN_FORCE` 40 N, out and back averaged. A bite is priced by all the wood under the blade, not by the width at its highest place (`stroke.rs`, `Under`).
3. **Through, the saw stops** (`stops_through`): as a piece comes off, the hand rests until the button is pressed anew, and the blade does not drop into the gap. The rest of that stroke moves nothing: it pushed the saw 20 cm off the wood.
   A blade also cuts when its middle is off the wood and another part of it on (it showed its line and took nothing).
4. **A face is looked for from right beside it** (`SolidBody::face_at`), from 0.5 mm off outward, on client and server alike. It was looked for from 25 cm (client) and 45 cm (server) off: in a gap that met the next tooth's back. No line, a hand that stuck, nothing removed: one cause.
5. **A push over a face no wider than the edge is long is gone from the wood when the push is over** (`solid/pared.rs`): exactly from one end of its way to the other. Neighbouring strips of one height grow together again. It is found again by the face it went over, not by where it ended: a hand pushes out past the wood, and there nothing was found, so nothing went.
6. **The eyes have a clear view** (`work_sight.rs`): from their own place if that shows the edge and the face around it; else as little round the work or higher as does. The next tooth, the fist on the handle, and no room for the body to stand there all count. The feet, the arm and the handle go with the eyes. The view moves only when the work has moved.
7. **What is put down between two cuts is put down** (`placing_follow.rs`; amends ADR-0144). Two rare faults, seen only when the whole job was played several times:
   - G let go during the last short step after a tool's place: nobody ended that step. The player walked on for ever with the saw bound to the hand. A step begun is now made and ended.
   - The crosshair on the side of a bench board, in the gap to the next: that seemed a place with something over it, and it was drawn in to the full vice, so the thing stayed in the hand. What is higher on both sides within 2 cm is a gap, whatever its depth.
8. **The line down a face is whole** (`work_wood.rs::line`; the user, 2026-12-26: "why cant i see the line all the way through?"). It was looked for from just before the wood's edge:
   - A piece stood a degree crooked was met there on its side, up to 25 cm down, and the line began at that place. A face that runs along with the cut is a side, not the top the line starts from.
   - Leant 45 degrees or more, the first look down the face passed over the edge, and there was no line at all. It starts inside the wood itself now.
   - Added 2026-12-29 (the user: "the line still sometimes disappears"): where a dash happened to end in a cut that crosses the line, the line ended there. Such a dash is drawn up to the cut now, and the line goes on past it to the foot of the wood. Test: `the_line_goes_on_past_cuts_that_cross_it` (144 lines, no more than 9 mm without; before, it ended at the cut).
   - Let go of in a cut, the first look went through the kerf, and there was none either. It goes on from the kerf's floor.
   Tests: `the_line_down_a_face_begins_at_its_edge` (588 lines, no more than 6 mm without), `the_line_of_a_cut_let_go_of_goes_on_from_its_floor`.

## Measured

| | |
|---|---|
| A 12 cm board | 12.1 m of strokes (was 3.1) |
| Two cuts leant to each other, the wedge comes off when their kerfs meet | 2.8 / 2.0 / 6.3 mm before their middles cross: the kerf's own width |
| 35 mm of a tooth's side pushed over once | 0.100 g; its shaving is 0.104 g |
| 40 pushes begun and ended anywhere on it | none takes nothing; 12 % less than the shavings' sum, never more; 19 cells; worst tick 1.4 to 2.2 ms |
| After the wedge is off, 26 more strokes with the button down | the piece weighs the same |

Tests: `a_wedge_comes_off_when_the_cuts_meet_not_before`, `a_face_in_a_narrow_gap_is_found_from_within_it`, `pare_side_tests.rs`, and `a_gap_is_sawn_out_of_what_is_clamped_by_hand` (the saw stops), `what_is_left_of_a_board_sawn_through_is_sawn_again` (it does not slide off), `a_blade_cuts_with_its_middle_off_the_wood`, `a_push_that_ends_past_the_wood_takes_it_too`, `let_go_of_on_the_step_after_it_it_is_laid_and_they_stand`, `aimed_into_a_gap_between_boards_it_is_meant_there` (401 places on the bench, none drawn aside). Seen in films from a player's commands only: drawn, clamped, sawn, the wedge lifted out, the tooth pared on its side.

## Measured and rejected

| Tried | Result |
|---|---|
| The finer rule for every cut there is | the full check: rips no longer parted beams, an axe did not get through a tree, a built board twisted round in the powered saw's guide and its wood was lost |
| Every sliver kept | 482 cells and 13.75 ms a push after 600 knife strokes |
| Fuzz up to 1 mm thick dropped | more than 128 strips kept on a face |
| Saw at 100 N, 25 N | 3.1 m a board: far too quick; 19.5 m: a chore |
| A push taken off by the hollow's cut (`SolidCut::Plane` with an extent) | the thin rest of the layer beside it went as dust: the whole side came down with every push, however short (0.27 g for 0.10), and where a check stopped that, 12 pushes in 40 took nothing |
| Taken off only when a whole face or 1.5 mm is gone over, as on wide faces | on a tooth's side nothing was seen to go for five pushes |
| Eyes always from their own place | the next tooth before the edge |
| Eyes judged by the edge alone | began badly and swung round as the knife went down |
| Any place that sees it | no room to stand there: their own body in the picture |
| The fist not counted | seen from the front, it hid the blade |

## Not good yet

- On a face wider than the edge (a blank's front) a push is still taken off the wood only when a layer or 1.5 mm is through; it shows at once, the weight comes later.
- A gap's floor is not cut to a corner with the knife yet.
- The eyes for a saw at a standing piece are still by rule (ADR-0149), not by what they see.

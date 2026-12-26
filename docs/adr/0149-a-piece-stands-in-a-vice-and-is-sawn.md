# ADR-0149: A piece stands in a vice and is sawn there

- **Status:** Built, 2026-12-26. Played the same day: "feels pretty good but the tool feels needs some work"; what was wrong is mended in ADR-0150.
- **Context:** the user, 2026-12-26, on cutting the cog out: "there shouldnt be any snapping to the paper lines, precision should come from the player". And on the first picture of it, a bow saw hanging at the edge of a blank laid out over the bench: "the way teh saw is used in the pcuture looks very unnatural. do we need a workbench clamp and a tool?" Yes to the clamp; the bow saw there is does the cutting.

## Prior work

| Found | For us |
|---|---|
| A coping saw is worked mostly with the piece flat on the bench under the left hand, which is awkward; a jig that holds the piece upright leaves both hands free ([Woodsmith](https://www.woodsmith.com/article/coping-saw-vise/), [KM Tools](https://kmtools.com/blogs/news/how-to-use-coping-saws), [Fine Homebuilding forum](https://finehomebuilding.com/forum/coping-saw-blades)) | The piece stands on its edge, the saw is drawn level across its top |
| Held too high in a vise a piece bends and shakes ([Fine Woodworking](https://finewoodworking.com/2010/04/08/bench-vise-secrets)) | The player says how high; 14 cm deep as it comes |
| Gears cut by hand: all the cuts on one side of the teeth first, round the wheel, then the others; the blank a little too big ([Woodgears](https://woodgears.ca/reader/walters/gear_cutting.html), [Fine Woodworking](https://www.finewoodworking.com/1986/04/01/making-a-wooden-clockworks)) | The blank is a square larger than the wheel, and is turned in the vice from gap to gap |
| Bow saws turn curves and take rough shapes out ([Tools for Working Wood](https://toolsforworkingwood.com/store/know/bowsawdesign.html), [Bob Easton](https://www.bob-easton.com/blog/new-bow-saw/)) | No second saw |

Not found: a source for how the hands share such a saw at an upright piece. The stance is ours.

## Decision

1. **A bench vice** (`data/vices.ron`, `world/vice.rs`): a jaw before the bench's front edge, on two screws. Real bodies, jointed to the bench. A new one is a new row.
2. **G puts a piece in it as it puts anything down.** Aimed at the mouth, the jaw or its handles, the piece is brought before the jaws, turned on its edge, over them and down between them, at the pace of hands (`placing_vice.rs`). How high it stands and where is the crosshair's; how it is turned is the wheel's: 15 degrees a notch, 3 with Ctrl. Let go, the jaw is wound to it.
3. **What it holds stands fast** (`Support::Clamped`) till it is taken out again with G. It is sawn there, falls apart there, and what comes off comes off.
4. **Something in the way** (another piece, a saw laid across it) is said, and G let go then keeps the piece in hand. Only what is where the piece would go counts.
5. **The saw lies across the top of whatever stands** (`work_standing.rs`): by its shape, not by where it stands. It goes along the edge with the mouse, leans by the wheel one degree a notch up to 60, and a dashed line down the face shows where the cut will go. **Nothing snaps to a drawing.**
6. **The eyes** are before the face and over it, on the side the frame does not hide. The left hand lies on the edge clear of the line.
7. **A cut is dark inside** (`solid_slots.rs`): the walls of a kerf see little sky. On a face in shade a finished cut could hardly be seen.
8. No hand holds what goes down between the jaws, and the view stays while the head goes down after it.

To cut a cog: `creeer_client --drawing`; draw it, rub it down, blank in the vice, two cuts a gap, turn it by a tooth (two notches for twelve).

## Mended on the way

| What happened | Why | Now |
|---|---|---|
| A bench walked round with a saw at the side was shoved 0.7 m | the saw is steered into what the body goes round | what is carried at the side passes what one walks round (`leads_round`) |
| A cut gone on with a hair beside its own kerf parted the piece far below the blade | a strip was split off along the kerf's wall for as long as the cell was, and dropped as dust | a blade so near its own kerf stays in it, and no strip that is only partly in the kerf is dropped (`solid/subtract.rs`); a cut of its own, `SolidCut::Kerf`, only for a blade drawn in the kerf it goes on with |
| "Too many commands", a cut seen seconds after the saw | the whole piece was sent again with every cut, the older cuts after it | it is told whole as it is put in, and cut by cut from then on; cuts it has already are not sent |
| A blank on its way to the vice hung back over the bench for as long as the view moved | its way began anew each time from its middle, 10 cm over where it was aimed | it goes on from where it had come to |
| A blank fell to the ground before the vice (3 of 6 times) | through the open mouth the ground was aimed at | the mouth is what is aimed at |

## Measured

| | |
|---|---|
| Blank put in the vice where aimed | within 3 cm along it, every time (9 of 9 films) |
| It slips while a wedge is sawn out | under 1e-9 m |
| A stroke of a metre of the mouse | 12 to 16 mm deep in 22 mm spruce |
| Taken out, turned by two notches (30 degrees) and put back | 27 degrees on: the hands do not give it back exactly as they took it. The wheel with Ctrl and the saw's lean make up for it, by eye |

Tests: `vice_tests.rs`, `session_solids_tests.rs`, `parting_tests.rs`, `placing_vice_tests.rs`, `no_hand_goes_down_between_the_jaws`, `the_view_stays_while_the_head_goes_down_after_what_sinks_in`, `a_saw_cut_is_dark_inside`, and the whole way through client and server, `a_gap_is_sawn_out_of_what_is_clamped_by_hand`.

## Measured and rejected

| Tried | Result |
|---|---|
| Bow saw hanging from the hand at the edge of a blank laid out over the bench (`0149/saw-hanging-from-the-hand.diff`): handle at the bottom, palm up, frame back or aside by 0 to 0.6 rad, three places for the eyes | "looks very unnatural" |
| Eyes at a standing piece .20/.40/.16, .45/.30/.05, .38/.34/.10, .22/.34/.12 (over, back, left) | the frame or the hand before the line |
| Eyes always left of the blade | hidden by the frame of a saw leant that way |
| The vice aimed at by an upright plane | jumped in height with the look |
| Turned upright over the jaws | struck the hook off the bench's edge |
| Straight in by the usual hold | there in 0.17 s, broke hook and jaw |
| Straight up from the hip | caught under the jaw |
| Drawn up again for every tilt in the jaws | pumped up and down |
| Eyes following the head into the vice | dived to a hand's breadth over the bench |
| Eyes on the piece's middle at the jaws | the crosshair went down with it, and it with that: 12 cm |
| Left hand 13 cm from the blade | its thumb over the line |
| "Standing" only if seen within 60 degrees of its face | from the bench's end the saw was held flat against it |
| Dust fixed inside `subtract_k` | changed every other cut |
| The kerf rule for every `SolidCut::Plane` | shaving a billet's corners round left the corners on; worst tick with the free saw 3.0 to 6.5 ms |
| Only where a wall of the wood lies within 2 mm of the blade's | 3.9 ms, but the corners still left on |
| Only where the blade has no wood on one side | 15.8 ms, corners left on: the shape does not tell, the cut must say it |

Thought of and not built: a grip limited by friction (creeps under the solver's tolerance), a clamp as a fastener, a fixed joint (keeps the bench awake), a holdfast (the piece lies flat); for the saw at the side, a cap on the hand's force (it is torn out of the hand).

## Not good yet

- What stands in the vice cannot slip or be pulled out by force, and its weight and the saw's push do not reach the bench.
- A vice cannot be made in play yet, nor is it saved.
- The gap's floor is left a little hollow or with a sliver: that is the knife's.
- A loose wedge sawn on is sawn to dust where it lies; a hand would push it out.
- After walking away and turning right round, the eyes sway by 10 cm for two seconds.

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
2. **G puts a piece in it as it puts anything down.** Aimed at the mouth, the jaw or its handles, the piece is brought before the jaws, turned on its edge, over them and down between them, at the pace of hands (`placing_vice.rs`). How high it stands and where is the crosshair's; how it is turned is the wheel's: 15 degrees a notch, 3 with Ctrl. **R flips it over** the way along the jaws, its other side to the jaw and its lower end up (the user, 2026-12-30: "let me decide how i want to orient the work piece ... a simple flip would be enough"; `over_the_vice_a_piece_is_flipped_with_r`). Let go, the jaw is wound to it.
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
- A vice cannot be made in play yet (it is saved: see the addendum below).
- The gap's floor is left a little hollow or with a sliver: that is the knife's.
- A loose wedge sawn on is sawn to dust where it lies; a hand would push it out.
- After walking away and turning right round, the eyes sway by 10 cm for two seconds.

## Addendum 2026-12-28: a vice and what it holds survive saving and loading

- **Status:** Built. Before it, `Vices` was not in the save: after loading a game its jaw and
  screws came back loose bodies and the piece in it fell out (the "Not good yet" bullet above;
  the row in `docs/future-improvements.md` moves with this addendum). Making a vice in play is
  still not part of this.

### Prior work

| Found | For us |
|---|---|
| Save sections by tag with per-section codecs (`creeer_sim/src/save/*`, ADR-0107 and its neighbours): optional, written iff every field is default, unknown sections skipped, a needed-but-missing one an error, broken bytes refused loudly with where | **Taken as the pattern.** `VICE` rides version 41 exactly so: gated on the vice list, decoded by `save/vices.rs`, ids as the other sections hold them (`u32` entity ids). |
| ADR-0107's standing rule: adding a field to a saved struct whose section presence is gated by an `is_empty` predicate requires adding it to the predicate | The section's only field is the list; an empty world writes no section, so a vice-less save keeps its bytes apart from the version. |
| The save-fixture rule (save/tests.rs): a change to how a version is written that would not read its fixture is a new version with a migration | Version 40 -> 41; the five `assert_eq!(super::VERSION, 40)` pins move with it, the decoded references renew by `write_decoded_references` (every one differs only in the version byte, checked byte by byte), and the old fixtures themselves are untouched. |

### Decision

1. **What is saved** (`crates/creeer_sim/src/save/vices.rs`): the host bench and the part of it
   the vice is on, its mouth off that part, its measures whole, its jaw and screws by entity id,
   how far open it is, how far it is wound to what it holds (`grips`), and what it holds and how:
   off the mouth, how it lies flat there, and the shape revision it was gripped at. The mouth as
   last seen in the world is not saved: the bench comes back where it was, so it is recomputed
   from the host on load, which also keeps the jaw from being re-stood every tick after a load
   (no tick costs more than before).
2. **Older saves load as before**: no section, no vices â€” their jaw and screws come back loose
   bodies exactly as before, nothing else changes. A newer save refuses cleanly in an older game
   (the version bump).
3. **Broken section bytes refuse loudly** as the other sections do: counts beyond the bytes,
   non-finite measures, frames that are no rotation, text that is not UTF-8 â€” `Damaged` with
   where it stopped. A vice whose bench is gone is not broken bytes but a broken world: it is
   dropped as a tick without the bench leaves it, and what it held is freed.
4. **On load** (`vice.rs::restore_vices`): gripped again as mount grips its parts and as
   `vice_takes` grips what it holds â€” `Support::Clamped` where it was clamped (already in
   `WRLD`), the let-pass pairs re-let (they are not saved; `persist.rs` re-lets the hinged
   severed ones the same way), the jaw wound from where it was. `vices_before` then goes on as
   uninterrupted: the saved revisions keep `worked_in` from re-deriving what is still whole.
5. **Version 41** header in `save.rs`, pins in the fixture tests, references renewed. No
   protocol change; no tick cost (restore is load-time only, and `seen` recomputed keeps the
   per-tick `moved` false where the bench has not moved).

### Measured

| | |
|---|---|
| Blank sawn once, saved, loaded | held at the same place within the test's 0.01 mm gate, on load and after 60 ticks with the saw going on |
| Taken out after load by the hands, vice opens, put back | gripped again, jaw wound, `holds.len() == 1` |
| Jaws told a joining client before vs after load | equal (`item_look(jaw).jaws`) |
| Sawing in the vice after a load, worst tick | within the 5 ms budget (`tick_budget_sawing_after_load`) |
| Vice-less save bytes vs before | identical apart from the version byte; no empty section is written (ADR-0107 gate) |
| Decoded references | all 20 renewed; byte 8 (the version) the only difference, verified per file |

### Measured and rejected

| Tried | Result |
|---|---|
| Always writing `VICE`, empty or not | **Rejected** (ADR-0107's own rejection): changes every genuinely empty save's bytes for no gain over the exact predicate. |
| Saving `seen` and re-standing from it | **Rejected**: recomputed from the restored bench it is the same frame, and a stale saved one would re-stand the jaw every tick after a load. |
| Refusing the whole save when a vice names a body that is not there | **Rejected**: a bench that broke in play is dropped by `vices_before` every tick already; the load does the same instead of making the save unloadable. |
| Saving the jaw's clamp in the vice section | **Rejected**: `WRLD` already holds every body's supports bit for bit. |

## Addendum 2026-12-29: out, turned and in again leaves the bench alone

The user: "the clamp sometimes gets so buggy i cant even use it anymore. it entire table is wobbeling, i cant let go, evrything is vibrating and i cant put the work piece in anymore ... i just took the piece out to rotate it differently". Replayed from a player's commands, out, look off, back, turn, in, some 13 times by each of 8 to 16 players: within four rounds or so in most of them the bench was dragged off or its vice torn away.

| What happened | Why | Now |
|---|---|---|
| Looked away past the bench's end, the piece went through the bench's corner | it was held straight at its place on the ground there | what goes far down goes across first, as high as it is |
| It struck that corner at 6.8 m/s | the hands had it wherever it was meant at the speed their grip can reach | it is brought at 2 m/s and turned at 3.5 rad/s (`paced`) |
| Caught on a screw it rattled there, and the bench with it | 287 N, half a man's lift, on 0.7 kg | the hands put a thing down with what it weighs, what brings it to speed and 40 N more (`laid_with`, told by `Hold::lays`): 103 N for the blank, all they have for a beam |
| Turned on its way in it jammed between the jaw and the bench | both stand against it | what goes in passes the jaw, the screws and the bench till it is clear of them, as what is gripped does (`vice_hands.rs`) |
| An offcut held on beside a piece taken out kept the vice shut | only the piece taken was let go | the jaw is opened: all that was between falls |

### Prior work

Nothing was looked up: each is a fault of ours, found by its trace.

### Measured

| | |
|---|---|
| 208 rounds (16 players, 13 each) | the jaw moved by under 0.01 mm in every one |
| Rounds before the vice was off its place, as it was | 2 to 9 in 7 of 8 |

Tests: `a_piece_taken_out_of_the_vice_turned_and_put_back_leaves_the_bench_alone`, `what_else_is_between_the_jaws_falls_as_one_is_taken_out`.

### Measured and rejected

| Tried alone | Result |
|---|---|
| The piece passing the jaw as it goes in | 3 of 8 still broke the bench |
| And across before down | 1 of 8 to 1 of 2 |
| And the hands' force limited | 2 of 8: 125 N over 40 cm is 6 m/s still |
| All but the force | 5 of 16 |
| The force limited for all that is steered, not only what is put down | bellows could not be pumped, nor a part lifted from under others |

**Amended 2026-12-30:** what is held at the vice stays meant there till aimed 3 cm off it, how high it stands is reckoned from its own corners, and at least 3 cm of it stand over the jaws ([ADR-0161](0161-what-is-held-is-moved-as-arms-move.md)). The saw there: [ADR-0159](0159-a-saw-is-held-in-the-hand.md). Where something else lies on the jaws (as a rule the corner just sawn off), the piece is held 3 cm over that, turned as it would go in, and they are told; before, it went down to the ground through the open mouth and came back up into the hands, in every second try: "sometimes it refuses to take it".

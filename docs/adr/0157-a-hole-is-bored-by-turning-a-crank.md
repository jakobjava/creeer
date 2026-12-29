# ADR-0157: A hole is bored by turning a crank

- **Status:** Built, 2026-12-29.
- **Context:** a cog needs a round hole in its middle. Until now a "brace" was a hafted lump whose blows bored as an auger's do, and nothing of it could be done by hand at the bench. The rules of ADR-0129 hold here as well: the mouse moves the tool, it cuts only where it is, one sees what it does, nothing snaps to a line drawn.

## Prior work

| Found | For us |
|---|---|
| A brace is turned by its handle while the other hand or the body leans on a pad in line with the bit; boring level, the pad is braced against the chest ([Fine Woodworking](https://www.finewoodworking.com/2017/03/27/brace-yourself), [Wonkee Donkee Tools](https://www.wonkeedonkeetools.co.uk/hand-drills-and-braces/how-to-use-a-brace)) | The left hand lies on the pad, the eyes look over it |
| The screw before the bit draws it in, so many millimetres a turn; one starts in a dimple pricked before ([Popular Woodworking](https://www.popularwoodworking.com/techniques/the-essential-brace-bit)) | How deep it goes is told by the turns, not by how hard the mouse is pushed |
| A crank of 130 to 150 mm, 5 to 15 N·m for long and 25 for a moment, 0.5 to 1 turn a second (`docs/research/g3-shafts-and-gears.md`, 1.1) | 100 N round the crank at most; 1.75 turns a second |
| Games with wheels and valves take the change of the angle from a fixed middle to the cursor | Not used: with the cursor hidden there is no middle to see, and it wanders off under the hand (below) |

## Decision

1. **A brace is a thing of parts** (`tools/crank.rs`): a bow of wood with a handle 110 mm off its axis, a pad behind, a twisted steel bit before it. Its row says `crank: Some((off, long))`; whatever has a bit so far off its grip is turned by hand (`Assembly::bit`), with its own radius, pitch and screw. No tool is named in the code.
2. **The way the mouse goes tells where on its round the hand is** (`work_bore.rs`): going right it is at the top, going down at the right. So a circle is a turn, large or small, round or lopsided, and wherever it began; straight up and down cranks as well; round the other way backs the bit out. From wherever the crank stands it goes on from there and not to where the hand is, and that difference fades by a quarter of what is turned.
3. **The screw draws it in by its pitch each turn, and the server alone takes wood** (`world/bore.rs`), as much as the hand's force on its way pays for by the wood's own boring energy (`u_bore`), and in bites of 0.8 mm. The last skin thinner than that breaks out.
4. **It goes on straight where it was set.** Its screw in the wood, it cannot be moved aside, and the client says with each stroke whether it was taken out since (`Stroke::swept`): it is the same hole however far a loose board has turned, or however long nothing was told. Pulled out and set over a hole of its own width it falls into the middle of that (`SolidBody::hole_at`: the walls felt all round, as a hand would feel them), and goes on as straight as that is, its screw in its old thread.
5. **Wood that nothing holds goes round with the bit**, as hard as that cuts and no faster than it, held where the bit is by the hands; by so much less it is bored. The player is told to hold it fast.
6. **A hole parts the wood into walls and a core.** The first bite leaves sixteen shares round the hole from face to face, and later ones only shorten the core (`solid/subtract.rs`, `cored`), down to a skin of a tenth of a millimetre.
7. **Shown:** before it is in, a dashed ring as wide as the bit with a cross where the screw goes. Off the wood the handle hangs to the right, clear of it.

## Measured

| | |
|---|---|
| A 25 mm hole through 22 mm of spruce at 1.5 turns a second | 5.0 s, 7½ turns |
| Matter gone, of what a sixteen-sided hole holds | 100.0 % (121 % before point 6, and again after the first fix 115 %) |
| Pieces the blank is made of after it | 16 (48 before) |
| Told and ticked, 360 ticks with nothing else running | median 0.5 ms, the worst 2.2 ms |
| A circle of the mouse of 70 to 500 pixels, five times | 5 turns, within 0.6 |
| Taken up at any of 8 places of the crank with the hand at any of 8 | never back by more than 3° |
| The hand off its handle, all round (upright, lying) | under 8 mm; 144 mm with the eyes where they first were for a lying piece |

Tests: `boring_no_joint_of_an_arm_goes_past_a_persons`, `a_brace_bores_a_round_hole_right_through`, `taken_out_and_set_in_again_it_goes_on_in_the_same_hole`, `a_loose_board_goes_round_with_the_bit`, `a_hole_bored_bite_by_bite_leaves_walls_and_a_core_and_takes_no_more_than_itself`, `a_bit_set_in_its_old_hole_goes_on_in_the_middle_of_it`, `a_circle_of_the_mouse_is_a_turn_whatever_its_size`, `tick_budget_a_hole_bored`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Each bite's caps cut first, then its sides | The wood behind the floor was one plate as wide as the blank, thinner each bite, and went as dust at last: a fifth too much was gone, 1 g of it in one bite |
| Every hole's shares cut along the lines between its walls, clean as it might be the old way | Of a block bored 49 times the shapes for contact grew when a side of it was sawn off (`stale_hulls_are_never_served_after_a_cut`). Only where the old way leaves dust now |
| The last skin of a floor treated as a saw's fuzz (under half a millimetre) | It went by itself with the bite before (`rotary_progress`) |
| A bite under the size of dust left to the old way of cutting | The last one split every wall again |
| The crank turned by how far the mouse goes along its own way | Circles smaller than the crank's turned it too little, and it stood still where they were not round |
| The crank going to where the hand is at once | It went back a quarter turn as often as forward, whenever the button was pressed |
| No more told once the bit was as deep as the client thought it could be | One stroke lost, and it stood there for good. Pressed on it now goes on telling |
| A lying piece seen from 70 cm above it (chosen by eye from six places) | The shoulders come with the eyes: the right hand was off its handle by up to 14 cm. The place was then looked for in 180 by reach and by what the sleeves hide |
| The hole told only by where the player sees it, on a board that turns | It is seen a tenth of a second late, 5 cm off by then: a new hole beside the old. Told for a quarter of a second without a stop it was then taken for the same: a game that stood still a little longer began the next |

## Found on the way

The test of what the arms hide while one draws a line (ADR-0134) took the sleeves from an eye that was not quite the player's. From the right one they hide up to 18.4 % of the view, over its limit of 17 %. The eyes were moved up by 4 cm (36 places tried): 16.6 % at most.

## Open

- The bit always goes in square to the face; a lean of it is not steered.
- An auger on a T-haft has no crank and is not turned by this.
- What lies behind the piece is neither bored nor marked, and wood does not break out in splinters round the far mouth.
- The body's lean on the pad does not press a loose board to the bench.
- There is one brace, on the staged bench, with one bit of 25 mm. To make one in play, and other bits for it, is content.

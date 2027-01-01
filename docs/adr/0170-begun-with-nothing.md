# ADR-0170: A game begun with nothing: stones, the other hand, an axe, a tree

- **Status:** Accepted, 2027-01-01. Stage A of `docs/milestones/g3-from-nothing.md`, as far as the felled tree. Protocol 87, saves unchanged.
- **Context:** The user, 2026-12-31: a playthrough "tying all things together: spawning with nothing, making tools, felling a tree", and, 2027-01-01: "no special systems in place, just generic ways to interact with the surrounding world".

## Decision

1. **Where it begins** (`world/beginning.rs`): the packs name a place on the planet (`data/planets/home_start.ron`) where hard stone, dead branches and trees of every thickness lie within a short walk. It is a glade 28 m across, so that the trees at its rim have room to fall into it and there is a place to work. There a player has clothes and nothing else. `--from-nothing` starts it; `--first-axe` is the same place with the axe already bound.
2. **The other hand** (`world/other_hand.rs`): while the right hand holds something, the left takes up a small thing the player aims at (G) and holds it before the body, to be struck or bound there. It is a body like any other in a hand; what a blow does to it is the one law of contact.
3. **How the edge lies in a blow** (`locked_head.rs` `edge_struck`): a tool's own frame says where its haft runs (x) and where its edge faces (y). The swing brings the edge round by the shortest way to face the way it strikes, and the tool turns with it. So how it is held and where it is swung decide how the edge lies, and the grain under it decides whether that notches the wood or parts it. **Nothing asks what is struck**: no case for a tree, a log or a board.
4. **How a tool hangs, and turning it**: what is swung by its haft is carried haft ahead, its edge in to the left, as the right arm brings it round: a plain click notches a trunk. `Z` rolls it a quarter turn in the hand, `Q` with the wheel by any angle, and the same click then parts the wood along its grain.
5. **An edge has a width**: a blow whose middle passes beside a trunk but whose edge reaches it still meets it. That is how bark comes off in strips, by a blow along the side.
6. **A cut tree is drawn cut** (`standing_notch.rs`): a standing tree's carved trunk is told to those who see it, and drawn in place of the grown one over the height it is cut in, as far as 74 m.
7. **What is swung strikes, what is drawn or pushed is dragged**: a tool swung by its haft is never told as one that drags (`ItemLook::drag_engages`). An axe on a lying trunk offered "Hold and drag", and a click did nothing.
8. **A cut tree is told as its blows** (`trees_told.rs`): the trunk as it grew (its recipe, 3 kB) and each blow's own cut, made again by who hears it, bit for bit. Drawing the cut by its real faces had sent the whole trunk after every blow: 85 kB against 120 bytes now; four players felling heard of no fallen tree for 20 s. And a game on one machine is not held to the budget of a wire (`Pacer::local`, 8 MB/s; over a network still 32 kB/s).
9. **A compound is told where its own trunk sits** (`SolidEntity::local_pos`), as its branches always were: the pose is at the centre of mass of them all. Every felled tree was drawn, and aimed at, about half a metre up itself from where it lay.
10. **A piece held beside stays in the hand that is closed on it** when a blow parts it (`solids/commit.rs`): the chip goes, the core stays.

11. **A stump is a piece of wood that is fast in the ground** (2027-01-01, `trees_rooted.rs` `told_with_tree`): told, drawn, aimed at and struck as any other body. Only a standing tree is still told and drawn with its tree. The crosshair took a stump for ground before, and the axe dug the earth away under it. When a blow parts it, what stands in the ground stays the tree's stump (`solids/commit.rs`), and the heaviest part keeps the name and the body (`commit_root.rs`): a splinter could take both, and left a body of nothing where a trunk had been.
12. **The strip a falling tree turns on is wood** (`solids/hinge_cut.rs`): a blow that takes wood off the stump or the stem where the strip is takes the same share of its section and its strength. Cut through, the tree is off its stump. And a blow on what is fast in the ground is sized by the swung head's mass alone (its own there is without end; the sum gave no number, and "nothing moves").
13. **What stands upright is struck level where a swing from over the shoulder would only glance down it** (`swing_way.rs`), down to where the hands hang. It is told from the face that is struck, whatever it belongs to.
14. **Branches bear a fallen trunk only as far as they bend** (`solids/winkler.rs`, `trees_junction.rs`): the weight on the ground is shared among the branches near it as an elastic bed shares it, but only while none has to bend by more than 0.3 of its length for that. Else each carries what lies on it, and breaks if it cannot. What another tree's stem gives is borne by the branch that touches it. A branch pressed along itself bows, and folds at Euler's load.

## Prior work

- **Knapping**: freehand percussion holds the core in the other hand, without an anvil, and that hand turns and supports it ([pressures on the core hand of nine knappers, PeerJ 2018](https://peerj.com/articles/5399)). So decision 2, not a stone that lies on the ground and flies off.
- **Felling with stone axes**: [Putz and others 2023](https://mdpi.com/1999-4907/14/2/202) needed on average 75 strokes more than with steel on stems of 3.5 to 5.6 cm; older trials are summed up as about 3.5 times steel's time (read second hand, not at the source). Ours is quicker than that (see Limits).
- **Games** mostly give a tree a number of blows, and a log another tool or key. Not done here: see decision 3.
- **Large bending**: a cantilever whose tip load gives 0.333 of its length as a straight beam goes 0.302 in truth (Bisshopp & Drucker 1945, *Q. Appl. Math.* 3); the two part quickly beyond. So the 0.3 of decision 14. **Bowing under a load along the axis**: Timoshenko & Gere, *Theory of Elastic Stability*, 1961.

## Measured

- The found axe (0.53 kg head, 30 mm edge) at a 27 cm trunk: 3.6, 15, 31, 49, 71, 94, 119, 145 cm³ a blow; it stays bound.
- A 17 cm spruce in play: through after 54 s of swinging (one blow in about 2.2 s). With the edge as before this decision fifteen blows left a slit 1 cm wide, and eleven of them passed through it.
- Of the eight thinnest trees about the glade, cut from its side, five come down (the two nearest at 77° and 80°, lying on their crowns); three hang up in their neighbours at 1° to 34°. In a clearing of 6 m it was two of four.
- Seven conifers of 17 to 30 cm felled with the stone axe. Before decision 14, the butt came to rest 2.1 to 4.5 m up on two branches in five of seven; the bed had reckoned the trunk 2 to 4.5 m lower than it was drawn. After it the butt lies at 0 to 0.5 m and 1 to 20 branches have snapped. One came down on the player's head and stayed there.
- A tree that hangs at 6° comes off its stump after 17 blows at the strip.
- The server's tick while a tree lies among its broken branches: every 60th took 120 to 240 ms, for the search for furnaces asked each pair of bodies whether they touch. Asked once for all (`World::touching_among`) it takes 2 ms. The heat of rubbing asked for all that a crown touches, 5 to 40 ms; now of its partners alone. Worst now 6 ms in the fall, 11.5 ms lying.

## Measured and rejected

| Tried | Why not |
|---|---|
| The edge as the carried tool has it, square to the blow | It was the little by which the haft was out of line with the blow: a trunk was slit along its grain |
| The edge level at what stands, upright at what lies | A rule about what is struck. The user: "no special systems" |
| The edge where the blade points once the haft is aimed at the thing | A haft held across then cut as if it were held along |
| The tool turned over to a blade facing back by the shortest way | From straight behind any way is shortest: half a degree turned the edge round. Turned over about its haft first, from 120° on |
| A tool to swing carried upright in the fist, like a stick | The haft must point at what it strikes for a roll in the hand to turn the edge |
| A fallen trunk's weight shared among all branches near the ground, however far they would have to bend | On paper the trunk sank by metres; in the world it stood on two branches |
| Sharing up to 0.1 of a branch's length | The same seven trees end the same way; 0.3 has its reason |
| The eyes shifted to look along the other hand | The view moved without the player |
| A split's width taken where the blow lands, not of the whole piece ([patch](0170-a-splits-width-where-the-blow-lands.patch)) | Right, and 3.4 times as far a split in a bent branch, but the blows after it still end at a sliver that is merged back. Both belong together: `future-improvements.md` |

## Limits

- The blow on a standing tree has its own preparation (`contact_standing.rs`): it drives level, whatever the look's pitch, before the one law of contact sizes it. A blow on anything else drives as it is aimed.
- A tree that hangs in its neighbour is told "it goes over" and stands. There is no way yet to pull or lever it down; cutting it again lower works.
- Branches break or stay straight: a trunk does not sink as they bend. And a trunk that falls on a player can rest on their head without knocking them down.
- The marks on the bark change as a tree parts from its stump: the two are painted from different seeds.
- Work at the bench (`work_*.rs`) takes a solid's pose for its own origin: right for all but a trunk that still has its branches.
- Stone cuts faster here than in the trials. The start is not kept in a save, and the dedicated server does not use it.

All in `docs/future-improvements.md`.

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

## Prior work

- **Knapping**: freehand percussion holds the core in the other hand, without an anvil, and that hand turns and supports it ([pressures on the core hand of nine knappers, PeerJ 2018](https://peerj.com/articles/5399)). So decision 2, not a stone that lies on the ground and flies off.
- **Felling with stone axes**: [Putz and others 2023](https://mdpi.com/1999-4907/14/2/202) needed on average 75 strokes more than with steel on stems of 3.5 to 5.6 cm; older trials are summed up as about 3.5 times steel's time (read second hand, not at the source). Ours is quicker than that (see Limits).
- **Games** mostly give a tree a number of blows, and a log another tool or key. Not done here: see decision 3.

## Measured

- The found axe (0.53 kg head, 30 mm edge) at a 27 cm trunk: 3.6, 15, 31, 49, 71, 94, 119, 145 cm³ a blow; it stays bound.
- A 17 cm spruce in play: through after 54 s of swinging (one blow in about 2.2 s). With the edge as before this decision fifteen blows left a slit 1 cm wide, and eleven of them passed through it.
- Of the eight thinnest trees about the glade, cut from its side, five come down (the two nearest at 77° and 80°, lying on their crowns); three hang up in their neighbours at 1° to 34°. In a clearing of 6 m it was two of four.

## Measured and rejected

| Tried | Why not |
|---|---|
| The edge as the carried tool has it, square to the blow | It was the little by which the haft was out of line with the blow: a trunk was slit along its grain |
| The edge level at what stands, upright at what lies | A rule about what is struck. The user: "no special systems" |
| The edge where the blade points once the haft is aimed at the thing | A haft held across then cut as if it were held along |
| The tool turned over to a blade facing back by the shortest way | From straight behind any way is shortest: half a degree turned the edge round. Turned over about its haft first, from 120° on |
| A tool to swing carried upright in the fist, like a stick | The haft must point at what it strikes for a roll in the hand to turn the edge |
| The eyes shifted to look along the other hand | The view moved without the player |

## Limits

- The blow on a standing tree has its own preparation (`contact_standing.rs`): it drives level, whatever the look's pitch, before the one law of contact sizes it. A blow on anything else drives as it is aimed.
- A tree that hangs in its neighbour is told "it goes over" and stands. There is no way yet to pull or lever it down; cutting it again lower works.
- The marks on the bark change as a tree parts from its stump: the two are painted from different seeds.
- Work at the bench (`work_*.rs`) takes a solid's pose for its own origin: right for all but a trunk that still has its branches.
- Stone cuts faster here than in the trials. The start is not kept in a save, and the dedicated server does not use it.

All in `docs/future-improvements.md`.

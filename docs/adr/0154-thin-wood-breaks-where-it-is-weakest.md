# ADR-0154: Thin wood breaks where it is weakest

- **Status:** Built, 2026-12-28. Not yet played by the user.
- **Context:** the user, 2026-12-26, with a picture of a thin spike left standing in a sawn gap: "we also need some way of knocking little pieces like here (or a file)". The file came with ADR-0151. A blow could mark, split or cut wood, but nothing broke off for being thin.

## Prior work

| Found | For us |
|---|---|
| Whether a crack begins needs both: the stress over the strength *and* the energy for the new surface (Leguillon 2002, "Strength or toughness? A criterion for crack onset at a notch"; [Doitrand et al. 2025](https://jtcam.episciences.org/14828/pdf)) | Both are asked of a blow; a push that goes on has the energy anyway |
| Objects broken along precomputed weak regions, in real time ([Sellan et al.](https://arxiv.org/pdf/2111.05249)) | Where it is weak matters more than how the crack looks. Ours is worked out when it is pushed, for the shape it has then |
| Wood takes some hundred times the work to break across its grain as along it (Jeronimidis); tension across the grain weakens with the volume under it, `(0.01 m3/V)^0.2` (Eurocode 5) | Short grain breaks at a touch, long grain does not |
| No game found that works out a section's strength | None to copy |

## Decision

1. **What is pushed is a beam on its own root** (`solid/work/snap.rs`). From the middle of the wood at the point pushed, the ways it goes on are found (its thinnest sections). Along the thinnest, sections are measured farther and farther off; each gets the force that breaks it, by bending and by shear, and the energy of the crack. A section counts only if what is pushed comes off with it and is the lighter part.
2. **All goes that the hand can break** (`breaks`), not only the weakest: the fine tip of a spike goes at a touch, and the tool pushed on meets the next of it.
3. **The push of a hand aside is 100 N**, its blow the speed it came with and the mass of hand, a third of the forearm and tool. A blow bears no more than the wood under the tool does before it is crushed. What does not break takes the push and moves, if it is loose.
4. **At work the right button frees the tool in the hand** (`work_knock.rs`): it cuts nothing, goes aside and up and down with the mouse, and stops at what it meets. Pushed on past that, the force grows over 3 cm of the hand's way. So after a cut the saw stays in it, and is pushed at the spike beside it.
5. **The crack is drawn before it comes**, as the line of a cut is, while the tool bears on the wood: where it will break if pushed with all the hand has. No line: it will not break.
6. **A blade pushes where it bears**: in the middle of all of its side that touches, over its real height.
7. The law is of any solid with a grain and any tool with a blade that is drawn; nothing in it knows of saws or cogs.

## Measured

| | |
|---|---|
| Fins 1.5 / 3 / 6 mm thick, along the grain | 14.3 / 57.3 / 229 N, within 8 % of the beam formula |
| The same across the grain | 2.6 / 8.5 / 27.7 N |
| A spike 15 mm high on a gap's floor, pushed 2 mm under its tip | short grain: 0.69 g off, all of it. Long grain: nothing. A tooth beside it: nothing |
| A fin 3 mm thick between two cuts 78 mm deep, sawn and pushed through client and server | 2.3 g off; pushed at the blank beside it, nothing |
| The same in the game, from a player's commands, three depths | 1.3 / 2.7 / 4.1 g off, at the root |
| One call | 1.0 to 1.2 ms; the worst tick with one 2.3 ms |

Tests: `work_snap_tests.rs`, `knock_tests.rs`, `what_stands_between_two_cuts_is_broken_off_with_the_saw`.

## Measured and rejected

| Tried | Result |
|---|---|
| Strength at slanted crack planes (Hankinson) | wood 2 to 5 times too weak: the section must be the piece's own |
| The weakest section anywhere in the piece | found chips at corners that nothing pulls on |
| All the ways the piece goes on at once | a slanted section won at 6 mm |
| `SolidCut::Plane` for the crack | drops what is under 0.5 cm3 |
| Only the weakest section goes | crumbs of the tip, one after another |
| The push told at the first place the blade meets | that was the foot of the fin, 0.6 mm over its root: no lever, and 100 N broke nothing |
| The wall felt from the blade's cheek | a hair inside the wood in a narrow cut, it met no wall and went 68 mm through the blank |
| One push held for the other after the swing from wall to wall within a frame | nothing told, the fin stood. The test let the button go in between and did not see it; a film did |

## Not good yet

- Only a tool in hand at work does it: a stone or a mallet swung at a thin piece still says that nothing is sharp.
- What a thin piece leans on behind it is not asked for: pushed at work it is free there.
- The knife does not: it lies on its cheek, and pares.
- A bit under 2 cm3 can go as chips on the spot and is not seen flying.
- Metal and stone, which have no grain, do not break by this law.

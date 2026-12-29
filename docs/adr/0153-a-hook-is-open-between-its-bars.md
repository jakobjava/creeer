# ADR-0153: A hook is open between its bars

- **Status:** Accepted (2026-12-28).
- **Context:** The holdfast's tests passed by luck (ADR-0152: 28 of 48, by how it had settled). Pushed evenly it held 22 to 33 N, much of that the blank's own weight. It did not press on the blank at all: a made thing collided as one hull about its parts, so a hook's inside was full, and its arm was made 30 mm short to go beside the work instead of over it (ADR-0066).
- **Builds on:** ADR-0066 (the bench and its holdfast), ADR-0046 (solids of several convex pieces on one body).

## Prior work

| Source | What it does | For us |
|---|---|---|
| Woodworkers' holdfasts | A round bar in a slightly wider hole, an arm over the work. Pressed down, the shank leans and binds at the hole's two edges; it holds itself while 2 x friction x reach is more than the top's thickness | **Taken.** Here 2 x 0.3 x 140 mm = 84 mm over 55 mm |
| Physics engines (Bullet, PhysX, Jolt) | A concave thing is a compound of convex shapes on one body | **Taken**, as our cut solids already are |

## Decision

1. **A bent bar collides as its lengths** (`Assembly::is_bent_bar`: round bars of one material, unbound; `item_bodies::made_parts`), each a hull about the thing's centre. Clients are told the hull about them, to draw and aim by; they do not simulate it.
2. **The holdfast reaches over the work** (`data/kit.ron`): shank 225 mm, arm 140 mm, tip 35 mm down onto it.
3. **It is driven home by a weight leant on its bend**, 700 N, taken off over half a second (`cog_jam.rs`; staging only). What friction locks stays.

## Measured

Sixteen settlings each, the tests' own pushes (jerks of 5 mm) and even ones:

| | Up | East | South |
|---|---|---|---|
| Tests passed before | 7 of 16 | 14 of 16 | 7 of 16 |
| Tests passed now | **16 of 16** | **16 of 16** | **16 of 16** |
| Even push before (median, N) | 27 | 25 | 49 |
| Even push now | **42** | **37** | 34 |

South is lower than before when pushed evenly: the old one's tip stood wedged between blank and bench top. `the_blank_is_held_against_an_even_push` keeps all three at 30 N or more.

## Found on the way: what is built is soft on a planet

**Contacts on anything built do not stiffen under load in the game.** A contact stiffens up to the weight it may carry at rest (`contact/cap.rs`), and that weight is summed from `Structure::gravity` (`stepping.rs`), which is zero on a planet: its pull is in `Structure::planet`. So each is as soft as its lone node allows, 16 g on a bench's slab, and a holdfast's shank lies 4 to 13 mm inside the wood at 11 to 46 N. The flat worlds of the physics tests have their gravity and never showed it.

Mended, the same holdfast holds hundreds of newtons, as a real one does. But it costs too much as it is:

| Tried | Even push up / east / south (N) | End sawn off / bench struck (ms) | Else |
|---|---|---|---|
| as it is | 42 / 39 / 35 | 4.5 to 4.8 / 4.8 | |
| the planet's weight (`0153-a-planets-weight-stiffens-contacts.patch`) | 158 / 155 / 94 | **14.0 / 8.6** | the log bridge's worst tick 574 rounds, over its gate; a 1 J blow takes more wood |
| a tenth, a fiftieth of that weight | 68 / 134 / 75, 48 / 69 / 58 | 11.2 / 9.4, 9.4 / 9.5 | |
| no weight, the contact sized by a twentieth of the structure's mass | 117 / 132 / 74 | 7.3 / **3.0** | bridge and blow as before |
| by a third of it, by all of it | 137 / 165 / 89, 114 / 110 / 91 | 6.8 / 4.3, 6.5 / 4.0 | with all, the bridge 638 rounds |
| by the nodes within 1, 2, 3, 4 members | 83 / 85 / 66 to 138 / 161 / 89 | 4.4 to 6.8 / 3.0 to 5.2 | bridge 778 to 902 rounds from 2 members on |

The way to go is the mass behind the contact, not the weight: its stiffness stays constant, where the weight's grows with e to the depth. It needs a mass with a reason, and the off-cut's fall made cheaper. It changes every contact of everything built, so it is a piece of work of its own (`future-improvements.md`).

## Also mended: a player who acts at once on joining

A client starts its playback clock a little before the first snapshot it is given, and draws that snapshot as it is until then. It told the server the clock's tick as what it had seen, a tick from before the player was there, and was refused ("not near a player when seen"). It now tells the tick of what it drew (`client.rs`, `nothing_is_seen_before_the_first_snapshot`). The new staging takes another number of ticks, which is how it showed.

## Measured and rejected

| Tried | Result |
|---|---|
| Every made thing as its parts | A knife's and a file's reach, an axe's edge, dividers' width, a saw's place: all are read from a tool's one hull. Seven tests of them failed |
| Hammerstones dropped on the bend to drive it home | 0.1 mm a blow, its bite gone a moment later: a blow of under a millisecond is spread over a tick, some 80 N for some thousand. (Held as well as leant on while contacts are soft; not when they are stiff) |
| Pressed home with 50 to 400 N, contacts stiff | It locks at once when the blank is lifted, as a real one does; then no tap frees it, for the same reason. Blows must be followed in finer steps before contacts are stiffened |
| The softest a point's contact may be set by the mass behind it: what moves with the point in the shape the structure takes under a push there, u'Mu / (e'u)² (a free worker's, 2026-12-29; right by the textbook: 33/140 of a cantilever, 17/35 of a beam) | A blank held by the holdfast bears 42 / 39 / 35 N for 42 / 37 / 34: nothing gained. Its test held without it as well. It served only the contacts of points, for with the flat ones too the log bridge went over its rounds; and it was kept by where a list lay in memory. Left on `codex/prime-stiff-contacts` |
| Faster by the same bits: blocks that are nought passed over in the unit solves; the bench's 99 members spread over cores in tasks of 50 or 25 for 128 | Eight runs each, the end sawn off / the bench struck, median worst tick: 4.83 / 4.86 ms as it is; 4.61 / 5.07; 5.12 / 5.10; 5.81 / 5.74. Nothing gained, or slower: waking a thread costs more than it does |

The two ticks stand close under the 5 ms (4.1 to 5.5 over the eight runs, by how fast the computer happens to be). Of the struck one's, 1.5 ms goes to making the matrices for two substeps of the blow and 1.3 ms to the members' energies over 18 trials.

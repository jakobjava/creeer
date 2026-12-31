# ADR-0166: A made cog goes on a shaft by hand, and comes off it

- **Status:** Accepted, 2026-12-31. Adds the hands to ADR-0100 (a made gear is measured where it is mounted); that measuring is unchanged.
- **Context:** a cog could be sawn, filed and bored by hand, and then went on a shaft only by a command from a list. Nothing in the player's hands did it.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Tching et al., virtual constraint guidance (as reviewed in [Haptic Assembly and Prototyping](https://arxiv.org/pdf/1712.00750)) | Planes that meet at a hole's axis keep a peg in line as it goes in; the user moves it along | Taken: in line with the shaft first, then along it only. |
| SHARP, [geometric constraints with physics](https://www.academia.edu/112367651/Combining_Geometric_Constraints_With_Physics_Modeling_for_Virtual_Assembly_Using_SHARP) | Contact alone is weak at close fits; constraints are made and dropped as parts meet | Taken: a 25 mm hole on a 24 mm shaft is not left to the contact solver. |
| [A VR assembly project (Bremen)](https://cgvr.cs.uni-bremen.de/teaching/studentprojects/vrassembly/paper.pdf) | Parts snap to their mounting places | Refused: where along the shaft, how far round and which face first are the player's (principle 13). |

## Decision

1. **The hole is felt in the matter** (`mech_world/hole.rs`): its middle near both faces, its way through them, how wide it is, and that one can look right through. No label says that a thing is a cog.
2. **G brings it on.** With G held it goes before the shaft's free end, in line, and along the shaft as far as the crosshair is, until something is in the way (rays round it at three distances). The wheel turns it about the shaft, R turns it over before the end. Let go, it stays there if the hole is no tighter or looser than ADR-0100 allows; else it stays in hand, and why is told.
3. **It comes off as it went on**: taken hold of, it is drawn along the shaft past its free end, and only then to the body.
4. **The player leaves room**: stepping up to it they stop 44 cm before the way it comes, and step back from nearer.
5. **A post that stands fast with a shaft in it is not taken in hand.** (It came out of the ground with one press of G, the shaft left in the air.)
6. A shaft thinner than 40 mm is drawn bare. The iron housings at its ends stood where nothing held it, and the cog went through one.

The stand in `--shaft` and beside the bench of `--drawing` is staged: two posts, a 24 mm shaft and a crank.

## Measured

| | |
|---|---|
| Where it goes for where the crosshair is | 5 mm off at 15 cm along the shaft |
| Fastest on its way | 1.2 m/s; 2.3 m/s where the player first had to step back |
| True to the shaft once let go | under 1 mm |
| Looking how far it goes | 0.23 ms a look; finding the hole 0.7 to 1.1 ms, once as it is let go |

Tests by a player's commands alone: `a_cog_goes_on_the_shaft_and_comes_off_it_by_hand` (the crank turns it in between), `they_make_room_for_it_and_it_goes_on_the_other_way_round`; on the server `on_shaft_tests.rs`.

## Measured and rejected

| Tried | Why not |
|---|---|
| Pulled off along the shaft from where it is, a little ahead at a time | What it sagged by was kept and added to; it left the shaft's line. It is pulled along the line itself. |
| Stepping up to the place on the shaft, as to a place on the ground | The free end stood at the player's belly, with no room for the cog to come before it |
| Nothing that stands fast is taken in hand | The nozzle of a bellows stands fast too, and is taken off by hand |

## Limits

- Only what has at least three teeth goes on yet: a pulley or a plain disc is refused ("no teeth"), as ADR-0100's measuring needs them.
- The shaft, its bearings and the crank are not made by the player yet.
- Through a gap between the teeth the ground behind is aimed at, not the cog.

# G3 from nothing: spawning in the woods with clothes on, to the first metal

Written 2026-12-31. The user: *"we also have to spend time how we can create a demo playthrough for g3: tying all things
together: spawning with nothing, making tools, felling a tree, cut the tree into workable planks after debarking it first,
making a fire, finding ore"* and *"coal for example: will have to be made from burning wood"*.

This is the order in which G3 is finished. A step counts as done when it has been **played by hand in one world, with
only what the steps before it gave**, not when a test or a staged scene does it.

**State**: *played* = the user has done it by hand; *tested* = a test does it with a player's commands; *staged* = works
only with things a scene lays out; *missing* = cannot be done.

## The chain

| # | Step | What it takes | State today | What is missing |
|---|---|---|---|---|
| 1 | Arrive with clothes only | Survival start | Tested (`survival_tests`) | A way to start it from the menu, with nothing staged |
| 2 | Find a hard stone and a flint | Loose stones by the ground they lie on | Tested | Chert lies only on limestone. **To measure: how far that is from the spawn** |
| 3 | Knap a flake | A blow of stone on flint | Tested, clumsy | The struck stone flies metres off: the other hand must hold it, as it holds small things at the forge |
| 4 | Stick, bark strip, stone axe | Peel bast, bind head to haft | Tested | Never played since hands and tools were rebuilt |
| 5 | Fell a tree | Notch and back cut | Tested with a made axe | The same; the axe's feel is older than the saw's and the knife's |
| 6 | Limb, cut to length, take the bark off | Axe, edge | Tested in parts | One go, by hand, on one trunk |
| 7 | Planks **without a saw** | Split with wedges, hew flat | Splitting tested | Wooden wedges cut by hand; boards flat enough to nail or peg. A saw needs steel, so it comes after step 13 |
| 8 | A place to work | Bench from split wood, holding by pegs | Staged | The benches so far have steel tools and a vice lying on them |
| 9 | Fire **without steel** | Rubbing wood on wood, or flint on pyrite | Friction heats what is rubbed (tested) | An ember by rubbing; tinder made by hand; charred cloth and a steel bar are only in the scene |
| 10 | Burn wood | Sticks and logs that catch from one another | **Missing in play** | Only heaps of charcoal burn. Needs solids lit by what they touch |
| 11 | Charcoal | Wood stacked, covered with earth, burned slowly, opened | Simulated beside the game only | A stack and its cover built by hand. The agents' `clamp-burn` branch is part of this, not reviewed |
| 12 | Clay: pot, mould, furnace | Dig clay, shape it, dry it, fire it | **Missing** | No clay lies in the ground of the planet; nothing shapes it; firing is not there |
| 13 | Ore | Find it, dig it, crush it | **Missing** | Copper ore starts 300 m down, tin ore is not on the planet. Dug ore cannot yet be made into a charge that smelts |
| 14 | More heat | Bellows of wood and hide | Staged, cannot be put together by hand | A hide that bends; where hides come from |
| 15 | Smelt, pour, cool | Pot on the coals, tip, mould | **Played** with tin bars (ADR-0168, 0169) | From ore |
| 16 | A metal tool | Cast head on a haft, ground sharp | Binding a head tested | A cast head as a tool; sharpening on stone |
| 17 | Shovel things about | A wooden or clay-edged shovel | Digging tested | Moving charcoal, earth and ore by the shovelful, with the mouse as the saw is |
| 18 | Cog, shaft, sawmill | Carve, bore, mount, crank | Cog, boring **played** | Bearings and crank by hand; the timber's carriage |

## What this says

1. **The middle is missing, not the ends.** Woodwork at a bench and pouring at a forge can be played. Between them there
   is no fire from wood, no charcoal, no clay and no ore.
2. **Two gaps are in the world itself** (clay, ore near the surface). They are small and block everything after: first.
3. **Metal before the saw.** The order the user named (tools, tree, planks, fire, ore) holds if the first planks are split,
   not sawn. That is also how it was done.

## Order of work

Each stage ends with something the user plays.

- **A. The wood, from nothing** (steps 1 to 7): start with clothes only; flint within a short walk; the free hand holds the
  stone that is struck; axe, tree, bark, split boards. Mostly there already: it is tying together and feel.
- **B. The fire, from nothing** (9, 10): an ember by rubbing, tinder, sticks that light one another. One generic law: what
  touches something hot enough catches. It also lets cloth and wood catch on the coals (open since ADR-0127).
- **C. The ground gives what is needed** (12, 13, 17): clay in the banks, copper and tin ore where weather has laid them
  bare, a shovel; clay shaped by the hand and fired in the fire of B.
- **D. Charcoal and metal** (11, 14, 15, 16): the earth-covered stack; the furnace of clay; ore to metal; a first cast axe.
- **E. The machine** (8, 18): bench, cog, shaft, crank, sawmill, with tools the player made.
- **F. One go**: A to E in one world, by script with a player's keys, then by the user. Then G3 is done.

## Rules it keeps

No prebuilt parts; no recipes; one law for every material; no names of what is about to happen, only of what is seen
(LAWS.md, law 8); prior work looked up before each stage and written into its ADR; every tick within 5 ms.

## To measure before stage A

- From the spawn: metres to the nearest chert, to water, to a tree thin enough for a haft.
- Time a player needs for steps 2 to 5 by script. Over ten minutes to the first felled tree is too long for a demo.
- Where clay and ore would lie by the geology there is (weathered shale and granite; the oxide cap over a copper deposit).

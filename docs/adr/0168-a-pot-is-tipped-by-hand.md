# ADR-0168: A pot is tipped by hand, and what is molten runs out by itself

- **Status:** Accepted, 2026-12-31. Replaces the pouring command `Command::Pour` (protocol 67). Protocol 85, saves unchanged.
- **Context:** G3.2. Until now the pour key named a vessel in reach, and a quarter second's worth of metal was in it. Nothing of that was seen, the pot in the hands did not move, and a pot knocked over kept what was in it.

## Decision

1. **Nothing is told to pour.** Every tick (`world/pour.rs`) the server looks at each vessel with something molten in it. If its level stands above the lowest part of the rim, it runs out there: held, dropped or knocked over alike. There is no command for it any more.
2. **How fast** (`pour_geo.rs`): the melt's level is found exactly for the hollow as it is turned. Over the opening's edge, `C_d · √(2 g h)` with `C_d` = 0.6 is summed over 12 heights of the part that is under the level. That is a weir's law, 0.6 as in ISO 1438. The last millimetre stays in, about what clings to clay.
3. **Where to**: along a falling body's path from the middle of the flow at the rim, to the first thing it meets. If that is the opening of a vessel, it is in there. Else it is a puddle.
4. **A puddle** (`pour_spill.rs`) is 6 mm deep, twice a molten metal's capillary length. More that lands on it widens it. It is set metal half a second after the last came, and its heat goes to what it lies on. Less than 2 g is loose drops.
5. **A vessel is hollow.** Its body is a floor and four walls, and it is drawn so, with what is in it up to its level, glowing by its temperature (`vessel_view.rs`). The stream is drawn as thick as so much metal is at its speed. What is hollow of boards or hides stays closed, and a hollow over 8 times as long as it is wide is a pipe: nothing records where a hollow is open.
6. **A casting is born once** nothing more was poured for two seconds, on the mould's floor and as high as it filled it.
7. **The hands** (`tipping.rs`): a vessel is carried upright. While `Y` is held it is brought over the crosshair and tipped to the left at 0.6 rad/s, about the corner of its rim, which stays 6 cm over the place. So how long the key is held is how far it is tipped, and letting go stops the metal. The player steps up to what is out of reach, and the eyes stay on the place. Nothing snaps to a mould: a pour aimed beside it lands beside it.

## Prior work

- **Weirs and notches**: ISO 1438 (thin-plate weirs) gives discharge coefficients about 0.6 for rectangular and V-notches. A tipped square pot is a V-notch that opens as it turns.
- **Foundry practice** pours over a lip held close above the sprue, in one go and without a pause: a broken stream leaves cold shuts. Point 6 forgives a short pause and nothing more.
- **Spread of melts**: on what it does not wet, a liquid lies about twice its capillary length `√(σ/ρg)` deep: 2.8 mm for tin, 3.8 mm for bronze.
- **Games** mostly pour by a click on the target or a bar that fills. Those with hands to steer (virtual-reality kitchens, for instance) tip the vessel itself; that is the way taken here.

## Measured

- Played by commands from a cold hearth (`forge_play_tests.rs`): tin molten 450 s after the pot goes on, poured in 2.2 s, 1.3813 of 1.3816 kg in the mould, set after 241 s, the bar lifted out by itself.
- With the hands (`tipping_tests.rs`): the lip 1.5 cm beside the place aimed at, 6.6 cm above it; the pot leans at most 17° as it is taken up.
- No metal and no heat is lost (`pour_tests.rs`): what left the pot is in the mould, in the puddle or in the drops.

## Measured and rejected

| Tried | Why not |
|---|---|
| A command that pours, with the target named | Nothing had to be held over anything; a pot that fell kept its metal |
| Quarter-second pulses through a lip of 15 % by 5 % of the pot's edge | The flow did not depend on how far it was tipped |
| "Over the mould" by its outline | A wall counted as its opening |
| The melt's level in the planet's coordinates | 6 400 km from the middle the volumes were rounding: upright pots leaked, and no tin ever got hot enough. Reckoned from the vessel's own middle |
| Vessels solid to physics | The casting came up on top of the mould and closed it |
| Each first trickle a casting of its own | It froze at once and closed the mould |
| A drop of less than 1 g as a body | Dozens of bodies from one pour |
| The pot carried slantwise like a stick | It was empty before the player stood up (24 puddles) |
| The place aimed at anew at every step towards it | The crosshair ran on before the player, 70 cm past the mould |
| Every hollow of clay an open vessel | The bellows' pipe became a trough: no air reached the fire (four heat tests found it) |
| Standing as near as to take a thing up (55 cm) | The head was 30 cm past the pot: nothing of the pouring was seen. Now 88 to 98 cm |
| Molten metal drawn as bare metal | It showed the dark of the sky, and looked like water |

## Limits

People are not burnt by a stream or by a hot pot. The stream loses no heat on its way. Half-molten metal pours as if it were liquid. A mould has no draft: its casting may lift it for a moment. All in `docs/future-improvements.md`.

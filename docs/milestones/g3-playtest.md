# G3 playtest guide (2026-12-21)

Three scenes, each its own command, run in the repo's folder. Nothing is saved. Esc: menu with
every control. The box at the bottom of the screen names what you aim at and its keys.

| Key | Does |
|---|---|
| W A S D, mouse | Walk, look |
| G | Take in both hands, or put down |
| Left click | Strike with, or work with, what is in hand (hold and drag to saw) |
| Q + mouse, R, Z | While holding: turn, stand up or lay down, roll |
| Wheel, Ctrl, H | While holding: nearer or farther, finer, hold still |
| F | Put into a container |
| J, K, U | Fasten, choose another fastener, take apart |
| Y | Pour molten matter |
| C, N, M | Creative kit, drawing pad, measuring tape |

## 1. Woodworking: `target\release\creeer_client.exe --woodworking-preview`

The bench holds a gear blank; saws, axe, drawknife, maul, brace, scribe and wedge lie on one side,
spruce on the other. Try: saw and split the spruce; carve the blank and push it about.
Tell us: does the blank stay put? Does the cut go where you aimed?

## 2. Forge: `target\release\creeer_client.exe --forge-preview`

1. Take the flint (grey stone, front row) and put it on the dark cloth tinder beside the charcoal,
   **right against the hearth's back wall**. In the open the first blow knocks it away.
2. Take the steel striker (small bar beside it) and strike the flint. Two good blows light the
   tinder in the test; it then lights the charcoal.
3. Then freely: ore into the crucible (F), bellows from planks, leather, cord and nozzle (J, K).
   A player has never done this part by hand: any place you get stuck is a finding.

## 3. Sawmill: `target\release\creeer_client.exe --sawmill-preview`

One person can saw with it (ADR-0126):

1. Take a cant (the two square timbers on the right) and hold it over the high end of the sloping
   bed, across the blade. Let it go: it slides down and comes to rest against the teeth.
2. Empty-handed, hold left click on the crank (Shift: backwards). Gears and belt turn the saw six
   times as fast; the cant sinks into it by its own weight as fast as your arms cut.
3. A cant takes about 80 s of cranking. Untried here: pressing on it, or laying the second cant on the
   first. Either should cut harder, until the press is too much and the blade stops.

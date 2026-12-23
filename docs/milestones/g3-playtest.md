# G3 playtest guide (2026-12-21)

Three scenes, each its own command, run in the repo's folder. Nothing is saved. Esc: menu with
every control. The box at the bottom of the screen names what you aim at and its keys.

| Key | Does |
|---|---|
| W A S D, mouse | Walk, look |
| G | Take, or put down where the crosshair is. Hold G to keep aiming, let go to set it down |
| Left click | Strike with, or work with, what is in hand (hold and drag to saw) |
| Q + mouse, R, Z | While holding: turn, stand up or lay down, roll |
| Wheel, Ctrl, H | While holding: hold it out where you look, or draw it in (all the way: carried again); finer; hold still |
| F | Put into a container |
| J, K, U | Fasten, choose another fastener, take apart |
| Y | Pour molten matter |
| C, N, M | Creative kit, drawing pad, measuring tape |

What you carry stays with your body: look anywhere, it hangs at your side or against the belly. It
goes out to where you look while you hold G, turn the wheel up, or place a building part. Strike
something small on the ground within about a metre, and you kneel and your free hand holds it.

## 1. Woodworking: `target\release\creeer_client.exe --woodworking-preview`

The bench holds a gear blank; saws, axe, drawknife, maul, brace, scribe and wedge lie on one side,
spruce on the other. Try: saw and split the spruce; carve the blank and push it about.
Tell us: does the blank stay put? Does the cut go where you aimed?

## 2. Forge: `target\release\creeer_client.exe --forge-preview`

The charcoal is the round black heap in the middle, with three black lumps before it; the tinder is the
thin black square on its left. The flint is the grey stone, the striker the small dark bar.

1. Take the flint (G), aim at the hearth's floor **between the tinder and the back wall**, and press
   G: it goes there. Stand within a metre of it: your free hand then holds it as you strike.
2. Take the steel striker (small bar beside it) and strike the flint. Two good blows light the
   tinder in the test; it then lights the charcoal.
3. Then freely: ore into the crucible (F), bellows from planks, leather, cord and nozzle (J, K).
   A player has never done this part by hand: any place you get stuck is a finding.

## 3. Sawmill: `target\release\creeer_client.exe --sawmill-preview`

Hold left click on the crank, empty-handed (Shift: backwards). Gears and belt turn the saw six
times as fast. **Known: one person cannot saw with it yet**: the blade stops as you bring timber
near, and does not yet push back on wood.

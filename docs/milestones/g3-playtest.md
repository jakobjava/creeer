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

From a cold hearth to a cast tin bar, about 15 minutes. Every step below was done in a test with a
player's own commands (`forge_play_tests.rs`).

1. **Fill the pot.** Three small tin ingots lie by the ore. Take one (G), aim at the clay pot, F. All three.
2. **Set the flint.** Take the flint (grey stone, front row) and put it on the dark cloth tinder beside
   the charcoal, **right against the hearth's back wall**. In the open the first blow knocks it away.
3. **Strike.** Take the steel striker (small dark bar) and strike the flint. About two good blows and the
   tinder glows.
4. **Light the charcoal.** Put the striker down, take the glowing tinder and lay it **on the slope of the
   charcoal**. Beside it is not enough: it must touch. The heap reddens there first; the glow crosses it
   in about 10 minutes and it burns for most of an hour. No bellows needed.
5. **Melt.** Put the pot on the hearth's floor against the charcoal. The tin is liquid after about 7 minutes.
6. **Pour.** Take the pot, hold it over the long clay mould, aim at the mould and **hold Y**. It runs until
   the pot is empty. Still solid: you are told that nothing runs out.
7. **Wait** about 4 minutes. The bar sets and comes to rest on top of the mould. Take it (G).

What does not work yet: **the bellows.** Two planks lash together (J, bast hinge) if you hold one
open against the other like a book; flat on each other you are told why not. The pipe can lie from
them to the coals. But the hide is stiff, cannot be fastened, and breaks things when pushed in, so there
is no blast, and copper and iron stay out of reach. The ore there is only to look at.
Tell us: did you know what to do next at each step? Did anything refuse you without a reason?

## 3. Sawmill: `target\release\creeer_client.exe --sawmill-preview`

Hold left click on the crank, empty-handed (Shift: backwards). Gears and belt turn the saw six
times as fast. **Known: one person cannot saw with it yet**: the blade stops as you bring timber
near, and does not yet push back on wood.

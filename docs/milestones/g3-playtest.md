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

From a cold hearth to a cast tin bar, about 15 minutes. Every step below was done in a test with a
player's own commands (`forge_play_tests.rs`). The charcoal is the round black heap in the middle, with
three black lumps before it; the tinder is the thin black square on its left. The flint is the grey
stone, the striker the small dark bar.

1. **Fill the pot.** Three small tin ingots lie by the ore. Take one (G), aim at the clay pot, F. All three.
2. **Set the flint.** Take the flint (G), aim at the hearth's floor **between the tinder and the back
   wall**, press G: it goes there. Stand within a metre: your free hand then holds it as you strike.
3. **Strike.** Take the steel striker and strike the flint. About two good blows and the tinder glows.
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

**Skip the sawing for now: laid by hand, the timber jams (ADR-0126).** What you can try:

1. Take a cant (the two square timbers in front). Go round to the right, to the side where the
   sloping bed faces you, look at the middle of the bed above the blade, and press G: it lies down
   across the blade and slides against the teeth. **Known: unless it lies within about a
   centimetre of the middle it swings round as you saw, and jams**; played in the game it did so
   after 30 s. A cradle that holds it square comes next.
2. Empty-handed, hold left click on the crank (Shift: backwards). Gears and belt turn the saw six
   times as fast; the cant sinks into it by its own weight as fast as your arms cut.
3. A cant takes about 80 s of cranking. Untried here: pressing on it, or laying the second cant on the
   first. Either should cut harder, until the press is too much and the blade stops.

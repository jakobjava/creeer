# One board: the plan (2026-12-23)

**Status: the saw is built (ADR-0129) and approved by the user, 2026-12-24 ("this feels exceptional"): do not change its feel unasked. The knife is built (ADR-0130); the user, 2026-12-24: "the hands and the arm block the view sometimes a bit too much (dont remove them completly, it is good for the immersion)": mended (ADR-0132), waiting for their second look. Marking is built (ADR-0134): the scribe held as a pencil, the mouse draws its line; waiting to be played. The same day: "when i hit the table with the scribe the table behaves completely weirdly": mended (ADR-0133).** The user rejected the woodworking feel on 2026-12-23.
Forge, sawmill and new features are frozen until they have marked, sawn and smoothed ONE board
and enjoyed it. Passing tests do not count as done; playing it does.

## Decided with the user

- The mouse moves the tool (hold left; the view stands still). The view leans in by itself.
- A line on the wood shows where the tool will cut, before it does; gone once cutting. (Chosen
  from three tried in a sketch. Amends "no HUD knowledge" for the held tool only.)
- Cuts only where the blade is; wood splits only when something is clearly driven in.
- Things stay in the hands. Looks come later. Open, to be judged by trying: the saw's weight
  (default: some), a crooked start (default: gives a crooked cut).

## What the recording showed, and the cause

| Seen | Cause |
|---|---|
| No tool or hand while cutting | `app/drag_stream.rs` only sends an aim; no working pose exists; the bench view hides the body |
| Knife cracks the wood at random | each tick of a stroke is sized as a driven wedge (`work/sizing.rs`): a split of about 0.2 m (noted in `drag_tests2.rs`, not acted on) |
| "Too fast: a moment" | the server's command limit (`session.rs::may_command`) refusing the client's own stream |
| Yellow crosses | `crossings.rs::draw_crossings`, drawn while any non-tool is carried |
| Bench breaks when a piece is laid down | members broke on steps the solver had not finished; a tool pressed down with an arm's full strength (ADR-0129) |
| No board on the bench | `play/woodworking.rs` stages the cog bench with a gear blank |

## Design

1. **Play it ourselves first.** A script mode for the real client (`app/script.rs`, new): hidden
   window, scripted mouse and actions through `mouse_moved`/`input`, `Renderer::capture` to PNG.
   Nothing is handed over before such a run has been looked at.
2. **A board scene.** The cog bench without blank and holdfast; one board along it, its end past
   the bench's edge; bow saw, knife, scribe. (There is no knife row in `data/tools.ron` yet.)
3. **Work view (client).** First click with a working tool on a solid in reach: lean in, the tool
   set on the wood. Then the mouse places it, the wheel turns it, held left works it, a walking
   key steps back. A saw strokes along its line only; knife and scribe move freely on the face.
4. **`Command::Stroke { target, into, along, travel }`** (new, protocol 69; next free tag 38):
   blade direction and travel are told, not guessed from aim points. Travel is capped at a hand's
   speed; at most one message a tick, so the limit is never met.
5. **Saw cut:** reuse `KerfBite`/`apply_kerf` (ADR-0126): a band across the whole engaged width,
   depth = stroke energy / (`sawing_energy` x kerf x width). Replaces the ragged per-tick patches.
6. **Knife cut:** a shaving, a thin `SolidCut::Plane` slab under the blade's path, committed when
   the pass ends. Force per width = R + sigma x t (Atkins): R from `g_split`/`g_cross` by the face
   cut, sigma the compressive strength along the cut. Check end grain: `g_cross` 8 kJ/m2 x 30 mm
   is 240 N before any depth. Beware `SLIVER_VOL` (2 cm3): a thin leftover layer goes as dust.
7. **Tool in the hands:** the bow saw's frame has the grip at its origin, blade along +Y, up +X,
   teeth 94 mm below the grip. Put that frame on the kerf floor and solve the right arm to it
   (`arms::Reached`), as `wield.rs` does; the free hand holds the board (`steady.rs`). The working
   edge's place should come from the item (`ItemLook`), not from the tool's name.
8. **Weight:** the tool lags the mouse as the cut resists (control/display ratio, pseudo-haptics).

Prior work: checked, in ADR-0129.

## After the board: what is left of G3 (2026-12-25)

In this order, each played by the user before the next:

1. **One clean board from beginning to end:** marked, sawn, smoothed. Boards and stones reached for
   by the hand as tools are (they still jump to it).
2. **A cog from the player's own drawing** (the user, 2026-12-25: "havent you forgotten to integrate
   the pen and paper system to build things like cogs?"). The drawing pad (N, ADR-0044) and staking
   a drawing in the world exist but are frozen since the reset, and nobody has checked them with the
   new way of using tools. Wanted: draw the cog, have its outline on the blank, and cut it out with
   the new saw and knife. First look at what of that works today.
   - The user, 2026-12-26, on the bench: "it feels 10x better than before but isnt perfect yet. i
     would like to move on for now". So this comes before point 1 is finished.
   - **a. From the pad onto the wood** (ADR-0148, `--drawing`): built, approved by the user
     ("great job, works perfectly").
   - No tool snaps to a drawn line (the user, 2026-12-26: "there shouldnt be any snapping to the
     paper lines, precision should come from the player"). Help comes only from things in the world.
   - **b. Cutting it out** (ADR-0149, `--drawing`): played, "feels pretty good but"; saw, knife on a tooth's side and view mended (ADR-0150): "feels pretty good, i want to
     continue for now". Asked for next: a way to be rid of the little pieces left in a gap. A file (ADR-0151)
     is built, not yet played; knocking them off with a blow comes after it. The blank
     stands in a bench vice, two saw cuts take each gap out, two notches of the wheel turn it to
     the next. The saw at a blank hanging out over the bench was rejected ("looks very unnatural").
     Left: the gaps' corners.
   - c. Its hole bored, and the cog put on a shaft (ADR-0100).
3. **Forge and sawmill unfrozen** and brought to the same feel.
4. **All three previews played**, what is found mended, and the complete `cargo xtask ci`.

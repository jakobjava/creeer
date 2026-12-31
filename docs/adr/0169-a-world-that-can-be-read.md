# ADR-0169: A world that can be read: real surfaces, real names, real grains

- **Status:** Accepted, 2026-12-31. Protocol 86, saves unchanged.
- **Context:** G3. The user played the forge and wrote: *"i have NO idea what to do because it looks like random blobs without any labels. i cant place anything in the round black big thing since everything slides off. what the hell are those graphics. the entire game needs better graphics"*. Then: *"go all in and make this game beautiful"*, *"make sure do document a consistent visual style. textures are still not allowed. keep it coherent and not 'ai slop'"*, and *"will these graphics also work in the finished game?"*

All of it follows from what a thing is made of, its size and its heat. Nothing here belongs to the forge scene but its sheet and where its things lie.

## Decision

1. **One look, written down**: `docs/art-style.md` §6a. Every surface is a palette token through the same layers. No images.
2. **Eight substances get their own token** (tin, bronze, raw and fired clay, fireclay, charcoal, slag, tallow) and two patterns, *Clay* and *Char*. Clay had been drawn as concrete, tin as steel, charcoal as rubber.
3. **A heap is its grains** (`heap_view.rs`): lumps of the size the heap is of, over the shape it is simulated as. The shape itself (`sim/items/bulk.rs`, `Mound`) is a cone cut off as high as grains of that size leave it, and grains hold what is set on them (`GRAINS_HOLD`). So a pot stands on coals.
4. **Everything has its name** (`data/names.ron`, `sim/items/called.rs`): the server tells it with the thing's look. It is what the thing is, never what to do with it (law 8).
5. **Heat is seen.** Bloom, adapted from Bevy (`CREDITS.md`), only on what sends out light. How a carved piece glows is told apart from its shape (`world/glows.rs`, `Matter::glow`), in steps of 10 K, when it changes. An ember not yet hot all through has the heat it holds in a share of its surface at the front's 1050 K: a red spot that creeps over the cloth, bright along its edge (`mesh.wgsl`, `hot_light`).
6. **Ground, plants and light**: fern and fallen leaves beside tufts and grit (`cover_plants.rs`, `data/ground/`), leaf shapes that hold together at a distance (`foliage_spray.rs`), a ground of patches (`ground.wgsl`), and the sky's reflection by the split-sum fit, which had made far ground pale.
7. **A staged scene tells its steps on a sheet** (`work_sheet.rs`), with the player's own keys, folded by F1. The keys of what is in the hands are one plate at the side, no longer across the middle.
8. **Hands and eyes at low things.** The player steps up to where the arms reach and no further, never onto the things (`stepping_up.rs`). The eyes stay short of what the free hand holds, and the trunk is not drawn where it bends on past them (`planet_eyes.rs`).
9. **What cannot be carried is refused with its weight** (`carry.rs`): what lies on a thing counts too. A hearth's floor had come up from under the fire.
10. **What rests on something the client does not simulate stays there** (`predicted/unseen.rs`). The heap had sunk 4 cm into the hearth on screen.

## Prior work

- **Bloom**: J. Jimenez, *Next Generation Post Processing in Call of Duty: Advanced Warfare* (SIGGRAPH 2014): 13-tap downsampling, tent upsampling. Bevy's version conserves energy and is MIT.
- **Ambient reflection**: B. Karis, *Physically Based Shading on Mobile* (2014): the analytic fit to the split sum, no lookup image needed.
- **Hash for scattering**: M. Jarzynski, M. Olano, *Hash Functions for GPU Rendering* (JCGT 2020), pcg3d.
- **Engines looked at for reuse**: Bevy and Godot are both MIT. Their renderers rest on their own worlds and 32-bit positions, ours on a planet in 64 bits; single passes can be adapted, and the notice must be kept.
- **Heaps**: angle of repose as before (ADR-0127); a heap of large lumps has a top a few lumps wide, not a point.
- **Smouldering** goes through charred cloth as a thin bright front with ash behind it; flint and steel light it at one point.

## Measured

- The sheet played with a player's keys: three tin bars into the pot (34.5 mm deep), the cloth lit by the first or second blow, picked up, laid on the coals.
- Graphics time, a tree felled at 1440p: 7.55 ms at the median (RTX 4070 SUPER).
- An ember from its first spot to all of the cloth: about 12 s, told in under 60 short messages. Before, none was sent: the cloth burned through and was black on screen.
- The fire in the heap, told slab by slab from the side it was lit at (`Heat`, the slabs ADR-0127 burns it in): by the cloth it glows after two minutes, over half the heap after five, all of it after nine.

## Found by playing it to the end

The first run by a player's keys from cold coals to the pour, ten minutes long. No test had gone the sheet's way:

- **A pot on top of the coals stayed cold** (295 K after ten minutes): a vessel belonged to a fire only if it stood on the hearth's floor within 3 cm. One that stands on the heap is in it now (`stands_on_bed`). It takes up heat with its bottom and with what its sides see of coals falling away at their angle of repose, (1 - sin a) / 2 of a half space. Tin is molten 100 s after it is stood on coals alight all through.
- **What two leaning bodies touch at was told wrong**: a face's patch at the middle of the whole face, though it touches along one edge. The bellows boards were hinged 30 cm from their mouth or not at all, by a millimetre of where they lay. The patch is cut down to what is within the margin first (`query.rs` `pressed_middle`). Hinged at the mouth, the upper board falls shut when let go (3 N·m against the lashing's 2): that it stood open before was the wrong hinge propping it, and the test that asked for it now asks where the hinge is.
- **A pot leant or rolled off the heap** where it was aimed at the slope, 35°: it was laid along it like a brick on a ramp. A person works a pot level into the lumps. A vessel aimed at a heap comes to stand on its level top, by the rim if it was aimed past that (`client/on_heap.rs`). Small solid things lie on the slope itself: on a side broad enough not to tip over there (`flat_on`), however they came to hand, and over the blunt edge between two of its faces as the two lie. By a player's keys: a pot at ten places up to 20 cm off the middle, the cloth and bars at three; none moved more than 3 mm.
- **The pour ran 10 cm past the mould**: the crosshair was aimed anew at every frame, and the eyes had bent down meanwhile. What is poured over changes only as the player turns the view; the eyes stay on it as the body steps and bends, as at any work (decision 7 of ADR-0128). The mould is seen filling.
- **The coals flashed white at the end of a pour**: the pot held low beside the hearth counted as in the coals (the box about a hearth lying askew is half as wide again as the hearth), and the last 0.35 mg in it took more heat in a step than brings it to the bed's temperature, gave back more, and so on to 1e31 K. It is over a hearth by the hearth's own shape now, and the exchange stops where the two are level.
- **What was taken up on the walk was torn away and leant**, 32° at 0.35 s of round trip: drawn about the player at once it leapt by as far as they had gone in that time, 0.4 m, was told to be held there, and struck what stood by; and the server's hands took it along with the walker, 6 cm, while it was to wait. It is drawn where it lies till the hands have it, their law starts from where the server has it about the player, and what waits is held still in the world. The pot stays upright to 1 part in 1000.

## Measured and rejected

| Tried | Why not |
|---|---|
| Glow strength 8.0 for hot metal | Everything over 900 °C was the same white. 1.9 keeps the colour by temperature |
| Moss as shoots, 40 to a square metre | A green noise at play distance; a pattern of the ground does it |
| Tufts in the depth prepass | Slower than what it saved |
| A heap cut off at 3 grains across | Still too narrow for a pot; 4.5 |
| Slabs of limestone or basalt under the forge | Glaring in the sun, or the charcoal vanished on it. Shale |
| Chert in its grey | Not to be seen on the slab; its weathered buff rind is as real |
| Eyes at most 0.3 m short of what is struck | They were still behind the player's own back |
| The trunk's end 0.12 m short of what is steadied | The head came past it, and the view spun round to look back |
| The cloth before the flint | The player's feet pushed it off the slab as they stepped up. It lies behind it |
| The cloth's mean temperature as its glow | Black for the first 12 s after it had caught |
| The heap's mean temperature as its glow | Black for six minutes with a fire creeping through it, then red all at once |
| The eyes over what is poured into as over what is put down | Its reckoning stops at 80° down; the view ended 10 cm beside the mould |
| What work brings to light told over the crosshair | It lay on the cloth that had just caught. Now over the name at the lower edge |
| The test of the pot taken up on the walk with less of a delay | It passed, and hid the fault: the delay is as it was, the taking up is mended |

## Limits

In `docs/future-improvements.md`: a hot vessel does not glow, a felled crown's branches glow as last cut, the ember's front does not start where the spark fell.

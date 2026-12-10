# The Laws of Creëer

> **Accepted by the user 2026-12-10.** These laws stand above every plan,
> ADR, brief and habit in this repository. Only the user changes a law, and each change is logged
> at the bottom with its date and reason.

Creëer is a **polished physics game**. The world is made of real matter, and the player is a body
in it. Everything the player does, such as felling a tree, splitting a log, knapping a flint or
building a bridge, is **a consequence of the physics, never a feature**. If a new kind of content
needs new code, the systems underneath are not general enough yet: fix the systems, not the content.

The core of the game (touching, holding, striking, cutting, carrying, joining, building) must be
**reliable**: free of bugs, doing exactly what the player expects every time, and consistent.
That is a fundamental, never polish: a bug in the core comes before any new feature.

Each law is one sentence, followed by what it means and how it is checked.

---

## I. The world: what exists

### 1. There is one kind of matter.
Everything physical is a **body**: a real shape, made of a **material**, held to other bodies by
**bonds**. Bonds include contact, friction, nails, lashings, roots, glue and welds, and each has a
strength. A tree is a wooden body bonded to the ground by its roots, and a log, plank, axe head,
rock, beam and machine part are the same kind of thing with different data. No kind of thing
gets physics of its own.
*Checked by:* architecture review, and one representation per physical thing (no separate
"standing tree", "felled log" or "piece" types describing the same matter).

### 2. Materials are complete data, and code holds no material constants.
Behaviour comes only from material properties: density, stiffness and strength along and across
the grain, fracture toughness, hardness, friction between pairs of materials, thermal and chemical
data. A new material, wood species, stone or tool needs data only. A missing property is a gap in
the data, never a constant in the code.
*Checked by:* a **made-up-material test** (an invented material in a test data pack must work in
every interaction with no code change), `creeer_tools validate`, and the data audits.

### 3. Nothing comes from nothing.
Mass, momentum and energy are conserved. Matter only changes form: wood cut away becomes chips of
the same mass, heat comes from friction or fuel, and a strike delivers the energy of the swing and
no more. In survival the player starts with the clothes they wear, and nothing else is handed out.
*Checked by:* conservation tests for every interaction, which sum mass and energy before and after.

### 4. What you see is what is simulated.
The shape you see, the shape you collide with and the shape the physics uses are the same shape,
within a stated tolerance. A distant or simplified level of detail is the **same law at a coarser
resolution**, never a different rule, and moving between levels of detail is invisible: no pops,
no colour changes, no jumps.
*Checked by:* tests that compare the rendered and simulated geometry per kind of body, and tests
that switch level of detail back and forth.

---

## II. Interaction: how anything happens

### 5. Every change in the world goes through one interaction chain.
**Contact → forces at the contact → the material responds → bonds and gravity decide the rest.**
The material can bend and spring back, dent, chip, cut, split along the grain or fracture. This
chain is the same for a hand, a tool, a machine, a falling tree, the wind and a river. A tree falls
because the wood left at the cut cannot carry the tree any more. A log splits because a wedge
along the grain opens a crack. A bridge collapses because its members fail.
*Checked by:* review, and law 7's checks.

### 6. The player acts only through their body.
The player has a small, fixed set of actions: **move, look, reach, grab, hold, turn what is held,
let go, and push, pull or swing**. A tool is just a body the player holds, and a machine is a set
of bodies driven by forces. The interface never changes the world directly. Creative and test
servers may add free materials and debug views, kept clearly apart from the game itself.
*Checked by:* the list of player actions is defined in one place, and adding to it needs the
user's approval.

### 7. Activities are names for outcomes, never code.
"Felling", "limbing", "bucking", "splitting", "knapping", "sawing" and "carving" are words a
person uses to describe what happened; they must not exist as functions, modes, menus, special
cases or data tables. The logic never asks *which* tool this is. It asks what touches the matter:
an edge, a point, a flat face or teeth, with what mass, speed and material. A thing's name
("a plank", "an axe") is a description worked out from its shape and material, for display only.
*Checked by:* a **banned-words check** in `cargo xtask` that rejects activity words in code
identifiers in the simulation and server crates, and a ban on logic that branches on item or tool
IDs.

### 8. No hidden knowledge: what the player sees is either real or something they put into the world.
The game never shows information that a person couldn't see, hear or feel in the real world:
- no progress bars or percentages ("notch 43 % through");
- no predictions of what an action will do;
- no stress or "will it hold?" indicators (debug views on creative and test servers only);
- no labels naming what is about to happen.

You see the notch deepen and hear the tree creak.

**Aids are allowed when they exist in the world**, made or placed by the player, as a real builder
uses them: drawings on paper, outlines staked out on site, marks, string lines, templates and jigs.
Building to those aids may snap and guide, because that is what a template or jig does, and
nudging parts around pixel by pixel is not the fun part. The test for any visual aid: *is it a
thing in the world that the player put there, or magic knowledge shown by the interface?* The
first is allowed; the second is not.
*Checked by:* review; HUD text is limited to the player's senses, their instruments and their
own drawings.

---

## III. Reliable: no bugs, works as intended

### 9. The core works as intended, every time, with no bugs.
Whatever the player does to the world, the result is what they would expect from the real thing.
A bug in the core loop (touching, holding, striking, cutting, carrying, joining, building) blocks
all new work until it is fixed, and its fix comes with a test that would have caught it. Typical
bugs this rules out:
- a body at rest jitters, creeps or slides where friction should hold it;
- something explodes, passes through another body or clips through it;
- a held object lags, wobbles or oscillates, or doesn't follow the hands within the arms' strength;
- a collision, impact or break doesn't look or sound like what it is.

*Checked by:* every reported bug is reproduced in a test before it is fixed, the whole test suite
is green before anything merges (no known failures carried over), and a **core-loop suite** of
tests runs in CI:
- resting stacks show no drift;
- held objects stay within a lag and oscillation budget;
- bodies do not overlap;
- impacts show no energy gain.

### 10. The game responds at once and always the same way.
Every action gets visible or audible feedback on the next frame, through client prediction, and
corrections from the server are invisible: no rubber-banding and no pops. The same action on the
same thing gives the same result everywhere: standing or fallen, near or far, survival or
creative (only what you are given differs). The simulation is deterministic.
*Checked by:* latency measured in the play benches, tests that replay the same input, and tests
that a save loaded again gives the same simulation bit for bit.

### 11. Fast and real together, never traded.
Every frame and every tick stays within its budget in the worst case, not just on average. A scene
that lags is a bug, fixed before new work starts. Realism is never cut to buy speed, and speed is
never postponed for later.
*Checked by:* the worst-tick and frame-time gates in the play scenes and `cargo xtask perf`.

---

## IV. The code

### 12. One path for each thing, proven by playing.
- **One path:** to generalise, build the shared path, move every caller onto it and **delete the
  old path in the same branch**. Nothing is kept for backward compatibility except save migration,
  which lives in one place. The code should get smaller as systems generalise, so a branch that
  grows the line count must say why.
- **Tests play the game:** behaviour tests drive the world only through the player's actions
  (law 6) and check physical outcomes against real-world ranges. For example: "a 30 cm spruce
  falls after 20–60 blows of a steel axe, towards the notch". No test calls an activity function.
  A test is never weakened to make it pass, and a changed expected value needs a reason from first
  principles.
- **Adapt before inventing:** before designing anything, find how proven games, engines and
  papers already solve it, and adapt the best of those into our engine, rewritten to fit our laws
  and code. Invent from scratch only where nothing fits, and say why in the ADR. If code is ported
  closely, its licence must allow it (MIT, Apache, BSD, zlib, CC0), and the source is credited.
- **Simple and small:** at most 400 lines per file; zero `unsafe`; the simulation crates know
  nothing of the client or server; record decisions in ADRs.

*Checked by:* `cargo xtask fast` / `ci` (file length, banned words, crate dependency direction,
line-count report), and a reviewer checklist made from these laws.

---

## Known breaches today (2026-12-10), to be removed

| Law | Breach |
|---|---|
| 1, 7 | Standing trees take their own strike path (`contact_standing_tree` and its "promotion" to a solid on the first hit). Felled trees with branches go through `try_limb_or_buck_crowned`, and built members through `cut_member`. The old `trees::Cut` summary is still kept for saves and the HUD. |
| 2 | Five hard-coded friction constants in the code disagree (0.3 to 0.9). Oak trees use birch wood data. Wood lacks tension and shear strength, fracture toughness and hardness (`docs/audits/material-data-audit.md`). |
| 4 | A struck tree's lower trunk changes colour. Poles slide down tree trunks (the trunk's collision shape and the trunk you see differ; `tree_joints_tests` fail). |
| 8 | Client side removed 2026-12-10 (ADR-0053): the automatic chalk cut-line preview, the HUD labels naming the coming action, the tree name's notch percentage, sight-only kilograms and the work ring's fill are deleted, and the client no longer displays "% through" notes. Server side removed 2026-12-10 (ADR-00XX): the "% through" note strings in `contact_work.rs`, `felling.rs` and `unbuilding.rs` and the numbered outcome notes (grams of bark, joules of a bruise, kilograms dug) are deleted. A chalk line the player drew themselves (chalk or a scribe as a held tool) would be allowed. |
| 9, 10 | Sixteen server tests fail: building by hand (held parts miss their target, poles do not sink into holes), poles on rims keep sliding, and a parked pile does not come back bit for bit. |
| 12 | 45 server tests are marked `#[ignore]` with unknown reasons. |

## Changes to the laws

| Date | Law | Change | Reason |
|---|---|---|---|
| 2026-12-10 | 8 | Snapping and guides are allowed when they come from aids the player put in the world (drawings, staked outlines, jigs); only magic HUD knowledge is forbidden. This replaces the absolute ban on snapping in plan.md Phase B principle 13. | The user: pixel-nudging parts is boring; pen-and-paper outlines are in the world, which is more real than a HUD percentage. |
| 2026-12-10 | 12 | "Research the prior work" became "Adapt before inventing": find how proven games, engines and papers solve it, and adapt that into our engine; invent from scratch only when nothing fits. | The user: much of what the game needs already exists elsewhere; adapt it rather than build it all from scratch. |

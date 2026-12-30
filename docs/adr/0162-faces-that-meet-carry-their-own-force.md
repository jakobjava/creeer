# ADR-0162: Faces that meet at a place each carry their own force

- **Status:** Accepted, 2026-12-30. Mends the contacts' start from the last step (`world/tgs/manifold.rs`).
- **Context:** the wedge sawn off a blank in the vice lay on the cut for 0.1 to 0.3 s and was then thrown, up to 17 m/s, in about every second run. Nothing else was within 8 cm of it. The user had reported pieces that fly off, a table that wobbles and things that vibrate at the vice.

## What was wrong

Each step starts the contact solver with the forces of the last step, kept by the bodies and by the place on the first body, rounded to 1 cm. Where a body touches two faces that meet at an edge, both contacts are at one place. They were added up, and each began the next step with half the sum. No such pair is in balance: the solver adds to the one that lacks something, and the next step halves the larger sum again. The two faces of a saw cut's end all but face each other (their normals 143° apart), so nothing moved and the sum only grew. A piece weighing 0.7 N was pressed with 18 000 N after half a second and with 1.3 MN after two. When one of the two was found a rounding step farther, it began with nothing, and the other threw the piece.

## Decision

A place keeps an entry for each of the faces that meet there: contacts share one only if their normals are within 25° (`ALIKE`). The entry keeps its normal, in the save too (version 42; what an older save tells is taken for the first contact there).

## Prior work

Box2D and PhysX keep a point's force by the pair of features that make it (edge or corner of the one, face of the other), which tells such faces apart by itself (known from their sources, not looked up today). Our faces are cut anew with every stroke, so they have no lasting numbers; the normal tells them apart as well.

## Measured

Five worlds taken from the game in the step before the throw, or while the force grew:

| | before | after |
|---|---|---|
| Most force on the piece in 2000 steps | 0.4 N to 1 338 000 N; three of five thrown | 0.3 to 0.5 N; none thrown |
| It comes to rest and sleeps | two of five | all |

Tests: `a_wedge_between_two_faces_that_meet_is_not_squeezed_harder_and_harder` (one of those worlds, its two bodies; it fails with the old rule), `faces_that_meet_at_an_edge_carry_their_own`.

## Two staged tests this showed up

- **The clamp pile** (`stage_clamp_pile`) was laid with three logs in the place of one. They burst apart, and what the pile did depended on how. It is laid nine abreast now, none inside another: 17.1 kg of char where the air is shut out, no leak.
- **The blow on a branch that lies on the ground** struck the same place thirty times, and once the middle was through, the hole. It is aimed at the wood beside the notch now, as a person would.

## Measured and rejected

| Tried | Why not |
|---|---|
| The normal rounded into the place's key | A face at 45° lies on the border of two roundings: its force would be lost and found from step to step |
| The place moved out along the normal by some centimetres | Two walls of a slot just so far apart would be one place again |

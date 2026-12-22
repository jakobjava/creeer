# The powered blade is solid

Status: accepted (2026-12-22). Supersedes the saw's resisting torque of ADR-0049. Asked for by the
G3 playtest: one player alone could not saw at the sawmill. Code: `creeer_sim::solid::disc` (the
disc against cells), `creeer_sim::solid::work::kerf` (the bite), `mech_world/types/saw.rs`,
`creeer_server/src/world/mech_blade.rs` and `mech_blade/hold.rs`, `mech_saw.rs`.

## What was wrong

- The blade lost 14·R N·m to every workable body whose *bounding ball* came near: a cant held
  10 cm clear of the teeth took it from 19 to 7 rad/s in half a second.
- It was no body. Matter passed through it standing still, and was cut only while it moved
  towards it, by a patch that took far more volume than its energy pays for.

So nothing could be laid on the blade, and the one pair of hands was needed both to feed and to
crank.

## Prior work

- **Specific cutting energy** (the classical model: main force = specific cutting resistance ×
  chip section). The packs hold it as gross work per kerf volume (`u_saw`, ADR-0046), with the rip
  and pitch factors of ADR-0071. **Taken**, now stated once for hand and machine (`sawing_energy`).
- **Fracture-mechanics sawing models** (Orlowski and Ochrymiuk, Wood Sci. Technol. 2013: pine
  toughness about 840 J/m², shear yield about 23 MPa; power = shearing + friction + new surface).
  They explain why thin chips cost more per volume. **Not taken**: the packs have neither
  number for every matter; the pitch factor stands for the size effect.
- **The feed (normal) force**: Porankiewicz et al., BioResources 6(4), 2011: it does not follow the
  main force by a fixed ratio and grows with the edge's wear. Crosscutting at constant feed force
  (bench studies of spruce and oak): the force sets the feed speed, more teeth
  in the cut share it into thinner chips. The USDA crosscut saw manual says the same of hands:
  pressing deepens the cut and costs work. **Taken**: the press is the input, the feed speed the
  result.
- **Bone sawing and drilling simulators** (Knott et al., ISBMS 2015; IEEE Haptics Symposium 2020):
  a constraint holds the tool out of what is left, and voxels go by the energy or the chip volume
  of each tooth. **Taken** in structure: hold against the remaining matter, remove by work.
- **Cutting in graphics** (Wu, Westermann and Dick's survey, 2014) treats the topology, not the
  force. No rigid-body engine we found has a blade that both holds and removes: games use a trigger
  volume and a timer, or split the mesh at first touch. **Not taken.**
- **Gravity feed**: old mill patents hang a weight on the carriage; portable mills tilt the bed so
  that log or head runs down into the cut. **Taken** for the sawmill's bed.

## Decision

1. **Contact is with the matter that is left.** `Disc::touch` clips each convex cell of a solid to
   the disc's plate and finds the rim's nearest matter and the points beside its two faces. The
   physics hulls (at most eight, ADR-0121) cannot carry a 4 mm slot; the cells can, so the kerf
   needs no record of its own.
2. **It holds by struts** (ADR-0023's one-sided spring-dampers, solved in the step with the body):
   one at the rim, up to four a face and cell, at 30 Hz and critical damping on the body's mass.
   Their friction, along the way the disc slides past, is what carries matter with the rim.
3. **The drag is the friction of that press**: μ·N·R at the rim, μ·N·r at the faces, μ the packs'
   for the pair. The shaft takes it as dry friction inside its own solve: it can stop the blade, and
   never turns it. Nothing that does not press slows it.
4. **The rim's drag work is the cutting work**, all of it and no other. It is saved on the contact
   until it pays for a 1 mm bite over the width of matter met, u·kerf·width·depth, and is charged
   for the volume truly removed. Meanwhile the matter sinks by the depth already paid for, so it
   goes down evenly. Matter without grain is flaked by the same contact's sizing as before.
5. **The sawmill's deck is a sloping bed** (60°, past the rest angle of spruce on spruce at
   μ = 0.5), split round the blade: timber let go above the blade slides into the teeth by its own
   weight, which leaves both hands for the crank.

## Results

RESULTS

## Measured and rejected

REJECTED

## Limits

- Friction as the cutting drag is a dull tooth's. Zero-rake theory gives a sharp one a main force
  about 3.3 times its normal force; with it a crosscut under the same weight would load the train
  that much more. No pack row states an edge's sharpness for a blade yet.
- The plate is taken as two thirds of the kerf. The spec states the kerf only.
- A bite is a straight band across the way in, not the rim's arc.
- People and bodies with no solid are not held (`docs/future-improvements.md`).
- What is saved towards the next bite (under one bite's work) is not saved with the world.

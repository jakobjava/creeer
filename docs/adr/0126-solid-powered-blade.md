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

Release build, this machine, one simulated player using only `Grab`, the steered hold, `Drop` and
`Crank` (`sawmill_preview_tests2.rs`):

| | laid square on the bed | let go level above the bed |
|---|---|---|
| the still blade then holds the cant (moved in 2 s, after 3 s to settle) | within 2 mm | within 2 mm |
| 10 × 8 cm crosscut | 80.9 s | 89.4 s |
| blade speed while cutting (mean) | 36.4 rad/s | 35.8 rad/s |
| worst server tick from the first turn to the two halves | 1.7 ms | 2.0 ms |
| the halves, 3 s later | 1.19 and 1.21 kg, 0.22 m from the shaft | 1.18 and 1.23 kg, 0.22 m from the shaft |

- The kerf takes 2.7 kJ, so about 33 W over the cut. (The press while cutting was not logged: at
  μ = 0.3 that power answers to 13 to 14 N on the rim. At rest on the still blade it was 26 N.)
- A 24 cm rod let down on a geared blade by 60 N: 17.6 kJ from the hand, 10.86 kJ in the kerf, and
  the section times the kerf times the law's 60 MJ/m³ is 10.86 kJ. The rest is the bearings' and the
  train's. Pressed by 2 kN instead, the blade stops after 55 J.
- A cant held a hand's breadth beside the turning blade changes its running down by nothing
  (under 1e-9 rad/s), where it used to take the blade from 19 to 7 rad/s in half a second.

## Measured and rejected

| Tried | Found | Verdict |
|---|---|---|
| The main force as 3.3 times the press (zero-rake Merchant, or `u_saw` over hardness) | By reckoning, not run: a cant's own 13–24 N would ask 10–17 N·m of a train that gives the blade 5–6 | Rejected for now; needs an edge's sharpness as data |
| Bed at 60° with its surface 7 cm above the shaft's axis (the teeth meet a cant's lower corner) | The cant tipped over the blade and fell off, blade still or turning | Rejected: the axis lies 4 cm above the bed, the teeth meet the face half way up |
| Bites up to 4 mm deep when more work was saved | The width met grows with depth on a round: 963 J of kerf out of 944 J from the hand | Rejected: 1 mm bites, and what a bite takes beyond its measure is owed |
| Each bite in the plate's own plane | The plate stands up to 0.7 mm aside in its kerf; leaves came off as solids of a gram or two and counted as "sawn through" after 4.5 s | Rejected: the wall of the kerf begun guides the next bite |
| Every cell in the plate counted as before the rim when measuring the width met | A wall leaned on by 0.1 mm was taken for the kerf's floor; bites went into air and the cut stopped 17 mm in | Rejected: matter poking in from one side less than the rim is pressed in is a wall |
| Work carried through the blade at 5 cm/s in tests (as before) | 5 cm/s of crosscut on the 24 cm rod is about 2.9 kW; the hand gives 60 W | The tests let the work down by a stated force |

## Limits

- **The sawmill forgives no crooked laying (found 2026-12-23, playing it in the client).** On the
  sloping bed the timber rests on one point, the teeth, with its weight above it: a balance. Swept
  over how far off the middle a cant is laid flat: 0 cm sawn in 82 s; 1 cm sawn in 90 s, swung 8.6°;
  3 cm in 93 s, 11°; 6 cm swings 37° and binds, not through in 150 s. Let go crooked it binds even
  from the middle (that test passed before by luck of where it started; ignored until fixed).
  Needed: a carriage that bears the timber on both sides of the blade, as a tilting-table farm
  saw's does, back and open when empty, brought to the teeth by the timber's weight.
- The bed was turned the same day to face whoever feeds it: a long thing is carried across the
  body, so facing the bed it lies across the blade. Stood beside the blade it lay up the bed.
- Friction as the cutting drag is a dull tooth's. Zero-rake theory gives a sharp one a main force
  about 3.3 times its normal force; with it a crosscut under the same weight would load the train
  that much more. No pack row states an edge's sharpness for a blade yet.
- The plate is taken as two thirds of the kerf. The spec states the kerf only.
- A bite is a straight band across the way in, not the rim's arc.
- People and bodies with no solid are not held (`docs/future-improvements.md`).
- What is saved towards the next bite (under one bite's work) is not saved with the world.

# ADR-0141: A walk on straight legs with loose arms, and a jump that is a stride

- **Status:** Built, 2026-12-25. Approved by the user, 2026-12-25 ("nailed it!").
- **Context:** the user, 2026-12-24: "robot like (for example how the arms swing when walking), unnatural and just unhuman", "the jump animation looks very bad and sprint jumping looks very weird"; 2026-12-25: "walking still feels robotic (especially the arms)".

## What was wrong

- Each arm swung in one plane by one sine, both alike, the trunk never turning against the hips.
- Walking, the standing leg stayed bent 26 to 47 degrees in mid-step, where a person's is nearly straight, and the swinging foot was lifted 12 cm.
- Every jump, standing or sprinting, was the same tuck of both legs; the landing was read as another leap and hung in the air for 0.15 s.

## Prior work

- Walking's joint angles and arm swing: Murray, Drought and Kory 1967; Perry's gait angles.
- Arms swing mostly by themselves, driven by the trunk: [Pontzer et al. 2009](https://pubmed.ncbi.nlm.nih.gov/19181900/). Arm swing by speed: [Kim, Hwang, Jung and Mo 2025](https://mdpi.com/2076-3417/15/12/6593).
- Shoulders turn against the hips: Wagenaar and Beek 1992; Crosbie et al. 1997.
- A runner is lowest over the standing foot, a walker highest: Cavagna, Heglund and Taylor 1977; Novacheck 1998.
- A running jump is a long stride: in hurdling the lead leg is stretched ahead, the other trails bent.
- Recorded movement: Quaternius' Universal Animation Library (CC0).

## Decision

1. **The upper body's timing is recorded, its size is measured.** `art/motion/gait_curves.py` takes the curves by phase from the recording into `data/motion/gait.ron`; `animate/recorded.rs` and `upper.rs` play them at the ranges Murray measured. The arms go a little across the body, the elbows late, the wrists loose, the chest against the hips.
2. **Our feet and legs stay ours,** and stand straighter (`feet.rs`, `hips.rs`): the foot swings low, the knee is nearly straight in mid-step.
3. **A jump goes on from the step it was made in** (`leap.rs`): standing, both legs; walking or running, one leads and one pushes off. The landing gives in the knees and goes on in the stride.
4. **It leaves the ground at the key press.** Nothing waits for a crouch.
5. **Jumping standing, walking and running, and stepping off a ledge, are in the range-of-motion test** (ADR-0128).

The running trunk's turn (15 degrees either way) is an estimate: no measured figure was found.

## Measured

| Walking at 1.4 m/s | Before | Now |
|---|---|---|
| Standing knee in mid-step | 26 to 47° | 5° |
| Thigh, forward and back | +48 / −6° | +36 / −16° |
| Toes over the ground, swinging | 12 cm | 8 cm at most |
| Swinging knee | 77° | 58° |

Running, the standing knee bends 44° at most and the hips are lowest over the standing foot. No joint turns faster than 9.8 rad/s where walking changes (the test's limit is 13).

## Measured and rejected

| Tried | Result |
|---|---|
| The recorded jump's poses | acted, a hero's: arms 70° out, hips down to 0.43 m |
| The recorded jog's chest, 44° either way | stylised; a third of it is used |
| The recorded legs | knee 24 to 37° bent while standing on it |
| The hips asked down from the start of the swing | they bobbed |
| The foot starting to swing still off its toe | it jumped at the lift |
| A softer landing (spring 9 to 18 1/s) | knees still bent after 0.42 s; fails the standing test |
| A nod of 1° a step | leaned back when stopping |

## Left open

- The hips dip about 1 cm as a runner pushes off.

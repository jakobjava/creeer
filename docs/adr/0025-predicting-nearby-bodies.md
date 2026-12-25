# ADR-0025: Predicting nearby bodies (G1.2e)

**Status:** accepted (2026-10-21).
**Context:** `docs/milestones/done/g1-plan.md`, G1.2e: the client predicts its own avatar alone (ADR-0008), so walking into a crate is learnt from the server a round trip late and shows as a correction. The gate: corrections over 1 cm ≤ 1 % of corrections.
**Builds on:** ADR-0008 (networking: snapshots, prediction, reconciliation), ADR-0023 (the character).
**Evidence:** `creeer_server/src/predicted.rs` and `predicted/nearby.rs`, their tests `predicted/tests.rs` (walking into crates, lossless and over a slow, lossy link), `creeer_net::snapshot` (`stale`).

## Measured first

Over 100–130 ms each way with one packet in twenty lost (`predict_tests.rs`, `play_tests.rs`):

| Scene | Corrections | Over 1 cm | Largest |
|---|---|---|---|
| Walking and jumping on bare terrain | 304 | 4 (1.3 %) | 1.4 cm |
| Walking into a row of six crates | 148 | 65 (44 %) | 38 cm |

The avatar alone is nearly within the gate already; what it touches is not predicted, and that is where the corrections are.

## Prior work

| Work | What it does | What it means here |
|---|---|---|
| Unity Netcode for Entities, prediction switching ([docs](https://docs.unity3d.com/Packages/com.unity.netcode@1.3/manual/prediction-switching.html)) | Most objects interpolated (a ping behind the server); those near the local player (what it collides with, what it triggers) switched to predicted (a ping ahead). A switch jumps an object by up to twice the ping between the timelines, so its pose is smoothed over a set time; prediction's cost grows with every predicted object | Taken: a bubble of predicted bodies about the avatar, the rest interpolated, a smoothed switch |
| Unreal Chaos networked physics, resimulation ([docs](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Chaos/FRewindData/OverlapsAnyResimBubble)) | Client-predicted, server-authoritative physics: on a correction, rewind to the corrected frame (from per-frame history, `FRewindData`) and replay the stored inputs; the "resim bubble" re-simulates only the particles whose state the correction could change | Taken: rewind and replay the bubble together with the avatar; a per-input history for the bodies a snapshot did not refresh |
| Rocket League (Psyonix, Jared Cone, GDC 2018, ["It IS Rocket Science"](https://gamedeveloper.com/design/video-the-rocket-science-behind-i-rocket-league-s-i-physics)) | Server-authoritative physics with client prediction by re-simulation (Bullet, fixed rate) | The same approach shipped at scale; its details not in the sources found |
| Glenn Fiedler, *Networked Physics* (gafferongames.com, 2014–2018) | State synchronisation with priorities; in shared-authority schemes, objects the player touches are taken over by that player | Not taken: the server stays the authority (ADR-0008) |

## Decision

1. **Bodies' matter in their spawn.** A rigid body's spawn carries its mass, friction, restitution and surface (E, ν, rounding), and whether it may be predicted: a lone rigid body, not a joint's side (a ragdoll's), not held (a character's). Protocol 6.
2. **Which a snapshot left out.** A body missing from a snapshot's bytes was either unchanged (the client's copy current) or left out by the budget (its copy behind), and the client could not tell. Of the bodies within `predict::NEARBY` (6 m) of the client's avatar, the server lists those the budget left out (`Snapshot::stale`), their room kept in the budget.
3. **Set back only where mispredicted.** The client keeps its prediction after each input (the avatar's and the bubble's motions). A snapshot that agrees with it at its input, within twice the quanta (positions 2/1024 m, velocities and spins 2/256, a milliradian), with the same bodies near, changes nothing. Chaos resimulates only on a misprediction too.
4. **The bubble.** Otherwise the prediction world is built afresh: the avatar from the snapshot, and the nearest predictable bodies within 0.95 × `NEARBY` of it (at most `MOST_NEARBY`, 12), each from the snapshot, or for one it listed as stale from the client's own prediction at that input. Bodies asleep there sleep in it (`Body::sleep_now`) and wake when touched. The inputs not yet applied are replayed on all of it.
5. **Drawn.** Bodies in the bubble are drawn as predicted. One coming in slides from where it was interpolated, one going out from where it was predicted to where it is interpolated, and each correction slides, all over the avatar's smoothing time.
6. **Not predicted:** other characters (their inputs are their own) and jointed bodies (ragdolls: the client has no joints).

## Validation (`predicted/tests.rs`, `server/play_tests.rs`)

| Scene | Before | Now |
|---|---|---|
| Walking into six crates, lossless | — | 1 of 163 over 1 cm (0.6 %, gate ≤ 1 %), the largest 1.8 cm |
| Walking into six crates, 100–130 ms, 5 % loss | 65 of 148 (44 %), the largest 38 cm | 5 of 148 (3.4 %), the largest 5.5 cm |
| Walking and jumping on bare terrain, same link | 4 of 304, the largest 1.4 cm | none over 1 cm, the largest 1 mm |

On bare terrain the gain is the set-back's: setting the avatar to the quantised state at every snapshot was itself a correction of up to a millimetre or two each time. CI gates the first two rows (lossless ≤ 1 % and < 3 cm; slow and lossy ≤ 5 % and < 10 cm) and the third (≤ 1 % and < 2 cm, tightened from 5 % and 10 cm). Crates pushed and come to rest are drawn within 1 cm of where the server rests them.

## Cost

The client's time setting back and replaying, per snapshot (about 30 a second), walking into the crates: 0.36 ms on a lossless link, 1.95 ms on the slow one (5.3 ms when it set back at every snapshot); on bare terrain 0.01 ms. A mispredicted snapshot over a slow link replays about fifteen inputs of the avatar and the crates it pushes: a few milliseconds on the client's main thread.

## Limits (also in `docs/future-improvements.md`)

- Other players' characters and ragdolls are not predicted: walking into another player is corrected a round trip late.
- A body at the bubble's edge, or pushed by something outside it, is predicted as if nothing outside touched it, until the server says otherwise.
- The replay's cost grows with the round trip and with the bodies pushed: about 2 ms a snapshot averaged over the slow link, a few on a misprediction.
- Walking into crates on level ground mispredicts more than on a slope (the character's box meets them face to face), and replays cost more for it: 4.5–7.4 ms a reconciliation averaged over the slow link at the spawn (G1.3i, amended below).

## Amended in G1.3i (2026-10-22): gated over an ensemble

Moving the spawn to level ground (ADR-0023, amended) failed the lossless gate: 3 of 163 corrections over 1 cm. Walking into the crates is chaotic: moving the row by a centimetre gave anywhere from 3 to 26, so one placement was one sample, and the old gate had passed on it by luck. The prior work is the climate modellers': Baker et al., "A new ensemble-based consistency test for the Community Earth System Model" ([GMD 2015](https://gmd.copernicus.org/articles/8/2829/2015/)), judge a chaotic model by an ensemble of runs, not one. The gates are now over eight placements of the row (0.56–0.63 m apart, 3.00–3.14 m ahead): the median and the worst share of corrections over 1 cm, and the largest correction, a tenth above what was measured.

| Eight placements, corrections over 1 cm (largest) | Lossless, of 163 | Slow and lossy, of 145–149 |
|---|---|---|
| Before G1.3i, the spawn by the pole | 0–1, median 0.5 (1.6 cm) | 3–10, median 6.5 (5.1 cm) |
| The plumb line and the avatar's sleep, by the pole | 0–2, median 0 (1.8 cm) | 0–6, median 3.5 (5.8 cm) |
| **The spawn moved to level ground (gated)** | **0–4, median 2 (2.9 cm)** | **5–25, median 16 (12.8 cm)** |
| The same, the crates turned 0.4 rad about the vertical | 0–1, median 0 (2.0 cm) | 1–11, median 6.5 (12.5 cm) |

Gates: lossless median ≤ 1.4 %, worst ≤ 2.7 %, largest < 3.2 cm; slow and lossy median ≤ 12 %, worst ≤ 19 %, largest < 14 cm. The changes of this amendment predict better where they were measured before; the level ground predicts worse. Its cause, measured: on level ground the character's box (it never turns) meets the upright crates face to face, a contact whose force a quantum of tilt redistributes; on the old slope the crates leaned, and turned crates predict as well as there. Measured and rejected: snapshots 4 to 64 times finer (still 3–4 of 8 placements over the old gate: the divergence grows from any difference), crates rebuilt at the server's exact rest pose (no change), the body as a 16-sided bevelled prism (worse: 0–9 lossless, 20–38 slow). A character whose contacts with what it pushes are well conditioned waits for G1.8's contacts (`docs/future-improvements.md`).

The client's replay cost over the slow link rose with the mispredictions: 4.5–7.4 ms a reconciliation averaged over the walk at the new spawn, against 2–4 ms by the pole (Limits).

## Amended in G1.4a (2026-10-22): the avatar drawn between its ticks

The user saw the upper body "four times, flickering every frame". The predicted avatar was drawn where its newest tick left it, so on a screen drawing faster than the 60 ticks a second it stood still for a frame or two and then moved a whole tick at once (5.8 cm running), and the animation (ADR-0027, G1.4a), measuring its motion frame by frame, read it as stop and go. Now `Predicted` keeps the avatar's pose before its last tick and the time since, and draws it between the two by the share of a tick passed: render interpolation (Fiedler, "Fix Your Timestep!", 2004; Unity's rigidbody interpolation). A correction moves the tick before with it, so the drawn avatar stays where it was and the smoothing takes it on as before. It is drawn at most a tick (17 ms) late. `Play::draw_later` lets the harness pass time between ticks as a client's frames do; the motion probe draws at 144 a second (`animate/probe_tests.rs`). The corrections themselves, and what is measured of them, are unchanged: they compare the prediction's own ticks.

## Amended after the user's play (2026-10-28): the clients' work measured and gated

The user's knapping gave 30 ms frames (ADR-0030, amended). Its cause was this prediction: a struck core, a body rocking beside the knapper for its swing's second, mispredicted at every snapshot, and every snapshot replayed the inputs not yet applied (3 in real time) with it, each step about 1 ms for the core's ground sampling. The client's session took 7–11 ms a frame. The core is now a body only from its blow on, so nothing is predicted while knapping.

**Measured.** The play harness timed only the server's tick. It now also times each client's own work (`Tick::client_ms`, the most of any client in a tick), counts its prediction's Newton iterations (`Corrections::work`, replays included; `Tick::client_work`) and takes the physics' phases of the clients' steps (`Tick::client_phases`); `creeer_tools play` prints them. A client's most work in a tick at CI's length:

| Scene | A client's most work in a tick (Newton iterations) | Its worst tick (ms, full length) | What it predicts then |
|---|---|---|---|
| crowd | 158 (tick 219) | 5.5 | crates dropped beside the players |
| work | 238 (tick 1) | 2.2 | crates struck, boxes carried |
| lumberjack | 5 | 0.5 | (felled parts are not predicted) |
| quarry | 468 (tick 45) | 2.8 | boulders rolling in the pit |
| toolmaking | 226 (tick 875) | 17.5 | four hammerstones put down, settling |
| builders | 1,955 (tick 521) | 317 (2,198 iterations at tick 623) | loose poles beside eight players |
| log_bridge | 144 (tick 143) | 220 (10,584 at tick 1,783) | poles and crates, the bridge breaking |

Each is gated a tenth above at CI's length (`play/tests.rs`, `CLIENT_WORK`). The worst are bodies settling or pushed beside the avatar: a replay's cost is the bodies' steps times the inputs replayed, at every snapshot that mispredicts them. *builders*' and *log_bridge*'s clients take up to 220–317 ms a tick (p99 106–111 ms) and *toolmaking*'s put-down 17 ms: a game's frames there are over budget. They are recorded in `docs/future-improvements.md` (*A client replays every body it predicts*) for the user to schedule. Choosing the bubble by what the avatar can touch within the replay (Unity's prediction switching), or cheaper hulls on the ground (P1's contacts), would cut them.

## Amended in G2.10 (2026-10-28): only what the avatar could touch

A client predicted the twelve nearest bodies within 5.7 m, and each costs its own step in every input replayed: boulders rolling across a pit 4 m away, or crates struck by others, were replayed at every snapshot that mispredicted them though the avatar could not reach them before the next correction.

**Prior work.** Unity's prediction switching predicts ghosts within a radius of the player and keeps them until they pass a margin beyond it, so they do not switch at its edge. Unreal Chaos' resimulation bubble re-simulates only the particles a correction could reach (both above).

**Decision** (`predicted/nearby.rs`, `Reach`, `chosen`):
- A body is predicted if the sphere about it could meet the avatar's (its box's) or another predicted body's before the next correction, each reaching as far as it moves in that time and a margin of 0.5 m. One touched moves at least as fast as what touches it.
- The time: the inputs replayed and four ticks more (to the next snapshot, and one lost).
- The avatar's speed: as now, grown by a jump at once (2.8 m/s) and its jetpack's most thrust (1,500 N on 105 kg: 14 m/s², more than the legs' 4 m/s²).
- A body predicted stays while within 1 m more (Unity's margin): one at the edge would otherwise switch, and rewind, at every snapshot.
- The twelve nearest of those at most, within 5.7 m, as before.

**Measured.**
- Walking into the six crates, the eight placements: the same corrections over 1 cm and the same largest on both links. The replays' work on the lossless link is 16–35 % less (placement 0: 7,482 Newton iterations against 8,944; 0.29 against 0.32 ms a reconciliation). On the slow link it is the same, since all six crates are within reach at its 0.3 s horizon.
- A client's most work in a tick at CI's length:

| Scene | Before | Now |
|---|---|---|
| work | 238 | 94 |
| quarry | 468 | 5 |
| toolmaking | 226 | 6 |
| builders | 1,955 | 1,917 |
| crowd, lumberjack, log_bridge | 158, 5, 144 | the same |

- The gates are a tenth above (`play/tests.rs`).
- *builders*' poles lie at its players' feet, so they are rightly predicted. The cost there is each pole's own step on the fine terrain: 7–15 ms a step until it sleeps, against 0.4–0.8 ms on the coarse terrain (`play/poles_probe.rs`). It is being worked on.

## Amended in G2.11 Q (2026-11-15): nothing resting on a structure

The prediction world has the terrain, the trunks and the bodies near: not the structures. At the bridge site a 1 t test weight set on the footbridge's deck was drawn on the gully's floor, 1.8 m under the deck still drawn whole, while the server, at 1–6 s a tick under the weight, had it resting on the deck (its newest snapshot 0.52 m above the gully's rims, the drawn weight 1.29 m below them): between the late snapshots the client replayed up to two seconds of its inputs with the weight falling through where the deck is.

**Decision** (`predicted/nearby.rs`, `against`): a body whose bounding sphere comes within 5 cm of a structure's member (the structure placed as the snapshot has its node 0) is not predicted, nor one whose sphere comes within 5 cm of such a body's (a second test weight set on the first fell through both); they are drawn as the snapshots have them. A structure's box about its nodes is tried first, so a body far from a large structure costs one test. *Prior work:* the bubble's rule (Chaos, Unity, above) predicts what the avatar could touch; it presumes the prediction world holds what those bodies rest on.

**Measured.** The bridge site's play-through (`--build-play site-load`), the test weight 3 s after it was set: drawn where the server's snapshot has it (below). Test: `a_body_resting_on_a_structure_is_not_predicted` (a test weight on a deck board and one on top of it left out, one 2 m beside them predicted).

**Limit.** The player's own avatar standing on a structure is predicted without it, corrected at every snapshot (read from the code, not measured: the bridge site's ticks were fast while the player walked the deck). Putting the structures near the avatar into the prediction world as fixed boxes (as the trunks are) would carry both; its cost is to measure first (`docs/future-improvements.md`).

## Amended 2026-12-25: what is built is in the prediction

The limit left in G2.11 Q is lifted for the player's own avatar: the members within 3.5 m are fixed shapes in the prediction world (ADR-0145). Bodies that rest on a structure are still drawn from the snapshots.

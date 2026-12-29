# ADR-0128: The body holds: hand first, then the thing

- **Status:** Accepted 2026-12-22 (the user on decision 1: "Stay with my body"). Built by 2026-12-23; not yet played by the user.
- **Context:** the user's forge playtest, 2026-12-22: "a very fundamental problem: the movement and handling of items is just awful in every way: visually bugged (arm contortion, passing through the body), the player does not hold items naturally (holding things behind the back, not gripping it properly with the hands but it just being INSIDE the hand), the items block the view when you look down, when the player walks and stops it does some additional steps"; "if [I] hit the stone it jumps and goes away"; "this needs quite a fundamental redesign".
- **Replaces, in ADR-0036:** the hold along the view's ray while carrying (2026-11-29), and the grips of `grasp.rs`. **Kept:** the physical grip and its strength (decision 1), putting down where aimed (2026-12-22), one carry for everything, R, Q, Z, H, J.

## What is wrong

Measured with `creeer_client --build-play hands <dir>` (real client and server, body animated every frame; `build_play_hands.rs`, `people_measure.rs`), seven things, looking level, 30° up, 35°, 60° and 85° down, then flicked 150° round, before any change:

| What the player sees | Measured | A person |
|---|---|---|
| Fingers inside the thing | clay lump 37 mm, cobble 17, granite block 20 to 68, board 25, pole 58 | on its surface |
| Wrists bent | small things 34 to 65°, stick 66 to 96°, pole 56 to 81°, granite block 91 to 128° | most tasks within 40°; at most about 74° bent in, 67° back, 39° and 29° sideways |
| Forearms turned | board 101 to 107°, granite block up to 121° | about 80° either way |
| Behind the back, turning round | the thing 69 to 103° off the way the trunk faces; the arm up to 39 mm in the trunk | carried round with the trunk |
| The view hidden, looking down | board 28 to 36 % of the screen, granite block 12 to 17 %, pole up to 22 %; the crosshair covered by the granite block from 35° down and by five of the seven things at 85° | looks past it |
| The hand bobs as one looks about | a small thing 0.50, 0.41, 0.33, 0.45 and 0.50 m below the eyes, looking level, 30° up, 35°, 60° and 85° down | hangs still |
| Steps after stopping | from 3 m/s the body stands after 0.8 to 1.1 s; 4 or 5 steps after the key, the last 0.5 to 1.0 s after the body stands still | the last step ends the stop |

**One cause for the first six: the order is backwards.** The view's ray says where the *thing* is and how it is turned (`Connection::direct_hold`); the server brings it there; then the drawn arm is bent to touch it wherever it is (`arms.rs`). So:

1. The thing follows the *camera*, the body follows the camera's way later (a right angle takes 3 s on the spot, `TURN_STAND` 1.2 rad/s): until then the thing is beside or behind the body.
2. The arm has no say. `arms::arm` bends elbow and shoulder to reach any hand frame; nothing limits the wrist, the forearm's turn or the shoulder, and nothing keeps the arm out of the trunk. The ragdoll has those limits; the drawn arm ignores them (against LAWS 4: what is seen is what is simulated).
3. The hand has one way of holding each kind of box, whatever that asks of the wrist.
4. The fingers close on a cylinder of at most 25 mm radius (`WRAP_MOST`) wherever the surface truly is, so on anything thicker they are drawn inside it.
5. Along the view's ray, what is held is *by construction* between the eyes and what is looked at.

**Stopping** is a second cause: `stop.rs` first ends the stride, then brings the feet side by side in further steps, and the stride's clock does not know where or when the body will stand. (The last two steps come after the body stands.)

**The struck stone** is a third: a 0.5 kg flint struck by a 0.6 kg bar while nothing holds it *does* fly (0.4 m, `forge_e2e_tests3.rs`). Nobody strikes one so: the other hand holds it. The player has no way to.

Five redesigns (2026-10-28 to 12-22) each changed where the ray puts the thing. None changed the order.

## Prior work

- **Turning on the spot**: 180° in 1.5 s (fast), 2 s, 3 s (slow); gaze first, then head, trunk, pelvis, the feet last (Khobkhun and Thanakamchokchai, Sci. Rep. 2023, 50 adults). Ours takes about 3 s for a right angle.
- **Wrists**: most tasks lie within 40° of bend either way and 40° of side to side in all (Ryu et al., 1991). The strongest grip has the wrist 15 to 30° back.
- **The arm's free turn**: with hand and shoulder fixed the elbow is still free on a circle; joint limits leave a range on it, from which one is chosen by a cost (Tolani, Goswami and Badler 2000; used for natural reaching postures by Chen and Li, Robotica 2022; Rosen et al., ICRA 2012). To be **taken**: ours fixes the elbow by a rule and lets the wrist pay.
- **Hands on things in games**: *Lone Echo* fits the hand to the surface it holds; Unity and Unreal grab kits either author a hold for each thing or close each finger until it meets the surface. To be **taken**: the closing (GraspIt's rule, already in `hands.rs`, on the true shape). Not taken: a hold authored for each thing.
- **Stopping**: the last steps are planned as part of the braking (gait termination studies, penultimate and last step).
- **Knapping**: struck freehand, the other hand steadies the core; else it lies on the thigh, between the feet or on an anvil (Crabtree's notes; archaeology reviews).

(From search summaries and abstracts, not the full papers.)

## Decision

1. **What is held belongs to the body.** Taken, a thing is held in a fixed hold in the hand and carried in an easy pose of the *trunk*: a small one in one hand beside the waist, the forearm a little down; a large one in both, low against the belly; a long one across both hands. Looking up, down or round does not move it. It goes out along the aim only when the player asks: G held or tapped (put down), H, J, Q and the wheel, and long parts being placed.
2. **The hold is chosen, not fixed by kind.** From the thing's true surface: places a palm can lie and ways round it, each costed by how far the carry pose bends wrist, forearm and elbow from ease. The cheapest is kept while held. No list of things, no special cases.
3. **The arm has a person's limits**, the ragdoll's and the wrist's as one table: the elbow's place on its circle chosen by the least cost, the forearm sharing the hand's turn, the arm kept out of the trunk. A hold that cannot be reached so is changed or the body turns or leans: never a bent wrist beyond its range.
4. **Fingers and thumb close on the true surface**, once a hold.
5. **The body turns as fast as people do**: 180° in about 1.5 to 2 s, head and trunk first.
6. **Looking down, one looks past what one carries**: it is held to the side or lower, never over the crosshair.
7. **A stop is planned**: when the key is let go the last steps are laid out to end as the body does; feet one before the other are a way to stand.
8. **The free hand steadies what is struck**, if it is small and in reach (about 1.1 m): a real grip of one hand's strength, for any tool on anything (`creeer_server/src/world/steadying.rs`). When it breaks, the hand keeps the largest piece it lies on. The body squats or kneels to it (`animate/steady.rs`).
9. **What strikes goes with the arm that swings it** (`animate/wield.rs`): raised, brought down with the thing's foremost part on what is struck, and back, the hand going round the shoulder; the trunk leans or stoops to bring the shoulder within reach, and only on the ground does it kneel.
10. **A person's ranges of motion are the test of every pose** (the user, 2026-12-23: "would it not be possible to define the range of motion of a human and then every weird behaviour could easily be detected?"). `animate/anatomy.rs` reads every joint of the drawn body off its bones; `anatomy_tests.rs` walks, runs, stops, carries and strikes, and fails naming the joint, by how much and when, on any frame more than 1° past a range, any bone snapping round faster than 35 rad/s, a knee or elbow in the ground, or a blow that ends more than 3 cm off what it strikes.

## A person's ranges

| Joint | Range used | From |
|---|---|---|
| Back | bent 50° on, 25° back; aside 25°; turned 31° | Luttgens and Hamilton 1997 |
| Neck | bent 60° on, 75° back; aside 45°; turned 80° | the same |
| Shoulder | raised 172°; behind 50°, less the higher; across 50° | Soucie and others 2011 (CDC, 674 people); Luttgens and Hamilton |
| Elbow, forearm | bent 150°; turned 87° each way | Soucie and others |
| Wrist | bent 72° each way; aside 32° | Luttgens and Hamilton; Ryu and others 1991 |
| Hip | bent 132°, back 32°; in 34°, out 45° | Soucie and others; in: Roaas and Andersson 1982 (28°, 5° either way) |
| Knee | bent 157° | Soucie and others: 138° to 142° turned by a therapist; more under the body's weight |
| Ankle | up 48°, down 62° | under weight (the lunge test, Bennell and others 1998); down: Soucie and others |

(From tables and abstracts, not the full papers.) Past what an ankle bends the heel comes up and
the foot turns about its toes. The simulated body's knees went to 137°, too little to kneel or
squat (hips 0.47 m up at the lowest, the arms short of the ground); now 155° (`ragdoll::LINKS`),
hips 0.37 m up.

## Gates (the same script, as a test)

Fingers at most 3 mm in and the palm at most 5 mm off; wrist within 40° carrying and never past its range; forearm within 80°; arm and thing never in the trunk; the thing within 45° of the trunk's front at any time in a 150° flick; the crosshair never covered while carrying, at most 10 % of the screen hidden; no step after the body stands still, at most 3 after the key; a flint on a flat floor struck with the free hand on it moves under 2 cm; worst tick still at most 5 ms. **And looked at:** pictures of every case, from the eyes and from the side.

## Measured after (2026-12-23, the same script)

| Gate | Before | After |
|---|---|---|
| Fingers in it, at most 3 mm | 7 to 68 mm | 0 mm, all seven things |
| Palm at most 5 mm off | | 1 to 5 mm (a stick thinner than the closed hand: held by the fingers) |
| Wrist within 40°, carrying | 34 to 128° | 5 to 29°, the pole 41° (**1° past**) |
| Forearm within 80° | up to 121° | at most 69° |
| In the trunk, turning round | arm to 39 mm | 0 mm |
| Thing within 45° of the trunk's front | 69 to 103° | at most 43° |
| Screen hidden looking down, at most 10 % | board 36 %, block 17 %, pole 22 % | block 7 %; board 16 to 20 %, pole 17 % (**missed**) |
| Steps after the key, at most 3; none once the body stands | 4 or 5 | 2 or 3; none |
| A struck stone within reach moves under 2 cm | flew 0.4 to 1.2 m | flint 0 to 3 mm; a 7 cm clay lump up to 27 mm (**missed**) |
| Joints past a person's range, all actions | 48 | 0 |

## Putting down, and the jacket (2026-12-23)

The user, of a picture of him laying a timber on the saw: "the upper body looks completely deformed again", and of his side under the raised arm: "gets compressed/indented". The joint test had passed: it never put anything down, and never read the upper arm's turn about itself. Both are in it now (four things, nine places, three turns each), and it found 105 faults. Causes and cures:

| What was seen | Cause | Now |
|---|---|---|
| He knelt in the air to a waist-high bed | The hips came down for anything below the shoulders | What is more than 0.7 m above the feet is leant to |
| The arm turned about itself up to 178° | Nothing counted it | Uneasy past 56°, never past 90° (`winding.rs::Shoulder`) |
| A hump over the shoulder, the back drawn like a wing | One bone an upper arm: all its turn was at the shoulder | Two: the turn builds up from shoulder to elbow (`people_skin.rs`) |
| A dent in the ribs under a raised arm | Bone heat gave the arm a third of the ribs' skin: they went 89 mm with it, and lowering the arms had pressed a 2 cm groove into the model | The arm's skin ends 8 to 14 cm off its bone (`art/engineer/body.py::leave_the_trunk`): 26 mm |
| Wrists 1° to 4° past their range | The forearm moved after the wrist was held in range | The hand is turned off the forearm where it came to be |
| A hand flipping over in one frame (188 rad/s) | No joint had a speed | Wrist 10 rad/s a joint, any arm bone 20 rad/s |
| The elbow behind the back, hands on a pole across the belly | No limit on where a shoulder goes in the arm's solution | The hand stops short of the hold, and a better hold is chosen |

Two tests keep it so: `whatever_it_does_no_joint_goes_past_a_persons` (no fault left) and `the_ribs_stay_as_the_arm_moves` (the drawn cloth itself, on the exported model; the model before fails it).

Limits: at the arm's furthest the fit check finds 8 more points seen past an edge in the full outfit than before, and the skin 9 mm through the base layer worn alone at 18 points. The cloth folds in front of a raised shoulder (133 cm² to less than half its width, 83 before): there is no collar bone to carry the shoulder forward.

## Measured and rejected

| Tried | Measured | Why not |
|---|---|---|
| Correcting symptoms on the old order (2026-12-22: small things in the palm, clear of the chest, hands slowed) | Fingers still 7 to 37 mm in, wrists to 86° | The thing still leads and the arm still follows |
| The hips back first, stooping to a stone | Bent double with the hips in the air | The knees first: squatting near, kneeling further off |
| The struck thing made a body only when the swing begins; a support under it asked for | 1 of 9 blows held | Held while it lies, handed on when it becomes a body |
| The swung stone left where it is carried standing, as made tools' bodies are | Kneeling, the shoulder was 0.23 m under it: the arm wrung up behind the back | Drawn in the hand that swings it (its body stays: `docs/future-improvements.md`) |
| The arm blended joint by joint from carrying to swinging | Forearm and hand snapped round at 163 to 183 rad/s | The hand goes along a way round the shoulder, the arm follows it |
| A wrist's limits measured about the unturned forearm | Palm down, it bent 70° sideways | Measured in the turned forearm's frame |
| Knees bent for waist-high blows | He knelt in the air | Above 0.7 m the hips come down 6 cm at most: he leans |
| A pole carried 5 to 12 cm lower | 11 to 17 % hidden, as before; stooped, one palm on top | At the height of level forearms |
| A thumb with two joints and no roll | "the thumb looks broken" | A saddle joint: 53° across, 57° of spread, 17° of roll (Cooney and others 1981) |
| The ribs' share cut in the game, by height | A ledge under the armpit instead of the dent, and the groove stayed | Cut where the model is made, by distance from the arm |
| The arm's share evened out over the cloth (5 to 200 passes) | More creased, 86 to 153 cm² | |
| The arm's skin ending 6 to 12 cm off its bone | Ribs 5 mm, creases 68 cm², but 80 more points seen inside the clothes under a raised arm | 8 to 14 cm |
| A wider seam over the shoulder than under it | The collar opened, or no less creased | One reach |

# ADR-0036: Holding by hand: a firm grip, steered by the player

- **Status:** Amended 2026-10-30, 2026-11-14 (G2.11 B / B2), and **2026-11-29 (direct spatial hold + contact-compliant hands + per-axis principal inertia grip)**. Waiting on the user's play at `--bridge`.
- **Amended 2026-12-22 (ADR-0128):** carried by the body, not along the view's ray; grips chosen on the true surface. Putting down where aimed stands.
- **Context:** the user's play of G2 (2026-10-28): "this current carrying/hold/grabbing system is absolutely horrible: things float, are not properly grabbed by the hand, start spinning for some reason, go through the player"; building "completely unintuitive, weird, slow (… it is difficult to get the things where you want them)". G2 cannot close until it is fixed. The user's aim: "a realistic system which does not make it hard just because the controls are bad; humans are beings which can manipulate things in space very well if the object is not too heavy". Chosen (2026-10-28): held firmly in the hand; for building, the part held where the player wants it and fastened while held; the key map below.
- **Replaces:** ADR-0027's G1.4f compliant hands (and its G2.9 amendment, raising by one end: now the grip's torque limit).
- **Builds on:** ADR-0023 (struts: capped springs solved with their bodies), ADR-0022 (joints; moved points' work booked), ADR-0024 (the energy guard's books).

## Prior work

- **Half-Life 2** (Source SDK `weapon_physcannon.cpp`, `hl2_player.cpp`): the held object is driven by a velocity controller towards a target pose (at most 1000 in/s, 3600 °/s); it is dropped only on a sustained error (after 1 s, beyond 12 in), never at a limit; hand pickup to 35 kg; the hold distance keeps it in front of the player. It sets the held object's mass to 1 kg so it cannot push the player: not taken (the reaction is real here).
- **Garry's Mod physgun**: the wheel pushes and pulls, E with the mouse turns, a key freezes the object in place: the controls taken (Q for turning; H holds it still).
- **Amnesia / Penumbra**: grab and drag with the mouse, the wheel for distance; reviewers found the gestures "take practice": not taken.
- **Boneworks / HurricaneVR**: hands as force-limited drives; heavy things need two hands; their melee felt "wobbly and laggy" (too soft). Half-Life: Alyx avoided physical hands for want of feedback to the player's own hand, as a mouse has none.
- **Catto's soft constraints** (Box2D v3 "Soft Step"), **Box3D's motor joint** (a velocity motor and a spring, each with its force and torque capped), **PhysX D6 drives**, **Jolt's motor springs**, **MuJoCo welds** (`solref`): a stiffness set by frequency and damping ratio, not N/m, so it behaves the same for every mass; implicit and capped.
- **Haptics' virtual coupling** (Colgate 1995) and the **god-object** (Zilles & Salisbury 1995): the hand's intent kept apart from the object and joined to it by a bounded spring-damper, the intent never running far ahead of a blocked object.
- **Lashing alone:** a square lashing is started with a clove hitch on the upright and the crossbar laid against it; its first wraps hold the crossbar while the rest and the frapping turns are drawn (Scouting Magazine, "Mark II" square lashing, 2019; scouting pioneering guides). No timing of lashing by hand was found (a Marine Corps knot course allows 30 s for a square knot): the tack takes its turns' share of the lashing's estimated time.
- **The hands drawn on what they hold** (surveyed before the drawing, 2026-10-28):
  - *Analytic two-bone IK* is the games' tool for an arm to a held thing: Unreal's Two Bone IK node puts the end bone at an effector (a socket on the object) and turns the chain so its middle joint points at a "joint target", optionally stretching the bones past 90–150 % of their length; Unity's Animation Rigging Two Bone IK Constraint has a target and a "hint" for the elbow, weighted in and out. Taken: an effector and a pole, blended in and out; not taken: stretching (bones keep their length; beyond reach the arm stops).
  - *Tolani, Goswami and Badler* (2000, "Real-time inverse kinematics techniques for anthropomorphic limbs") solve the elbow in closed form from the shoulder–wrist distance and place the arm by a swivel angle about that line, faster and surer than Jacobian or optimisation solvers. Taken, for the legs too: the law of cosines with the bones off the hinge's plane (the elbow and knee bend about x, their bones not in its plane).
  - *Half-Life: Alyx* draws no arms: Valve found no arm drawing that matched every player's real arms ("if you get it wrong, it stands out an enormous amount"); its hands snap to poses per object. Here the arms are the character's own, seen from behind, and must be drawn; the hands' place is the server's, so they cannot drift.
  - *Grasps:* GraspIt-style closing (each joint until its bone meets the object; G1.4b) on handles up to 50 mm across (Kong and Lowe 2005 tested 25–50 mm; 30–40 mm most comfortable); a box without handles held on its sides, the fingers under its bottom (a UFSCar study of industrial load handling: experienced and new handlers alike).
  - *Stooping or squatting:* neither is better for the back (van Dieën, Hoozemans and Toussaint 1999, a review of 27 studies); people mix them (Straker's semi-squat). Taken: the lean shared between the hips and the waist, the hips lowered with it.
  - *Drawing one's own steered load ahead of the server:* ADR-0025's prediction does not reach a load in the hands (the grip is the server's). The god-object's rule (above) bounds the correction: never further ahead of the server's load than the hands are yet to bring it.
- **Human limits**:
  - two hands lift about 58.6 kg to the elbows (ADR-0027);
  - one hand carries comfortably 9–10 kg (men's one-handed carrying);
  - the wrist holds about 11–12 N·m (Delp et al.: radial deviation 11.0, flexion 12.2);
  - forward grip reach is about 0.7 m;
  - stooping and squatting bring the shoulders from 0.818 of the stature down to about 0.43 of it, the trunk leant forward (Winter's segment lengths: hips at 0.23 of it in a squat, the trunk 0.29 of it leant 45°): for a 1.75 m person 0.7 m lower and 0.35 m on, so the hands reach the ground before the feet;
  - peak hand speeds in reaching are 1.5–2 m/s;
  - a braced hand places to about a millimetre, a free one to a few.

## Decision

1. **A grip** (`creeer_physics::world::grip`, solved in the body's group with its contacts and joints, as struts are):
   - **What it is:** a capped spring-damper from the point held and the node's turn to where the hands mean them, its target moving.
   - **Its law:** k·(target − p) + c·(target's velocity − p's): a vector Huber spring, stiff within the cap and constant beyond it. A load too heavy lags or sags; it is not dropped for it.
   - **Its turn:** alike, by three arms on the node's axes.
   - **Stiffness:** by frequency, 8 Hz critically damped (k = m·ω², c = 2mω; the arms' from the largest moment), so it settles in about a tenth of a second whatever it weighs.
   - **Caps:** its pull at most the hands' strength, 575 N with two hands and half with one. Its torque at most the two hands' grip, 57.5 N·m, or the wrist's 11 N·m with one hand.
   - **In the energy guard:** within a step its target stands still, so its spring is a potential, counted by its change as the struts' and contacts' are. The hands' work booked is their damper's drag at the target's own speed.
2. **The hands** (`creeer_server`'s `hands.rs`, `carry.rs`):
   - **One hand or two:** by need. One for what is at most 9 kg and levered at most 11 N·m about the grip (a made tool, always); two for anything else.
   - **What can be grabbed:** anything up to twice their strength (one end can be raised, the other resting where it lies).
   - **Where they mean it:** where the player steers it, held still in the world (steady), or by themselves before the body (elbow height, a forearm out; a tool by the side).
   - **Kept clear of the body, within reach:** at least as far out from its axis as the load needed when taken, and within 0.75 m of the shoulders, which come down by up to 0.7 m and out by up to 0.35 m towards what is held below them (stooping and squatting): what lies before the feet is held where it lies.
   - **The plan:** they bring it there along a plan in the body's frame, critically damped at 3 Hz, its acceleration within their spare strength, at most 2 m/s, never more than 0.25 m ahead of what they hold.
   - **The plan's turn:** alike, its angular acceleration within half of what their torque gives the load's moment, never more than 0.5 rad ahead of the load's.
   - **Supplied as planned:** its weight and the plan's acceleration.
   - **The body:** bears their last pull back at its centre.
   - **Dropped only** when it has been beyond the arms' reach (from as far as it was taken from, closing as it comes in) by 0.35 m for half a second.
   - **Held things pass the body's box.**
   - **Twist:** a slender load does not twist in the fist beyond the grip's friction (G1.7's rule, kept: `twist.rs`).
   - **Hand over hand:** a pole's hands move along it at 0.5 m/s when it lags behind where they mean to be the way the body faces, or when they push it forward (over 40 N) and it does not go. So a pole is walked up into its hole.
3. **Steered by the player** (protocol 30, with ADR-0008's round 31; the grip told, 32):
   - **The hold:** sent with every input (`AvatarInput::hold`: the load's centre from the avatar's, its turn, steady), delta-coded and quantised (1 mm, a quarter milliradian), so the client predicts with what the server applies.
   - **Taken:** it is held where it was, relative to the view.
   - **The keys** (`creeer_client`'s `holding.rs`; one way, the body leading: the user, 2026-10-29, after rejecting the modes below):
     - held before the chest, the forearms raised 30°, the load against the body (`carry::held`; one hand before its own half of the chest), the way the view heads;
     - lowered as the view looks down and raised as it looks up (1.6 m per unit of the pitch's sine: 45° down lays it on the ground before the feet), the body stooping within the arms' reach;
     - the wheel holds it up to 0.45 m farther out; Q with the mouse turns it, Q with the wheel rolls it; Ctrl makes all of it five times finer;
     - J fastens it where it touches: the hands keep it still while the other hand works, lashings too; G puts it down; T throws it.
   - **A hint** of these keys shows while something is held.
4. **Fastening while holding:**
   - **J fastens what is held where it touches**, held or not, nails, pegs and lashings alike: while the other hand works the hands keep the part still where it was (`hands.rs`: steady while the fastening is under way), with one hand's strength and torque, so a part too heavy for one hand sags unless it rests on something (the user, 2026-10-29: "i cant get things to fasten"; tested as the player builds, `server/build_flow_tests.rs`: a pole lowered onto another by looking down touches in 2.6 s and is nailed, or lashed, into one structure).
   - A lashing tacked under the rule before (an older save's) is finished with J (`tacking.rs`).
   - **Fastened, the hands let go:** the joint holds the part, and a part made a structure has other nodes than the one gripped (held on, it was yanked towards the old node's frame).
5. **Drawn** (the client: `creeer_client`'s `animate/grasp.rs`, `arms.rs`, `holding.rs`, `hands_rest.rs`; the own load in `creeer_server`'s `client/steered.rs`):
   - **The grip told** (protocol 32): `Kind::Character`'s `carries` is a `Carried`: the load, the point held in the frame the load is drawn in (its node 0's, to 1/1024 m) and one hand or two (one too while the other fastens). It is told when taken; again at once when the hands change, and when the point has moved over 1 cm along a pole hand over hand, at most every 6 ticks, as a structure's shape is (`grip_told.rs`).
   - **Where the hands hold** (`grasp.rs`):
     - one hand: the right, at the point held;
     - a pole (its box's least moment under a tenth of its largest: the server's `carry::SLENDER`): along its long axis, 0.4 m apart about the point held (`carry::HANDS_APART`), kept a hand's half breadth within its ends, each to the nearer shoulder; closed round it as G1.4b closes a hand on a handle (to 50 mm across; a thicker one has the palm on its surface, closed on 50 mm);
     - a box: on its sides across the body, the fingers curled under its bottom (`Hold::Edge`: each bone bends until it meets the face beyond the edge) when its bottom is within 0.3 m below the point held and 3 cm off the ground; else flat on its sides at the point held's height (`Hold::Open`), as people take a box up from the ground;
     - the thumb and index towards the body's middle, front and up as near as the pole lets them; the fingers on along the way the arm reaches.
   - **The arms** (`arms.rs`): two-bone inverse kinematics solved exactly by the law of cosines with the bones off the hinge's plane (`skeleton::Chain`, now the legs' too). The hand is turned to hold first, which puts the wrist; the elbow bends (at most 2.5 rad) to the wrist's distance, the arm turned at the shoulder with the elbow towards a pole back, a little out and down. Beyond reach the arm points at it as straight as it goes and stops: no stretching.
   - **In and out:** the arms reach over 0.35 s along a smooth step (at most about 1.7 m/s: peak reaching speeds 1.5–2 m/s), each joint's turn blended so the arm stays one; a hand's hold slides to a new place on the load at 1 m/s and 8 rad/s (hand over hand, a box turned to another face).
   - **The stoop** (`holding.rs`): along the way the server assumes (`reach::stooped`, now shared), only as far as brings each hand within 0.9 of its arm's reach, at most all of it: the trunk leant at the hips (70 %) and the waist (30 %) up to 50°, the hips lowered as far as leaves the legs 3 cm of their shortest reach, the head looking down by half the lean; followed critically damped (12/s).
   - **Facing it:** standing, the body turns to face what it holds once it is over 30° off its front, at 8 rad/s.
   - **The player's own load where steered** (`steered.rs`): drawn at the server's pose relative to the avatar plus the change of the hold since the input the server had applied at the moment drawn. The part the server has applied is released as a model of its hands' plan follows it (the server's law: 3 Hz, at most 2 m/s and 6 rad/s, the spare-strength cap for a body whose mass is known: `carry::PLAN_HZ`, `plan_spare`), stepped a tick at a time on the timeline drawn. Changes to or from steady, and held steady, count for nothing (the server holds a point in the world).

## Amended 2026-10-30: first-person placing

The user's play of the chest carry and Alt placing (2026-10-30): "moving the view around makes the character and the item completly loose its mind, everything looks and feels completly janky, i cant get things to attach to trees ... i do not understand how set a log in a hole ... this system has to fundamentally change ... effortless in the sense of not having to fight a system that does not behave the way you want it: the limitations of not having a way to measure things or to create cad ... can remain". Chosen with the user, question by question: first person by default; the held part rests against what the crosshair meets; a couple of metres' reach (an arm extender later); R stands it up or lays it down and Q with the mouse turns it; weight limits only what can be lifted, and what is lifted sits where it is aimed; J fastens in a short time the player sees; the first builds posts in holes with crossbeams, and a log bridge.

**Prior work.**
- *Unity's editor surface snapping* (Ctrl+Shift while dragging): an object is put on the surface under the cursor, flush, turned to its normal. Taken: the part rests on what is aimed at, side to surface, the point aimed at where they touch; no grid, no ghost.
- *Half-Life 2's player pickup* and *Garry's Mod* (above): held before the eyes at a set distance, turned with a key and the mouse. Taken: meeting nothing within reach, it hangs a metre before the eyes; Q with the mouse turns it.
- *Client-side prediction with server reconciliation* (Valve, "Source Multiplayer Networking"; Gambetta, "Fast-Paced Multiplayer", 2014): the client applies its own inputs at once by the server's rules, keeps those the server has not acknowledged, and on each authoritative state replays them from it. Taken for the own load: the hands' law for aimed things stepped on each input, started where the server had the load when it had applied one.

**Decisions** (replacing decision 3's keys and decision 5's model of the plan):
1. **First person** by default (`planet_view.rs`: the camera at the avatar's eyes, `reach::eye`; the own body not drawn); F5 puts the camera behind. Stripping bark moved from R to X.
2. **Placed where the crosshair meets something** within 2.5 m of the eyes (`reach::PLACING`; the ray looks 1 m beyond, into a hole's far wall), standing trees included (`Connection::surface_aimed`, `place_hold` in `client/place.rs`):
   - its long axis across the view, turned `yaw` by Q with the mouse, tilted by R (lying ↔ standing) or Q;
   - **lying**, with something under it within 0.3 m below the point aimed at: let down onto the highest thing under its whole length (nine rays along it), as a beam onto two posts' tops; else flush against what is aimed at (a trunk), its side to the surface's normal (from two rays beside the aimed one);
   - **standing**: let down from where its axis will be (off a hole's wall by its own half-width) until its foot meets what lies below, up to 1.5 m, and held 3 cm above it: aimed at a hole's mouth, the post goes to its floor;
   - **resting** (lying): held 1 cm above what it rests on, a ray under the point aimed at itself among those along it;
   - **meeting nothing**: a metre before the eyes;
   - **turning** (more than 10° from how it is meant): lifted clear by its half length and 10 cm, by the share of the turn left up to 29°, to turn in the air;
   - the wheel slides it along itself (±1.5 m, 5 cm a notch: a beam from one post's top to the next); Ctrl makes all of it five times finer;
   - the hold kept within the placing reach at the grip, as the server's hands keep it.
3. **The hands, aimed** (`hands.rs`): straight to the hold, at most 2 m/s and 8 rad/s (`carry::aimed_step`, the one law of the server's hands and of the client's drawing), not along the damped plan; held at the balance point (the plan moved with the grip, so it does not lurch), a long thing (over 0.3 m from its middle) in both hands; torn only beyond the placing reach from the eyes. While the other hand works (or held steady) it is held still where it is, not where it was aimed, with no reach or clearance clamp. By themselves (no hold) they carry as before: by the point taken, hand over hand.
4. **Fastening** (`building.rs`, `tacking.rs`, `building_parts.rs`): J fastens the held part where it touches; held, one J fastens every crossing it touches (up to five, a fastener each): a beam held on two posts' tops is nailed to both. Times are short and seen, with a ring on the screen: nails 2 s, a peg 10 s, a lashing 8 s (`data/fasteners.ron`), a post's backfilling 8 s. Parts 3 cm apart still touch. A fastening that would not hold (`would_hold`: the fastener's law for the two parts, a nail's penetration among it) is refused before the parts are merged. P sets a post while it is held.
5. **The own load drawn** (`steered.rs`): the hands' law stepped on each input's hold from where the server had the load when it had applied an input (as drawn then, its own pose relative to the avatar), the newer inputs replayed from there; drawn at the server's pose moved on by how far the law took it from the input applied at the moment drawn to the newest. A gap in aiming (no hold) starts it afresh; held steady, it does not move.

## Amended 2026-11-14: building played and looked at (G2.11 B)

The user, 2026-11-13, after the first-person placing: "troubleshooting the same basic building system for hours ... nothing seems to work ... plays horrible". Every version so far had passed its tests and failed in the player's hands: nobody had looked. The user's choices stand (2026-10-30, and 2026-11-13: carried by hand; real pieces only; fastened by hand, quickly: "aim where two parts touch, one key, one nail, about a second and a hammer blow"; they choose where nails go and how many).

**Played and looked at first.** Whole builds are played through the client's own path, a frame at every step, first person with the crosshair and from behind: `creeer_client --build-play <bridge|frame> <dir> [--until n]` (`build_play.rs`, `build_play_scripts.rs`, `build_play_shot.rs`: a singleplayer game in real time, the keys pressed as a player presses them), and as tests through the client (`server/build_play_tests.rs`, `builder_tests.rs`, lossless and over 100 ms each way). The bridge: two 3 m, 27 kg poles taken from a pile, carried 4 m to a trench, turned along the view, laid across; three rails laid across them, each nailed at both ends.

**What the player met** (frames in the stream's `building/before-bridge`, numbers from `build_play_tests.rs`'s traces):
1. **A pole taken from the ground flew up out of sight.** Taken, it was turned at once to lie across the view and, being turned, lifted clear by up to its half length: it bobbed 0.4–1.8 m above the eyes, 3–28° off level, for as long as it was held (6 s traced), out of the view in first person; from behind it floated over the head, out of the hands' reach (frames 02–03).
2. **Rolled as it turned.** The turn asked was a whole turn to a set frame: turning, the pole was rolled about its own length too, and the grip's turn springs pulled at their cap against the fist's twist friction (`twist.rs`): 5–28° off level for four seconds.
3. **Carried, it hid the world.** Meeting nothing within reach, it hung a metre before the eyes at their height: a 3 m pole across the view covered all but the sky; along the view it ran back through the camera.
4. **Walking up to the gap, the player went into it.** Stopping from 3 m/s at the bank (and asked 1.9–3 m/s, she went 3.8–4.1), she slid on 1.4–2.2 m over the rim and fell into the trench, letting go (A4's: the character's walking; scripts and tests now slow the last metre and a half, as anyone walking up to an edge does).
5. **J aimed where a held rail rests on a pole moved the rail.** It follows the crosshair: aimed at the crossing, it was re-centred there; the crosshair, past it on the ground, asked nothing (frames of the first full run: "ground · 1.2 m", no command).
6. **The first fastener (75 mm) cannot nail a 60 mm rail to anything** (15 mm into the second part, 6 d = 19 mm needed): refused, unless the player knew that K chose another.
7. **One J nailed every crossing a held part touched** (up to five), not where the player chose.
8. **A nail took 2 s written in the catalogue**, not the work of driving it.
9. **In first person the player has no arms or hands** (the own body is not drawn).
10. A 3 m pole is named "stick" at the crosshair (for A3's prompts).
11. **A part taken from under others stays caught:** a pole taken from beneath another came up steeply (27–40° off level) and was carried so; a rail taken from under two others that had fallen across it stayed by the feet while the crosshair aimed it into the gap (not fixed: the hands pull it straight towards where it is aimed; lifting it clear of what lies on it first is left, `docs/future-improvements.md`).

**Prior work** (surveyed 2026-11-13; the user has not played most of these: what they teach is told plainly):
- *Sons of the Forest* (Endnight, 2023), the best-known carried free-form log building: the log is on the shoulder; a placement outline shows where it will go and snaps to logs already placed; Q and R turn it, the right mouse button switches lying and standing. Taken: two states (lying, standing) on one key. Not taken: the outline and the snapping (principle 13: the part in the hands is the real part).
- *Kerbal Space Program*'s editor: W/S, A/D, Q/E turn a part 90° about its three axes, Shift for 5° steps; *Space Engineers* alike with six keys; *The Enjenir*: Shift, Alt and Ctrl with a drag turn about three axes, which players call fiddly (`docs/milestones/playability-plan.md`). Taken: as few keys as do it — R for the quarter turn that matters (lying ↔ standing), Q and the mouse for the rest.
- *Half-Life 2* and *Garry's Mod* (above): a held thing hovers before the eyes. Not taken for carrying: a long part there hides the world (defect 3); carried before the chest instead, as the HSE's guidance carries a load (decision 3 of 2026-10-29 rejected only its pairing with Alt-placing).
- *Held objects against the world*: games drive a held body to a kinematic target by a capped velocity or spring (HL2's physcannon; Unity and PhysX joint drives with force caps; ADR-0036 above): kept. What was wrong was the target (defects 1–2), not the drive.
- *First-person arms*: most games draw separate arms ("viewmodel") from their own camera; full-body ones ("true first person": *Arma 3*, *Escape from Tarkov*) draw the body and hide the head; the held object drives the arms by IK (the s&box wiki's held-object rig; Unity's Two Bone IK). Here the arms already reach the grip by two-bone IK (decision 5): the own body is to be drawn with its head hidden (not built: Limits).
- *Driving a nail*: framers drive a 16d common nail (88.9 × 4.11 mm) in 2.3–2.7 swings (Pro Tool Reviews' framing hammer tests; Bob Vila: 3–4 for a professional); a 1.09 kg framing hammer swung at about 10 m/s gives about 55 J (ADR-0027's sources); repeated hand-tool strokes come about twice a second (self-paced sawing 2.0 ± 0.4 Hz, PLOS ONE 2017; hammering studied paced at 1–5 Hz, EPFL; one strike a second was a fatiguing pace for 20 nails, Buchanan et al. 2016). EN 1995-1-1's withdrawal parameter f_ax = 20·10⁻⁶·ρ_k² for smooth nails.

**Decisions:**
1. **Taken, held the way it lay** (`Connection::held_turn`, `holding.rs`): its length turned as it lay (no spin in the hands), lying level or standing as R puts them (a pole taken from a pile, where it lay tilted 30° over another, was carried so tilted).
2. **Turned by the least turn** that lays its length where asked, from the turn last asked (`place_hold`'s `from`), never rolled about its length; and on the server (`hands.rs`) a round or square slender thing lying is turned only so far (the fist holds its own axis). Stood up, as before (a set frame).
3. **Carried before the chest**, meeting nothing within reach: 0.4 m below the eyes, its near side 0.35 m clear of them (at least 0.6 m ahead), and not lifted to turn in the air (it has nothing there to clear).
4. **J with a part in the hands nails it where it touches another nearest where the crosshair rests it** (`fastening.rs`: the held part and the crosshair's surface point; `nailing.rs`: the nearest touch); the hands keep it still meanwhile and let go when it is nailed (the joint holds it; a part on two supports rests on the other). **J again**, aimed at another crossing, drives another: one J, one nail (G2.10's one J nailing every crossing is gone).
5. **The hand reaches for the fastener** (`nailing.rs`): no name asked, the shortest nail at hand that holds there, then a peg, then a lashing (a 3.4 × 90 mm nail added: through a 60 mm rail it reaches 30 mm). K still chooses one by name; the flow no longer needs it.
6. **A nail's time is its blows** (`creeer_building::hammering`, `data/hammering.ron`): the work of driving it, W = d·(f_a·(t_a·L − t_a²/2) + f_b·(L − t_a)²/2), over the share of a blow that drives it (0.34 of 55 J, from the framers' 2.5 swings for 47 J), at two blows a second. A 75 mm nail through a 50 or 60 mm part of green spruce: two blows, 1 s; 90 mm through 60 mm: three, 1.5 s; 100 mm: five, 2.5 s. Each blow is told as it lands (`ServerWorld::take_hammer_blows`: who and where, for sound and drawing).
7. **Nailed while held, held still:** the nails driven into a part still in the hands are joints made when the hands let go (G); meanwhile the hands keep it still where it is, whatever the crosshair does (`Building::driven`; the client sends steady holds, `holding.rs`). So a beam on two narrow post tops is nailed at one end and the other with nothing sliding off between (let go after one nail it had pivoted off, G2.10), and the part is never held as a structure just merged (which had failed the solver, G2.10).
8. **The own arms and hands seen in first person:** the player's own body is drawn, its head sunk 0.5 m into the trunk (`People::first_person`), so the eyes see their own arms reaching the grip and the hands closed on the part.

**Validation (2026-11-14,** `server/build_play_tests.rs`, `build_flow_tests.rs`, `world/building_tests.rs`, `creeer_building::hammering`):
- A 3 m, 27 kg pole taken lying 45° to the way and carried 4 m looking level: held as it lay (−45°, level), never more than 0° off level (G2.11 before: 3–28°), 0.39 m and more below the eyes, steady before the chest while walked with (its distance ahead within 0.1 m).
- Two such poles each taken, carried to a 1.5 m trench, turned along the view and aimed into it, let go: each lies on both banks (ends 59 mm over the ground: the pole's radius), still, along the way across as the eye laid it (within 20°; 6° and 17° measured lossless), lossless and over 100 ms each way.
- The 16d nail of the framers' tests (47 J) takes 2–3 blows; the catalogue's into green spruce: 75 mm 1 s, 90 mm 1.5 s, 100 mm 2.5 s. No fastener named, two 50 mm poles crossed are nailed with the 75 mm nail in two blows, both told where they land, made one structure after a second.
- Two posts set in their holes (as before: 0.8° and 1.5° from upright), a 60 mm beam laid across their tops and nailed by one J at each end while held, let go: one frame, sinking under 2 cm in 3 s; a deck pole across two sills nailed at each.

## Amended 2026-11-14, second pass: the deck by hand (G2.11 B2)

What still stood between the player and the bridge site's footbridge (ADR-0039: three stringers across a 2.3 m gully, deck boards nailed across them), found building it at the site through the client's own path (`creeer_client --build-play deck <dir>`, `build_play_deck.rs`, a frame at every step) and in the client-path tests:

1. **A second nail between parts already of one structure was refused** ("nothing touches it there": a built structure's members do not collide with each other), so a deck's loops could not be closed.
2. **The nail went through the part aimed at:** aimed at a stringer under a board, up through the stringer's 150 mm and 25 mm into the board, which held nothing against pulling, yet was accepted.
3. **A nail driven into a held part was a joint only once let go:** between nails nothing held it to what it was nailed to.
4. **A part could not be rolled about its length:** a stringer (150 × 75 mm) must stand on its edge to carry anything (it carries a third as much flat), a deck board lie flat; R and Q turn a part about the vertical and up and down only.
5. **A part taken from under others, or aimed past things lying in the way, was caught:** the hands brought it straight to where it was aimed.
6. **A long part carried before the chest swung past where it was turned and back** (found building the deck: a 3 m stringer or pole taken across the view and turned along it with Q swung from 90° to 23° off the view and out to 62° the other way, for seconds).

**Prior work** (for 1–3; the nail's law and the carpenter's practice are ADR-0033's G2.11 section): framers and deck builders nail down through the board into the joist, two nails a crossing, holding the board with the free hand until the first nail is in, then letting go (decking guides; BTCV *Footpaths*). The Enjenir's nails are joints the moment they are placed. Half-Life 2 and Garry's Mod let go of what is welded or frozen; here the hands hold on, as a person's do.

**Prior work** (for 4, a third axis): *Kerbal Space Program*'s editor turns a part a quarter about its three axes with W/S, A/D and Q/E (roll on its own pair, Shift for 5° steps); *Space Engineers* six keys alike; *Garry's Mod*'s physgun turns about the view's two axes with E and the mouse (a roll needs two turns), Shift snapping to 45°; *Sons of the Forest* has R and Q and the right button for lying or standing (its logs are round: no roll); *Valheim* and *Satisfactory* turn about the vertical only; *The Enjenir* a modifier key per axis with a drag, which its players call fiddly (`docs/milestones/playability-plan.md`). Taken: KSP's roll as one key, a quarter turn a press about the part's own length, from how it is held (a sawn part lies two ways, flat or on edge: two presses come back). Not taken: snapping to the world's level (none: it rolls from how it is held), more keys.

**Prior work** (for 5 and 6): manual-handling guidance (HSE, *Manual handling at work*) has a load lifted clear first, then carried; robot and game controllers alike plan a heavy load's motion within what their actuator can stop (bang-bang profiles, Half-Life 2's physcannon capping speeds by mass). The first pass's travel lift (lifted while far from the aim) is in the table below.

**Decisions:**
1. **J nails wherever two parts touch at the aim**, whether or not they are one structure already (`world/building_crossing.rs`); several nails at a crossing are one joint of their number and spread (ADR-0033, G2.11).
2. **The nail goes the way a carpenter drives it:** from the side the player stands on, through the part there into the other, each as thick as it is along the nail; one too short to hold is refused before its blows, in the player's words. The hand reaches for the shortest nail that grips fully (12 diameters into the part behind): through a 50 mm deck board, the 100 mm nail (four or five blows, 2–2.5 s, not "about a second": that is the work of a nail that holds).
3. **A nail driven into a held part holds at its last blow** (`world/building_held.rs`): the parts are made one then, and the hands hold on to what the part has become, at its node nearest where they held it, still where it is, until let go (G). The body meets the structure again at once: it may be the deck the player stands on (held things pass the body's box). Once a nail is in, J aims at what the crosshair is on, not where it rests the part (`fastening.rs`): the part is one with the rest, and the crosshair passes through what the hands hold. (Held on as a structure just made had failed the solver in G2.10, `ImplicitSolver::new`; it does not now: the joint is made between nodes put in where the parts cross and the solver rebuilt, before the hands take hold again.)

4. **Z rolls what is held a quarter turn about its own length** (`holding.rs`, `Connection::rolled`; the controls' table, `bindings.rs`, and its prompt "Roll onto its edge, or flat", offered for squared parts): lying, the turn it is laid from is rolled once and kept as it is turned on; stood up, the set frame it is held in is rolled. The server's hands turn a part that is not round or square fully (`hands.rs`), roll and all.
5. **Taken, a part is first lifted straight up 25 cm from where it lay, turned as it lay** (`Connection::lifting_hold`, `holding.rs`: for at most about a second), then goes where it is aimed: what lay on it falls off, and it comes out from under. (Lifted while travelling far, the first pass's next idea for lying parts only, was not needed for the deck: the frames show its boards brought down from the chest onto the stringers clear of the others.)
6. **Aimed, a part is turned no faster than the hands' torque turns it and stops it** (`hands_plan.rs`, split from `hands.rs`): the plan's turn from the load's own (never more than 0.5 rad ahead of it, the god-object's rule the hands' unaimed plan kept already), at most the speed from which half their torque stops it in the turn left (√(2αθ)), and still at most 8 rad/s. The client draws its own load by the hands' law of speed alone (Limits).
7. **Played at the site** (`build_play_deck.rs`, `server/build_deck_tests.rs`): each stringer taken from its row, lifted, turned along the view looking level, carried to the near bank, aimed at its rim and slid out along itself over the gully with the wheel (the gully's floor, 1.8 m down, is beyond the hands' placing reach to aim at), let go; each deck board taken from beside its row's end, carried across the view, aimed at the middle stringer where it goes, nailed there (J, held still from then on), then at each crossing, two nails each, and let go.
8. **Play scenes' players hold** (`play::record::Act::hold`, recordings version 3; a client's own recording keeps the hold it sent): a scene steers what its players' hands hold as a client does, so a scene's bridge can be carried and laid by its players.

**Validation (2026-11-14,** `world/building_crossing_tests.rs`, `server/build_flow_tests.rs`, `server/build_play_tests.rs`, `server/build_deck_tests.rs`):
- A deck board held across two stringers on edge and nailed where it crosses the first: one with it after the nail's blows, still held, held still to 4 mm; nailed at the second, let go: two joints, the board 4 mm from where it was nailed.
- A stringer lying flat, taken, rolled (Z) and laid before her: held and lying on its edge (cosines of its 150 mm with the up over 0.97).
- A 3 m stringer taken across the view and turned along it (Q), carried before the chest: within 5° in four seconds (before: 90° to 23°, out to 62° the other way, still swinging).
- A rail taken from under two 3 m poles lying across it and aimed 1.5 m off: lifted first, it lies within 0.3 m of where aimed.

## Measured and rejected

| Tried | Measured | Why not |
|---|---|---|
| G1.4f's soft arms: 445 N/m (an arm's stiffness against unexpected pushes, Perreault), applied as the step's load | A 15 kg box rang at 0.87 Hz, damping ratio 0.47 (about 19 % overshoot, over a second to settle); the user saw held things float, lag and spin | A stiffness in N/m floats more the heavier the load; a load outside the implicit solve cannot be stiff |
| The hands' whole pull booked as their work over the way the point went | A 1 kg box raised 0.22 m had six of its steps redone by the guard | Within a step the target stands still: the spring is a potential; only the damper's drag at the target's speed is the hands' |
| Planning on regardless of the load (the plan led it without bound) | A pole lifted by its end fell behind the plan and was dropped "out of reach"; the work scene's boxes were never thrown | The plan is kept within 0.25 m of what is held (the god-object's rule) |
| Out of reach judged from the arms' reach alone | A pole grabbed where it lay, 1.5 m from the shoulders (the body bent to it), counted as torn from its first tick while its end rose | Judged from as far as it was taken from, that reach closing as it comes in |
| The plan in the world's frame | Walking off with 45 kg, the plan's spare-strength limit (1.27 m/s²) held the load back; the body walked into it, it trailed, and the hands yanked her over from behind (tipped at tick 219) | Planned in the body's frame: the body's own acceleration reaches the load through the arms, capped by the grip (ADR-0027 had learnt this of G1.4f too) |
| The held load colliding with the holder's body | 30 kg carried at 0.40 m/s instead of 1.20: the box rubbed along the body's single box (no chest and arms) | It passes the body; the hands keep it clear of it |
| The turn planned at a set rate (6 rad/s) whatever the load | A 1.4 m branch in one hand fell far behind as the body turned to walk off; the grip swung it round at 14 rad/s | Its angular acceleration within half of what the hand's torque gives its moment, and tied to the load's turn |
| The fist's twist left to the grip's turn springs (`grip_holds_twist` dropped) | That branch, drooping in one hand at the wrist's cap, spun about its own axis at 150 rad/s in a step | The fist holds a handle's own axis by its friction (G1.7's rule kept) |
| Hand over hand towards the point of the pole nearest the hands' target | The hands stayed at the very end of a pole raised overhead (the target above its end), and it stalled at 42° | Along it the way the body faces when the load lags, or when they push it forward and it does not go |
| The arms' reach measured from the standing shoulders alone | A pole lying 0.6 m before the feet, held steady where it lay to be nailed, was lifted 0.58 m in half a second into the arms' reach, off the pole it was to be nailed to ("not on the body as it was"): nothing could be held on the ground or lowered onto it | The shoulders come down and out towards it, as a person stoops and squats |
| The hold kept relative to the camera (its place from the camera, its turn the view's) | The user's play (2026-10-29): "things move around when you move the mouse (float away), things are not held in the hand ... the arm go through the body". The camera follows the avatar 4.5 m behind: turning the view swung the hold round the camera on a 4–5 m arc; the wheel's 0.25–1.1 m was from the camera; taken looking down, a stick stood up as the view came level. Played as the client steers (`held_view_tests.rs`): tilted 28°, drawn 66 cm beyond the hands' reach | From the avatar's eyes in the view's frame, turned with the view's heading only, and brought within the arms' reach before it is sent (`Connection::hold_in_view`, `reach::within_arms`, the server's own clamp) |
| Held where the view aims all the time (steered with the view, from the eyes) | The user's play (2026-10-29): "it looks like the item is manipulated in space and the character adapts to it and not the other way around; this makes the character crouch weirdly, when moving forward the arms goes through the body"; "things are usually carried in front of the chest and not at some random position close to the body (like behind the back)" | Carried before the chest by default, going with the body; aimed only while placing (Alt), and then only before the body (the HSE's carrying guidance takes the load held against the body, between knuckle and elbow height, the torso upright, with virtually no twisting) |
| Carried at the elbows, the forearms level (G1.4f's `carry::held`) | Drawn (`--style-board --holding`): a box at the hips, a pole at the waist | The forearms raised 30°: the hands at the lower chest, about 14 cm higher |
| A lashing refused while a part is held (it takes both hands) | In survival the only fastener is a lashing (nails need iron, pegs an auger: G3), so no part could be held in place and fastened at all | Tacked by its first turns with one hand, finished with both |
| The arms drawn in G1.4f's fixed carrying pose (upper arms hanging, elbows a right angle) | Its own test held the hands within 8 cm of the default hold only, and nowhere near a load steered elsewhere; the user saw things "not properly grabbed by the hand" | Two-bone inverse kinematics to where the hands hold it: within a micrometre (Validation) |
| The drawn body stooped all the way the server's reach assumes (`reach::stooped`: for anything below the shoulders) | A pole held at the elbows had the body 0.34 m down and 0.17 m on; its wrists came 0.17 m from the shoulders, closer than the bent arm reaches, and the hands were 28 mm off the pole (`docs/adr/0036/stoop-all-the-way.diff`) | The stooped shoulders are the reach's limit, not a posture: the body stoops only as far as the hands need |
| A box on the ground held flat on its sides at its middle's height | 0.28 m box 0.45 m before the feet, stooped all the way: the hands 80 mm short | At the point held's height (high on its sides): reached |
| The own load's correction ended as the server applies the input (the change since the input it last applied, released at once) | Steered 180 mm on the slow link, the drawn load jumped back 175 mm when the input was applied, and came on again with the server's (its hands bring it there over about 0.3 s) | Released as a model of the hands' plan follows it: a frame moves 2.2 mm at most |
| The knee bent by searching (G1.3g: a ternary search for the straightest, then bisection), and the arms so | The straightest found only to 2.1·10⁻⁸ rad (the span is flat at its longest), some 110 evaluations a leg a frame | The law of cosines, the bones off the hinge's plane: exact (the same reach to 6·10⁻¹⁶ m), one arccosine |
| The stoop's lean found by bisection every frame something is held | Holding a box cost 2.5 µs a frame more than walking | Skipped when the hands reach without it, the lean by Newton's method on its closed form: 1.6 µs |
| **The raising test as written before G2.10** (`raising_tests.rs`): the pole laid with its foot 20 cm down the hole and its top on the ground 3 m west; the hands held at head height before the body, the pole turned upright at once | Neither was possible. The pole lay up to 28 cm into the ground past the rim, was pushed out, and came to rest with its foot 7 cm above the mouth, over the hole, not in it. The hold asked the grip, 2.9 m up the pole, to be 3.7 m from its foot: the grip pulled at its most (575 N) and dragged the foot 0.77 m. It passed only because every impact under the person's feet stopped the pole dead (ADR-0005, G2.10); with that fixed, the pole was dragged out and never stood | A slot dug beside the hole along the pole, as linemen dig one to walk a pole up into its hole (the user, 2026-10-29), and a hold within reach (below) |
| A slot 14 cm across, 2 cm wider than the pole | Finer than the terrain's 12.5 cm cells and its rounds draw: the pole wedged in it, its steps finding up to 239 kJ | As wide as the hole (30 cm) |
| The slot rising 3° to the west | It ran 3 m before the pole cleared the ground, and the ground between hid the grip point from the eye ("behind the ground") | Rising 8°: the pole clears the ground 2.1 m out, its middle over the slot's floor |
| The hold turned about the foot towards the hands at head height, past the arms' reach | The hands held where they reached; lifting straight up there, the foot was drawn 0.6 m up the slot | The grip turned about the foot only as far as the arms reach (0.7 m from the stooped shoulders, `raising_tests::reachable_hold`): never farther from the foot than it is along the pole, nor beyond the arms |
| **Carried before the chest, placed with Alt, lowered by looking down** (decision 3's keys, 2026-10-29) | The user's play (2026-10-30): the item and the character "loose its mind" as the view moves, things cannot be attached to trees, a log cannot be set in a hole: "this system has to fundamentally change" | First-person placing (the amendment) |
| The hands' damped plan (3 Hz) for aimed holds | The load lagged and swung behind the aim; the user: "anything lifted sits steady exactly where aimed" | Straight to the hold at the hands' speed (`carry::aimed_step`) |
| Aimed at 4 m/s | A post driven into its hole struck the floor and was thrown at 64 m/s | 2 m/s, the hands' peak reaching speed |
| Stood up at once (no turn limit) | A pole swung round at 94 rad/s and knocked its holder down | 8 rad/s |
| Turned where it lies, about its middle | Stood up from lying, its end met the ground and it never stood | Lifted clear while it turns |
| Lifted all or nothing at 10° off | A 27 kg, 3 m pole swaying ±10–15° as it was lowered into its hole was lifted 1.6 m and let down again over and over (its foot 0.6 m above the mouth after 3 s) | Lifted by the share of the turn left, from 10° to 29° |
| Turning judged by the whole turn, then by the axis's direction | A round beam turned about its own axis (it rolls in the hands) never counted as turned and stayed lifted | Its length's line only (the absolute cosine) |
| A standing post let down from the point aimed at | Aimed at a hole's wall, the ray ran down the wall and stopped 15 cm in | From where its axis will be, off the wall by its half-width |
| A lying beam flush against the point aimed at on a post's top | The rounded top's normal (from rays beside it) missed so narrow a top: the beam was set beside the posts | Let down onto the highest thing under its length |
| Reach from the arms (the shoulders) while aimed | A post held 2 m off was dropped as torn, the reach found when it was taken | From the eyes, the placing reach |
| One hand for a light pole while aimed | A 1.6 m pole turned by the wrist's 11 N·m took over a second to come across the view | Both hands for a long thing aimed |
| Held where it was taken while aimed | A pole taken near its end sagged and turned about its grip, not where it was aimed | At the balance point while aimed (the plan moved with the grip: else the load lurched by the shift) |
| One J nailing one crossing, the hands letting go | A beam on two posts' tops pivoted on its one nail and slid off the second post's narrow top | One J fastens every crossing the held part touches |
| The hands kept holding the merged structure (regripped) | The solver failed: "matrix cannot be made positive definite" (a grip on a structure's node just merged) | The hands let go once it is fastened |
| A refused fastening found after the merge | The parts were left one structure with no joint; another left inserted nodes and a stale solver: "index out of bounds" | `would_hold` before the merge; the solver rebuilt whatever the outcome (to a tree too) |
| Parts within 1 cm touch | A beam on two posts 1.6 cm apart in height was nailed to one only | 3 cm (as near as a nail or lashing draws them) |
| A 120 mm beam nailed with 100 mm nails | Refused: under 24 mm (6d, EN 1995-1-1 8.3.1.1) into the post | The demos' beams and decks 60 mm |
| The own load drawn at the newest hold at once | The view swept from the ground to before the eyes: drawn 2.48 m from the server's (it glides there at the hands' speed) | The hands' law stepped on each input (`steered.rs`) |
| The law started where the load was drawn when taken | The server's hands had carried it by themselves meanwhile: the law glided 0.2 m behind the server's to the same hold (drawn 0.24 m off) | Started where the server had it when it applied an aimed input; afresh after a gap |
| The law stepped at the load's middle, the reach kept at its middle | The server's grip was 0.26 m off the middle: turned, the two went different ways (0.12 m off) | At the grip, as the server's hands; within the reach at the grip |
| A post let down to the lowest point the drop meets | Its square foot met the hole's round floor 2–3 cm higher: the hands pressed it into the floor at their full strength | Let down to 3 cm above it |
| The foot felt into the middle of the hole by four level rays to its walls | Posts ended on the rim beside their holes, and the build tests took five times as long (652 s) | Not taken: aimed at the hole, the post goes in within 1.5° of upright without it |
| The post rested on the highest of its foot's four corners (rays down at each) | The post fell over (89° from upright), its holder pushed 2.6 m off | Not taken (3 cm above the floor instead) |
| A lying part let down onto what nine rays along it, 20 cm apart, find highest | A post's 10 cm top fell between two rays: the beam was held beside it at its height | A ray under the point aimed at itself too |
| Settled across its line onto the crest of what is under the point aimed at (eleven rays across, 2 cm apart) | One found something 0.8 m above a set post's top (unexplained: the set post's drawn members), and the beam was lifted there | Not taken: aimed at a post's top (its crown), the beam rests on it |
| A lying part let down exactly onto what it rests on | Both hands pressed a beam into two set posts' tops; when one hand held it while the other nailed, it was pushed 7 cm off them | Held 1 cm above (within the 3 cm a nail draws together) |
| Held still for the work at the hands' plan | The plan was where it was aimed, not where it lay: a beam on two posts was lifted 4 cm off them as the nailing began | Held still where it is |
| The still hold kept within the placing reach and clear of the body | Its holder swayed back 0.13 m while nailing (holding through work she slides: Limits) and the reach's clamp dragged the beam off the posts | A still hold is where it is; beyond reach it is torn from the hands |
| The beam's turn fixed once, relative to the view (the build test) | The view moved with the body: the beam's line drifted 8°, and slid 0.72 m along it, missed the second post | Kept squared as the view moves (a player does with Q; the test re-aims each tick) |
| Raising a pole by its end and walking under it (G2.9, decision 2's hand over hand while steered) | Aimed things are held at their balance point: the pole came to 70° only | Superseded: a pole the hands can lift (to 58.6 kg) is stood up with R and let into its hole; raising one too heavy by its end is left (`docs/future-improvements.md`) |
| **Taken, turned at once to lie across the view** (the 2026-10-30 amendment) | A 3 m pole taken lying 45° to the way: lifted to turn, it bobbed 0.4–1.8 m above the eyes, 3–28° off level, for the 6 s traced, out of sight (G2.11, `build_play_tests.rs`) | Held the way it lay |
| Lifted clear to turn while carried in the air | The lift was judged from the drawn tilt; lifted, it tilted, and lifted again: the bobbing above | Lifted only against what it rests on |
| The turn asked from how it is drawn each frame (the least turn from the drawn one) | The drawn turn is the server's moved on by what was last asked: asked again from it, the asked turn ran 2 rad away from the pole's | From the turn last asked (`place_hold`'s `from`) |
| The whole turn asked of a pole on the server (its roll too) | The turn springs pulled at their cap (57.5 N·m) against the fist's twist friction: the pole lifted 5–28° off level and came level only after 4 s | Lying, a round or square slender thing turned only as far as lays its length (`round_slender`) |
| The same, standing too, and the least turn from the last asked for standing | Posts swung 10–80° off upright as they were let into their holes, and one never stood (`build_flow_tests.rs`) | Stood up as before: a set frame, the whole turn |
| Taken, held exactly as it lay (its tilt too) | A pole taken from a pile, lying 30° over another, was carried tilted 30–54° | Lying level or standing, as R puts it |
| Hanging a metre before the eyes, meeting nothing (the 2026-10-30 amendment) | A 3 m pole across the view hid all but the sky; along it, it ran back through the camera | Before the chest, below the eyes, clear of them |
| J with a part in the hands sent at the crosshair's target | The held part follows the crosshair: aimed at a crossing, it was re-centred there, and the crosshair (past it on the ground) asked nothing | The held part, at the point the crosshair rests it against; the nearest touch there |
| The fastener chosen by K, the 75 mm nail first | Too short for the kit's 60 mm rail into anything: refused | The shortest nail at hand that holds |
| One J nailing every crossing a held part touches (G2.10) | Not the user's way (2026-11-13: they choose where nails go and how many) | One J, one nail |
| A nail's time written in the catalogue (2 s) | Not from the work (plan.md principle 1) | Its blows: driving work over a blow's share, at two blows a second |
| Lifted clear while far from where it is aimed (its depth and 0.25 m, wholly from 0.5 m off, level; `0036/travel-lift.diff`), so a rail taken from the ground passes over poles lying in its way | Posts let down into their holes were lifted again while near: 8–12° off upright, their feet short of the floor; a pole laid across the gap over a slow link 23° off the way across | Not taken (rule 7, its first try; lying parts only is the next try): a part is carried, not dragged, from the chest (`docs/future-improvements.md`) |
| Nails driven into a held part made joints as the hands let go (G2.11's first pass) | Between nails nothing held the board to the stringer nailed; the second pass's deck found later nails' parts gone (the first made them one) | A joint at the last blow, the hands holding on (`building_held.rs`) |
| A nail through the part aimed at, its least penetration 6 diameters (G2.3–G2.11) | Aimed at a stringer under a board: up through the stringer, 25 mm into the board, no withdrawal, let go at once (ADR-0039's table) | From the side the player stands on, 8 diameters (ADR-0033, G2.11) |
| The hand reaching for the shortest nail that holds at all | The 75 mm nail through a 50 mm board: 25 mm into the stringer, 8.06 diameters, 2 % of its withdrawal | The shortest that grips fully (12 diameters), else the deepest |
| The aimed plan turning at the hands' 8 rad/s whatever the load (G2.10) | A 3 m stringer turned along the view swung 90° → 23° → 62° the other way and on for seconds (`build_flow_tests.rs`); the deck's stringers were let go across the bank, not the gully | No faster than half their torque stops it, 0.5 rad ahead at most |
| A stringer aimed into the gully's middle to be let down onto both banks (the first pass's way across a 1.1 m trench) | The site's gully floor, 1.8 m down, lies beyond the placing reach and the 1 m looked beyond it: the stringer stayed before the chest and fell in when let go (`<frames>/building2`) | Aimed at the near rim and slid out over the gully with the wheel |
| Lifted on taking turned as drawn each frame | A deck board taken from its row stood up 46–56° in the hands as it rose | Turned as it lay when taken |
| Held on at the point the hands held, off the structure's node | Aimed, a grip off its node is moved onto it: the hands pulled the node to where the point had been, and a deck pole nailed at one end shifted off the second sill | Held on at the node nearest, still where it is |
| A part round or square when its two large moments are within 5 % | A 150 × 75 mm stringer's are (both its length's): it passed as square, its roll was never asked of the hands, and Z did nothing | Within 5 % of its least moment (its section's) |
| The hands' mass of what they hold counting nodes held fast (a set post's ground) | Infinite: held on to a beam nailed to a set post, the grip's stiffness was NaN and the step stopped ("the step's objective is NaN") | Nodes held fast left out |

## Validation

- **The grip** (`grip_tests.rs`):
  - boxes of 1, 15 and 40 kg settle critically damped, with no overshoot beyond a millimetre (1 and 15 kg within a centimetre of a 0.22 m move at 0.17 s; 40 kg slower, its 392 N weight leaving the hands 183 N);
  - carried at 1.5 m/s it follows within 2 mm;
  - 120 kg is not lifted and nothing is thrown;
  - a 1.2 m stick held at its end turns to the hands' turn within 2° and spins under 3 rad/s while its hands bob 3 cm at 2 Hz;
  - at most one step redone, as a box comes to rest at the guard's nanojoule floor.
- **The hands** (`carry_tests.rs`, `raising_tests.rs`, `loose_tests.rs`, `play/work.rs`):
  - a box is brought to the elbows and carried along, and walking off at once lifts and carries it;
  - 130 kg is refused; 70 kg is held but stays on the ground; 40 kg is held up, and with 30 kg set on it, it sinks and is still held;
  - 30 kg is carried at 1.2 m/s; 45 and 55 kg do not tip the body over;
  - a 3 m, 27 kg pole grabbed at its end is held in both hands, raised by that end, its far end down;
  - lying in a slot dug beside a 30 cm hole, its foot 20 cm down the hole, steered up within reach and walked under, the pole came to 23° from upright, its foot 0.39 m down the hole (0.45 m at most), the hands 1.6 m along it (G2.10, the test set up anew: below; set aside since first-person placing, ignored with its reason);
  - a branch picked up and carried walking follows the body's half turn in about half a second, steady to a thousandth of a rad/s after;
  - in the work scene every blow falls and no box is dropped;
  - over a slow link, walking with a load is corrected as rarely as before.
- **Fastening while holding** (`tacking_tests.rs`): a pole held where it lies before the feet, not steady, is refused a nail or a lashing ("hold it steady first"); held steady, it stays within a centimetre while a nail is driven in its 6 s, the two poles become one structure and the hands let go. With the stoop taken out, the hands lift it 0.58 m off the other in half a second. Tacked while held steady, it stays within a centimetre for the tack's 15 s; then the hands let go and its joint holds 1,920 N apart. Taken again, it cannot be finished ("both hands"). Put down and finished, 15 s later its joint holds the whole lashing's 3,840 N (`creeer_building`: two turns are half the clamp).
- **Built as the player builds** (`server/build_flow_tests.rs`, through the client's `surface_aimed` and `place_hold`, the amendment's demos):
  - two 1.6 m posts, each taken, stood up (R), aimed at its 0.6 m hole's mouth and let down to its floor (over 0.3 m down, 0.7–1.5° from upright), set (P) while held and let go; a 60 mm beam aimed at the first post's crown, kept squared to the frame and slid halfway along itself, one J: the three are one frame, and let go it sinks under 2 cm in 3 s;
  - a 60 mm deck pole laid across two squared sills and slid onto both: one J nails it to both, one structure;
  - the user's 3 m, 27 kg pole taken at its middle, stood up (1.1° from upright), let down to its hole's floor, set and let go: it stands, still, over 3 s.
- **Placed as the client places** (`held_view_tests.rs`, the user's case): a 0.95 m spruce stick taken from the ground, the view swept 90° and up from the ground to before the eyes in a second, walked with at 3 m/s for two, turned back looking down: held to the end, within the placing reach, tilted at most 0.95° (3.1° slow), at most 5.5 m/s (walking and the hands). As drawn, a frame moved it 48 mm at most (49 slow), it was off the server's by 122 mm gliding (the round trip 6.5 ticks: 217 mm at the hands' speed; slow 401 mm, 24 ticks: 791 mm) and 0.4 mm at rest (6 mm slow). Drawn at the newest hold at once, it was 2.48 m off.
- **The input:** a hold reads back within a millimetre and a quarter milliradian (`inputs.rs`).
- **The grip told** (`carried_tests.rs`, `grip_told_tests.rs`, `replicate/tests.rs`): it reads back within half a millimetre in one hand or two, in 5–7 bytes more than holding nothing; three hands are refused. Taken, it is the point grabbed to a millimetre; aimed, the hands go to its balance point, a long pole in both, told once and not again; the other hand at work, one hand is told at once, two again after. Walked under by the hands themselves, 1.23 m hand over hand, it was told 53 times in 360 ticks (at most every 6), at most 42 mm behind (the client slides the hands between).
- **The arms** (`arms_tests.rs`, on the engineer's hands as exported):
  - within a micrometre of where each hand holds, within reach: one hand on a 30 mm stick (15.0 mm from the point held, its radius: the handle's axis on the stick's), two under a 0.28 m box's bottom edges, two on a 60 mm pole 0.400 m apart;
  - a box held on the ground 0.45 m before the feet: both hands flat on its sides within a micrometre, the body leant 49°, the hips 0.49 m down, the shoulders 0.63 m down, both ankles at 0.111 m (the feet on the ground);
  - torn 1.5 m away: 0.88 m short, the arm straight to 1.0000, every bone finite; a hand meant at the shoulder itself, finite too;
  - reaching out and back, the hand at 1.33 m/s at most; an arm reaching its own hand at rest has its elbow 6.2 mm off the model's;
  - under an edge the fingers' bones stay 11.0 mm (a finger's half thickness) below the box's bottom (`hands_tests.rs`); the exact knee is the old search's to 2.1·10⁻⁸ rad, reaching the same to 6·10⁻¹⁶ m (`skeleton_tests.rs`).
- **The cost** (`arms_tests.rs`, release, the least of five rounds): walking 1.4 µs a frame, walking with a box in both hands 3.0 µs: 1.6 µs more a character, 3 % of the animation's budget of 50 µs, 0.01 % of a 60 Hz frame.
- **The own load on a slow link** (`steered_tests.rs`: 100 ms each way, 30 ms jitter, 5 % lost):
  - steered 180 mm and turned 0.3 rad at once, the drawn load moves 33.3 mm in the same frame (the hands' 2 m/s) and is there, turned, in 100 ms; the server's own pose shows it 417 ms later; a frame moves it 33.3 mm at most, and at 2.5 s it is drawn where the server has it (to 0.01 mm and 10⁻⁴ rad);
  - pushed 150 mm into the ground (blocked), drawn 147 mm in it, over a centimetre in it for 450 ms: the round trip as drawn (417 ms) and the hands' glide (73 ms).

## Limits

- **The body:** bears the hands' pull at its centre, a step late; its moment about the body is not on it, and the body does not lean into a push.
- **The stoop is drawn only:** the server's body (its box and its legs' strut) stands as it was while its hands reach from stooped shoulders; the drawn body stoops and squats to them. The stoop leans along the way the body faces only: what is held low at the side is reached by the arms.
- **The held load passes its holder:** the body is one box, without chest and arms, so a load pressed against it would rub along that box; the hands keep it clear of the body's axis instead.
- **No tiring:** the hands do not tire: a load is held as long as the player holds it.
- **The two hands are one grip:** at one point, the two hands' torque its cap. Two hands at the load's two ends, each with its own grip, are not modelled.
- **Fingers:** they close on a handle up to 50 mm across, curl under a box's edge or lie flat on it; a thicker pole has the palm on it and the fingers closed on 50 mm (their tips in it); the thumb lies straight under an edge and flat. A change between holds (flat on a box's sides to under its bottom as it is lifted) is at once.
- **The hands' places are from the load's box:** a hull (a stone, a branch) is held at the box about it, so its hands may stand a little off its surface; a structure's grip is in node 0's frame as told, its flexing since within the 1 cm the grip is told again by.
- **Which hands work:** the left hand's work while the right holds (fastening) is the whole of "the other hand": no tool in it is drawn yet, and the left arm hangs as it walks.
- **Facing:** the body turns to what it holds standing only; walking, it faces the way it goes, so a load held behind it (walking backwards) is reached for behind. Turned on the spot, the feet pivot until they stray far enough to step.
- **The own load ahead of the server:** the hands' law for aimed things has their speed and turn caps, not their strength's or torque's (a heavy load turning lags its plan: the drawn load then leads the server's by the lag until both arrive), the grip's 8 Hz spring, or the hands holding still while the other works (the client does not know a fastening is under way: its drawn load follows the crosshair, then is the server's when the hands let go). A blocked load is drawn in what blocks it for the round trip and its glide. The avatar is still predicted without the hands' pull on it (pressing a load into the ground lifts the server's body 21 mm that the drawn one is not).
- **Sliding while holding through work:** holding a post through its 8 s backfilling, the holder slid back about 0.3 m (the frame test steps her back to the frame before the beam); not yet explained (the hands' pull borne at the body's centre is the likeliest).
- **Aim leaving the reach:** meeting nothing within it, the part hangs a metre before the eyes, so looking up from a point 2.5 m off glides it 1.5 m back at the hands' speed (0.75 s).
- **Raising by one end:** aimed, a thing is held at its balance point, so a pole too heavy to lift (over 58.6 kg) cannot be walked up by its end; the hands by themselves still go hand over hand.
- **Fastening while holding:** checks that the part is held steady, not where the free hand is.
- **First person** (2026-11-14): the own body is drawn with its head sunk into the trunk; the camera stays at the upright body's eyes, so stooping to what is held low the drawn trunk and legs lean in below the view, and a part placed farther than the arms reach (the placing reach is 2.5 m from the eyes, the arms' 0.75 m) is seen held beyond the hands reaching for it. No hammer is drawn in the free hand yet (`docs/future-improvements.md`).
- **Turning:** R (lying ↔ standing), Z (a quarter turn about its length) and Q with the mouse (about the vertical and up and down). The client draws its own load turning at the hands' speed; the server turns a long heavy part no faster than their torque stops it, so the drawn part leads the server's while it turns (G2.11 B2: a 3 m stringer takes about two seconds to come round).
- **Held on, nailed:** once a nail is in, the hands hold the whole structure the part has become at one node, steady, with one hand's strength: a deck they hold on to is held still at that node by at most 287 N.
- **Lifted on taking:** 25 cm straight up, for at most about a second, whatever lies on it; what is too heavy to lift so lies where it was and is then brought as before. A part aimed past things lying in its way travels straight to the aim (no travel lift: the deck's boards did not need it; `docs/future-improvements.md`).

## Amended 2026-11-29: direct spatial hold and contact-compliant hands

The user's feedback after returning to `g2`: "currently things are floating, moving weirdly, not going where i want it to go etc." Root-cause audit identified six compounding defects in the G2.11 B/B2 pipeline:
1. **Ten-raycast surface-snapping mode switching (`surface_aimed` / `place_hold`)** jumped abruptly between chest carry (1 m) and surface hover (1–3 cm above hit points) whenever the crosshair left a narrow beam or gully rim, creating visible floating and teleporting.
2. **Isotropic `Grip::turn_stiffness`** used the body's *largest* moment of inertia (`20.25 kg·m²` on a 3 m pole) on all three axes, putting a ~160 Hz over-stiff spring on the tiny roll axis (`0.0486 kg·m²`, 417× ratio) that fought `twist.rs` and leaked cross-axis Huber torque into 43.8° pitch tilt.
3. **Full gravity compensation while resting on surfaces** fought the ground and beams, causing 21 mm avatar push-back and chatter instead of settling weight onto supports.
4. **Flat 2 m/s approach with no braking ease-out** drove lowered deck boards into nailed stringers hard enough to snap stringers during placement.
5. **T-joint crossing rejection (`building_crossing.rs`)** rejected beams resting squarely on vertical post tops (`way` parallel to the post's axis) unless the beam hung off-center.
6. **Stoop-camera parallax & manual-brace override**: pitching down to place parts shot `camera.forward()` from the standing upper chest instead of the stooped first-person eyes (`self.eyes`), shifting boards back toward the player's feet; and a missed `J` click unlocked a manual `H` brace.

**Decisions (staying 100% faithful to Principle 13: real parts, real mass/strength, no grids/snapping/ghosts):**
1. **Per-axis principal inertia grip (`creeer_physics::world::grip::Grip::principal_turn`)**: exact closed-form principal-axis decomposition (`m_i = (I_j + I_k - I_i) / 2 >= 0`) so slender poles, beams, and boards are critically damped at 8 Hz on **all three axes** (removing the `round_slender` workaround while keeping unsteered G1 holds bit-identical).
2. **Realistic wide-hand leverage & braking ease-out (`creeer_sim::carry`)**: two hands spread up to 1.1 m along long timbers (`two_hand_torque`: ~158 N·m on a 3 m stringer vs 57.5 N·m shoulder-width), `STEERED_TURN = 2.85 rad/s` (single-substep in `turn.rs`), and `steered_move_step` smooth deceleration (`STEERED_BRAKE = 12 m/s²`) shared between server hands and client prediction (`steered.rs`).
3. **Contact-compliant god-object hands (`creeer_server::world::hands_plan::directly`, `hands.rs`)**: zero-cost `world.supports(b)` yields downward and laterally against immovable supports (`DIRECT_LEAD = 0.08 m`, `SIDE_SEAT = 2 mm`) and smoothly transfers gravity compensation (`rest_share`) to the support so parts sit solidly with real weight and zero floating/chatter.
4. **Direct spatial hold (`creeer_server::client::place.rs`, `creeer_client::holding.rs`)**: deleted all 10-raycast mode switching and hover offsets. Parts are held directly along the view ray at player-controlled distance (`Scroll`), anchored at upper chest when carrying level (`HOLD_ORIGIN_DROP = 0.22 m`) and smoothly blending to `self.eyes` when pitching down for zero stoop parallax. Unified world-space orientation quaternion: `initial_hold` keeps exact yaw/roll while leveling lying pitch; `Q` + mouse turns yaw/pitch, `Q` + wheel rolls continuously, `Z` rolls 90°, `R` stands/lays, `Ctrl` gives 5× finer control and locks world angle against body yaw, and `H` manually braces dead-still (preserved even if `J` is refused).
5. **Direct surface fastening & T-joints (`fastening.rs`, `planet_aim.rs`, `building_crossing.rs`)**: `J` aims directly at the held part's surface first (auto-bracing while hammering), `P` targets the held post's surface, `planet_aim` aims onto `own_load()` while braced, and `between()` recognizes T-joints (horizontal beams resting squarely on vertical post tops).

**Validation (2026-11-29, release & CI + `--build-play deck` visual frame review):**
- `build_deck::the_deck_is_built_by_hand_at_the_site`: all 3 stringers across the 2.3 m gully at `(0.075 m, 0.77–1.16°)`, all 6 crossings nailed (12 × `nail_100`, 1391–1413 N each), zero broken stringers.
- `build_play::two_poles_carried_and_laid_across_a_gap`: lossless `0.39°` / `0.50°` (58.8 mm ends, 0.0 m/s); 200 ms RTT slow link `0.44°` / `0.49°` (58.8 mm ends, 0.0 m/s) — vs `6°` / `17°` before.
- `build_flow::a_stringer_taken_across_the_view_is_turned_along_it`: 90° → `0.2°` in 1.3 s with zero overshoot; `a_stringer_lying_flat_is_rolled_onto_its_edge`: `1.000` cosine held & dropped; `a_board_nailed_while_held_holds_at_its_last_blow`: `2.1 mm` held, `2.0 mm` after drop.
- `build_flow::two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops` & `a_heavy_pole_stood_up_and_set_in_its_hole`: posts held at `0.0°` from upright, beam nailed squarely onto both post tops into one frame.
- `steered::a_load_pushed_into_the_ground_is_drawn_in_it_no_longer_than_the_hands_take`: avatar push-back reduced from `21 mm` to **`1 mm`**.
- `--build-play deck` rendered frames verified: first-person hands cleanly on both sides of stringers/boards, all 3 stringers parallel on edge across gully, deck board dead-center on stringers under crosshair with `[H] Unbrace` / `[J] Fasten (a nail at hand)` prompts and `nail_100` driving cleanly.

## Amended 2026-12-10 (LAWS): predicted pickup, one carry, the drawn load tethered

The user's play: "when the player picks something up it just looks completely shit" — the most
visible defect left. The G3 interaction audit (`docs/audits/g3-interaction-audit.md`, branch
`agent/jank-audit`) had already ranked the causes: F3 (the drawn load replayed a law with no
supports), F6 (pickup a round trip away), F12 (heavy carry speed-capped below the hands).
Played and looked at first (`--planet post|rail|reach|carry`, `--style-board --holding`):
third-person grasp poses (box sides, pole across, stick in one hand, stoop to a ground box)
were sound; the live path was not — a plank or log picked up went to a kinematic placement
preview (translucent, surface-snapped, spawned on placing, no hands on it at all), the arms
reached only when the server's snapshot landed, and lowering a part onto posts drew it through
them for a round trip, then snapped it back.

**Prior work.**
- *Half-Life 2 physgun / Source manipulator:* the held object is simulated everywhere, so
  contact is visible at once; the grip spring at its cap is the same family as ours. Taken on
  the server (already); the miss was the client's drawn copy ignoring contacts (F3).
- *Half-Life: Alyx* (no arms drawn; Valve found no arm drawing matching every player's real
  arms) and *Boneworks/Bonelab* (physical hands, force-limited, famously wobbly): not taken —
  our engineer is a drawn body in third person and first, and the grip here is stiff (8 Hz)
  by decision 1, not VR-soft.
- *Blade & Sorcery, Exanima:* two hands when leverage demands it, one for light things,
  grip pose from the object's shape. Taken already as the server's rule (radius/mass in
  `hands.rs`); the drawn hands now follow the same rule on a predicted pickup.
- *Gang Beasts, Totally Accurate Battle Simulator:* ragdoll hands that grab what they touch.
  Not taken: grip here is a solved, capped spring (deterministic, LAWS 9), not ragdoll flail.
- *Mirror's Edge* (true first-person body): the own body drawn headless is taken already;
  its lesson kept is that the held thing and the arms must sit in the view as a body carries
  them, never clipped by the camera (decision 6 below).
- *Sons of the Forest / Valheim* (a log carried on the shoulder): considered for long logs and
  rejected — a shoulder log leaves the hands and the placing reach, and hides the part's far
  end; the two-handed chest carry (`carry::held`, decision 3 of 2026-10-29) keeps hands, aim
  and part in one system. Shoulder carry by mass remains a possible pose of the same grip,
  not a second carry.
- *God-object / virtual coupling* (Zilles & Salisbury 1995, already cited): the client keeps
  the hand's intent (the law's follow) and the object (the server's pose) apart and displays
  the proxy. Decision 4 applies it at the display, with the server's own tether as the bound.
- *Optimistic state with reconciliation* (Source prediction; Gambetta 2014, already cited):
  inventory/hands state predicted at the click and corrected on the server's word is ordinary
  client prediction, the same pattern `Predicted` uses for the avatar body. Decision 2.

**Decisions.**
1. **One pickup path.** `planet_aim::grab_or_drop` takes every body into the hands' grip
   (`Command::Grab`); the size/mass diversion into kinematic placement carry is deleted, and
   with it the ghost preview, surface snap and spawn-on-place for planks, poles, crates and
   blocks. Grip follows shape and mass only (one/two hands, balance point, plan caps), per
   LAWS 1, 4, 7. The server's placing command and the client's builder preview remain in the
   tree, unreachable from pickup, for their tests; deleting them outright is recorded in
   `docs/future-improvements.md` (protocol change, lead's call in a multi-agent merge).
2. **Predicted pickup (F6).** A grab/drop records an intent (`Holding::intent`); `carrying()`
   is predicted from it (a second Take inside the round trip is the drop it means; a swing
   click right after picking up is armed), reconciled when the server's word matches, a
   refusal since the click clears it (the thing stays on the ground, seen at once), or after
   two seconds. The player's own drawn hands reach for the thing from the click, at its
   balance point (where the steered grip holds it) at the surface (decision 5), and slide to
   the server's told grip in the load's frame when it arrives — no pop. Drop arms retract on
   the server's word (the hands are on the load until it lets go; the 0.35 s reach blend
   covers the round trip). Wield appearance prediction is unchanged (local `wielding`
   already drives prompts).
3. **Speed caps derived, not chosen (F12).** The steered plan's caps are the grip-equilibrium
   speeds ω·lead: `STEERED_FASTEST` 2.0 → 4.02 m/s and `STEERED_TURN` 2.85 → 6.03 rad/s,
   with `GRIP_HZ` (8/14 Hz) and the tethers `STEERED_LEAD*` moved to `creeer_sim::carry` so
   server plan and client drawing step one law. The caps that bind remain physical: hands'
   strength, wrist/two-hand torque, the tether, and the braking profile (12 m/s²). The
   solver's turn check (`world::turn`, 0.05 rad per substep) substeps, bounded, when a fast
   turn in contact needs it; it no longer sets the hands' speed.
4. **The drawn load tethered at the display (F3).** `steered_drawn` keeps the step
   newest−shown except the part deepening a block already shown: the shown law's lead over
   the server's load past tether-plus-spring-lag (rate/ω at the step's rate) measures the
   penetration, and the step's deepening part is removed in proportion to it over one
   tether's worth (`free_step`, continuous everywhere — no snap as it engages or lifts).
   In free space the step is kept whole, however far the newest law has run (that is
   legitimate travel-to-come; capping it there brought back the round-trip lag — measured
   below). While pressed into a block the drawn load rests where the server has it. The
   transient penetration during the first round trip of a push is bounded by the push
   itself: the client cannot know a surface before the server applies the push that meets
   it, and no display law can invent it.
5. **Hands on the real surface.** `Load` carries hull points and sphere radius: a hand on a
   ball lies on the sphere (was: the box corner, a corner's distance off, up to
   (√2−1)·r), on a rock at its nearest corner, and a pole's palm/fingers close on the
   section radius where held (ring radii interpolated along a tapered stick, bounded by the
   box face), not the thickest end's.
6. **Camera clearance along the aim.** `direct_hold`'s least distance is the part's support
   back along the aim itself plus the eye clearance (was: along the level heading, which let
   a beam pitched down-forward reach within centimetres of the eyes).

**Measured and rejected.**

| Tried | Measured | Why not |
|---|---|---|
| Drawn lead capped at the tether (never draw more than `STEERED_LEAD` ahead of the server's load) | A free 180 mm move reached its aim in 600 ms instead of 150 ms (slow-link test trace: drawn stuck at the lead while the server's load was still a round trip behind) | The newest law's lead in free flight is travel-to-come, not penetration; capping it reinstates the round-trip lag prediction exists to remove (F6/F12) |
| `free_step` v1: remove the step's excess growth past the tether unconditionally | Same 600 ms free-flight stall | Excess at the newest measures penetration only once the shown law has penetrated; before that it is the step itself |
| Flat caps raised by feel (e.g. 3 m/s, 4 rad/s) | — | No derivation; the equilibrium speeds (decision 3) are the highest the grip can follow before its own force/torque caps bind, and the lowest that never bind first |
| Running the server's `directly` in the client prediction world for the drawn load (audit P3 in full) | The prediction world has neither structures nor bodies resting on them (`predicted/nearby.rs` excludes both), so `supports` is unavailable exactly at posts and beams | Decision 4 gets the visible behaviour (rest at the surface, no snap back) from the server's own reported motion, with no second physics world; the full form is recorded in `docs/future-improvements.md` |
| Shoulder carry for long logs (Sons of the Forest) | — | A part on the shoulder is out of the hands' reach and the placing aim; chest carry keeps one grip system for every size |
| Kinematic placement preview for big parts (deleted, decision 1) | No hands on the part at all; flush-surface snapping; the real part spawned (zero velocity) on placing | What-you-see was not what was simulated (LAWS 4): a ghost that snaps is the defect the user reported, for exactly the parts players carry most |

**Validation (2026-12-10, branch `agent/pickup-look`).**
- `steered::the_own_load_answers_the_hold_within_a_frame_and_comes_to_the_servers` (slow link):
  drawn moving 34.7 mm in the first frame (the braking-profile step for the move), there in
  150 ms, at most 31.2 mm in any frame, correction 0.00 mm at 2.5 s.
- `steered::a_load_pushed_into_the_ground_is_drawn_in_it_no_longer_than_the_hands_take`:
  pushed 150 mm in, drawn at most 142 mm in (the push, during the round trip), over 1 cm for
  450 ms against a 400 ms round trip + 35 ms glide, and under 1 cm at the surface thereafter
  however long the push is held (asserted).
- `client::steered::free_step` unit test: free steps whole at any distance, a block keeps the
  load at the server's surface, lifting out engages smoothly.
- `held_load::a_pickup_is_predicted_until_the_server_confirms_or_refuses_it`;
  `grasp::a_hand_on_a_ball_lies_on_its_surface_not_its_box_corner`,
  `a_hand_on_a_rock_lies_on_a_corner_of_the_rock`, `a_tapered_stick_is_held_thin_at_its_thin_end`;
  `place::a_beam_pointed_down_forward_clears_the_eyes_along_the_aim`.
- `--play-bench fell` (6 s): tree felled, frame `all` p50-scale 7.44 ms, worst frame 17.23 ms;
  `--play-bench knap`: flake struck off, 7.57 ms, worst 21.80 ms — no perf change from the
  raised turn cap in these scenes.
- Screenshots (`target/agent-tmp/`, before on the base commit): third-person holding sheet
  unchanged (box sides, pole across, stick in one hand touching, stoop to a ground box);
  first-person `post`/`rail` settled carries as before, with the post now the real gripped
  part; new `reach` (hands closing on a ground stick at the click) and `carry` (stick at the
  chest) moments.
- The 16 pre-existing `creeer_server` failures listed in the G3 audit are unchanged
  (162 passed, same 16 failed, 45 ignored) — no new failures; `creeer_client` 164 passed.

**Limits of this amendment.** The drawn load's transient penetration in the first round trip
of a push (bounded by the push, decision 4); the client's turn-rate estimate of the server's
torque limit (shape-based, as before — the tether bounds its error); a predicted loose
pickup's grip at the thing's centre until the server's body and grip arrive (the slide in
the load's frame covers the difference); ground pickups beyond a stoop's reach show the hand
short of the thing by the arm's span (measured ~0.1 m at a 0.55 m pickup — the body's stoop
depth against `reach::ARM`'s 0.75 m assumption is the movement work's, recorded in
`docs/future-improvements.md`); first-person torso in the near plane looking down (the drawn
shoulders fill the frame's edge — camera/eyes work, same record).

## Amended 2026-12-10 (review fix): the staked outline is a jig; placing deleted

Review of the amendment above (`REVIEW-1.md`, verdict FIX FIRST): routing every pickup
through the grip had orphaned the blueprint builder-snap (its only sender was the deleted
diversion), and the remaining held-path snap was narrow and self-disengaging. The user
decided (option A): **one carry for everything** — a part is always held in the hands, and
bringing it near a staked outline/drawing slot, the drawing guides it in like a jig and it
settles flush (LAWS 8: snapping to an aid the player put in the world is allowed).

**Prior work (jig/template/socket snapping in building games).** *Valheim*: pieces snap to
existing pieces' snap points within a radius, angles quantised to the target's frame.
*Space Engineers*: connectors magnetically capture within a field and lock aligned.
*Litematica* (Minecraft schematic): a hologram guides placement by eye; the block is placed
by hand, no physical capture. *Factorio* blueprint ghosts: no held physics at all (the
builder path's ancestor — rejected here by the one-carry decision). *LEGO builders*: stud
alignment is a full-pose constraint once seated. Common shape: a capture volume, an
alignment tolerance, hysteresis on release, and a full-pose target from the guide's frame;
the motion into the seat is the carrier's own (here: the hands' plan at its caps, so
capture/release are motions, never pops). Adapted: capture by part proximity *or* by the
view ray (aiming at the slot from across the site is how a player naturally brings a part
to it), slot pose from the folio's frame (position and section roll), release past a wider
radius than capture.

**Decisions.**
1. **The jig is `snap_hold` v2** (`draft_snap.rs`): capture within 0.45 m (part centre to
   segment) or 0.35 m (view ray to segment, slot within placing reach of the eyes) at
   ≤35° misalignment; engaged until steered past 0.70 m (and the ray off the slot) or
   turned past 60°; ray capture (the aimed slot) ranks ahead of centre capture (the
   measured table below). Guided pose = slot centre
   (overhang shifted flush to the near end) with the nearest slot-frame seat (four rolls ×
   both directions). The player's own load never counts as filling its slot
   (`slot_filled_in` excludes it — the self-disengage). `Ctrl` fine and `H`/`J` brace
   override and disengage. Letting go seated settles flush (plan velocity ~0; gravity and
   supports finish by millimetres).
2. **The placing path is deleted** (LAWS 12, same branch as the diversion's removal was
   deferred from): `Command::TakeToPlace`/`Place` and `PlacingView`/`Inventory.placing`
   (protocol 38, bumped to 39 at the g3 merge — both parents had used 38 for different
   wire changes), server `placing.rs` + tests, client builder preview/span and
   `builder_struct`; `builder_draw` keeps only the crossing markers (`crossings.rs`).
   Shape geometry the guide needs (`guide_shape`) lives with the other shape bounds in
   `held_load.rs`. `carried_mass` (pockets only now) moved to `items.rs`.
3. **Review minors.** Steered test budgets restored to the original bounds (measured with
   the final tether: 31.2 mm/frame against a 34.7 mm step; 142 mm transient under a
   150 mm push — the loosened bounds dated from intermediate tether versions). One-vs-two
   hands is `carry::two_hands` shared (client radius about the shape's centre, as the
   physics measures hulls). No per-frame hull copies: points are `Arc`-shared and cached
   per entity/shape (`held_load::shared_points`), the animator takes the load by
   reference and clones only on change, pole ring radii are scanned once per reach.

**Measured and rejected.** *Scoring capture by raw distance across metrics* (centre
distance vs ray distance in one pool): a handrail the ray crossed (0.256 m) outranked the
stringer the part was beside (0.356 m) and the guide seated the part in the wrong slot.
*Centre capture ranked ahead of ray capture*: the same handrail, beside the carried part
(0.426 m), outranked the stringer aimed at dead-on (ray distance 0.000 m) — measured in
the end-to-end test (`engaged (0,3)`, never guided in). Final rule: the aimed slot ranks
first (the player's aim is the intent), centre capture is the fallback when aiming
elsewhere. *Release on centre distance alone*: a part captured by the ray from 2 m would
release the next frame (0.9 m > release) before travelling in; release now requires the
ray off the slot too.

**Validation.** Unit: capture/hysteresis/release, misaligned (90°) and unreachable
(> placing reach) slots do not engage, own load never fills its slot. End-to-end
(`holding_tests::a_stringer_carried_to_a_staked_slot_is_guided_in_and_settles_flush`):
starter folio staked on site, kit stringer taken through `grab_or_drop`, turned to the
slot, guided in (engagement asserted), let go seated and settled flush (<8 cm of the
slot centre, axis >0.97, still). Shots `--planet jig` (first person) and `--planet jigback`
(third person, stringer seated in the chalk wireframe). `cargo xtask fast` green except
the 16 pre-existing server failures being fixed elsewhere (same list, no additions).

**Addendum 2026-12-11 (playtest fix-carry).** *Prior work:* the traced audit
`docs/audits/play-2026-12-11/stake-and-carry.md` §2.5 (g3 at 677f3c4), whose four fixes
are adopted here in the one-path form: the end-on→across turn moved from the dead client
branch (`holding.rs` guard `max_dist < PLACING`, while long parts get `PLACING`) into
`Connection::initial_hold` (`place.rs`), deciding two hands by `carry::two_hands` as well
as the told grip (a long part taken at its balance point is told one-handed until its
first steered hold); two-hand carries start at `carry::held` distance from the chest
instead of a radius-based ~0.8 m the drawn arms (≈0.67 m span) cannot touch; drawn span
is `carry::hands_span(length)` everywhere (pole grip, beam grip, server unsteered/twist
torque `hands::grip(length)`), deleting the fixed `HANDS_APART` span uses; squared
sections (box shape, no hull points) get a face grip (`grasp::on_beam`: palms under the
lowest face at the real half-extent, thumbs outward palm-up so fingers point forward and
forearms stay on the body side), round hulls keep `on_pole`; a vertical pole's hand-frame
`z` falls back to the body's forward rejected from the axis, never `any_orthonormal_vector`.
*Measured and rejected:* auto-laying an upright-grabbed part across (rejected in the
audit: setting a post upright is a core workflow; `R` lays it level instead — the fix is
grip correctness on the vertical axis); IK bone stretching (already rejected above).
Numbers: end-on sill axis·heading 1.000 → 0.001 across, start distance 0.712 → 0.38 m;
stringer drawn hands on its bottom face (was 12 cm off on the axis), 1.1 m apart (was
0.4 m), forearm midpoints below the beam; 2 m round pole 1.0 m apart (= `hands_span(2)`).

## Amended 2026-12-22: put down where the crosshair is, and a calm body

**Context.** The user's forge playtest, 2026-12-21: "the handling system is awful, with i press g
it just drops it, i cant place it; also the arms moves in weird ways, the feet and the legs also
keep moving". Measured through the real client and server (`placing_tests.rs`):

| What the player met | Measured before | Cause |
|---|---|---|
| G drops | A small thing is let go where it hangs, about 1.2 m over the ground | Held at most 0.72 m from the eyes since 2026-11-29; placing deleted 2026-12-10 |
| The arm folds to the face | Looking 70 to 85 degrees down, a lump is held 0.25 m from the body's axis | The hold follows the view's ray, which looking down runs down the holder's own chest |
| The arm jerks | Glancing 15 degrees either way, a hand moves at 4 to 5 m/s round a flint and a block | The hand held whichever side of the thing's box faced its way; that side switched at 45 degrees |
| The feet keep stepping | After a turn each further glance takes a step | The pelvis stopped 43 degrees short of the way looked, at the edge where it turns again |
| (Seen measuring) a thing let go leaps up 23 cm and falls again | Four frames | Drawn from the predicted hands to the server's past at once |

**Decision.**
1. **G brings what is held to what the crosshair is on, and lets it go there** (`placing.rs`,
   `Connection::resting_spot`). Tapped, to where was aimed; held, it follows the crosshair, still
   turned with Q and R, until G is let go. Aimed at a wall it goes to the wall's foot, against it.
   It comes down from over its place and is let go 8 mm above. A thing within 15 cm of its middle
   is turned in the hands onto its nearest firm flat side (within 60 degrees), as a person sets a
   stone down; a longer one is only squared up within 10 degrees, so a post leant stays leaning.
   Nothing snaps to a grid or to another part. With nothing in reach it is let go at once. Carrying itself is unchanged: nothing
   switches between carrying and placing but the key.
2. **Looking down, a thing carried at arm's length stays 0.32 m clear before the body's axis.**
3. **A small thing (14 cm at most) lies in the palm**, from the hand's own side however it is
   turned (`grasp_palm.rs`); on a bigger one each hand keeps to its side until another faces its
   way 1.7 times as squarely (about 60 degrees). Hands slide to a new hold at a reach's 1.7 m/s.
4. **A turn once begun is finished**: the pelvis comes square to the way looked (`facing.rs`).
   Feet are drawn on stones, branches and worked wood, not through them.
5. **What is let go is drawn on by its steering** until the server's own letting go is what is shown.

**Measured after.** Three spots 0.6 to 1.2 m away, seven runs, six of them at once: each came to
rest within 1 mm of the aim, let go 1 cm above, 0.45 to 0.7 s after G. (Let go before the server's
own copy had come there too, one on a busy machine leapt 10 cm; the hands wait for it.) Glancing with a flint or a stick the hand moves with it, at about 1 m/s. Glancing after a
right-angle turn: no steps.

**Prior work** (the games from general knowledge, not looked up anew). Half-Life 2 and Garry's Mod hold a thing before the eyes and drop it; *The Long
Dark* and *Skyrim* mods, *Valheim* and *Green Hell* place at the crosshair on a key of its own.
This ADR's own 2026-10-30 decision (flush with what is aimed at, effortless, no ghost, no grid)
was the user's choice and is what this restores, on the key and not while carrying.

**Measured and rejected.**

| Tried | Measured | Why not |
|---|---|---|
| Placing on by itself while carrying (2026-10-30 to 11-29) | Jumped between carrying and surfaces | "things are floating, moving weirdly": only the key places |
| Let go as it was held | A lump let go on a corner tipped 4 cm, once 12 cm, from its place | Set on a flat side |
| Going straight to its place | Could touch the ground on the way | Comes down from over it, 0.5 rise over run |
| The hand on a box side with no memory | 4 to 6.7 m/s at an elbow | Keeps its side |

**Limits.** A right-angle turn on the spot takes about 3 s and 6 steps; a person takes 3 to 5 steps
in under 2 s. Letting go while walking, the thing still shifts by the walk of one round trip.

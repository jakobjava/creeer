# G2P plan: tick time (the A6 stream of G2.11)

Status: **done/merged** (written 2026-11-13, at the start of the stream, as plan.md's G2P asks).
**Landed:** `main` "G2: building system, playability & G2P" (`6543bd4`, 2026-12-06), including the revised G2P TGS pass (plan.md G2P, revised 2026-12-01). The dated notes below record the state at writing. G2.11's pass (2026-11-14) found and fixed the breaking tick's cause, energy from nothing; its gates are not met, and what remains is measured below ("What comes next"). 2026-11-15: how wood breaks applied, and a nail pulled now yields and draws out (Part 1b). 2026-11-30: the baseline after `2b566c3` measured, and P1's rest taken apart (Part 3); its next steps wait on the user. Branch `g2`. This plan covers the parts of G2P that G2.11 brought forward (`docs/milestones/playability-plan.md`, stream A6): P3's *log_bridge* breaking tick and P1's loose poles at rest. The rest of G2P (P2's second pass, P1's ragdolls and piles, *builders*' and *drop*'s worst ticks) keeps plan.md's order and is planned when it starts.

## Why

The first thing that must be fun is a bridge loaded until it breaks. In *log_bridge* (two sills, a 150 × 50 mm spruce plank nailed across them, 200 kg crates dropped on its middle), the game froze for 2.6 s at the moment it broke: tick 941, 445,513 Newton iterations, then 47,618 and 12,627. The plank was said to burst into about 19 pieces of 1–32 kg spinning at up to 831 rad/s. A loaded timber plank that fails in bending breaks at one or two sections and its halves fall. So the breaking tick was first examined as a physics question: if the model is wrong, fixing it is the speed fix, validated against an analytic or published case; if it is right, the cost needs a method (subcycling, ADR-0035).

## The gates

- The breaking tick and the ticks after it within the play gates: worst ≤ 5 ms, p99 ≤ 2 ms (plan.md, Phase B, principle 4). If out of reach in this pass: as far as it goes, the remaining cost measured and its cause named.
- Loose poles at rest (G2P, P1): `rim_tests.rs`' pole at rest over a whole second at 10°, 20° and 30°; *builders*' first 100 ticks under 5 ms; *lumberjack* no slower; `rest_tests.rs`' lone trunk asleep.
- Throughout: every test, tolerance and gate as it is; golden hashes renewed only for an intended change, explained.

## Prior work (surveyed before any change)

### Timber beams failing in bending

| Source | What it says | For Creëer |
|---|---|---|
| *Wood Handbook* (FPL-GTR-282, 2021), ch. 5; ASTM D143 | The modulus of rupture (MOR) is the stress at failure computed as if the beam were elastic to the end: the moment at failure is MOR · bh²/6 for a rectangle. Small clear specimens fail in static bending as simple, cross-grain, splintering or brash tension, in compression or in horizontal shear: at one section, near the largest moment | A plank's failure moment is MOR·W_el. Creëer caps a member's moment at σ·Z_pl (bh²/4) with σ = MOR for green wood: 1.5 times the moment a plank breaks at (`structure/plastic.rs`). Recorded below |
| Thelandersson & Larsen (eds.), *Timber Engineering* (Wiley, 2003); Madsen & Buchanan (1986), *Can. J. Civ. Eng.* 13 | Timber in tension and bending is linear to brittle failure; compression parallel to the grain yields first. A beam breaks at its weakest section near the largest moment; strength falls with size (Weibull) | One or two breaks, not a burst |
| Gordon & Jeronimidis (1974), *Nature* 252:116; Jeronimidis (1980); Atack (1961) as cited by Nairn | Work of fracture across the grain about 10⁴ J/m² (pine 9,200 J/m²); along the grain about 100 times less (100–300 J/m², spruce green) | A 150 × 50 mm plank broken across takes about 75 J to break; the plank stores about 150 J at failure under a central load (P²L³/96EI at P = 4·MOR·W_el/L). Breaking takes about half: there is little left to throw pieces |
| Audoly & Neukirch (2005), *PRL* 95:095505; Heisser et al. (2018), *PNAS* 115:8665 | A brittle rod bent and released at one crack sends a flexural wave that bends it harder elsewhere: further cracks (dry spaghetti breaks in three or more) | A cascade needs stored energy many times the fracture work, released at once. Not timber's case (above) |

### Fracture in implicit and beam solvers

| Source | What it does | For Creëer |
|---|---|---|
| Element deletion ("erosion": LS-DYNA's `*MAT_ADD_EROSION`, Abaqus' element deletion) | An element past its failure measure is removed with its stored energy | Creëer's brittle members do this: zero stiffness at the end of the step that made them flow (`plastic.rs`) |
| Hillerborg, Modéer & Petersson (1976); Bažant & Oh (1983) | Cohesive and crack-band models: a crack dissipates the fracture energy G_f per area of crack whatever the mesh | The regularised way to make fracture take its energy; not needed while breaking dissipates the member's own stored energy and the plank breaks at one or two sections (measured below) |
| Armero & Ehrlich (2004), *CMAME* 193:3129; Ehrlich & Armero (2005), *Comput. Mech.* 35:237 | Beams with softening plastic hinges: the hinge's moment falls to nought while dissipating the fracture energy, dynamics well posed | The method should Creëer's breaks need a fracture energy (Limits) |
| Rots (2001), sequentially linear analysis; Schlangen & van Mier (1992), lattice models | One element fails at a time, the structure solved again before the next | Creëer breaks every member that flowed in a step at once. With 0.5 ms impact substeps two members broke in different substeps (measured below): the load was redistributed between them |
| Hall (2006), "Problems encountered from the use (or misuse) of Rayleigh damping", *EESD* 35:525 | Stiffness-proportional damping over-damps high frequencies and puts spurious forces in a structure as it fails | Measured below: most of the moment that broke the plank's members was their dashpots' |

### A body put into the world inside another

| Source | What it does | For Creëer |
|---|---|---|
| Bullet's split impulse (Coumans) | A penetration is corrected by a pseudo-velocity that moves the bodies apart and is then dropped: no velocity remains from it | The method taken (below): the step moves the bodies apart, the velocity it gave is taken back |
| PhysX `maxDepenetrationVelocity`; Box2D v3 `contactPushMaxVelocity` (3 m/s) | The speed an overlap's push-out may give is capped | The same aim, as a cap |
| Li et al., "Incremental Potential Contact" (*SIGGRAPH* 2020) | Barriers: an overlap can never arise, a start inside one is invalid | Creëer's penalty contacts allow it; a spawn inside a body is the spawner's fault, but the physics must not turn it into energy |
| Unity `Physics.ComputePenetration`, engines' spawn checks | A spawn place is tested and moved clear before a body is put there | The ragdoll's layout should be (reported to the character's stream) |

### Loose poles at rest

The survey for P1's rest is ADR-0005's ("Friction anchors loaded beyond sticking": Li et al. 2020, Kikuchi & Oden 1988, Wriggers 2006, Box2D's persistent manifolds) and ADR-0024's (persistent manifolds in Bullet, Box2D, Jolt; Gregorius 2013, 2015). Its starting point is `docs/adr/0005/anchors-kept-and-clamped.diff` with its tests.

## Part 1: *log_bridge*'s breaking tick

### Found: the 2.6 s tick was energy from nothing, not the plank's fracture

Measured with `play/break_probe.rs` (each body's mass, speed, spin and energy tick by tick) and a temporary trace of the energy guard's books in every substep (not kept).

- **What broke it.** The first crate (200 kg, 1 m) landed on the plank at 6.1 m/s, on the head of the builder standing at the stringer. He was knocked down: his body became a ragdoll of 14 segments (`creeer_sim::character::ragdoll::fall`). The segments are laid out from the standing pose; only the ground is cleared. **Its head (7.25 kg) was laid out 13.4 cm inside the crate.**
- **The energy audit across the breaking tick** (every body but the standing players):

  | | before the tick | after it |
  |---|---|---|
  | the world's energy | 4,299 J | 388,487 J |
  | the crate | 1,582 J, 4.0 m/s | 217,754 J, 43.9 m/s |
  | the ragdoll's segments | 705 J, 3.9 m/s | 155,800 J, up to 115 m/s |
  | the bridge | 59 J (elastic), one body | 2,600 J in 6 pieces |
  | the contact crate–head at the step's start | 221.8 MJ | |

  The "19 pieces of 1–32 kg" were the ragdoll's 14 segments and the bridge's 6 pieces: the plank was smashed by the crate and the segments flying through it.
- **Why the energy guard let it through.** The guard takes energy that contacts hold beyond what the last step left from the motion (ADR-0005, F6). It knows the last step's books only for bodies it stepped: new bodies have none (`left_by_group`), and an impact's step drops them (`set_left(None)`). The tick was an impact on a structure (0.5 ms substeps), its contacts found 222 MJ, and the guard counted them as energy the step had.

So the model was wrong, but not in its fracture: in its energy books for a body put into the world inside another.

### Kept: what a body new to the world holds when put in pressed never becomes motion (`Body::born`, `structure/owed.rs`)

A body put in since the last step (`World::add`) is born. What its contacts hold when first measured is owed: each contact owes the least of what it held then and holds now (what it gains after is the motion's). The energy guard counts only what is still owed at a substep's end, and takes the velocity the overlap gave back out of what the substep gained (a split impulse: the bodies are moved apart, not thrown apart). A copy of a body as it is elsewhere (a client's prediction) is added as not new (`World::add_copy`). Details and validation: ADR-0005, amended in G2.11.

**After it.** The scene plays otherwise from its first tick: a sill laid level by its middle on the slope held 580 J in the ground and was thrown by it at the first tick; now it is pushed out, and the sills are laid along the ground anyway (`play/log_bridge.rs`). The first crate again lands on the builder at the stringer and knocks him down (tick 938), and his head is again laid inside it, now pushed out, not thrown. Crate, man and plank stop together in tick 941 (64,269 Newton iterations, where the old tick took 344,750). At tick 946 the plank breaks **at one section, in its middle**, under the crate lying on the man; its halves fall, the nails pull out of the sills (947), and the falling halves break again at their ends (948).

The energy audit, every body but the standing players (`break_probe.rs`):

| tick | 940 | 941 (crate stops) | 945 | 946 (the break) | 947 | 948 |
|---|---|---|---|---|---|---|
| the world's energy (J) | 4,383 | 1,315 | 1,274 | 1,263 | 1,291 | 1,245 |
| the fastest body (m/s) | 4.0 | 0.18 | 0.51 | 0.66 | 2.2 | 1.0 |

It falls but for 28 J at tick 947, as the halves come off the sills (2 % of what is in play; before the change: +384,000 J in one tick).

### Measured, the realism of the break itself (recorded; not changed in this pass)

- **The plank breaks at a third of its strength, by its dashpots.** The members' material damping (stiffness-proportional, c = 0.02 s for green spruce) acts in series with the plastic slider: a brittle member breaks when spring and dashpot together reach its capacity. In a 0.5 ms impact substep γ = c/β ≈ 61. At tick 946 the plank's middle member broke with 901 N·m in its spring, 23 % of the 3,844 N·m it may carry, under a crate and a man lying still on it (about 2.5 kN; a central load breaks it at 5.1 kN by the *Wood Handbook*'s MOR). In the first trajectory two members broke at 41 % and 12 %. c = 0.02 s is ζ = c·ω/2 ≈ 1.2 at this plank's first mode (19 Hz), where timber has about 1–2 %: a value that suits trees' slow sway. With c a hundred times smaller the plank broke into fewer pieces and the ticks cost the same: it changes how and when it breaks, not the cost.
- **A plank holds 1.5 times its real bending moment** (σ·Z_pl with σ the MOR, which is defined on W_el: above).
- Both change every wooden structure and tree, and need their own validation (the ASTM D143 three-point bending test against the *Wood Handbook*'s MOR; a damping ratio from measured timber members). Recorded in `docs/future-improvements.md` for G2P.

### The cost that remains (measured after the fix)

Newton iterations summed over the bodies (deterministic); times on a machine shared with seven builds, to be measured again on a quiet one.

| | before | after |
|---|---|---|
| the tick the crate lands on the man on the plank (941) | 344,750 (2.0–4.7 s here) | 64,269 (0.37 s) |
| the plank's break (946 after; 941 before) | (the same tick) | 11,496 (0.09 s) |
| ticks after, as man, crate and pieces fall into the gap | 3,500–31,000 | 9,500–68,000 (0.03–0.25 s) |
| ticks 997–1007, the man and the crate lying on the pieces | 800–3,600 | 126,000–174,000 (1–2 s) |

**The whole scene got slower** (`creeer_tools play --only log_bridge`, 1,800 ticks): p50 1.2 → 1.6 ms, p99 97 ms → 4.9 s, worst 4.3 → 9.9 s here; most work in a tick 344,750 (tick 940) → 467,868 (tick 1742). Before, the 384 kJ threw the man and the crate tens of metres away, and the next seven crates fell on an empty site. Now the man, the crate and the plank's pieces stay in the gap, and every crate after lands on that pile: a pile of crates, a ragdoll and structure pieces, stepped in impact substeps (below). The cost is real physics now; the method is what is too slow.

Not met: the gates (worst ≤ 5 ms, p99 ≤ 2 ms). What the remaining cost is, measured with the physics' profile (`break_probe.rs`):
- **Every point impact on a structure is stepped in 34 impact substeps** (0.5 ms). A ragdoll's segment or the crate rocking on a piece of the plank closes faster than 5 cm/s, and the whole group (the man's 14 segments, the crate, the pieces: 16–17 bodies, 150–300 contacts) is stepped in substeps, about 250 Newton iterations each, as ADR-0024's ragdoll under a crate takes. Faces (prisms) are judged by whether the impact can yield a member at all (ADR-0005, G2.3: a hundredth of the least yielding energy at the struck node); points are not, because the save fixtures held their motion then. They no longer do (the user, 2026-10-26). Judging points alike is the next step (a hand at 0.3 m/s brings mJ, a member stores tens of J at yield).
- **Fast-spinning fragments put their groups in turn substeps** (up to 16 world steps a tick, and a redo): single nodes of the plank, 0.9–4.3 kg, spinning at 15–100 rad/s once both their members broke.
- **The man under the crate** is ADR-0024's open case (a ragdoll and a crate: 40 iterations a substep).
- **The pile does not converge.** From tick 997 on, the man, the crate, the sills and the plank's pieces (about 22 bodies) lie in the gap nearly still, and their group's Newton steps end at the 500-iteration safety net: 10,005–22,004 iterations a tick with no impact substeps at all (`break_probe.rs`, the profile's iterations 1,004 in two group steps). That is ADR-0024's open work on piles (friction's lagged normal forces, the ragdoll's joints), met here first.

Measured and set aside (ADR-0005, G2.11): point impacts judged as faces are (impact substeps only where the impact could yield a member): ticks 936–1009, 2.34 million iterations against 3.06 million (whole runs, chaotic), the most in a tick 113,072 against 173,505; the pile's non-convergence as before.

Subcycling the struck region (ADR-0035) is not what this scene needs: the plank is 12 nodes, struck whole.

### What comes next for the breaking tick (in this order)

1. **The pile's convergence** (G2P, P1): the group at the 500-iteration limit, taken apart on its own saved states (ADR-0024's method: `play/break_probe.rs` can write them).
2. **Impact substeps for points**, measured on the same states (`docs/adr/0005/points-by-yield-energy.diff`).
3. **The break's realism: done as a patch, held back** (2026-11-14; ADR-0005, "how wood breaks"; `docs/adr/0005/brittle-elastic-and-wood-damping.diff`). Brittle members break in bending at MOR·W_el, and wood's damping is its own (1 % at 20 Hz, not 120 %). ASTM D143 is met within 0.2 %, a struck bar breaks at 99 % of its breaking moment (47 % before). Held back: *log_bridge*'s CI work at its nailing 133 → 181 (ceiling 142), and at full length the pile it leaves blew up through a hole in the energy guard (233 GJ). **The guard's hole is closed** (2026-11-14, ADR-0005, "what a solve that ran out of iterations leaves"): a solve that ends at the 500-iteration net leaves its contacts' energy owed, so the overlap it leaves is pushed out, not thrown out. On the same states (ticks 1020–1100 with the patch) no body goes faster than 9.4 m/s against 170 km/s before, the world's energy falls from −2,750 to −4,978 J, and the pile is at rest by tick 1064; each tick 1020–1028 still costs 100,000–150,000 iterations (the pile's convergence, item 1). **Then a member made where it lies starts in its sag** (ADR-0005, 2026-11-14: settled on what it rests on, a pin and rollers), **and the patch is applied**: *log_bridge*'s most work at CI's length 133 (tick 390) → 127 (tick 390), its ceiling 142; *builders* 1,031, *bridge_demo* 618 → 623, every client within its ceiling. (Planned:) the damping law and the bending capacity of brittle members, each validated on a timber case (ASTM D143 three-point bending against the *Wood Handbook*'s MOR; a measured damping ratio of timber members), before any of it changes the trees and buildings.
4. **The ragdoll laid out clear of what knocked it down** (the character's stream, A4): now pushed out, not thrown, but laid 13 cm inside a crate.

## Part 1b: people on a nailed bridge freeze the game (the bridge site, ADR-0039; measured, not fixed)

The bridge-site stream measured people on *bridge_demo*'s deck at 228,742 Newton iterations in a tick and ticks of 1–10 s. Taken apart (`play/deck_probe.rs`, by hand: the scene as `what_the_bridge_costs` plays it, each slow tick's phases and groups):

- **The bridge breaks under one person.** As the first person (105 kg) steps onto the deck (tick 343), two deck nails are pulled out: their joints carry 1,240 and 1,337 N in withdrawal against a capacity of 706 N. The tick takes 631–1,112 Newton iterations and 229,000–321,000 plastic splits (the deck's joints and members at their capacities). Within four ticks the stringers' members break and the bridge falls into 14 pieces (a 70-node piece and 13 small ones).
- **The freeze is the pieces.** From then on the man, the 70-node piece and its 13 pieces are one group of 14–17 bodies, stepped in impact substeps (15–40 a tick) at 70–500 Newton iterations each: 32,000–124,000 iterations (summed over the bodies) and 1.3–3 s a tick here.
- **With the wood patch** (ADR-0005, how wood breaks) the nails are pulled alike (the same tick, 1,240 N), and the bridge then falls into dozens of one-node pieces: the patch does not save it. A member broke at 85 % of its strength in elastic stress with the deck already falling (its dashpot, now 0.2 of its spring's rate in a 0.5 ms substep, the rest).
- **The cause to find first:** why a person standing on a board pulls its nails with more than his weight. A board pressed down onto its stringers loads its nails in withdrawal only where it lifts (a two-span board loaded in one span lifts its far end by about a tenth of the load). The legs (struts, set each tick: the character's stream, A4) and each step's impact on the deck are the suspects; the solver's share is then the pieces' group (Part 1's pile).

### Found and fixed (2026-11-15): a nail let go at once at its capacity (ADR-0033, G2.11 A6)

Merged with the wood fix, one gate failed: the bridge site's builder holding a 4 kg post at the built footbridge (`client::bridge_bench`) knocked 16 or more deck nails out in one server tick, pulled with 583–1,616 N against 706 N, and her client predicted the pieces (514 Newton iterations a tick against a ceiling of 52). A nail's withdrawal was checked after the step and let go at once: a strike carried many nails past their capacity in one step before any gave, each taking only its elastic energy. Until the wood was fixed, the joints' damping (120 % of critical) had carried most of each fast pull.

Now a fastener pulled yields within the step at what it holds and draws out along a falling curve, lets go at a slip, and its work is plastic work (ADR-0033, G2.11 amendment; validated in `docs/validation/g2p-validation.md`). The builder's client: 47 and 47 Newton iterations (worst, p99) lossless, 48 and 44 over the slow link, within the gate (52, 52; 53, 49).

## Part 2: G2P performance pass (2026-11-30)

Completed on `g2` with all CI gates green:

- **Gully hovering-face culling (`world/ground_sample.rs`):**
  - Whole-face sphere-tracing reject (`estimate > radius + margin + 0.15`) skips completely hovering faces (e.g. stacked deck boards resting on stringers above a dug gully) in a single field sample while keeping all near-ground faces and outline curvature bit-exact (`walking_into_crates`, `a_heavy_pole_stood_up_and_set_in_its_hole`, `the_deck_is_built_by_hand_at_the_site`, `two_poles`, `rest_tests` all pass).
  - Combined with deterministic parallel `detect`, un-nailed stacked planks over the dug gully (`placing_tests::probe_unnailed_stacked_planks_walk`) dropped `detect` **70.20 → 20.7 ms (3.4×)** and worst tick **72.57 → 27.7 ms**.
- **Full rigid-pile Schur coupling + substep `born` carry-over (`structure/coupled.rs`, `minimise.rs`, `group.rs`, `solver.rs`, `world/mod.rs`, `world/turn.rs`):**
  - Extended `Coupled` Schur complement (`<= 32` rigid bodies, `<= 48` contacting structure joints) with rigid-to-rigid off-diagonal couplings in `A_r`, `Coupled::refill` column reuse on every Newton relinearisation, and `Coupled` rebuild after `v.refactor(s)`.
  - Unconverged substeps immediately mark `body.born = true` inside `World::step_found` (while `still_owed` carries unresolved overlaps `> 100 J` and `> mass` across `World::step()`), eliminating the +29 kJ explosion on *log_bridge* tick 978 (world energy strictly dissipative).
- **Deterministic parallel `detect` & bit-identical contact-law fast paths (`world/detect.rs`, `world/contact/measure.rs`, `patch/measured.rs`):**
  - `detect` runs deterministically in parallel (`rayon`) when `items.len() >= 8`.
  - Direct `measured_depths` eliminates intermediate `Vec<(f64, DVec3, DVec3)>` allocation and unused lever-arm math; `Patch::evaluate_from` short-circuits non-touching patches before allocating `offsets()`.
- **Compact `Frame::boxes` wire encoding & broken timber rendering (`creeer_net/src/message/plastic.rs`, `creeer_client/src/planet_net.rs`):**
  - Compacted rectangular section axis encoding (`3×i8` vs `3×f64`, 1 byte when none) so `bridge_bench` slow/lossy link stays within its work gate; broken wooden stringers with zero nails left continue rendering as rectangular sawn wood rather than steel tubes.
- **Fast dev/test & incremental release profiles (`Cargo.toml`):** Disabled Thin LTO in `[profile.release]` (kept `lto = "fat"` in `[profile.dist]`) and bumped `creeer_physics` & `creeer_terrain` to `opt-level = 2` in `[profile.dev]` for faster iteration and `cargo xtask ci`.
- **Deferred for dedicated P1/P3 passes:**
  - `points-by-yield-energy.diff`: skipping 0.5 ms point-impact substeps pulled 2 nails in `the_deck_is_built_by_hand_at_the_site` (nail withdrawal energy is much smaller than wood beam bending yield energy).
  - `anchors-kept-and-clamped.diff`: gating `within_stick` to off-plane anchors passes both `rest_tests` and `rim_tests` 20° (`0.00000`), but still triggers the known ADR-0005 lossless crate prediction gate miss (`0.0613 > 0.061`) and `crowd` turned 1.57 work spike.
- **Play & stress golden hashes** in `tests/scenarios/play.txt` and `tests/scenarios/stress.txt` renewed for these intended physics fixes (`crowd`, `work`, `lumberjack`, `quarry`, `toolmaking`, `tower`, `collapse`, `beams`, `factory`, `server`, `flyover` unchanged bit for bit). Remaining deep-physics items stay in `plan.md`.

## Part 3: the baseline after `2b566c3`, and P1's rest measured (2026-11-30)

### The baseline
Every play and stress scene at full length, `--release`, one run each on a quiet development machine (`creeer_tools play --check`, `stress --check`). Times in ms; work is the most Newton iterations in a tick.

| Play scene | p50 | p99 | worst | work (tick) | a client: p99 / worst |
|---|---|---|---|---|---|
| *crowd* | 0.718 | 14.8 | 62.0 | 11,947 (1545) | 2.55 / 5.22 |
| *work* | 0.525 | 1.50 | 2.20 | 212 | 1.45 / 2.20 |
| *lumberjack* | 1.20 | 13.9 | 34.3 | 200 | 0.08 / 0.54 |
| *quarry* | 0.134 | 0.81 | 1.17 | 192 | 0.05 / 0.15 |
| *toolmaking* | 0.192 | 2.59 | 6.26 | 74 | 0.06 / 0.08 |
| *tower* | 25.6 | 123.9 | 136.8 | 6 | 0.03 / 0.49 |
| *collapse* | 25.8 | 120.8 | 125.6 | 6 | 0.03 / 0.57 |
| *drop* | 3.25 | 183.6 | 285.0 | 804 (198) | 0.05 / 0.43 |
| *builders* | 1.61 | 11.5 | 47.1 | 1,054 (875) | 5.95 / 6.55 |
| *log_bridge* | 0.80 | 71.0 | 521.7 | 51,856 (973) | 3.37 / 8.39 |

| Stress scene | first | p50 | p99 | worst |
|---|---|---|---|---|
| *beams* (50,000 under moving loads) | 18.2 | 14.0 | 16.2 | 16.6 |
| *cars* (10 crashing) | 0.55 | 0.48 | 24.8 | 101.1 |
| *factory* | 37.0 | 1.94 | 3.20 | 4.83 |
| *server* (8 players, 100,000 parked) | 2.59 | 0.83 | 1.67 | 2.20 |
| *flyover* | 0.04 | 0.47 | 0.72 | 8.20 (longest wait for detail 8.2 s) |

Within the play gates (worst ≤ 5 ms, p99 ≤ 2 ms): *work* and *quarry*. Every hash is deterministic across runs and thread counts (1, 3, 16). Three full-length goldens committed in `ed80cc9` were stale (*drop*, *log_bridge*, stress *server*: `ed80cc9`'s own build gives today's hashes, so `2b566c3` is bit for bit); they are renewed. CI checks the short lengths, which held.

### P1's rest: what was measured (ADR-0005, "Measured in G2P P1")
- **Today's friction anchors hold bodies still by the energy guard, not by friction.** The lone felled trunk's offsets reach 15–19 mm against a stick distance of 0.1 mm, and it sleeps because the guard falls back on every step and stops it dead. Bodies truly at rest trip the guard too (0.2–1.2 µJ a step from the contacts found anew, against a limit of nanojoules): each such step is solved two or three times.
- **Friction carried as a spring** (the discrete-element method's; `docs/adr/0005/carried-springs.diff`, 27 lines fewer) makes the 20° and 30° rim poles rest over a whole second and *crowd*'s worst tick 57 % less work, but the trunk then rocks on a crest of the ground for 6 s before it sleeps (7.8 s against the gate's 5), the 10° pole misses its rest by a little, and *lumberjack*'s worst tick (34 → 69 ms) and *log_bridge*'s p99 (71 → 197 ms) come out slower on their changed trajectories.
- **The terrain's contacts are made of concrete** (30 GPa) in every world. On soil-like ground (30 MPa) the carried-spring trunk stops rocking within 2 s and sleeps at about 4 s; the 10° pole is then worse.
- **Faces over curved ground cut more cheaply** (two ways, both rejected): *lumberjack*'s slow ticks are the faces' laws over sampled ground (14.8 of 28.7 ms in tick 1128), every slender trunk face 101 points. A cut along the length alone measured a pole too sparsely over a hole's rim (it fell through and gained 1,155 J); the fan's fine cut both ways is what catches what one fitted curvature misses.

### Decided with the user (2026-11-30)
The user chose the recommended answer to each:
- **Friction carried as a spring is adopted** as the basis, and what it shows is fixed until every test and gate passes before it is committed.
- **The ground's contacts are made of what the terrain is** where they touch (soil, rock), from the terrain's data, validated against published values.
- **P1 goes on next**, in plan.md's order (P3 and P2 after it).

The questions as asked:
1. **Friction carried as a spring**: it is what the literature does and what today's anchors are not, at the cost of slower settling (and some chaotic scenes' times) until the rocking on concrete ground is taken in hand.
2. **The ground's contacts made of what the ground is** (soil where it is soil, from the terrain's data): a change of realism in every scene.
3. **Order**: whether P1's rest continues with these before P3 (struck structures) and P2's second pass (SIMD members), as plan.md orders, or P3 and P2 go first while P1's physics is settled.

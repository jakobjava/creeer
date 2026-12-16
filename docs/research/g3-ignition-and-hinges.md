# G3 research: ignition and hinges

Status: research only. No code changed. Two blockers for the forge:

- **Ignition.** A player cannot light a fire. No kindle or ignite command exists.
- **Hinge.** A bellows needs two boards joined by a hinge. Today `Command::Fasten` merges
  two parts into one body, so they cannot swing.

Code facts below were read from branch `g3` (head fa060a2d). Numbers from the web are
marked. Anything marked **unverified** is not confirmed by a source I could read.

---

## 0. Summary

- Ignition should be **one generic heat path**, not an "ignite" feature. Mechanical work
  at a contact becomes heat in the contacting bodies. A body whose temperature passes its
  material's ignition temperature starts to burn. Strikes between hard and soft pairs add
  a spark deposit. Both use data rows, not item code.
- The biggest missing piece is **temperature on solids**. Logs, tinder and boards have none
  today (see `docs/research/g3-fire-and-heat.md` section 4.2, step m1).
- Hinges should be a **new fastener Kind** that skips the merge. Two bodies stay apart and a
  physics `Hinge` joint links them. Felling already builds exactly this kind of joint
  (`felling.rs`, around line 246), so the physics side exists. The server fasten path,
  and save, are what is missing.
- Recommended order: hinge first (smaller, unblocks the bellows geometry), then the
  temperature state, then friction and spark heat, then tinder ignition.

---

## 1. Prior work

### 1.1 Fire by friction (bow drill, hand drill, fire plough)

What is known:

- An ember needs the wood near the drill point to reach about 340 to 430 °C. Estimates
  cluster near 370 °C. Source: Phys.org / The Conversation article on the physics of friction
  fire, https://phys.org/news/2023-12-friction-requires-physics-principlesthere-ways.pdf
  (figure quoted in the search snippet; full article not fetched, so treat as **partly unverified**).
- Ember formation time falls as bow speed rises. Stroke length mattered less. Source: a
  primitive-skills write-up, https://primitiveways.com/fire_Baugh.html (**unverified**,
  a hobbyist source).
- Bradley Duncan's working paper, "The Physics of Fire by Friction", models a bow drill as a
  time-averaged heat balance up to ember formation. It is the best lead for power numbers.
  https://core.ac.uk/download/388902091.pdf and https://ecommons.udayton.edu/ece_fac_pub/418.
  **Power in watts was not found in the excerpts I read. Unverified. Need to read the full paper.**
- Hand drill power output: **not found.** Searches gave no measured watts. Treat the
  player's effort as an open number to measure in a test, not a figure to copy.

Physics we can use, stated plainly:

- Friction heat per second = friction force × slip speed. Coulomb friction gives the force
  as μ × normal force.
- Heat goes into the two surfaces. Most of it stays in the hot spot if the slip is fast.
  How it splits between two bodies depends on their thermal properties (effusivity).

### 1.2 Percussion: flint, pyrite and steel

- A steel striker shaves off small iron particles from a hard flint. The particles are hot
  and burn in air. The sparks are small hot particles, not a glow of the whole steel.
  Source: https://www.livescience.com/chemistry/why-does-striking-flint-against-steel-start-a-fire
  (qualitative; **no spark temperature number found**).
- The spark only works with hard steel. Higher carbon gives a harder steel and more sparks.
  This fits our data model: hardness is already a material property (`hardness` in
  `data/materials/engineering.ron`, for example 6.0 GPa for the tool steel row).
- Ferrocerium (the modern "ferro rod") sparks at a cerium ignition point of about 150 to
  180 °C. Source: https://en.wikipedia.org/wiki/Ferrocerium. This is a different material,
  but it shows that ignition temperature is a material datum.
- Pyrite strikes give a similar spark. **No numbers found.**

### 1.3 Tinder and char cloth

- Char cloth (charred cotton) autoignites at about **349 to 455 °C**, depending on source
  and how fully it was charred. Source: https://en.wikipedia.org/wiki/Char_cloth.
  This is a good data row target for the ignition threshold.
- A spark lands on char and makes a glow. The glow then has to be moved into a tinder bundle
  (dry grass, bark fibre, small twigs) and blown up into a flame. Same source; the
  step-by-step is standard bushcraft practice.
- A player starts with the clothes they wear (law 3). A cotton shirt could become char cloth.
  This is a strong fit, see section 4 open questions.

### 1.4 How games and engines do it

**Not searched in depth.** Honest status: I did not find or read a survival game's fire
model in this session. The usual pattern in such games is a timed "ignite" action with a
chance roll, which **breaks our laws 7, 8 and 10** (an activity name, a hidden progress
value, and randomness). Do not copy that. Copy only the idea of a timer that rises with
heat delivered, and keep it hidden (law 8: no percentage in the HUD).

### 1.5 Hinged joints in engines

- Box2D revolute joint: "relative rotation … with no relative translation", also called a
  hinge or pin joint. https://box2d.org/documentation/group__revolute__joint.html
- Rapier: a revolute joint prevents all relative motion except rotation about one axis.
  The axis is an **input** when the joint is made. https://rapier.rs/docs/user_guides/rust/joints
- PhysX: two local frames sharing an origin and x-axis, free rotation about it, optional
  angle limits. https://docs.nvidia.com/gameworks/content/gameworkslibrary/physx/guide/Manual/Joints.html

What to copy: the joint is one constraint with one axis, plus optional limits. The axis is
set by the code that creates the joint. None of these engines infer it from contact. So our
own code must compute it at creation time. That is what we already do in felling.

What to avoid: merging two bodies into one to fake a hinge. That is the current bug.

---

## 2. Ignition options (generic)

Laws in play: 3 (energy comes from somewhere), 5 (the contact chain), 7 (no
activity names), 8 (no hidden progress), 10 (deterministic), 2 (data, not constants).

### Option I-A: friction heat at contacts

Work done by friction at a sliding contact becomes heat, split between the two bodies.
A bow drill is then just a stick held by hands and pressed on a board. Its heat comes from
the same friction rule as any rub. No drill code.

Existing paths:

- Solver friction: `crates/creeer_physics/src/world/tgs/contact/friction.rs`. It applies the
  friction impulse. It does **not** book the energy as heat. Missing.
- Heat sink precedent: `crates/creeer_sim/src/powerhouse/mod.rs` books friction into
  `self.heat.receive(...)` (line 189). `crates/creeer_mech/src/step.rs` books clutch slip as
  heat. So the booking pattern exists in the sim crates.
- Thermal network: `crates/creeer_thermal/src/network.rs` has `add_mass` and `receive`
  (joules from another domain). Usable verbatim for a body's lump.

Missing:

- Temperature on a solid body (fire doc m1). Solids are `{shape, material, density, grain,
  revision}` only.
- A per-step friction energy per body, from the solver, into the body's thermal lump.
- Conservation test: friction energy out of the mechanics = heat in the lumps, per step.

Cost: medium to large. Pays off for every rub, not just fire.

### Option I-B: spark from a hard strike

A strike whose head is much harder than the workpiece (pair data: hard steel on flint)
makes sparks. Model: a fraction of the strike energy `energy_j` (already in `Contact`,
`crates/creeer_sim/src/solid/work.rs`) goes into hot particles. Each particle carries heat.
If a tinder or char body is in contact with the spark's landing zone, it receives heat.

Existing paths:

- Strike path: `crates/creeer_server/src/world/contact_work.rs` (builds `Contact`, line ~99).
  `Contact` already has `hardness_pa`, `friction` and `energy_j`.
- Commands: `Command::Strike`, `Command::StrikeLoose`, `Command::StrikeTree`
  (`crates/creeer_net/src/message/command.rs`). No ignite or kindle command.

Missing:

- A spark rule: fraction of energy to particles, from pair data (not code).
- A pair datum for spark yield (new column, data pack). Numbers **unverified**.
- A deterministic deposit. Law 10 forbids random rolls. Use a fixed fraction, not a chance.

### Option I-C: heat carried by an ember

A glowing body (char or a hot ember) touches tinder. Conduction moves heat. This is the
same thermal link as I-A. No separate rule. Needs the same temperature state.

### Option I-D: tinder ignition as material threshold (needed by all options)

Each material row gets `ignition_temperature` and a burn rate. When a body's temperature
passes the threshold for long enough, it burns (self-heats by its fuel rate). Burn physics
for wood, char and charcoal are in the fire doc steps 2 to 4. For the first slice, a simple
rate is enough.

Note: `data/materials/engineering.ron` has `decomposes` for woods (300 °C) but no
ignition field and no charcoal or char-cloth row (fire doc m2).

### Which paths are missing, in one list

1. Solid temperature state (fire doc m1, step 1). **Largest gap.**
2. Friction energy booked per body in the solver.
3. Spark yield from strike pair data.
4. Ignition and burn data fields, and a char-cloth row.
5. Ignition check per step for bodies at or above threshold.
6. A save field for body temperature (fire doc m8).

---

## 3. Hinge options

Laws in play: 1 (one kind of matter, bonds between bodies), 5, 6 (player acts through body),
9 (no jitter at rest, no overlap), 12 (one path).

### Option H-A: hinge as a new fastener Kind (recommended)

Add a variant to `fasteners::Kind` in `crates/creeer_building/src/fasteners.rs`:

    Hinge { pin_diameter: f64, travel: f64, friction: f64 }

- `Kind` is a serde enum read from `data/fasteners.ron`. A new row is data.
- `Fastener::law` returns a `JointLaw`. A hinge does not fit that return shape (it
  constrains rotation, not slip). So the hinge path must return a physics `Joint`
  (`crates/creeer_physics/src/world/joint.rs`, `Kind::Hinge { range }`) instead.

Fasten path: `crates/creeer_server/src/world/building_parts.rs`, `fasten(x, y, point, fastener)`.
Today it does `make_built` for both, then `remove_entity(y)` and `structure.append(...)`,
so the two become one structure. For a hinge:

1. `make_built` both. Keep both as separate bodies. Skip the remove, append and
   `absorb_part_solids` steps.
2. Find the axis (see below).
3. `Joint::new(&world, ((body_x, node_a), Some((body_y, node_b))), (at, axis, reference), Kind::Hinge { range })`,
   then `world.join(joint)`. This is the same call felling makes (`felling.rs` ~246).
4. Record the pair in the building record, so save can rebuild the joint.

Deriving the hinge axis (proposal, to verify in a test):

- The two parts touch along a strip where their faces meet. The contact manifold gives
  the contact normal n and the strip's direction s. The hinge axis is s.
- Fallback: the long direction of the contact patch. For a plank pair touching along one
  long edge, this is the edge. Reference direction: perpendicular to the axis, in the
  contact plane.
- Hinge range: from geometry (the angle at which the boards would meet on the far side)
  or from fastener data. Open question 2.

Save: no hinge joints between built bodies are saved today. Fire doc and R-B1 both note this.
Save needs a list of (body, body, axis, reference, range, friction) per hinge, in one
place, with a migration note. Save version bump.

Cost: medium. About 3 to 4 tasks (section 4).

### Option H-B: hinge by a "pivot" pair of parts (no fastener)

Put a pin body into two holes. The pin is a body, the holes are contacts. Hinge from
contact geometry alone. Pros: no new Kind. Cons: needs holes as geometry, a pin as a body,
and a solver stable under rotation about a pin. More physics risk and more shape work.

### Option H-C: a contact-only "knuckle" (no joint)

Two boards touching; they just sit against each other and rotate about the contact line.
Rejected. The contact would not hold them; the joint must be a constraint, not a friction
guess. It also has the same missing input as the formation path in R-B1.

### Recommendation for hinges: H-A

Smallest change that uses existing joint code. Keeps the two bodies apart (law 1:
bonds between bodies). Hinge axis from geometry at creation (law 7: no tool name).

---

## 4. Recommendation and ordered tasks

Order matters. Each task passes its tests before the next starts (law 9, one path per
thing, law 12). Size: S under a day of careful work, M a few days, L about a week.

| # | Task | Size | Files (expected) | Test that proves it |
|---|---|---|---|---|
| 1 | Hinge Kind data + enum variant + validator row | S | `creeer_building/src/fasteners.rs`, `data/fasteners.ron`, `creeer_tools validate` | Round-trip load; validator rejects a bad hinge |
| 2 | Hinge fasten path: keep bodies apart, derive axis, `Joint::new` + `join` | M | `creeer_server/src/world/building_parts.rs` (over 400 lines: put hinge code in a new `building_hinge.rs`), `building.rs` | Two planks fastened by `Command::Fasten` stay two bodies, joint count 1, no overlap |
| 3 | Hinge behaviour: rest without drift, swings within travel, stops at range | M | `creeer_server/src/world/building_hinge_tests.rs` | Resting pair: no drift (law 9). Pushed pair swings and stops at range. Only player commands used |
| 4 | Save and reload of hinge joints for built bodies | S | save codec (find `creeer_server` save module), version bump | Save, reload, same swing bit for bit (law 10) |
| 5 | Solid temperature state (fire doc step 1, m1) | L | `creeer_sim` solid spec, `creeer_server` world registry, `creeer_thermal` `add_mass` | Solid carries T; save keeps it; conservation of energy |
| 6 | Friction energy per body booked into its thermal lump | M | `creeer_physics/src/world/tgs/contact/friction.rs` (energy output), `creeer_server` contact glue | Sliding block heats by μ·N·s split between two bodies; sum matches |
| 7 | Ignition and burn data fields; char-cloth and tinder rows | S | `data/materials/engineering.ron`, `creeer_materials` | Validator; made-up-material test |
| 8 | Spark yield from strike pair data, deterministic deposit to contacting body | M | `creeer_server/src/world/contact_work.rs`, `creeer_sim/src/solid/work.rs` | A steel strike on flint deposits a fixed fraction; char 10 cm away gets none |
| 9 | Ignition check and simple burn rate for bodies over threshold | M | server world tick (new file), `creeer_thermal` | Char glows at threshold, not below. Player-only test: strike, then glow |
| 10 | Player scene: hinge bellows + ignition test (forge playtest) | M | `creeer_server/src/play/` scenes | Full chain test through commands |

Tasks 1 to 4 unblock the bellows geometry. Tasks 5 to 9 unblock ignition. Tasks 1 to 4
and 5 to 9 can run in parallel on separate branches, if capacity allows.

Note on fire doc: its steps 2 to 4 (fuel chemistry, gas lump, enclosure) are out of scope
here. Task 9 is the minimum that lets a player light tinder. Wider kiln and bellows
chemistry stays in the fire doc.

---

## 5. Open questions for the user

1. **Hinge range.** Should the stop angle come from the geometry (boards meet on the far
   side) or from the fastener data (for example a strap that limits swing)?
2. **Hinge pin.** Is a hinge a fastener you buy and fit (a pin or strap), or should two
   boards pivot with no hardware? This changes the data row and the save shape.
3. **Char cloth from clothes.** The player starts with their clothes (law 3). May a cotton
   shirt be cut and charred into char cloth? This needs no new kit rows.
4. **Spark chance.** Real sparks are unreliable. Law 10 wants the same result every time.
   OK to use a fixed spark yield per blow (deterministic), so the outcome depends on blow
   energy alone?
5. **Power numbers.** A bow drill or hand drill needs a rough target: how many seconds of
   sustained rubbing should an ember take? I can not find measured watts. Can you accept a
   target from one test scene, tuned by feel and checked against the ember range?
6. **Scope.** Is task 5 (solid temperature) allowed now, or should ignition wait until
   the fire doc's step 1 is done?

---

## 6. Sources and verification log

Fetched or read via search this session (snippets, not full pages unless noted):

- https://phys.org/news/2023-12-friction-requires-physics-principlesthere-ways.pdf
  (ember temperature range; partly verified)
- https://core.ac.uk/download/388902091.pdf (Duncan, bow drill model; not read in full)
- https://ecommons.udayton.edu/ece_fac_pub/418 (same paper, listing)
- https://primitiveways.com/fire_Baugh.html (ember time vs speed; hobbyist, unverified)
- https://www.livescience.com/chemistry/why-does-striking-flint-against-steel-start-a-fire
  (spark mechanism, qualitative)
- https://en.wikipedia.org/wiki/Char_cloth (autoignition 349 to 455 °C)
- https://en.wikipedia.org/wiki/Ferrocerium (cerium ignition 150 to 180 °C)
- https://box2d.org/documentation/group__revolute__joint.html
- https://rapier.rs/docs/user_guides/rust/joints
- https://docs.nvidia.com/gameworks/content/gameworkslibrary/physx/guide/Manual/Joints.html

Not verified:

- Bow drill and hand drill power in watts. No source found.
- Spark particle temperature and mass. No source found.
- Pyrite spark numbers. No source found.
- Survival game fire models. Not searched.
- Hinge axis from contact normal in any engine. None found; this is our own proposal.

Repo verification (read from branch g3, head fa060a2d):

- `crates/creeer_net/src/message/command.rs`: `Command` has `Strike`, `StrikeLoose`, `StrikeTree`,
  `Fasten { target, fastener: String }`, `Unfasten`, `Mech`, `Stance`, `PrintPattern`.
  No kindle or ignite variant.
- `crates/creeer_building/src/fasteners.rs`: `Kind` is `Nail`, `Peg`, `Lashing`. `Fastener::law`
  returns `JointLaw`.
- `crates/creeer_server/src/world/building_parts.rs`: `fasten` merges `y` into `x`
  (`remove_entity`, `structure.append`), then `join` with a `JointLaw`.
- `crates/creeer_physics/src/world/joint.rs`: `Joint::new` and `Kind::Hinge { range }`.
- `crates/creeer_server/src/world/felling.rs` (around line 246): builds a `Hinge` joint
  between a stem and its stump. Precedent for H-A.
- `crates/creeer_server/src/world/heat_live_form.rs` (line 90): scans `Hinge` joints.
- `crates/creeer_sim/src/solid/work.rs`: `Contact` has `hardness_pa`, `friction`, `energy_j`,
  `impulse_n_s`. No heat output.
- `crates/creeer_sim/src/powerhouse/mod.rs` (line 189): friction heat booked into `heat.receive`.
- `docs/research/g3-fire-and-heat.md` section 4.2 and `docs/adr/0065-g3-2-heat-state.md`
  addendum R-B1: solids have no temperature; no kindle command; no hinge fastener.

---

## 7. Lead engineer rulings (2026-12-16, pending user veto)

1. Hinge range comes from geometry (contact stops it), not a data number — generic.
2. No bought hardware (no prebuilt parts): a hinge is player-made — a leather strap nailed
   across the joint (historic bellows) or a wooden pin through bored holes. The fastener
   Kind describes the joint; the matter is what the player fitted.
3. Char cloth from clothes: REJECTED by the user (2026-12-16, "seems silly"). Tinder comes from
   plant matter instead (dry grass, bark fibre, punk wood, charred plant fibre) — see the
   other-plants placeholder in docs/future-improvements.md.
4. Deterministic spark yield per blow (law 10): yes.
5. Ember time: target the commonly reported 30 s – 2 min for a bow drill, checked in one
   test scene; tuned numbers live in data and are recorded in the ADR.
6. Order: hinge tasks 1–4 first; solid temperature (task 5) is allowed next.

**Correction (2026-12-16, lead):** §0's "solids have no temperature" is wrong on g3. `SolidBody`
carries `heat: SolidHeat` (crates/creeer_sim/src/heat_state.rs, ADR-0065 step 1), and material
reaction rows already carry `ignition_surface` (crates/creeer_materials/src/reaction.rs). Task 5
is done; task 7 is partly done (check char-cloth/tinder rows only). Next real gap: task 6.

# What G4–G11 will demand of Creëer's core (a foundations audit)

- **Status:** research audit, 2026-12-12. Read-only: no code was compiled or changed.
- **Base audited:** `bd9ba0c4` (G3, after W3-10, before W3-7/8/9). Code claims
  grep/read-verified; timings quoted from ADRs/validation on this tree.
- **Authority:** `LAWS.md` first, then `plan.md`, `ARCHITECTURE.md` (wave-3
  target), `docs/milestones/future-roadmap.md` (G4–G11 detail),
  `docs/milestones/g3-plan.md`, `docs/future-improvements.md`, ADR-0004..0063.
- **Question:** for each core area — (a) what G4–G11 will concretely need,
  (b) whether today's design can grow into it, with evidence, (c) the cost of
  changing now versus later. It ends with the 10 core decisions to get right
  now, and conflicts with LAWS.md found on the way.

## 0. The budgets every demand below is measured against

| Budget | Value | Source |
|---|---|---|
| Server tick | 60 Hz; worst play-scene tick ≤ 5 ms on the dev machine, p99 ≤ 2 ms, aim 2–3 ms | plan.md Phase B principle 4 |
| Reference tick | 20k active beams, 1,000 machines, 2 km² loaded terrain, 8 players; ≤ 10 ms projected to min-spec | plan.md §5; ADR-0016/0021: 4.54–4.61 ms dev, **9.09–9.23 ms projected** |
| Bandwidth | ≤ 256 kbit/s per client, typical play | plan.md §5; ADR-0008 measured 157 kbit/s down / 46 up |
| Determinism | `f64`, `creeer_math::det` trig, fixed iteration counts, ordered traversal; same save + same inputs = bit-identical sim, all three OSes | plan.md §1.3/§6, LAWS 10 |
| File/code law | ≤ 400 lines per `.rs`/`.wgsl`, zero `unsafe`, sim crates know nothing of client/server | LAWS 12 |

The honest starting point (all numbers from this tree's records):

- Struck structures blow the 5 ms gate: bridge-under-10 t 31.7–33.2 ms,
  crash frame 16.8–17.5 ms (ADR-0035), ten cars at 15 m/s: 91 ms (P6). G2P
  re-admits "worst collapse ≤ 16 ms" — **two gate numbers coexist** (decision 5).
- Play scenes after G2P (`g2p-validation.md:87-98`): crowd worst 7.81 ms,
  lumberjack worst 17.42, builders 20.88, log_bridge 103.24, bridge_demo
  661 ms worst; tower/collapse/drop FEA p50 27.2 / 31.5 / 4.1 ms.
- Networks: 20k-node thermal hall first step 20.7 ms; 5,000 pipes' rate
  estimate ≈ 9 ms once when built (ADR-0021) — why P4 exists.
- W3-7 crowned tree (unmerged; `status.md:12-21`): crown landing worst
  29 ms; a TGS ball-lock sleep bug cost p50 13.2 → 0.7 ms when fixed.
  Compound-body cost is measured, and already over budget.

## 1. Rigid-body solver and joints (`creeer_physics` TGS + implicit groups)

### What exists today (verified)

- Two stepping paths chosen per group in
  `crates/creeer_physics/src/world/stepping.rs:65-119`:
  a group with no deformable body (`element_count() == 0`, line 74) goes to
  the TGS solver (or one exact Newmark step if a single unconstrained body,
  lines 78-87); a deformable group goes to the implicit FEA group solver
  (`structure/group.rs::step_group_with`, scheme Newmark/BDF2/backward-Euler
  per `stepping.rs:213-226`), with crush substeps of ≤ 0.5 ms
  (`IMPACT_STEP`, line 22) when a member-yielding impact strikes it.
- TGS (`crates/creeer_physics/src/world/tgs/mod.rs:24-39`): 4 substeps per
  tick, 24 velocity iterations (rising to `min(64, max(24, 2·bodies))`,
  line 138), 6 split-impulse position iterations, 16 extra joint-position
  sweeps, warm-start cache (`WarmMap`, line 22) saved from v15
  (`world/save.rs:264`). Pure-jointed groups take a separate RATTLE path
  (lines 83-136). There is also a micro-jitter velocity snap for near-still
  frictional groups (lines 188-237) — a tuned resting aid, scoped so it never
  touches rolling spheres, grips or moving bodies.
- Joints (`crates/creeer_physics/src/world/joint.rs:50-60`): `Kind` has
  exactly two variants — `Ball { cone, twist }` and `Hinge { range }` — plus
  damping, friction and a torque-limited `Drive` (lines 62-72), multipliers
  carried across steps, and a `collide` flag. No prismatic (slider), no
  fixed/welded joint kind, no distance/rope joint in the physics `Joint`
  enum (grips and leg struts are separate constraint types, `tgs/struts.rs`).
  The same `Joint` type is stepped by the implicit path
  (`world/joint/rows.rs`, augmented-Lagrangian rows) and by TGS
  (`tgs/joints.rs`) — one type, two solvers.

### (a) What G4–G11 will need

- **G6 vehicles (the biggest single demand on this area).** Scenario: a truck
  built by hand — FEA chassis of ~40 bonded part solids, 4 wheels on
  steering knuckles and suspension, a diesel engine on mounts, driven at
  30 m/s over terrain, 8 players' trucks in one 2.5 km active radius
  (future-roadmap G6 play scenes: *crash* ten cars in pairs at 15 m/s,
  *convoy* 8 trucks, *harbour*, *airfield*). Needs: hinge joints with drive +
  limits at wheel axles (exist), a **prismatic** suspension travel or its
  equivalent (does not exist), per-wheel contact that is a *tyre* (soft,
  load-sensitive, heated — Pacejka/brush per G6.1) not a rigid hull point,
  and crash behaviour where the whole vehicle is struck at once
  (P3/P6: 91 → ≤ 5 ms target, future-roadmap P6).
- **G6 water/air:** boats need joints that survive wave loads and grounding
  (a boat hull is one deformable structure striking water and rocks —
  crush substeps at boat scale); aircraft need panel aero forces feeding
  jointed control surfaces (hinges with drive exist).
- **G7 automation:** pistons and arms are prismatic joints driven by
  actuators; 500 Lua controllers commanding them. A piston built from a
  crank + connecting rod + hinge can be faked today, but a direct slider is
  the honest primitive players will reach for.
- **G8 rockets:** gimbal hinges with drive (exist), decouplers that sever a
  joint under load and turn two compound bodies into two free ones, launch
  clamps, docking (a fixed joint that must form/break on contact).
- **G9:** creature bodies are jointed chains at animal scale (50-creature
  *herd* scene) — the ragdoll path must not explode (ADR-0024 measured a
  ragdoll on the ground at 1.4 ms p50, 15 ms worst, with crowd worst ticks
  to 58 ms in the old solver). Explosions strike whole structures at once
  (P3 recheck, G9.4).
- **G4/G5 machines on structures:** a steam engine piston rod, a rolling
  mill's rolls, a crane hook — hinges/sliders whose reaction torques load
  the FEA structure they are mounted on (mech housing reactions already
  exist, ADR-0012; the joint must transmit them into the *same* group solve).

### (b) Can today's design grow into it?

Mostly yes for hinges/balls/drives; no for prismatic/fixed, and the
two-solver seam is the structural risk.

- The group classifier is binary and brittle at the boundary:
  `stepping.rs:96-110` — a group containing joints never takes crush
  substeps ("ragdoll/character joint groups touching a broken structure
  never trigger 34-substep crash substeps"), and mixed piles of 3+ rigid
  bodies with a structure cap substeps to ≤ 2 (`crush()`, lines 264-266).
  These are measured workarounds (ADR-0035: the crash frame is struck
  whole, 495 Newton iterations, mostly plastic splits), not physics. A G6
  truck crash is exactly "jointed + deformable + struck whole", i.e. the
  case both workarounds were written to avoid paying for. The design can
  *run* it, at 30–90 ms a tick until P3/P6 work lands.
- Iteration counts are fixed-shape but body-count-scaled (TGS velocity
  iterations up to 64, line 138; implicit Newton to a 0.3 µm stopping rule,
  ADR-0004 addendum). Determinism holds (counts are functions of group
  membership/size, not wall-clock), but worst-tick cost is a function of the
  largest group, which G6/G9 maximise. There is no per-group work budget or
  degradation policy in the step itself — cost is discovered, not ledgered.
- Missing joint kinds are a data-model gap, not a solver gap: adding
  `Prismatic { range }` and `Fixed` means a row builder in `joint/rows.rs`,
  a TGS constraint in `tgs/joints.rs` (+ joint-position block), a save tag
  in `joint/save.rs`, and the RATTLE fast path exclusion — the same four
  places Ball/Hinge already touch. Cheap now; a rewrite of every vehicle/
  piston/docking call site later.

### (c) Cost now vs later

- Prismatic + fixed joints now: small (one variant each, both solvers,
  tests). Later, after G6/G7/G8 each invent a local workaround (crank-slider
  hacks, weld-as-FEA-element), unifying them costs a migration of save
  data and player builds. LAWS 12 makes the late fix more expensive, not less.
- The rigid/deformable seam: deciding *now* that a group is classified by
  content (deformable? jointed? struck?) with an explicit work ledger per
  class — instead of three ad-hoc guards in `stepping.rs` — is a
  medium refactor of one file plus its tests. Deciding after G6 vehicles
  exist means re-validating every vehicle scene against a new classifier.

## 2. Structures FEA (`creeer_physics::structure`, coupling, buckling)

### What exists today (verified)

- Co-rotational Timoshenko beams, 6 DOF/node, implicit Newmark default /
  BDF2 in contact / backward-Euler on impacts, energy guard with BDF2
  fallback, sparse block Cholesky (3×3 blocks, geometric nested dissection,
  bit-identical across thread counts) — ADR-0004 and its addenda.
- Cost profile (ADR-0004/0021/0035): a 5,000-beam bridge ≈ 1.7–1.9 ms p50
  alone on the dev machine (≈3.5–3.8 ms min-spec projection, budget 4 ms);
  eight at once slow each step 1.6× (quiet machine) to 2.5× (shared),
  because the 12 MB factor streams from DRAM past a 96 MB L3 — the solve is
  memory-bandwidth-bound (41–48 GB/s single-core streaming, ADR-0035).
  SIMD block kernels are bit-identical and help the welded block (−9 % solve,
  −15 % factorisation) but not the bridge (bandwidth, not arithmetic).
- Known approximation list is long and honest (future-improvements,
  Structures): no necking, no kinematic hardening, no local (shell)
  buckling, no residual stresses, lateral-torsional buckling of open
  sections low by up to ~40 % at 3 m (no warping DOF), wood members
  isotropic-brittle, fastener laws simplified (no n^0.9 row efficiency,
  single shear only).

### (a) What G4–G11 will need

- **G4:** boilers and pressure vessels are structures whose wall stress is
  the burst criterion (future-roadmap G4.1: "a boiler can burst: pressure
  in its wall's stresses"). A vessel is a *closed shell*, not a beam frame:
  beam elements can approximate a riveted boiler barrel as rings + longerons,
  but thin-wall local buckling (listed as needing shell elements,
  ADR-0005/future-improvements) becomes gameplay, not a footnote.
- **G6:** crashing vehicles — local buckling of body panels, tearing at
  joints, controlled crush. P6's target (91 → 5 ms) is a *solver* demand:
  subcycling the struck region (Prakash–Hjelmstad, ADR-0035) or cheaper
  plastic-split iterations.
- **G8:** a 2,000-part rocket flexing under thrust and aero at liftoff
  (future-roadmap *launch* scene); heat-soaked material properties
  (E, yield fall with temperature — today's `Material` ductile set is a
  20 °C row, `law.rs:71-76`); thin tanks (shells again); staging events
  that split one structure into two mid-flight.
- **G9:** explosions = many struck regions at once (P3 recheck); quakes =
  ground motion input to every structure in a region.
- **G10:** superalloys/composites are data rows (fine); shell elements for
  thin aerospace structures are named as the possible lift (G10.3).

### (b) Can today's design grow into it?

The beam-FEA core is the strongest, most-validated part of the engine
(analytic validation to 1e-9 on cantilevers, buckling within 3 % for solid
sections, golden hashes). It grows to G4/G9 loads by data (better material
rows) without redesign. Two structural limits are already measured:

- **Memory-bandwidth wall at many-structures.** Reference tick needs the
  members' evaluation in SIMD/SoA (ADR-0035 "next step"); eight-at-once
  needs ~3× fewer factor bytes, which only an f32 factor or fewer solves
  give — both change trajectories and were rejected twice (ADR-0004/0021).
  G6/G8 multiply the number of simultaneously-awake structures; the wall
  will be hit by count, not by size.
- **Shell behaviour is absent, and beams fake it badly.** A boiler or rocket
  tank modelled as beam rings will buckle at beam loads, not shell loads,
  and will not dent locally. The roadmap already names the lift (shell
  elements, G10.3/future-improvements "Local buckling of thin walls").
  Faking shells with beams is exactly the kind of second representation
  LAWS 1/12 forbid growing silently.

### (c) Cost now vs later

- Members-evaluation SoA/SIMD (P2 second pass): weeks, bit-identical if
  done as ADR-0035 prescribes. It is on the critical path for the reference
  tick (needs ≈0.6 ms off 3.4–3.9 ms of structure work) and therefore for
  everything G4+ adds on top. Doing it before G4's grids load the tick is
  the cheap moment; after, every new domain's budget argument gets harder.
- Shell elements: large whenever done. Cheap *now* decision: (i) beam with
  shell-corrected section, (ii) future shell element in `Structure`, or
  (iii) rigid cell solid with bond-graph failure. Picking (iii) for tanks/
  boilers keeps one matter model; picking after G4 means rebuilding vessels.

## 3. Editable solids, bond graph, `MatterLaw`, one contact path (ADR-0046/0056/0057/0059)

### What exists today (verified)

- `SolidBody` (`crates/creeer_sim/src/solid/mod.rs:167-201`): shape is the
  truth — `Shape::Recipe(SolidBase)` untouched, `Shape::Cells(Arc<[ConvexCell]>)`
  after the first change; material id is a `String`, density `f64`, grain
  `Option<DVec3>`, `revision: u32`, stored `external: Vec<Bond>`, pith axis
  for end-grain rendering. No cut log is stored (ADR-0057); `SolidCut`
  (Wedge/Plane/Peel/Bore/Sever, lines 96-137) is the change message, applied
  by the same code on server and client, revision-checked.
- Physics export caps at `MAX_PHYSICS_HULLS = 8` hulls and
  `MAX_VISUAL_CELLS = 48` (`solid/mod.rs:45-48`); excess cells merge by
  least box-volume bloat (`solid/hulls.rs:26-47`) — merged hulls are convex
  unions that *fill* notches and gaps between cells. A stem is 20-sided
  (`STEM_SIDES`, line 53).
- Bonds (`solid/bonds.rs`): derived from shared cell faces (area, centroid,
  normal, Hankinson `t_peak` with deterministic per-bond scatter CoV 25 %,
  `g_c` lerp split→cross). `damage` is 0 or 1 and `slip` is always 0
  (ADR-0059). External bonds exist in the type/codec/save (v20) but are
  **empty in production** (`solid/mod.rs:182`: "empty until W3-7/9/14") and
  are not partitioned when a solid splits (ADR-0059 Limits).
- `MatterLaw` (`creeer_materials/src/law.rs:17-79`): density, orthotropic
  moduli (optional), Hankinson strengths, stored fracture energies
  `g_split/g_cross/g_shear`, Atkins `r_*/tau_*`, hardness, gross process
  energies, restitution, 20 °C ductile set, grain size. Friction is a
  symmetric pair table (`friction.rs`, geometric-mean fallback).
  **No Poisson ratio, no temperature dependence, no moisture, no fatigue/
  creep, no per-material minimum cell size** (the sliver threshold is one
  code constant, `SLIVER_VOL`, future-improvements). Rock moduli are `None`
  (law.rs:22-24) until geology carries E. ADR-0048's fitted process
  constants still live in code (`solid/work/calibration.rs`), labelled.
- One contact entry point: `apply_contact(&mut SolidBody, &MatterLaw,
  SolidHit, &Contact) -> Result<WorkOutcome>` (`solid/work.rs:99-125`).
  `Contact` (lines 22-36) carries profile, head hardness, pair friction,
  aim/edge directions, `energy_j` and `impulse_n_s` — but sizing reads
  energy only (comment lines 33-35). One hit, one solid, one instant: there
  is no continuous-contact (duration/power/feed) form except by emitting
  repeated per-tick contacts (powered saw/cam, ADR-0062, `mech_saw.rs`).
- On this base the legacy silos are **not yet deleted**: standing trees
  still take `contact_standing.rs` (whole-shape `TreeCut.solid` re-tell,
  no entity id — ADR-0057 decision 2), and crowned felled parts still route
  through `try_limb_or_buck_crowned` (`world/felling.rs:166`, called from
  `world/contact_work.rs:87`). W3-7/W3-8/W3-9 are the deletion spine
  (ARCHITECTURE §5); LAWS.md's known-breaches table lists exactly these.

### (a) What G4–G11 will need

- **G4:** boilers burst by wall stress — a solid (vessel shell) failing
  under internal pressure through the bond graph, not a beam section.
  Corrosion/erosion thinning a wall is material removal by the same
  contact path (steam/water chemistry eating metal = a contact with a
  chemical profile). Insulation melting, wire heating: thermal state on
  solids (today a solid carries no temperature; `Bulk` does).
- **G5:** reactors, columns and tanks as solids with contents; pipe walls
  thinning, fouling, scaling (deposition = negative removal); a tank
  leaking at a bond face. Cutting/drilling/machining by powered tools at
  production rates (feed × specific energy, stall torque — the saw's
  resisting torque is still a sim constant `14·R`, future-improvements
  Heat/electricity row).
- **G6:** crash damage to solids (a truck door is a cut solid, not a beam);
  tyres as solids that heat, wear and burst; a boat hull holed by rocks
  (bond failure at a face, flooding through the hole — needs the hole to
  be a real opening in cells, which compound-convex cells can represent).
- **G8:** micrometeorite chips, tank insulation foam shedding, heat-shield
  ablation (mass leaving as `Bulk`, shape shrinking — peel by contact with
  plasma is a `Contact` with a thermal profile). Landing legs crumpling.
- **G9:** ballistics penetration (a projectile is a high-energy small
  contact; today's sizing is calibrated for hand swings and saw discs,
  energies ≲ hundreds of J, not kJ in 0.1 ms); explosives as pressure
  contacts over many faces at once.
- **G10:** semiconductor processing removes material at µm scales
  (etching/doping) — far below the 2 cm³ sliver floor and the ~8 mm stated
  resolution (future-improvements). Either G10 stays at bulk-process
  abstraction (rates on `Bulk`/stocks) or the solid engine needs a stated
  sub-resolution regime. Deciding *which* is a now-decision.
- **All milestones:** per-region temperature/stress/moisture state, and
  material laws that vary with temperature (steel at 600 °C is not the
  20 °C row) and moisture (green vs seasoned wood withdrawal falls to ¼ on
  drying, future-improvements Joints row).

### (b) Can today's design grow into it?

The direction (candidate A: compound-convex cells + cohesive bonds + one
contact path + beam FEA only for slender parts, ARCHITECTURE §1.1–1.5) is
the right foundation and is unusually well-evidenced (ADR-0046/0056/0057/
0059, calibration ADR-0048). Growth risks are specific, not general:

- **Bond identity does not survive clipping.** Scatter is seeded by the
  current cell-index pair, so a cut re-rolls surviving bonds' strengths
  (ADR-0059 Limits); `damage`/`slip` cannot persist across renumbering for
  the same reason. G4+ needs *history* on bonds (partial damage from
  pressure cycles, corrosion, fatigue) — history requires identity.
  Geometric matching of shared faces across a clip is the known fix and is
  medium-sized; it is much harder after W3-7/9/14 mint the first stored
  external bonds, because then identity also has to survive splits.
- **External bonds have no partition rule yet.** When `components()` splits
  a solid, fragments carry no external bonds (correct only while the
  production list is empty). Root bonds, fasteners and hinge bonds all
  arrive with W3-7/9/14. Partition-by-endpoint-component is small *now*,
  a save-format break later.
- **8-hull export vs LAWS 4.** Merging cells into ≤ 8 convex hulls by box
  bloat fills concavities (a notched, bored or holed part collides as its
  convex-ish union). For logs and planks this is sub-centimetre; for a
  G6 vehicle part with a wheel arch, a G8 tank with a feed hole, or a G4
  boiler nozzle, the bloat is the feature. The drawn shape follows cells
  (≤ 48) while physics follows ≤ 8 hulls — a stated-tolerance question
  LAWS 4 demands be measured, and today it is not measured per solid.
- **`Contact` is an instant, not an interval.** Machining, ablation,
  corrosion, tyre heating and ballistic penetration are power/pressure over
  time. The per-tick re-emission trick (saw) works while a machine ticks
  at 60 Hz beside the solid, but stall, feed-rate and heat partitioning
  need the workpiece's cutting resistance inside the drivetrain step —
  already recorded as the saw's remaining limit (ADR-0062/future-improvements).
  Generalising `Contact` to carry duration/power/pressure *before* G5
  builds process machines on per-tick hacks is the cheap moment.
- **`MatterLaw` is a 20 °C, dry, virgin snapshot.** Temperature-dependent
  E/yield for fire/space, moisture for wood joints, and chemistry-driven
  property drift (carburisation, radiation damage in G10) all need the law
  to be a function of state, not a constant row. The row has the right
  shape to grow functions (Hankinson is one), but every solver that reads
  scalar fields directly (FEA sections, bond `t_peak`, contact stiffness)
  would need the state threaded through. Poisson's absence already forces
  the contact kernel to guess surface stiffness per body (next section).

### (c) Cost now vs later

- Bond identity + external partition + damage persistence: medium, and it
  is W3-2's own recorded follow-up. Now = a geometric face-match in
  `solid/bonds.rs` plus the partition in `components()`. Later = the same
  work plus a save migration for every world that contains W3-7+ external
  bonds, plus re-tuning every calibrated hinge/felling test that scatter
  re-rolling currently (silently) participates in.
- Hull-budget policy (measure bloat, per-material caps, or compound cells
  in narrow phase): deciding the *policy* now (report bloat % per commit;
  refuse/merge-to-dust past a stated tolerance) is small. Rewriting narrow
  phase for compound cells is large whenever done — but G6 is when the
  bill arrives either way, so the policy decision should be made with G6
  scenes costed, in G3/G4, not discovered by them.
- `Contact` interval form: adding optional `duration/power/pressure`
  fields beside `energy_j` now touches the one planner and its callers
  (hand, saw, cam). After G5, every process machine has its own timing
  loop to unpick.

## 4. Compound bodies (one physical thing, several solids/shapes)

### What exists today (verified)

- Physics `Body` (`crates/creeer_physics/src/world/body.rs:12-42`) is a
  `Structure` (one node for a rigid body, many for FEA) plus
  `shapes: Vec<(NodeId, Shape)>` (line 18), one `surface: Surface` and one
  friction/restitution pair **per body** (lines 19-27). `Shape` is
  Sphere/Box/Hull (`world/shape.rs:10-23`). A solid export attaches ≤ 8
  hulls to the single node. A rigid body has exactly one node — a truck
  chassis as a rigid compound would be shapes on node 0; as FEA it is many
  nodes with beam elements between them.
- Surface tagging: `Body::structure()` takes the surface from the first
  element's material (lines 67-71); `Body::new` defaults `Surface::STEEL`
  (line 96). ADR-0056's Limits record it plainly: "Rigid bodies' contact
  surface untagged — `Body::new` defaults `Surface::STEEL` for every rigid
  body (solids and items included), so contact stiffness ignores the body's
  material". Friction *is* data-tagged per body at build (ADR-0056
  decision 2), but contact stiffness is not, and neither is per-shape.
- The felled tree — the brief's example of W3-7 "one body of several
  solids" — does **not exist on this base in that form**: a felled crowned
  part is today a physics body from the legacy crown path, branches are
  jointed twigs, and W3-7's born-solid version (stem + branch solids +
  bonds, ARCHITECTURE §1.4) is the unmerged branch whose landing cost
  29 ms worst tick on this machine (`status.md:19-21`). Whether the crown
  becomes one `Body` (shapes/nodes) or several `SolidBody` entities joined
  by physics joints/bonds is precisely the undecided compound question.

### (a) What G4–G11 will need

- **G6 (canonical):** a truck = ~40 part solids. Options today:
  (i) one FEA `Structure` (beams for slender parts per ARCHITECTURE §1.5,
  rigid cells for chunky ones — but a rigid cell part inside an FEA body
  means its solid's cells become a shape on a node, and the node's motion
  is the beam's), (ii) one rigid `Body` with ≤ 8-hull-per-solid shapes
  multiplied by 40 solids (hundreds of shapes on one node — narrow phase
  cost per shape pair), (iii) many rigid bodies jointed together (the
  ragdoll pattern: sleep/wake groups, joint iteration cost, drift).
  Each option has a measured failure mode already in the tree:
  (i) needs the §1.5 representation rule finished (W3-10 did built members;
  vehicles add rotating machinery mounts), (ii) hits the 8-hull cap per
  solid and per-shape material absence, (iii) hits ADR-0024's ragdoll
  costs and the W3-7 crown landing cost.
- **G8:** a rocket is 2,000 parts as one compound; staging is compound
  *splitting* (one body → two bodies, state partitioned: fuel, thermal,
  bonds). No split-compound operation exists in the physics today
  (`come_apart` splits FEA structures, `world/apart.rs` — that is the
  one precedent and it is FEA-shaped).
- **G4/G5 plants:** a refinery is thousands of compounds; pipes/tanks are
  solids joined by bonds *and* by fluid network edges — two different
  graphs over the same parts (see §6).

### (b) Can today's design grow into it?

`Body.shapes: Vec<(NodeId, Shape)>` is genuinely compound-capable: many
shapes, on FEA nodes, saved whole. The blockers are tagging and budget,
not shape:

- One surface/friction per body makes a mixed-material compound (steel
  chassis, rubber tyres, timber load, glass cab) collide with the wrong
  stiffness for most of its parts, and friction tagging from the solid's
  material only works because today one body ≈ one solid. This is the
  single most consequential missing datum for G6: tyres *are* a different
  surface on the same body.
- There is no shape→material-id link in `Shape`; adding
  `surface: SurfaceId`/material per shape entry (and pair friction-sporting
  contact resolution per shape pair) is a contained physics change —
  contacts already resolve pair friction by the two bodies' coefficients
  (`world/pass.rs` geometric mean), so per-shape means resolving by the
  two shapes' tags where present, body tag as fallback.
- Splitting a rigid compound (staging, crown sever, vehicle tear-off) has
  no physics-level operation; the sim-level precedent is FEA `come_apart`
  attribution (first piece keeps items). A rigid-compound split must
  partition mass/inertia tensor, shapes, bonds and network edges — the
  same partition problem as §3's external bonds, one level up.

### (c) Cost now vs later

- Per-shape surface/friction tags: small-to-medium now (one field on the
  shape tuple, contact-law reads, save tag bump). Later, every G6 vehicle
  built before it exists carries workaround physics (separate tyre bodies)
  that must then be migrated — player builds are save data, so physics
  representation changes are save migrations (LAWS 12 allows exactly one
  migration home; the cost is real either way, but migrating *empty*
  vehicle saves in G3 is free).
- Compound split semantics: decide with W3-7 (the tree crown is the first
  compound split in production). The rule chosen there — what the stump
  keeps, what the falling part keeps, who keeps network edges/bonds —
  becomes the template for staging and vehicle tear-off.

## 5. Canonically-coupled physics: contacts between everything

### What exists today (verified)

- One contact-law family in `world/contact/` (Hertz point, face patch in
  series with resolvable stiffness, turning normals, sampled curved-ground
  patches) for the implicit path, and TGS manifolds (≤ 8 points per face,
  `tgs/manifold.rs:69`) for the rigid path. Terrain contacts are sampled
  (a face over curved ground takes 5–40 ground points; 50 crates on terrain
  ≈ 2× the plane cost, future-improvements Contacts). Ground presses as
  concrete (30 GPa) everywhere — "the terrain's contacts are made of
  concrete" (future-improvements; a forest floor is 5–50 MPa).
- Member–member self-contact exists partially (ADR-0034): members joined
  by a broken joint stay skipped near it; bare frames pass through
  themselves. Energy guard, born-body books and `owe_all` residuals are
  recorded in ADR-0005 addenda and future-improvements (Contacts rows:
  found-anew energy, friction anchors as springs since failing-tests).

### (a) What G4–G11 will need

- Terrain that is soil, mud, snow, rock and waterlogged — per-point
  material from geology (the data exists: rock catalogue + edits), at
  G6 convoy speeds (terrain contact is the hot path at 30 m/s over bumps).
- Vehicle–vehicle and vehicle–structure crashes: hull–hull at speed,
  where the implicit path wants 34 crush substeps and the TGS path wants
  ≤ 4×4 turn substeps (`world/turn.rs:13-17`) — the two paths' answers at
  a mixed group boundary must agree to the tolerance the play gates claim.
- G9 ballistics/explosions: tiny fast bodies (tunnelling at 800 m/s =
  13 m per tick), blast pressure as a distributed contact over faces.
- G8 re-entry/landing: continuous contact with another body's terrain
  while frames switch (bubble ↔ rails), plume impingement as pressure.

### (b) Can today's design grow into it?

The contact *laws* are deep and validated; the *composition* is the risk.
Two solvers measure overlap differently (penalty energy books vs
split-impulse position projection with 5e-5 m slop, `tgs/mod.rs:35`), so a
pile that is half rigid, half FEA (a felled tree on a bridge, a truck on a
wooden ramp) has two resting behaviours in one group — and the classifier
in §1 chooses one solver for the whole group. This already produces the
recorded oddities (jointed groups exempt from crush, mixed-pile substep
cap). Terrain-as-concrete is a realism debt with a measured cost
(soil ground stops a rocking trunk in < 2 s where concrete rocks it for
seconds — future-improvements) and a data path exists (geology per point);
the cost is sampling/material lookup in the hottest loop, which is why it
was deferred. Neither issue needs a rewrite; both need a *budgeted*
decision before G6 multiplies mixed groups by vehicles.

### (c) Cost now vs later

Per-shape surface tags (§4) and per-point terrain material are both
"thread one more datum through the contact" changes: cheap while contacts
have two material read sites, expensive after G6 scenes tune tyre/terrain
behaviour around the wrong values. Ballistic tunnelling (substepped query
or swept shapes) should be scoped now as "projectiles are contacts with a
swept manifold" before G9 weapons assume discrete detection.

## 6. Networks: mech / thermal / electric / fluids / chem / logic (P4/P5)

### What exists today (verified)

- Shared kit (`creeer_network`, ~400 lines): islands (split, sleep),
  `Ledger` (compensated-summation books that must close — a bug detector),
  `Exchange` (energy accumulated across rates, never sampled), schedule.
  Sparse solvers in `creeer_math::sparse`: LU (Gilbert–Peierls, threshold
  pivoting, pivot-reuse refactorisation) and Cholesky (minimum-degree,
  parallel subtrees, bit-identical) — ADR-0009. **No PCG, no supernodal**
  (both deferred, ADR-0009/0014; ~1 GFlop/s up-looking Cholesky,
  0.45 ms for a 2,500-junction grid).
- Domains: `creeer_mech` Drivetrain::step (backward Euler, rigid
  constraints as multipliers, housing reaction torques, `response()`
  coupling to circuits — ADR-0012); `creeer_thermal` Network::step (BE +
  Newton, islands in parallel, enthalpy with melting — ADR-0010);
  `creeer_electric` Circuit::step (MNA, BDF2, nonlinear Newton) and Grid
  phasor step (ADR-0011); `creeer_fluids` pipes (global-gradient,
  dry-tank EPANET rule, content tracer, turbine links) with a deterministic
  cost-estimate rate picker settling at 60/20/10 Hz
  (`pipes/schedule.rs: RATES = [1,3,6]`) and worker-beside-the-tick
  stepping for slow networks (ADR-0016 — the one production P4 pattern);
  `creeer_chem` Reactor::step (kinetics/equilibrium, Gibbs, shrinking-core
  — ADR-0013); `creeer_logic` Network::tick with sandboxed Lua 5.4 under an
  instruction budget (ADR-0015).
- In the running game (`creeer_server/src/world/step.rs:8-48`): machines
  tick **before** physics (`tick_machines`), then surroundings push,
  people/carry/mech prepare, `world.step()`, mech/carry/people finish,
  then blows, fastenings, failures, `come_apart`, trees, ageing. The G3
  `MechWorld` (`sim/mech_world/`, `MechKind` enum: Axle/Gear/Pulley/Crank/
  Blades/Winch/Cam/Saw…, saved as `MECH` v16) is the only production
  network assembly in the player loop today. Thermal/electric/fluids/
  chem/logic exist as validated domain crates + the `powerhouse` bench
  machine, not yet as player-built assemblies in the server world.
- Measured costs (ADR-0009/0016/0021): 10k-node DC circuit refactor+solve
  0.20 ms, 22k-node "machines' parts" Cholesky 0.68 ms (budgets met);
  10,100-node wiring *mesh* LU 14.4 ms, 10,000-node conduction *sheet*
  5.2 ms (informational — direct-solver fill `n·log n`, work `n^1.5`).
  Real networks are tree-like; meshes are the P5 problem.

### (a) What G4–G11 will need

- **G4 (P4 for grids/heat):** a 20,000-node grid being built and edited
  *while running* (*powerplant*/*grid edit* scenes): no tick > 5 ms on
  connect/cut. Unbalanced three-phase, mixed AC/DC via rectifiers/inverters
  (average models — future-improvements), two-phase steam lines, boiler
  pressure. First multiplayer playtest on a rented Linux VM (P7: reference
  tick in a VM today projects 28.8 ms against 9.2 native — thread wake-up
  cost in containers, future-improvements).
- **G5 (P5):** a meshed refinery network of 2,500 junctions *at 60 Hz*
  (today 20/10 Hz by the rate picker), compressors in gas networks,
  water hammer/cavitation, heat exchange of pipes with surroundings,
  100 reactors (*chemical plant* scene). Supernodal Cholesky + PCG for
  large meshed islands are the named methods (future-roadmap P5).
- **G6:** engines/gearboxes/differentials as drivetrain content; a
  drivetrain feeling body linear acceleration (today only spin enters —
  future-improvements); electric drive coupling through `response()`.
- **G7:** 500 Lua controllers + 1,000 sensors at their budgets
  (*automated factory*); messages between controllers beyond wires.
- **G8:** cryogenic tanks boiling off (thermal × fluids × chem coupling),
  pump-fed engine cycles (fluids pressure → mech torque → throttle).
- **G10:** chips feeding controllers — logic becomes hardware (transistors
  named in plan.md; the optional RISC-V decided at G10).

### (b) Can today's design grow into it?

Yes — this is the best-generalised part of the foundation (one kit, islands,
ledgers, exchange; every domain validated against analytic results in F6).
The gaps are scheduling and assembly, not solvers:

- **P4 is implemented for exactly one domain.** Pipes step beside ticks
  from a snapshot, taken in at a fixed tick — deterministically bit-equal
  to stepping inline (ADR-0016). Mech/thermal/electric edits (a player
  bolting a gear, cutting a wire mid-run) still pay ordering+analysis on
  the tick thread when topology changes (the 20.7 ms first-step problem).
  Generalising "build beside the tick, swap in at a fixed tick" into the
  kit (`creeer_network`) is the P4 work; doing it per-domain in G3/G4/G5
  triples it.
- **Rate-picking exists only for pipes.** Thermal at 20 Hz, chem at 10 Hz
  are plan-level splits (plan.md §1.5), spreads by `Schedule`; a meshed
  thermal island at G4 scale needs the same deterministic cost-estimate →
  rate logic, or it silently eats the tick. The pipes' estimator is
  pattern-based (factor size from the solver pattern, never wall-clock) —
  that determinism property is the part to generalise.
- **Coupling is pairwise and order-dependent.** ADR-0016's prepare/finish
  split means two couplings on one drivetrain see each other's torques
  half a tick apart. Correct and booked, but G6/G8 chains will stack
  several such lags; the *ordering rule* should be stated once.
- **No PCG/supernodal** caps meshed networks at 10–20 Hz. P5's target
  (2,500 junctions at 60 Hz within its tick share) needs one of them; both
  were measured-and-rejected *for structures* (bandwidth) but networks are
  latency-bound along elimination chains (ADR-0009), a different regime —
  supernodal dense panels may pay there. This is a G5 decision with a G4
  shadow: G4's powerplant scene is already 20,000 nodes.

### (c) Cost now vs later

Generalising P4 + rate-picking into `creeer_network` during G3 (while
`MechWorld` topology edits are the only live case) is medium work in one
crate. Later it is the same work in four crates plus re-validation.

## 7. Abstract mode and simulation LOD (active / abstract / on rails)

### What exists today (verified)

- Bodies: `lod::ACTIVE = 2,500 m`, `PARK = 3,000 m`, pass every 10 ticks,
  wake at most 200 bodies/tick nearest-first (`crates/creeer_sim/src/lod.rs:22-30`).
  Only *asleep islands* park (union-find over bounding balls, 5 cm margin);
  awake far bodies keep simulating until they rest. Parked = bit-identical
  save/load (ADR-0019, save `PARK` v6). Measured: LOD pass 0.010 ms p50 with
  100k parked; waking a 1,000-crate yard spread over ticks adds 0.43 ms.
- Machines: abstract mode (ADR-0020) — stocks + measured-rate processes,
  exact segment integration (matrix exponential), probes run the real
  machine, predictor-corrector across probes, within 1 % of full sim on
  the powerhouse (measured: every stock ≤ 0.8 % over 4.5 h; probing costs
  15–27 % of full while slow thermal states move, against a 2 % plan
  target — recorded, not met). `MACH` save v7. **Production limit:**
  "machines sharing stocks" is handled by the rate solver but "the world's
  machines do not share any yet" (ADR-0020 Limits) — i.e. abstract mode is
  proven on one machine type (powerhouse), not on a factory of G3+
  assemblies sharing tanks/bins.
- Rails: universe vessels beyond 3 km propagate on restricted n-body
  rails (ADR-0007); majors always integrate. Bubble frames switch at
  `RANGE_IN/OUT` = the same radii (`sim/universe/mod.rs:44-46`).

### (a) What G4–G11 will need

- **G3.8/G4–G5:** whole factories abstract while away (the *away* scene:
  every stock within 1 % after return). A refinery (G5) is hundreds of
  machines sharing stocks — the unbuilt case. Boilers at pressure going
  abstract is a safety question: an abstract boiler must still be able to
  burst (its stock is pressure; the burst is an event the rate solver must
  emit, waking the island).
- **G6:** 20 trucks per server, most parked/driven-off-player; convoy
  scenes cross the 2.5 km boundary continuously (wake cost per crossing,
  hysteresis already 500 m).
- **G9:** explosions/landslides far from players must wake what stands
  there *before* applying (ADR-0019's recorded limit: a parked island
  under a terrain edit is currently impossible only because edits need a
  player within 500 m; G9's long-range edits break that premise).
- **G8:** stations/rockets on rails while players are elsewhere; a vessel
  arriving back must re-enter the bubble bit-consistently (rails
  propagator vs bubble integrator agree only via the ephemeris/focus
  machinery — ADR-0007).

### (b) Can today's design grow into it?

The three-tier model (active/parked/abstract + rails) is the right shape
and it is deterministic by construction (fixed pass ticks, fixed order).
Growth needs:

- A **Machine registration** general enough for G3 assemblies: today's
  `Machine` trait (`sim::abstraction`) is implemented by the powerhouse;
  G3's `MechWorld` machines (sawmill, crusher…) and G4's boilers/grids
  need stocks/processes/fast-state save per assembly kind. The framework
  (probes, predictor-corrector, shared-stock rate networks) is proven;
  the per-machine adapters are the work, and they are cheapest designed
  once, generically, while there is exactly one production machine kind.
- A **wake-before-disturb** rule: any far-field actor (explosion, terrain
  edit, weather) must wake parked islands in its radius first, in fixed
  tick order. Today the guarantee is incidental (edit range < active
  radius). Stating it as a rule now costs a radius check in the two
  call sites that will need it (dig/edit, G9 blast).
- Far *awake* bodies that never rest (a perpetual machine, a spinning
  top far away) stay simulated forever — the recorded limit. G7's
  automated factories running unattended are exactly this. The abstract
  path is the intended answer; it needs the registration above.

### (c) Cost now vs later

Generic Machine registration during G3.2/G3.3: medium. Retrofitting it
onto G4 boilers + G5 refinery + G6 vehicles' engines separately: three
times the adapter work plus three save-format extensions. Wake-before-
disturb: trivial now, a correctness bug (silent edit under parked bodies)
later.

## 8. Planet, terrain, orbit, sea/sky

### What exists today (verified)

- Terrain (`creeer_terrain`): cube-sphere tiles (quadtree per face) +
  planet-centred voxel octree (32³ chunks, 1 m cells at full detail),
  Surface Nets meshing clipped at chunk boxes with geomorph blending,
  SDF density from heights + edit brushes, geology (crust layers, deposit
  models), sea level as equipotential. Edits are an ordered brush log
  saved bit-exactly (`EDIT` section; deltas on the wire, ADR-0008).
  Streamer workers generate/mesh off-thread (a rare 4–7 ms frame in 1,200
  in the stress flyover is recorded, ADR-0021/future-improvements).
- Orbit (`creeer_orbit`): full n-body majors with pushes (machines can
  push moons — ADR-0007), IAS15 (`radau/`) for rails, ephemeris store,
  Lagrange/Hill/Roche analysis, procedural generation checked for
  stability over centuries. Recorded limits: spins never change, no J2,
  minor bodies don't pull each other, major collisions detected not
  resolved, rails at constant angular velocity (future-improvements).
- Fluids/sea/sky in the planet view: atmosphere profile, panel aero,
  buoyancy, flood model (heights only — water inside hulls does not move,
  no waves, no water over the deck, isotropic added mass,
  future-improvements Fluids). Only the nearest body streams terrain;
  other bodies are spheres casting no shadows.

### (a) What G4–G11 will need

- **G6 boats/planes:** waves (sea state, roll radiation damping), sloshing
  in tanks/hulls, water over the deck, added-mass tensor, hull drag;
  aero interference (downwash, pitching moments), transonic gap — all
  named lifts in ADR-0014/future-improvements.
- **G8:** other bodies' terrain streamed (land on a moon while Earth is
  in the sky), eclipses, sea in the solar-system view, J2 for
  sun-synchronous orbits, maneuver nodes, spinning bodies torqued by
  pushes (a mass-driver asteroid must change spin — currently impossible),
  major-body collision resolution (at warp-stop, today).
- **G9:** weather (wind field with gusts — today uniform steady wind),
  quakes (ground motion into structures), terrain edits far from players,
  radiation/weather hazards driving survival.
- **G4/G5:** atmosphere composition is already data (air separation in G5
  needs cryogenic liquids — a chem data gap, NASA polynomials missing for
  O₂/N₂/CH₄, future-improvements Chemistry).

### (b) Can today's design grow into it?

Terrain/orbit are the other two finished foundations (F3/F4 gate-passed,
golden hashes cross-platform). The growth risks are representation seams:

- **One streamed body.** The universe bubble carries one body's terrain
  (`Bubble::on_surface`); G8 needs at least two (surface + sky body with
  real terrain, not a sphere). The octree/streamer is per-planet and
  deterministic; the seam is in `sim::universe::terrains` (plural module
  exists) and in save/protocol (edits are one log for one planet — a
  second body's edits need their own log identity). Deciding the
  multi-body edit-log identity now is cheap; retrofitting it onto a
  single-log save + wire format after G6 boats exist is not.
- **Sea is a heightfield of one body.** Sloshing/waves need a free-surface
  state per hull/tank (§5's flood model is the placeholder). The network
  fluids solver already has tank levels; hull sloshing is a coupling
  (fluids ⇄ rigid body via `Surroundings::water_of`) that G6 will stress.
- **Push-without-torque.** ADR-0007's "pushes change orbits" excludes
  spin; G8.5 names it. The majors integrator carries spin state
  (`Spin` in `orbit::body`) unused by pushes — the data path is half-built;
  the decision is whether angular momentum books through the bubble
  (a machine on a moon torquing the moon) or only through rails. The
  bubble already mediates ground reaction (§4 of ADR-0007); extending the
  book to torque is the same seam.

### (c) Cost now vs later

Multi-body edit identity and push-torque are design-now, build-in-G8
items (an ADR addendum now vs a save+protocol migration under G8).
Waves/sloshing/J2 stay G6/G8 work.

## 9. Save format and protocol

### What exists today (verified)

- Save (`crates/creeer_sim/src/save.rs:79`): `VERSION = 24`, magic
  `CREEERSV`, tagged sections skipped if unknown, missing optional section
  = empty, newer refused. Sections (lines 212-226): META, EDIT, WRLD,
  SURR, PARK, ENTS, MACH, PEOP, AGES, ITEM, TREE, PITS, BILT, MECH, SOLI.
  Versions 1–24 each added a section or a trailing field (v24: built part
  solids trail structures in `SOLI`, ADR-0046 W3-10 addendum). Atomic
  write (beside-then-rename, ADR-0008). Fixtures exist per version
  (`save/fixtures/`, v5–v24 present; ARCHITECTURE §4 notes v12–15 lacked
  fixtures — "do not repeat that").
- What a save must carry to resume *bit-identically* is unusually deep:
  solver histories, factorisation provenance (matrix built from which
  shape/members — ADR-0008), friction anchors, TGS warm cache (v15),
  joint batches (v19), parked islands, abstract machines. Derived data
  (cells of a recipe, internal bonds, hulls) is never saved (ADR-0057).
- Protocol (`crates/creeer_net/src/lib.rs:31`): `PROTOCOL_VERSION = 46`.
  renet UDP, reliable + unreliable channels; server 60 Hz, snapshots every
  2nd tick (`channel.rs:20-24`); hand binary codec with per-length checks;
  quantisation (position 1/1024 m, orientation 3×16-bit smallest
  components, velocity 1/256 — idempotent, ADR-0008); snapshot delta
  against each client's acknowledged baseline (32 kept per side); pacer
  32,000 B/s on the wire incl. 64 B/packet overhead, snapshot floor 192 B,
  cap 1,100 B; interest = 600 m view (32 m grid cells, occupied-cell
  fast path, ADR-0008 G1 amendment) with snapshot-round held messages
  (protocol 30/31). Client prediction: avatar + held load + nearby bodies
  (ADR-0025/0055), adaptive interpolation buffer (ADR-0050). Structures
  replicate frame + ≥1 cm plastic deltas; elastic jiggle is local.
  Data-pack hash in hello; mismatch refused (ADR-0018).
- Gaps by record: connections unsecured (connect tokens are G9.5);
  prediction world excludes structures/bodies resting on them
  (future-improvements Characters); a solid's material is a **string id**
  (`SolidBody.material: String`) — pack renames are save breaks with no
  alias table; whole-world single-file save (no regional/chunked
  incremental save — plan.md's "region files" remain aspirational);
  `MECH`/`SOLI` etc. are optional sections, so a v24 reader silently loads
  a v23 save with machines... no: missing section = empty, and worlds
  saved before MECH existed load with their machines gone if the section
  is absent — documented behaviour, worth stating for G4's electrical/
  thermal sections.

### (a) What G4–G11 will need

- **G4:** electrical/thermal network state in saves (per-domain sections
  or one NETWORKS section?), grid state replication within 256 kbit/s
  while a plant runs (potline scene), first dedicated-server playtest on
  a rented VM (P7) — join/spectate/save-load over a real network.
- **G5:** bulk-material state at refinery scale (stocks in tanks/pipes —
  content tracer state), save size growth: a refinery's pipe contents +
  reactor species are per-node state; single-file save/load time becomes
  a play-scene gate (load hitch = frozen player).
- **G6:** vehicle replication: driver predicts own vehicle, others
  interpolate; crash plastic deltas within budget (future-roadmap G6.6).
  A truck is ~40 solids + FEA + joints: its spawn packet and its damage
  deltas must fit the pacer next to 19 other trucks.
- **G7:** Lua scripts/coroutines persisted (decided at G7: restart-from-
  source vs save closures — logic crate already has `persist.rs`/`save.rs`
  stubs); 500 controllers' state.
- **G8:** ephemeris + rails state, multi-body terrain edits (§8),
  time-warp replication (server-wide, governed — ADR-0007).
- **G9:** signed packs + connect tokens for public servers (security
  model arrives here, but the *handshake/versioning* seams it needs —
  protocol-id capability bits — are cheaper stated now).
- **G10/G11:** design files (CAD) as validated data shared between
  players; modding API (Lua for mods); packaging all three OSes.

### (b) Can today's design grow into it?

The sectioned, versioned, atomic single-file save with migration-in-one-
place (`save/solids.rs` precedent) and the paced, quantised, delta
snapshot protocol are both proven at 100k parked bodies and 8-player
scenes. The growth risks:

- **Version churn.** 24 save + 46 protocol versions by G3 (~one per
  feature). Cheap per bump (optional sections), but migration debt grows
  and a section-per-domain sprawl tempts. Rule now: one section per
  persisted assembly kind, trailing-field evolution, fixture per version.
- **String material ids** in saves and on the wire: a mod renaming
  `oak_green` or a pack split orphans every saved solid of that material
  (loader would need the law to refuse strikes — it does refuse, safely,
  ADR-0056 lawless-solid test — but the world loses cuttability).
  Interned numeric ids with a pack-provided alias/migration table is a
  save-format decision that is free before G4 multiplies materials and
  migrations after.
- **Single-file whole-world save/load** will hitch at G5/G8 scales
  (a world with a refinery + two bodies' edits). Regional/incremental
  save is a large build; the *trigger criterion* (save size or load
  p99 threshold in a play scene) should be written now so G5 doesn't
  discover it as a frozen frame.
- **Prediction ownership** is avatar-shaped today. G6's driver-predicts-
  vehicle needs the input/reconcile shape generalised (whoever is
  "seated" sends vehicle inputs; server applies in its jitter buffer;
  client replays). The carry work (ADR-0055: client steps server's own
  `sim::carry` law) is the template — shared stepping code in `sim`,
  never client-only physics. Stating that template as the rule for
  vehicles/machines now prevents a second prediction stack.

### (c) Cost now vs later

Interned ids + section rule + regional-save trigger: small ADR + codec
touch now. Later: save migration for live player worlds (exactly what
LAWS 12 quarantines to one place — the cost lands all at once, in a
milestone that didn't budget it). Prediction generalisation: decide the
interface in G3 (seated-driver input shape), build in G6.

## 10. Determinism and multiplayer authority

### What exists today (verified)

- Determinism machinery: `f64` sim, `creeer_math::det` (libm) trig, no FMA
  reliance, scalar-ordered sparse solvers (bit-identical any thread count),
  fixed stamp orders, id-sorted bond traversal, ≤ 4 relaxation passes
  (ADR-0059), TGS warm cache sorted for save bytes, golden hashes in
  `tests/scenarios/` (stress/play) checked cross-OS in CI.
- Authority: server decides; commands range-checked (500 m from avatar,
  finite points, brush ≤ 10 m, ≤ 5 cmd/s — ADR-0008); clients never plan
  cuts (server-only `apply_contact` planning, ADR-0053/W3-4); prediction
  is optimistic + reconciled with sliding corrections (≤ 3 cm measured
  over a 100–130 ms, 5 % loss link, ADR-0008).
- Network tick vs world tick are separate counters (a loaded save doesn't
  overflow delta baselines, ADR-0008).

### (a) What G4–G11 will need

- **G4:** grid edits by any player within authority range — topology
  changes are commands; their deterministic application order (same tick,
  same result) must be defined (the P4 swap-in tick *is* the order).
- **G6:** seated driver = authority holder for a vehicle; passengers,
  remote control (G7 actuators), and *who predicts* when the driver is
  200 ms away.
- **G7:** Lua instruction budgets deterministic per machine (mlua sandbox
  instruction counting is deterministic; wall-clock timeouts would not
  be — the budget must stay instruction-based, ADR-0015).
- **G9:** PvP = adversarial clients. Command validation today assumes
  friendly clients (range/rate checks exist; *semantic* validation —
  can this player fasten to that tree, does their inventory hold the
  nail — is server-side by construction in the joining queue, good).
  Eye-occlusion/aim honesty is recorded as a remaining gap
  (future-improvements: server judges tree strikes by reach at the aimed
  point only).
- **All:** replay tests (same input → same hash) must survive every new
  solver path; `HashMap` iteration is the classic leak (interest grid,
  warm cache) — today contained by sorted/occupied-cell iteration and
  key-lookups, but each new subsystem must be audited for it.

### (b) Can today's design grow into it?

Yes, with governance: determinism here is a *discipline* (fixed counts,
sorted traversal, pattern-based rate picks, instruction budgets) more
than a mechanism, and the discipline is currently enforced by tests +
review, not by a lint. Two seams to watch:

- Iteration counts that scale with group size (TGS, §1) are deterministic
  but make replay hashes depend on group membership — a grouping change
  (broadphase order) changes bits. That's acceptable (goldens regenerate
  with a reason, LAWS 12) but G6's vehicle groups will churn goldens often;
  the play gates should assert *invariants* (energy/mass books, work
  counts) more than hashes, as plan.md Phase B already steers
  ("gate on physical invariants … rather than brittle chaotic micro-hashes").
- Thread-count independence is proven for the sparse solvers and FEA;
  group stepping shares one `rayon` pool (per-island pools measured faster,
  ADR-0016, not pursued). P7 forces a grain decision: startup-measured,
  recorded in the save/replay header as a per-process constant — a
  mid-run change would break cross-machine replay.

### (c) Cost now vs later

Stating the determinism contract for P4 swaps, P7 grain choice and Lua
budgets (one ADR addendum) is cheap. Discovering a nondeterminism source
in G7 (a controller whose result depends on scheduling) invalidates
replays retroactively — the expensive direction.

## 11. Server tick budget (5 ms) and scaling P6/P7 — the ledger problem

### What exists today (verified)

- One pool, everything on the tick: `ServerWorld::step` (§6) runs machines,
  surroundings, people, carry, mech, physics groups (parallel over groups,
  `world/mod.rs:242-272`), then post-step bookkeeping — **serially ordered**
  in one function. Profile scopes exist per phase (`creeer_core::profile`,
  in-process + server-reported to clients, ADR-0021) and play scenes gate
  *server work counts* (Newton iterations) in CI plus *times* in
  `cargo xtask perf` (ADR-0021 amendment).
- The 5 ms play gate vs 16 ms collapse allowance (§0) — two numbers in
  current docs, reconciled nowhere in one place.
- Reference tick budget allocation exists only as a bench (ADR-0016 table:
  domains 1.75–1.88 ms projected of a ~5 ms share; beams the rest).

### (a) What G4–G11 will need

Per-milestone worst-tick ledgers: G4 powerplant (3 boilers, 2 engines,
20k-node grid, lighting a base) + grid-edit spikes; G5 refinery 2,500
junctions at 60 Hz; G6 crash/convoy/harbour/airfield; G7 500 controllers;
G8 2,000-part launch; G9 raid (explosions) + storm + herd. Each scene's
worst tick must be *attributable* (which phase, which group, how much
work) or the 5 ms gate is unenforceable — ADR-0021's profiler is the
attribution tool and play benches already print client/server phases.

### (b) Can today's design grow into it?

Measurement stack is strong (profile scopes, work-count gates, perf
baselines). Missing: a **budget ledger as data** — per-phase worst-tick
allowances scenes assert against — so domain cost is negotiated before,
not in ADRs after (P2/P3 "targets not met"). Also missing: P7 startup
grain and the P3 build-or-relax decision, each without a stated fallback.

### (c) Cost now vs later

A budget-ledger table + per-scene phase assertions: small, in `creeer_tools`
play gates. P3 subcycling: large whenever done; the *decision* (build it
for G6, or relax the crash gate to the measured 17 ms with a written
reason) should be taken before G6 vehicle design assumes either answer.
P7 grain: small now (measure wake-up at startup in the harness), a
portability bug farm later.

## 12. Content / data packs and the made-up-material test

### What exists today (verified)

- Packs merge by name, validated by `creeer_tools validate` (0 errors,
  46 friction pairs at ADR-0056), content hash exchanged at hello
  (ADR-0018). `MatterLaw` fields are unit-parsed SI strings with range/
  ordering/process-zone checks in the validator (`law.rs:204-262`).
  Made-up-material test is live (LAWS 2 check, ADR-0051/0056: invented
  hardness/fracture energies drive `apply_contact` with no code change).
- Data today: materials (engineering.ron + law blocks), flora, geology,
  friction, tools, fasteners, ground/art, planets, chemistry species.
  Remaining code constants are inventoried (future-improvements):
  friction literals (boots 0.9, ragdoll 0.8, legacy chop 0.3…), `SLIVER_VOL`,
  calibration.rs process fits, saw `14·R`, `Bulk` hand-built literals
  (288.15 K…) awaiting the one `Bulk::of` constructor (ARCHITECTURE §1.4).

### (a) What G4–G11 will need

- Thousands of new material/process rows (G4 aluminium chain, G5 polymers,
  G10 superalloys/semiconductors) — data authoring throughput becomes the
  bottleneck; the validator + integrity tests (element/charge balance,
  ΔG signs, no mass-from-nothing cycles, plan.md §6) must scale to them.
- Mods: pack override semantics (later pack wins per row), versioned
  pack API vs save compatibility (§9), signed packs (G9).
- Per-piece scatter/quality data (strength CoV per material — bond scatter
  is a code constant CoV 25 % today, ADR-0059; footprint for G10
  tolerances: a machined part's *actual* dimensions vs nominal belong in
  the piece record, cf. `Item::Piece` forms).

### (b) Can today's design grow into it?

Yes — most LAWS-2-compliant area after W3-1, with a real validator gate.
Risks: volume, identity (§9), remaining labelled constants (saw stall
G5, sliver G10). Template per subsystem: pack data with sources +
validator check + made-up-material test (ADR-0056).

### (c) Cost now vs later

Small: finish the inventoried literals (`Bulk::of`, sliver per material,
saw torque from specific energy) as their owning W3/G3 rows land — each is
already scoped in future-improvements. Later each becomes a gameplay
inaccuracy players can measure.

## 13. Client rendering and prediction (what the player sees)

### What exists today (verified)

- wgpu renderer (Vulkan/DX12/Metal via naga), camera-relative f32 with
  reversed-Z (ADR-0003); instancing, cascaded shadows, SSAO, foliage atlas
  (ADR-0046 phase 1: forest GPU p50 35.2 → <10 ms). Terrain draws are the
  known cost: 8,117 draws/frame at the bridge site (1.3 ms of wgpu
  translation) and shadow passes 2.3 ms of a 4.7 ms GPU frame
  (future-improvements Rendering). Tree LOD0 ≈ 40k triangles near camera
  against an 8,000 budget (art-style §7); impostors beyond ~50 m deferred.
  Solid cells draw flat-faced with surface tags (ADR-0057) — bark/cut/split/
  flaked buckets keep stored cells round-looking (LAWS 4's presentation half).
- Client frame = session (snapshots in, prediction replay, aim, scene
  build) + render; measured and gated via `--play-bench fell|knap`
  (ADR-0021 amendment: worst own-work 1.6–3.3 ms knapping after fixes).
  Prediction exclusions recorded in §9.

### (a) What G4–G11 will need

- **G6 vehicles:** thousands of parts instanced with per-part material
  tokens (§4's protocol gap is already recorded: "Built structures drawn
  as their parts" — the protocol should tell each member's token/profile/
  fastener; until then members draw as round timber, future-improvements).
  A convoy scene is draw-call + shadow-pass load multiplied by vehicle
  count; indirect draws (one call per pass for the chunk arena) are the
  named fix for terrain and generalise.
- **G8:** orbit map view exists (ADR-0007); rocket plume, re-entry glow
  (real temperature colour exists, art-style `hot` token), other bodies'
  terrain/sea in one sky (§8).
- **G9/G11:** weather visuals must come from the simulation's wind field
  (no decorative fog — art-style §5 forbids it), fauna animation on the
  ragdoll skeleton, temporal upscaling/MSAA settings (P8, G11).

### (b) Can today's design grow into it?

The renderer is decoupled (sim threads, interpolation, ADR-0050 adaptive
buffer) and style-checked in CI (palette/contrast goldens). The structural
risks are draw-call scaling (per-chunk/per-part paths) and protocol
bandwidth for part-accurate drawing (§9) — both named, both medium.
LAWS 4 is the governing constraint: LOD must be "the same law at coarser
resolution, invisible transitions" — geomorphing does this for terrain;
parts/vehicles need the same commitment (screen-error LOD, art-style §7)
rather than distance pops, before G6 multiplies part counts.

### (c) Cost now vs later

Indirect-draw arena + part-token protocol fields: medium, best done with
G3 machines (their part counts are the first real load). Later, G6
retroactively requires both under scene-gate pressure.

## 14. Prior work: how long-lived engines grew (and what they would do differently)

| Engine/game | What it did | Lesson for Creëer (already reflected above, stated plainly) |
|---|---|---|
| Space Engineers (VRAGE) | A ship is one physics *grid*; subgrids attach via rotors/hinges; everything is blocks on a grid, power/oxygen per grid [1]. Long-lived worlds hit simulation cost cliffs as grid/part counts grow; splits are grid ops. | Compound identity (§4) is the hard problem, not the solver. SE's grid/subgrid split is our Body/solid split question — decide the split operation once (stump/falling part, staging) before vehicles exist. |
| KSP (Unity/PhysX) | Parts in a tree under one root part; joints break unrealistically ("Kraken"); vessel physics only near focus; part-count performance wall is famous. | Jointed-compound drift and focus-bubble switching are the known failure modes; Creëer's FEA-first chassis + explicit LOD (§7) is the deliberate refusal of both. Keep focus-switching bit-consistent (rails↔bubble). |
| Factorio | Entity system grew heavy; specialised systems replaced it piecemeal (belts 0.12, particles 0.18: 224 B → 64 B, separate particle chunks, max entity update 7 → 2.4 ms) [2]. Fluid system was rewritten wholesale for 1.1. | Domain SoA solvers beside the entity bookkeeping (plan.md §1.4) is the right instinct — validate it by finishing P4 generally (§6) rather than per-domain. Its fluid rewrite is the cautionary tale for P5: meshed networks deserve the solver decision *before* G5 content assumes 60 Hz. |
| Teardown | Voxel bricks, 6-connected component splitting; cutting separates unsupported islands under gravity [3]. | Taken in adapted form (ADR-0046: connected components over convex-cell faces) — the adaptation (exact cells, no voxel Nyquist limit) is the point; §3's resolution floor must be stated for G10. |
| Minecraft | Chunk tickets with load levels 31/32/33 (entity-ticking / block-ticking / border), propagated ±1 per chunk, timeouts per type [4]. | LOD by *ticket purpose*, not just radius: our ACTIVE/PARK radii + abstract machines are level-31/32 equivalents; G9's far explosions need level-propagation thinking (§7 wake-before-disturb) rather than a binary in/out. |
| BeamNG.drive | Soft-body beams (~2 kHz explicit), each beam with separate deform and break thresholds [5, via ADR-0035]. | Two-threshold semantics taken (bond `t_peak`/`g_c`, ADR-0059); the 2 kHz rate is the opposite trade — Creëer's 60 Hz implicit step is why cohesive softening (§3) is deferred, and the deferral should stay a stated limit, not a silent absence. |
| PhysX / MuJoCo (engines) | Multiple shapes per body ("compound bodies"); D6 joints with linear/angular limits per axis; rolling resistance terms. | Per-shape material (§4) and richer joint kinds (§1, swing–twist ellipse for ragdoll limits — already in future-improvements) are standard engine furniture Creëer will need; adding them as data-shaped variants now is cheaper than grafting later. |
| RedMax 2019; Prakash–Hjelmstad 2004; CHOLMOD (papers) | Reduced coordinates for jointed chains, hybrid with maximal constraints for loops; FETI multi-time-step coupling with energy-exact interface; supernodal Cholesky. | All three are already in Creëer's record adapted or queued (ADR-0022/0024 jointed groups, P3 subcycling, P5 supernodal). The meta-lesson (LAWS 12): the survey-first discipline works — keep applying it per package (P4/P5/P6/P7 each get their Prior-work section before design). |

Sources: [1] https://www.spaceengineersgame.com/features/ ·
[2] https://factorio.com/blog/post/fff-322 (particle/entity specialisation;
fluid-rewrite history per Factorio 1.1 release notes tradition — verify
before citing a specific FFF number in an ADR) ·
[3] https://teardowngame.com/ · [4] https://minecraft.wiki/w/Chunk ·
[5] https://www.beamng.com/ (soft-body physics pages; rate via ADR-0035).

## 15. Conflicts with LAWS.md found in this audit

| Law | Tension on this base | Evidence | Disposition needed |
|---|---|---|---|
| 1/7 (one matter, no activity silos) | Standing-tree strike path and crowned-part path still exist as separate code (deleted only by W3-7…W3-9) | `world/contact_standing.rs`, `try_limb_or_buck_crowned` (`felling.rs:166`); LAWS known breaches | Already scheduled (W3 spine); do not add G4+ silos behind them |
| 2 (materials are complete data) | Rock moduli `None`; process fits in `calibration.rs`; `SLIVER_VOL` constant; saw `14·R`; `Bulk` literals; per-body STEEL surface default | `law.rs:22-24`, ADR-0056 Limits, future-improvements rows | Each inventoried with an owning row — finish as scoped; add Poisson + temperature functions before G4 thermal loads need them |
| 4 (seen = simulated) | ≤8-hull merged export fills notches; drawn member follows sliced extent not groove; structure members draw as round timber (protocol lacks token/profile) | `solid/hulls.rs`, future-improvements W3-10 Limits + Rendering | Measure bloat per commit (§3/§4 decision); protocol part-token fields (§13) |
| 8 (no hidden knowledge) | Compliant on client (ADR-0053); server "% through" strings deleted with paths | ADR-0053, LAWS breaches table | Keep: clients never plan cuts (§9) |
| 9/11 (core reliable, worst-tick budgets) | Measured worst ticks above the 5 ms gate in lumberjack/log_bridge/tower/crash scenes; two gate numbers (5 ms / 16 ms) coexist | §0 table, ADR-0035, g2p-validation | One ledger (§11 decision); record non-met gates, never loosen silently |
| 10 (same result everywhere, prediction) | Structures/resting bodies excluded from prediction world; tree-part mass not replicated (flat turn fallback) | future-improvements Characters row | §9 prediction-ownership decision; small protocol additions |
| 12 (one path, delete in same branch) | Two stepping paths (TGS/implicit) with classifier workarounds; per-domain P4 missing (pipes only) | `stepping.rs:74-110`, §6 | Justified split today; generalise P4 in the kit; classifier becomes stated rule (§1) |

No conflict requires changing a law. All are "finish the recorded work
before G4 builds on the seam" conflicts.

## 16. The 10 core decisions to get right NOW (ranked)

Ranked by (blast radius if wrong) × (cheapness now). "Touches" names the
current/upcoming W3 step or G3 branch each decision lands in.

1. **Compound-body identity and split semantics.**
   Decide: one entity = one physics `Body` containing several solids'
   shapes/nodes, split = partition shapes/mass/bonds/network-edges by
   component (the `come_apart` precedent generalised). This is the
   template for the felled crown (W3-7), G6 vehicles, G8 staging.
   *Touches: W3-7 `crowned-solid` (its 29 ms crown landing is the first
   data point), ARCHITECTURE §1.4/§1.5, ADR-0059 partition follow-up.
   Cost now: a stated rule + partition fn. Cost later: three incompatible
   compound models (tree, truck, rocket) to migrate.*
2. **Bond identity that survives clipping, plus external-bond partition.**
   Geometric shared-face matching across a clip; persistent
   damage/slip/scatter per bond id; partition `SolidSpec.external` by
   endpoint component at split. Without identity there is no fatigue/
   corrosion/pressure-cycle history — G4 boilers and G10 materials need it.
   *Touches: W3-2 follow-up (ADR-0059 Limits), must precede W3-7/9/14
   minting the first production external bonds.*
3. **Per-shape surface/material tagging (contact + friction).**
   `Shape` entries carry material/surface; contacts resolve pair values
   per shape pair; body tag becomes fallback. Poisson/moduli data per
   material joins `MatterLaw` so stiffness stops defaulting to STEEL.
   *Touches: `world/shape.rs`/`body.rs` tagging (ADR-0056 follow-up),
   rock-E data row (future-improvements), before G6 mixed-material
   vehicles. Also closes most of LAWS-2's remaining literals.*
4. **Joint kinds: add Prismatic and Fixed (weld/dock) beside Ball/Hinge.**
   Both solvers (implicit rows + TGS), save tags, drive/limits. Steering,
   suspension, pistons (G7), gimbals/docking (G8) stop needing workarounds.
   *Touches: ADR-0022 amendment, `world/joint.rs`+`tgs/joints.rs`+
   `joint/save.rs`; lands anywhere in G3 cheaply, is a migration in G6.*
5. **Group-classifier rule + struck-region decision (P3).**
   Replace `stepping.rs`'s three guards with a stated classification
   (deformable/jointed/struck) and a work ledger; decide P3 subcycling
   (build for G6) vs relaxing the crash gate to measured ~17 ms with a
   written reason. One worst-tick number (5 ms or 16 ms) survives.
   *Touches: G2P follow-up in `world/stepping.rs`, ADR-0035, P6 scoping.
   G6/G9 design assumes one answer or the other; undecided = both costs.*
6. **Hull-budget policy vs LAWS 4.**
   Measure and report collision bloat (% volume filled) at `physics_hulls`
   export; per-material caps replace the flat 8 where a part's features
   demand it, or narrow phase learns compound cells for cut solids.
   *Touches: `solid/hulls.rs` + `solid/mod.rs` constants, W3-7 (crown
   hulls), G6 body panels. Policy now, mechanism in G6 if costed.*
7. **P4 generalised into the network kit: build-beside-tick for every
   domain + pattern-based rate picking.**
   Snapshot-build-swap-in-at-fixed-tick becomes `creeer_network` furniture
   (pipes already prove determinism); thermal/electric/mech inherit it;
   rate estimates move from pipes-only to the kit so meshed islands pick
   60/20/10 Hz deterministically. *Touches: G3 mech topology edits first,
   G4 grids/heat (P4), G5 meshed pipes (P5 solver choice rides along:
   supernodal vs PCG decided for *networks*, latency regime, not structures).*
8. **Abstract-machine registration + wake-before-disturb.**
   General `Machine` adapters for G3 assemblies (shared stocks included),
   the abstraction used by G3.8/G4/G5 factories; any far-field actor
   (edit, blast, weather) wakes parked islands in radius first, in fixed
   order. *Touches: G3.2/G3.3 (`sim::abstraction`, `save` MACH), ADR-0020
   limits, ADR-0019 limit. One adapter design now vs three in G4/G5/G6.*
9. **Save/protocol identity rules: interned material/part ids, section
   discipline, regional-save trigger.**
   Numeric ids with pack alias migration replace save-critical string ids;
   one-section-per-assembly-kind rule with a fixture per version; a
   written load-time/size threshold that triggers regional saves.
   *Touches: save v25 planning (`save.rs` VERSION 24 today), protocol 47+,
   G4 first new sections. Free before G4 multiplies materials; a player-
   world migration after.*
10. **Prediction ownership, generalised from carry.**
    Rule: whoever is seated/holding sends inputs through the server
    jitter buffer; the client steps the *server's own* `sim` code for its
    avatar, held load, and (G6) its vehicle; structures and resting bodies
    enter the prediction world. *Touches: ADR-0025/0055 pattern,
    `predicted/`, W3-13 carry precedent; interface decided in G3, built
    in G6. Prevents a second, client-only vehicle physics.*

## 17. Open questions for the user

1. Worst-tick law: is the ship gate **5 ms** (play scenes) with collapse
   ticks *recorded as known debt*, or do we adopt the G2P wording
   (worst collapse ≤ 16 ms) as the formal gate and keep 5 ms as the aim?
   (Decision 5 depends on the answer; P3's weeks of work depend on it too.)
2. Compound rule (decision 1): is "one entity = one Body, split by
   component partition" the model you want for trees, vehicles and
   rockets alike — including foliage/staging mass partitioning rules?
3. Hull budget (decision 6): accept per-material hull caps with a stated
   bloat tolerance (measured, LAWS 4), or fund compound-cell narrow phase
   before G6?
4. G10 resolution: does sub-mm etching live in the solid engine (§3), or
   is G10 process work rate-based on stocks/`Bulk` by design?
5. P7 grain (decision in §10): may the server choose parallel grain from a
   startup wake-up measurement if the choice is recorded in the save
   header (replay-safe), or must grain be a fixed constant on all machines?
6. Public-server security (G9.5) is games-later, but capability bits in
   the handshake are decision-9-adjacent and cheap now — wanted, or
   explicitly deferred with the token service?

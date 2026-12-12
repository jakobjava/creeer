# Open questions for G4–G6: the decisions only the user can make

- **Status:** docs only, distilled 2026-12-12 from `docs/research/g4-steam-and-electricity.md`,
  `g5-chemistry-and-fluids.md`, `g6-vehicles.md` and `core-future-needs.md`, under `LAWS.md`
  (which overrides everything else; only the user changes a law).
- **How this list was made:** every question those documents address to the user was collected
  (34 items), duplicates merged (water hammer appears in both G4 and G5; boiler violence and
  the general hazard dial are one question; simple oxygen machines and liquid-oxygen ambition
  are one question), and the result cut to the **15 decisions that block work earliest**,
  ordered by how soon each one blocks. Group headings show which milestone each belongs to.
- **Not counted in the 15:** decisions that block a late slice only, or that the Laws and the
  research recommendations already settle in one direction, are listed once at the end
  ("Decided later, when their slice starts") so nothing is lost. They get their own decision
  at the start of their slice, with the same plain format.
- **How to answer:** pick an option per numbered question (or amend the recommendation).
  Questions are written in plain language for a physics enthusiast, not a programmer;
  technical source references are kept small under each group heading.

---

## Foundations — decide before G4 starts (they block every later milestone)

### 1. May the worst moments run slower than everything else?

**Question:** When a bridge collapses or trucks crash, may that one moment take up to three
times longer than the normal speed limit for the whole game world?

- **Option A — One strict limit (5 milliseconds) for every moment:** crashes stay perfectly
  responsive, but a hard crash may need weeks of extra solver work first.
- **Option B — Relaxed limit for rare collapse/crash moments only (up to 16 ms), strict
  everywhere else:** vehicles and collapses can ship sooner, at the price of a brief slow-down
  in the worst crash.

**Recommend A, with B only as a recorded, measured fallback.** A limit that quietly moves is
no limit (Laws 9 and 11); if a spike proves 5 ms impossible for a struck vehicle, renegotiate
with numbers in hand rather than assuming either answer while designing vehicles.
*Sources: core-future-needs §0/§11/§16–17 (two gate numbers coexist today); g6-vehicles §4.1.*

### 2. Is a built thing one lump that splits, and how simple may its collision shape be?

**Question:** Should a tree crown, truck or rocket always be simulated as one lump of matter
that splits into connected pieces when it shears apart — with its collision shape allowed to
fill small notches only within a measured tolerance?

- **Option A — One lump, splits by connected pieces; small measured filling allowed:**
  trees, trucks and rockets all behave by one rule, and a wheel-arch fills in by millimetres,
  not metres.
- **Option B — Many separate parts jointed together from the start:** simple to bolt together
  at build time, but jointed piles drift, cost more, and tear apart differently each time.
- **Option C — Exact collision shape with no filling allowed:** the most faithful feel, bought
  with the largest speed risk before any vehicle exists.

**Recommend A.** It is the one-matter rule of Law 1 applied to splitting, and it keeps the
drawn shape and the felt shape honest (Law 4) without betting the vehicle milestone on a
collision rewrite. *Sources: core-future-needs §3–4/§16 items 1, 2, 6 and §17 items 2–3.*

---

## G4 — Steam and electricity

### 3. Are steam pipes designed once for G4 and G5 together?

**Question:** Should the pipes carrying boiling steam in G4 be designed properly from the
start to also carry the oil, gas and mixed liquid-and-vapour flows of the G5 refinery?

- **Option A — Design the shared pipe physics once, G4 pays the first cost:** steam lines,
  refinery lines and gas lines are one system; nothing is thrown away in G5.
- **Option B — A quick steam-only version for G4, replaced in G5:** G4 finishes sooner, then
  every steam pipe the player built must be migrated or rebuilt.

**Recommend A.** Two-phase flow is the foundation both milestones stand on; a throwaway
steam-only version is exactly the second path Law 12 forbids keeping. *Sources:
g5-chemistry-and-fluids §6.2/§9 item 1; g4-steam-and-electricity §4.2.*

### 4. Are G4 engines real crankshaft mechanisms, or torque curves in a box?

**Question:** Should a steam or petrol engine be a real built mechanism — crank, rods, pistons
you can bore, time and repair — rather than a sealed box that outputs a torque curve?

- **Option A — Real mechanisms (steam fully; petrol/diesel as real crank plus modelled
  cylinders):** engines can stall, shake their mounts, fail to start at dead centre and be
  repaired piece by piece.
- **Option B — Torque-curve boxes with correct fuel and heat accounting:** cheaper to build
  and 80 % of the feel, but nothing inside can be inspected, tuned or broken.

**Recommend A.** Vehicles inherit whatever G4 builds here: a torque box cannot lurch, stall
or roll back, and a vehicle built on one cannot be repaired part by part. *Sources:
g6-vehicles §1.5/§4.4/§6 item 3; g4-steam-and-electricity §1.5.*

### 5. How powerful may G4 steam plant get?

**Question:** Should G4 steam stay with ordinary power-station practice — boilers up to about
40 bar and 450 °C — leaving extreme supercritical steam for later?

- **Option A — Ordinary plant only in play (tables computed with headroom to ~250 bar /
  600 °C, no supercritical gameplay):** boilers stay village-to-mill scale; shell mass and
  burst energy stay learnable below ~1 MW.
- **Option B — Supercritical steam included in G4:** the biggest power stations become
  buildable early, at the cost of much heavier shells and harder failure behaviour.

**Recommend A.** Above ~40 bar the gains are small at game scale while shell stress grows
with pressure; the headroom in the tables costs nothing in play. *Source:
g4-steam-and-electricity §1.4/§6 item Q1.*

### 6. How violent are industrial accidents, and how safe are the first boilers?

**Question:** When a boiler bursts or a fuel vapour cloud ignites, should the damage be the
full physical event — flying shell fragments, flashing steam, fire — with the first boilers
given generous safety margins through their material data?

- **Option A — Full physical failure, generous first-equipment margins:** a burst is a
  structural event the player schedules against with relief valves and water level, not a
  health-bar effect; early shells are thick because their data says so, not by a mercy rule.
- **Option B — Softened damage tuned for kindness:** accidents sting but rarely destroy the
  base; the lesson arrives gentler and vaguer.
- **Option C — Full physical failure with no extra margin:** honest from day one, and the
  first boiler a player builds is the likeliest to kill its builder.

**Recommend A.** Laws 3, 5 and 9 require the failure to be real; the margin is a data choice
like any other material property, and it can be tightened as the player's craft grows.
*Sources: g4-steam-and-electricity §1.3/§6 item Q6; g5-chemistry-and-fluids §1.7/§9 item 7.*

### 7. Which electricity is in G4, and which motors?

**Question:** Should G4 electricity use balanced alternating current (with single-household
branches handled like simple direct-current circuits) plus direct-current and induction
motors, leaving unbalanced three-phase wiring and electronic motors for later?

- **Option A — Balanced AC + simple DC/induction motors first:** grids up to the planned
  20,000-node powerplant scene fit the speed budget; the workhorse induction motor (no brushes,
  no commutator) is buildable.
- **Option B — Full unbalanced three-phase in G4:** any single overloaded house can drag its
  phase down realistically, at triple the grid maths and a blown speed budget.
- **Option C — Add electronic (brushless) motors now too:** smooth modern drives early, but
  they need transistor electronics that do not exist until G10.

**Recommend A.** The exclusions are sequencing, not bans: unbalanced phases return with
automation loads at G7, electronic drives with transistors at G10. *Sources:
g4-steam-and-electricity §1.9/§1.11/§4.3/§6 items Q3 and Q5.*

---

## G5 — Chemistry and fluids

### 8. How fully is the surge from slamming a valve modelled?

**Question:** When a player slams a valve shut on a water line, should the pressure surge be
a simple lumped thump in that pipe, or a pressure wave that travels the line, bounces and can
burst a joint at the far end?

- **Option A — Lumped surge/inertia first, travelling waves only on pipes that see fast
  events:** valve slams thump and can burst an undersized joint; full wave timing appears
  only where playtests show it missing.
- **Option B — Full travelling-wave simulation on every pipe from the start:** the most
  faithful hammer, bought with a wave grid on every run of pipe at 60 steps per second.

**Recommend A.** It captures the burst-the-joint lesson immediately and adds wave detail
behind event detection if players actually miss it. *Sources (merged duplicate):
g4-steam-and-electricity §6 item Q4; g5-chemistry-and-fluids §1.6/§6.4/§9 item 2.*

### 9. Do gauges read perfectly, or with real instrument error?

**Question:** Should pressure gauges, thermometers and sight glasses read with real-world
error and lag — a cheap gauge off by a few percent, a good one nearly true — so the player
must allow for the instrument they built?

- **Option A — Real error and lag, as data per instrument:** "precision is technology" bites:
  a pegged cheap gauge on a high-pressure line is a player-made hazard, and a good gauge is
  worth building.
- **Option B — Perfect readings everywhere:** every needle tells the exact truth, and there
  is nothing to learn about instruments, ever.

**Recommend A.** It is Law 8 taken seriously: what the player sees is a real instrument's
reading, not secret knowledge. *Source: g5-chemistry-and-fluids §4/§9 item 8.*

### 10. Does every oilfield give a different crude to separate?

**Question:** Should each underground oil trap contain a crude with its own mix of cuts
(light petrol-rich, heavy tar-like, anything between), so the same column yields different
products depending on what the player drilled?

- **Option A — Per-field crude assay:** geology matters again; one column design separates any
  crude, and yields, sulphur and corrosion follow the field the player found.
- **Option B — One fixed slate of fractions for all crude:** every field behaves the same;
  the refinery arrives sooner and teaches less.

**Recommend A.** Separation by boiling range is the physics itself; a fixed slate would fake
the one thing the column exists to show. *Source: g5-chemistry-and-fluids §1.1/§6.7/§9 item 3.*

### 11. How ambitious is air separation in G5?

**Question:** Should G5 build up to a proper cold air plant that delivers liquid oxygen and
liquid nitrogen, starting from simpler membrane or adsorption machines that make oxygen-rich
gas?

- **Option A — Simple gas machines first, full liquid plant in G5:** early oxygen for bottles
  and welding, then the real cryogenic column (turbo-expander, not just a throttle) that G8
  rocketry needs.
- **Option B — Cryogenic liquid plant only:** no early oxygen, and the hardest machine in G5
  must work before any air product flows.
- **Option C — Gas machines only in G5, liquid oxygen deferred past G5:** the G8 milestone
  inherits an unbuilt capability it is named after.

**Recommend A.** It sequences the same physics honestly — separation first, liquefaction when
the expanders and insulation exist to do it properly. *Sources:
g5-chemistry-and-fluids §1.2/§7 (G5.4)/§9 items 6 and 9 (merged).*

### 12. Is hydrogen made both ways for ammonia?

**Question:** Should hydrogen for the ammonia loop be makeable both by reforming gas with
steam and by splitting water with electricity, with the player choosing by real energy cost?

- **Option A — Both routes, priced by their real energy:** gas reforming builds on furnace
  craft; electrolysis builds on the G4 grid; neither is favoured by the code.
- **Option B — Gas reforming only:** one route to fund, and no use for surplus grid power.
- **Option C — Electrolysis only:** one route to fund, and no use for a gas well.

**Recommend A.** Both feeds enter the same synthesis loop through the same pipes; the choice
is gameplay, not a fork in the code. *Source: g5-chemistry-and-fluids §1.3/§9 item 5.*

---

## G6 — Vehicles

### 13. Are tyres a grip law on a contact patch, or deformable rubber solids?

**Question:** Should a pneumatic tyre be simulated as a contact patch whose grip grows, peaks
and falls with sliding (the brush picture, derived from rubber data and inflation), rather
than as a solid rubber ring that must itself bend and tear?

- **Option A — Brush patch law with honestly drawn deflection:** cornering stiffness,
  relaxation lag, load sensitivity and combined braking-and-turning all emerge from rubber
  and inflation data; a player-invented rubber works with no new code.
- **Option B — Deformable solid tyre on the bond graph:** a cut tyre can tear and flap as
  matter, at months of extra work and a poor fit for ring shapes.

**Recommend A**, revisiting only if drawn-vs-felt deflection ever mismatches visibly in
playtests. *Source: g6-vehicles §1.2/§4.2/§6 item 1.*

### 14. Does the driver steer by hands and feet, or do keys move the controls?

**Question:** Should driving work only through the driver's body — hands on the rim, feet on
pedals, levers pulled by arms — which would mean amending Law 6 if keys were to move the
controls directly instead?

- **Option A — Through the body, keys only aim hands and feet:** stalls, burnt clutches and
  heavy steering are felt in the limbs; nothing moves that no hand moved.
- **Option B — Amend Law 6: keys deflect steering, throttle and brakes directly:** familiar
  driving-game feel from the first vehicle, and the game's central rule bent for one feature.

**Recommend A.** Law 6 is the thesis of the game; sitting, feet and pedal linkages are
character work G6 needs for boats and aircraft anyway. *Source: g6-vehicles §0/§4.10/§6 item 2.*

### 15. Do wheels sink into soft ground, and do they plough ruts?

**Question:** Should wagon and truck wheels sink into soil with rolling resistance set by the
ground under the patch — while leaving the deeper rut-ploughing for later?

- **Option A — Sinkage and ground-dependent resistance now, ruts later:** a field of soft soil
  slows and bogs a heavy load where concrete carries it; the ground material at the patch is
  the same datum every contact will use.
- **Option B — Full rut-cutting now:** a convoy ploughs its own road, at the price of terrain
  edits as a side-effect of every wheel, touching saves and determinism.
- **Option C — Hard ground everywhere:** wheels behave the same on rock or mud — the first
  wagon already lies about where it can go.

**Recommend A.** Sinkage is one material datum per ground point; ruts are a terrain-editing
system and should earn their place after the wagon proves the simpler law. *Sources:
g6-vehicles §1.2/§4.2/§6 item 5; core-future-needs §5.*

---

## Decided later, when their slice starts (not counted above)

Each item below was left to the user in the research documents. They are excluded from the
15 only because they block a late slice, or because the Laws plus the research already point
one clear way; each deserves the same three-option treatment at its slice's design review.

- **Aluminium potline scale and first chemistry (G4 §6 Q7–Q8):** keep real currents (150–600 kA
  per cell is the gameplay — busbar sizing is the lesson), and learn the electrolyte machinery
  first on room-temperature copper refining before molten cryolite. Decide at G4.6.
- **Steam-table source of truth (G4 §6 Q2):** precomputed tables from a published formulation,
  checked against the chemistry module's boiling points — a technical choice for the G4.1 ADR,
  not a player-facing one; revisit only if accuracy gates fail.
- **First teaching column fluid (G5 §9 item 4):** ethanol pot-still first (safe, teaches the
  azeotrope wall), then the textbook benzene–toluene column for validation. Decide at G5.3.
- **Save growth for pipe networks (G5 §9 item 10):** accept a pipe-network save section with
  the usual fixture discipline; cap parcel counts only on measured evidence. Decide at G5.0.
- **Driver prediction scope (G6 §6 item 4):** predict the whole vehicle from the driver's
  screen, gated by measured replay cost, falling back to vehicle interpolation only if the
  client frame budget fails. Decide with the S3 protocol work.
- **Waves for boats (G6 §6 item 6):** sample a sea-height field rather than flat water;
  record the remaining damping limits. Decide at S5.
- **Folded frames passing through themselves in a crash (G6 §6 item 7):** accept and measure
  in the crash scene; the energy guard already forbids explosions. Decide at S4.
- **Tracks and airships (G6 §6 item 8):** defer continuous tracks past the first vehicles;
  airships become cheap once boats land. Decide after S3/S5.
- **Self-running far vehicles (G6 §6 item 9):** record and defer; distant vehicles stay fully
  simulated until a play scene needs an abstract runner. Decide only on scene evidence.
- **Trailer hitches (G6 §6 item 10):** a drawbar member first; a rated distance joint only if
  a spike proves members too slow. Decide at S1/S2.
- **Beyond G4–G6 (core-future-needs §17 items 4–6):** sub-millimetre etching as stock
  bookkeeping rather than solid-engine detail (G10); server parallel-grain measured at startup
  and recorded in the save header, or fixed — a G4/P7 technical call; public-server capability
  bits in the handshake — cheap now, worth stating before G9. None blocks G4–G6.

---

## Core work to start early (from core-future-needs §16, ranked there)

What G4–G6 will demand of the foundations, in the audit's own ranked order. One line each,
with the milestone it unblocks:

1. **Compound-body identity and split semantics** (one lump splits by connected pieces) —
   unblocks G6 vehicles and G8 staging, and settles the tree crown now.
2. **Bond identity that survives clipping, plus external-bond partition at splits** —
   unblocks G4 boiler pressure-cycle history and G6 solid parts in crashes.
3. **Per-shape material tagging for contact and friction** (tyres differ from chassis on one
   body) — unblocks G6 mixed-material vehicles.
4. **Prismatic and fixed joints beside ball/hinge** (sliders for suspension, racks, pistons) —
   unblocks G6 steering/suspension, G7 pistons, G8 docking.
5. **One group-classifier rule, the struck-region decision, and a single worst-tick number**
   — unblocks G6 crash scenes and G9 explosions; this is question 1 above.
6. **Hull-budget policy with measured collision filling** — unblocks G4 boiler nozzles and
   G6 body panels under Law 4; this is half of question 2 above.
7. **Build-beside-the-tick network construction generalised into the shared kit, with
   pattern-based rate picking** — unblocks G4 grids/heat edits and G5 meshed refineries at
   60 Hz without a first-step freeze.
8. **General abstract-machine registration plus wake-before-disturb for far events** —
   unblocks G4/G5 away factories (boiler at pressure must still be able to burst unattended).
9. **Save/protocol identity rules: numbered material ids, one section per assembly kind,
   a written regional-save trigger** — unblocks G4's first electrical/thermal saves while
   migration is still free.
10. **Prediction ownership generalised from carrying** (whoever is seated steps the server's
    own simulation code on their screen) — unblocks G6 driver prediction without a second,
    client-only physics.

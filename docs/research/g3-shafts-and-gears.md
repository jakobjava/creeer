# G3.1 — shaping round shafts and wooden gears by hand

Research for the engineering agent(s) who will build hand shaping of round
shafts and wooden cog wheels / lantern pinions. Nothing here is built yet.
This document surveys the real craft, surveys games/engines/papers, maps
what already exists in Creëer (verified in code), and gives an ordered,
test-first implementation plan that obeys LAWS.md: one contact path, mass
and energy conserved, activities are names for outcomes (law 7), no magic
HUD knowledge (law 8), precision is technology (plan.md Principle 13).

Scope (from the brief): shaving horse, drawknife, spokeshave, adze; making
a shaft round and true (octagon method, gauges); spring-pole lathe and bow
lathe; boring with brace and auger or spoon bit; wooden cog wheels (cogs
mortised into a rim), lantern pinions (staves between discs),
pegged/wedged joints; tolerances for wooden gears to mesh and run; wear
and lubrication (tallow). Mapping: solids (cells fine enough for a shaft?),
`apply_contact` (edge, auger), how a made gear's actual shape drives the
mech simulation (ADR-0045: cut path shapes the extruded mesh and affects
friction/balance), how mech parts are recognised from shape and material
(law 7: names are descriptions), measuring with in-world gauges/calipers.

Conventions: **M** = measured/reported in the cited source. **E** = estimate
or derived from stated bounds (derivation shown). Every Creëer number was
verified by reading the code on this branch tip; file:line is given for
load-bearing claims. Units are SI throughout.

---

## 0. Executive summary — the five findings that decide the design

1. **A round shaft needs no new "shaping" system.** The octagon method is
   just a sequence of wedge/plane/peel contacts whose *target* is an
   octagon, then a circle. `apply_contact` already sizes wedge notches,
   along-grain cleaves, bounded plane kerfs, bark peels and 16-sided bores
   from the workpiece's `MatterLaw`
   (`crates/creeer_sim/src/solid/work.rs:99`,
   `crates/creeer_sim/src/solid/work/sizing.rs:27`). What is missing is a
   *shallow pulling scrape* (drawknife/spokeshave at grazing incidence) —
   today a grazing wedge on bark peels bark and on fresh wood glances off
   (`sizing.rs:176-201`). Generalising that one branch, not adding a
   "shaving mode", is the core code change.
2. **Cell resolution is already fit for shafts — barely, and measurably.**
   A shaft solid is born of 20-sided frustum rings
   (`STEM_SIDES = 20`, `crates/creeer_sim/src/solid/mod.rs:53`), dust floor
   `MIN_CELL_VOL = 5e-7 m³` (`clip.rs:9`) and sliver merge
   `SLIVER_VOL = 2e-6 m³` (`ops.rs:23`). A 50 mm Ø shaft shaved 0.5 mm deep
   over a 100 mm stroke removes ~3.9e-6 m³ — about 8 dust cells, 2 sliver
   cells. It works, but sub-0.3 mm finishing passes fall under the dust
   floor and must be counted as removed dust (mass conserved, geometry
   coarse). The plan (§4, step S1) sizes shaves at ≥0.4 mm and treats the
   remainder as dust, exactly as bores already do (ADR-0052).
3. **Today's gears are ideal proxies, not made things.** `MechKind::Gear
   { radius, teeth }` carries invented densities (750–800 kg/m³ in code,
   a LAWS 2 breach flagged in the audits), auto-meshes within ±0.035 m
   centre-distance tolerance at a fixed 0.96 efficiency and 0.01 rad
   backlash (`crates/creeer_sim/src/mech_world/topology.rs:11,303-309`),
   and draws a perfect trapezoidal contour from `spur_gear_contour`
   (`crates/creeer_render/src/extrude_shapes.rs:10`). The G3 plan's promise
   — "your actual cut path shapes the real extruded 3D mesh and affects
   friction/balance" (`docs/milestones/g3-plan.md:41`) — is not yet true:
   no conversion from a cut solid to a drivetrain element exists (audit:
   "no conversion `CarvePattern`→part found"). §4 step S6 builds that
   shape-derived recognition; the catalogue `MechKind` becomes a spawn
   recipe only.
4. **Wooden gears are forgiving by design, and the forgiveness is physics,
   not a tolerance fudge.** Separate replaceable cogs, mm-scale backlash,
   tallow, and compliant wooden shafts mean a hand-made wheel with
   1–2 mm tooth errors runs, wears in, and quiets down. Creëer's mech
   solver already has the right slots to express this — `Element::Gear`
   backlash/efficiency (`crates/creeer_mech/src/drivetrain.rs:46-52`),
   `Element::Belt` capstan capacity, `Element::Bearing` viscous+Coulomb
   (`drivetrain.rs:77-79`) — the numbers just need to come from measured
   cut geometry and pair friction instead of constants.
5. **Gauges and calipers are real held solids, not HUD readouts.** The
   player checks roundness by closing caliper jaws (two small bodies)
   around the shaft and feeling/seeing the gap — the same read that a tape
   measure already does client-side, but physical. Law 8 allows in-world
   aids the player made; a caliper the player whittles is exactly that.
   No new measurement *mode* is needed: contact + gap reading suffices.

---

## 1. The real thing

Pre-industrial to early-industrial practice, step by step. Sources are
books, standards, museum/craft publications and engineering references;
URLs are given for the ones that exist online.

### 1.1 Tools: geometry, forces, energies

**Drawknife.** A straight blade 200–300 mm wide (10–12 in typical for
shaft work; narrow 100 mm "inshave" variants exist for fine work), with a
handle forged at each end in the blade plane. Edge bevel ~20–25° on the
classic flat drawknife; the bevel faces *away* from the user ("bevel-up")
for roughing, toward for finishing. The user sits at a shaving horse,
pulls the knife toward themselves with both hands, thumbs braced on the
blade back to control depth. Chip thickness on green wood along the grain:
0.5–2 mm roughing, 0.1–0.3 mm finishing [M, workshop practice; e.g.
Country Workshops / Drew Langsner, *The Shaping Room Handbook*;
Highland Woodworking library]. Sustained two-hand pull: ~100–250 N bursts,
~50–100 N average over a stroke of 0.3–0.5 m [E: arm pull ~200 W
sustained × stroke time]. Wood removal per stroke: blade width 250 mm ×
chip 1 mm × stroke 400 mm ≈ 1e-4 m³ ≈ 80 g green spruce — but only the
facet engaged, so 10–50 g per stroke in practice [E].

**Spokeshave.** Blade 50–65 mm wide in a short sole 200–250 mm long with
a mouth that breaks the chip. Bevel ~25–30°. The sole rides the surface
being shaped, so depth is set by mouth + blade projection (0.05–0.2 mm
for finishing). Force: one- or two-handed push/pull, 20–80 N [M workshop;
Lie-Nielsen tool guides]. It is the finishing tool after the drawknife:
it *references* the surface it has already cut, which is why it makes
things round-true rather than merely smaller.

**Adze (carpenter's / gutter adze).** A swung wedge like an axe but with
the edge across the swing, head 0.8–1.5 kg, edge curved in plan. Removes
scoop chips tangentially: each blow is a shallow wedge cut whose chip is
freed by the next. Per-blow energy is axe-like (100–250 J at full swing;
short controlled taps 10–40 J for hewing a shaft blank) [M: tool masses
and swing law as calibrated in `docs/research/tool-work-calibration.md`
§1]. Hewing a log to an octagon with an adze/axe is the first stage
before any shaving.

**Shaving horse.** A bench the worker sits on astride; the workpiece is
clamped between a fixed jaw and a treadle-driven jaw. Foot pressure on
the treadle multiplies through a lever (roughly 3–6×) into a clamp force
of order 500–1500 N at the jaw [E: 75 kg worker presses with ~400 N leg
effort × lever ratio; friction at jaw wood-on-wood μ≈0.4–0.5 then resists
the drawknife pull]. Crucially the clamp is *compliant*: it holds but
yields a fraction of a mm under the pull, which is why a skilled hand
feels a bad setup as chatter. No other holding is needed — the horse is
itself built from parts (bench, jaw, treadle, link) exactly like any
G2 structure.

**Brace and auger / spoon bit.** The brace is a crank: offset handle at
radius ~130–150 mm from the axis, head that spins freely in the palm,
chuck holding the bit. Bits: (a) twist auger (Jennings/Irwin pattern):
lead screw pulls the bit in at its pitch, cutting spurs scribe the hole,
twin wings lift chips; (b) spoon bit: a single spade with a bore-shaped
cup, no lead screw — used for angled holes (mortises in chair work,
wagon work) where the auger would wander. Hand torque at the crank:
sustained ~5–15 N·m, bursts to ~25 N·m [E: 100–150 W at 0.5–1 rev/s →
τ = P/ω ≈ 15–45 N·m ideal, hand-limited]. Boring green softwood specific
energy in Creëer's own pack data: `u_bore = 12–16 MJ/m³` for spruce/pine/
birch green, 28 MJ/m³ oak green (`data/materials/engineering.ron` `law`
rows). A 25 mm Ø × 100 mm deep mortise hole: volume 4.9e-5 m³ → ~0.7 kJ
→ at ~50 W net on the cut, ~14 s of cranking plus chip clearing [E].
Feed per revolution is the lead-screw pitch: 3–6 mm/rev typical, so depth
is inherently metered by turns, not by push.

**Chisel and mallet (for cog mortises).** Socket chisel 20–32 mm wide,
mallet 0.5–1 kg beech. Mortise chopped in the rim: waste removed in
~10–30 mallet blows per mortise [M workshop practice]. This is the same
wedge chip physics as the axe calibration, at lower energy.

### 1.2 Making a shaft round and true — the octagon method

The classic wheelwright/cooper sequence (e.g. Langsner; wagon-wheel
making texts; museum collections such as the Museum of English Rural
Life; the Wood Handbook for the wood science):

1. **Select and saw.** Choose a straight-grained billet slightly
   oversize: for a 50 mm finished shaft, start at 65–75 mm Ø green ash,
   oak, hickory or elm (tough, interlocked grain for shafts; spruce/
   pine only for light work). Saw to length + 20 mm trimming allowance.
2. **Hew to octagon.** With axe/adze, knock off 8 flats, rotating the
   blank in the shaving horse (or on two trestles) between facets.
   Check flats against each other with a straightedge/rule held across
   corners. Target: octagon circumradius ≈ finished radius × 1.08
   (the flats' corners are the waste; the inscribed circle is the shaft).
   At this stage errors of ±2 mm are normal and irrelevant.
3. **Shave the flats away.** Drawknife pulls along the grain, facet by
   facet, rotating the work. The corners between facets are the
   reference: shave until the high points (octagon corners) just
   disappear into flats of equal width. Now the section is a 16-gon
   reading as round to the eye.
4. **Gauge.** Calipers (inside/outside) or a stick gauge: measure across
   flats at 3–4 stations along the length and at each facet orientation.
   Reading is by fit: jaws that close on high spots rock; on low spots
   they fall through. Tolerance at this stage: ±0.5 mm.
5. **Finish with spokeshave.** The sole referencing the cut surface
   removes 0.05–0.2 mm passes until calipers "feel" equal all round and
   the shaft rings true when rolled on a flat bench (no wobble).
   Final tolerance for a cart/windmill shaft journal: ±0.25–0.5 mm on
   diameter; the journal in its wooden bearing wants clearance anyway
   (see §1.5), so ±0.5 mm roundness is plenty. A *true* shaft also wants
   straightness: sighting along it, or rolling on a bench, bow < 1–2 mm
   over 1 m [M practice].
6. **Season.** Work green (shaves cleanly, no tear-out), then dry.
   Shrinkage green→12% MC: tangential 5–8%, radial 2–4%, longitudinal
   0.1–0.3% (Wood Handbook FPL-GTR-190 ch. 4, shrinkage tables [M]).
   A 50 mm shaft shrinks ~2–3 mm across the grain as it seasons — the
   wheelwright shapes slightly oversize or shapes in two stages.
   **Creëer today does not simulate moisture** (recorded limit,
   `docs/future-improvements.md`: green parts drying round their nails).
   See §6 open questions.

Forces/energies in shaving (for `apply_contact` sizing): removing
1e-4 m³ (one roughing stroke above) from green spruce at the pack's
sawing/boring specific energies (60 / 15 MJ/m³) would cost 1.5–6 kJ if
it were sawing — but shaving is *splitting ahead of the edge* (Franz
Type I/II chip formation), whose cost is the fracture energy
`g_split ≈ 250 J/m²` (pack, green spruce) times new surface (~0.1 m² per
stroke) plus friction: ~25 J fracture + friction work. A 150 N pull over
0.4 m is 60 J — same order [E, consistent with Atkins' wood-cutting
analysis and McKenzie & Cowling's √r edge law already used in
`crates/creeer_sim/src/solid/work/calibration.rs:65-71`]. This is why a
drawknife stroke is a *low-energy, long-stroke* contact (≈20–80 J),
irrespective of blade width: width sets chip *width*, grain sets the
fracture cost. The existing wedge sizing (energy → depth via
`SEVER_PRESSURE_RATIO`/`BLOW_TRANSFER`, `calibration.rs:19,25`) models
*impact* wedge driving; a pull is the same material response at lower
speed with continuous feed — sizing must accept an energy-per-stroke
contact with aim nearly tangent to the surface, which today glances
(`sizing.rs:190-201`). That branch is the gap (§4 S1).

Times [M/E]: roughing a 1 m shaft blank from octagon to round-true by
drawknife: a practiced hand, 5–15 minutes; with spokeshave finishing and
gauging, 15–30 minutes total. The G3 plan wants the *game* version at
~1–2 minutes per log/cog by hand (`docs/milestones/g3-plan.md:46`) —
i.e. the player pulls maybe 60–150 strokes, sees the octagon melt into a
shaft, gauges twice, done. Stroke cadence in-game should be a pull of
~0.7–1.2 s, not a swing (§5).

### 1.3 The lathe: bow lathe and spring-pole lathe

Both are reciprocating lathes: the workpiece is driven back and forth,
cutting only on the forward stroke; the return stroke the tool lifts or
idles. (Continuous rotary power lathes — treadle with flywheel/belt —
come with the powered primitives Creëer already has.)

**Spring-pole lathe.** A flexible green pole (ash/hazel) overhead,
anchored at the far end, pulls the treadle rope up; the worker's foot on
the treadle pulls the work rope down, spinning the workpiece (mounted
between centres, driven by a cord wrapped round it) one way; the pole
returns it. Workpiece speed: cord ratio typically 3–6× treadle motion;
effective cutting speed at a 50 mm Ø shaft ~0.5–1.5 m/s on the drive
stroke, 15–40 strokes/min [M: e.g. Greenwood/workshop reconstructions;
Wikipedia "Spring pole lathe" summary of museum examples]. The chisel is
held in the hand against a tool rest; the operator feels the cut through
the reciprocation — there is no governor, speed is leg rhythm.

**Bow lathe.** A bow (like a saw bow) with a loose cord drives the work
by sawing the bow back and forth; the turner works the bow with one hand
and the tool with the other. Slower, for small work (chair rungs, pegs):
cord speed similar, but only one hand tools. Historically the older and
simpler machine; Roman/Egyptian precedents [M].

For Creëer both lathes decompose into existing primitives with **no new
machine kind**: treadle = a lever body whose foot end the player pushes;
spring pole = a slender FEA beam (already solved as a built structure,
ADR-0033/0058); cord = a belt link between treadle drum and workpiece
cylinder (`Element::Belt` with capstan capacity,
`crates/creeer_mech/src/drivetrain.rs:85-88`); workpiece + centres = a
shaft node spinning in the drivetrain. The *cut* is a wedge contact
between a held chisel edge and the moving workpiece surface — energy per
pass from workpiece surface speed × tool force, delivered through the
same `apply_contact`. §4 S4 orders this after the hand-shaving path,
because the lathe is an accelerator, not a prerequisite: a shaft can be
finished by hand (that's the G3.1 milestone), then sped up.

### 1.4 Wooden cog wheels and lantern pinions

**Cog wheel (great wheel).** The rim is built up from curved segments
(felloes) joined by dowels/pegs, shrunk onto spokes driven into a hub
(the "compass arm" construction). Teeth are **not cut in the rim**:
separate cogs of hard wood (hornbeam, oak, maple — wear-resistant,
straight grain across the rim) are mortised into mortises chopped round
the rim face and wedged/pegged. Cog pitch on mill gearing: large —
50–120 mm circular pitch on great wheels of 1–3 m diameter, cog
projection ~40–80 mm [M: millwright texts, e.g. Lucas, *Millwrighting*;
Rex Wailes on windmill gearing]. Why separate cogs: (a) a worn or broken
cog is replaced by driving out the wedge and knocking in a new cog —
minutes, not a new wheel; (b) grain: a cog's grain runs radially so its
tip bears across-grain compression (pack `f_c_perp`); a tooth cut in the
rim would be weak along the rim's grain and snap at the root; (c) the
rim can be soft wood, the cogs hard — material where the contact is.

Meshing: a peg/cog wheel meshes with a lantern pinion (§below) or with
another cog wheel at 90° (crown wheel) or parallel (spur). The pair runs
with **deliberate backlash**: centre distance set a few mm oversize,
cogs with clearance in the mesh gaps. Wood-on-wood (dry) friction
μ ≈ 0.3–0.5 (pack: 0.5 rough, `data/friction.ron:27-31`; dressed
surfaces 0.3–0.4, Wood Handbook ch. 4). Greased with tallow: μ ≈
0.10–0.18 [M band: machinery's-handbook wood bearing values; tallow film
partly hydrodynamic at mill speeds]. Mesh efficiency: dry wooden gearing
~85–92%, tallowed ~93–97% at rated load [M/E: historical mill
measurements vary; the loss is mostly sliding at entry/exit]. Torque
capacity is set by cog root bending and rim mortise bearing, not by a
catalogue ratio: a 1 m wheel with 48 oak cogs (40×60 mm section) carries
of order 1–3 kN·m before cog roots approach green-oak bending strength
(~40–60 MPa) [E: σ = 6M/(b·h²) per cog × cogs in contact (~2–3)].

**Lantern pinion.** Two parallel discs (cheeks) joined by round staves
(pins, usually 6–12, steel or hard wood) set on a pitch circle between
them — like a squirrel cage. The mating cogs roll on the cylindrical
staves: contact is rolling-plus-sliding on a round, so the pinion
tolerates inaccurate cogs and misalignment far better than a toothed
pinion. Used in clocks (escape-wheel pinions aside), windmills and
water mills precisely where precision is unaffordable [M: clockmaking
and millwright literature]. Stave Ø 15–40 mm on a 150–400 mm pitch
circle; centre-distance tolerance is generous (±2–3 mm) because a cog
entering the cage always finds a stave to roll on — the failure mode is
*jam* (cog too thick / centres too close), never "wrong ratio". Ratio =
cogs : staves, exact by counting.

**Pegged and wedged joints.** Mortise-and-tenon / cog-in-mortise joints
are locked by trenails (pegs): 25 mm Ø oak pegs (pack: `peg_25`,
`data/fasteners.ron:41`, peak slip 10 mm, failure 20 mm, 10 s to drive)
driven through bored holes, often *draw-bored* (hole offset 1–2 mm so
the peg pulls the joint tight), and tenon ends wedged with kerf wedges
that swell the tenon in the mortise. The joint law is Eurocode 5
(`JointLaw`, ADR-0033, unchanged by this work): peg in double shear
through a mortise-and-tenon, capacity from the peg's material bending
strength and embedment in the members (both from `MatterLaw`). A cog
held by its wedge alone (no peg) is a friction+key joint: it slips
before it breaks, which is the desired failure order — cog slips or
shears before the rim splits.

### 1.5 Tolerances, wear, lubrication

**What tolerance does a wooden gear actually need?** The millwright
answer: enough that it runs without jam and wears in rather than
hammering. centre distance oversize by 1–3 mm on a metre wheel (0.1–0.3%);
tooth thickness under-size by similar; roundness ±1–2 mm on the rim;
cog height variation ±1–2 mm. A wheel built to ±0.1 mm by hand is
unnecessary labour and *worse*: no compliance, so every error is an
impact. The compliance that makes this work is real and already in
Creëer: wooden shafts twist (`Element::Shaft` stiffness, `topology.rs:24`
currently 6000 N·m/rad — a green 50 mm shaft 2 m long twists
GJ/L = 0.58 GPa × 6.1e-7 m⁴ / 2 m ≈ 177 N·m/rad, so the constant is
~30× too stiff for a shaft; it must come from geometry, §4 S6), wooden
bearings give, and the mesh itself has backlash to absorb entry error.

**Bearings.** Shaft journals run in wooden pillow blocks or directly in
mortised posts, greased with tallow. Journal Ø 50–80 mm, bearing
pressure at mill loads 0.2–0.5 MPa, friction torque μ·N·r with
μ_greased ≈ 0.08–0.15 → for a 2 kN radial load on a 30 mm radius journal,
~5–9 N·m of drag — comparable to windmill shaft power at light load,
which is why tallow matters and why a dry bearing squeals, heats, and
seizes (tallow melts ~40–50 °C, then thins and is wiped away: the
"lubricant" is a consumable film, replenished by the miller's rounds).
Creëer's drivetrain bearing is `Element::Bearing { viscous, coulomb }`
with constants 0.03 N·m·s/rad / 0.12 N·m (`topology.rs:19-20`) — the
slots are right; the numbers must derive from journal radius, radial
load and the pair's greased friction (§4 S6).

**Tallow.** Rendered mutton/beef fat, applied solid (rubbed on cogs and
journals) — it melts at hand temperature + bearing warmth into a film.
In pack terms it is a *material* (rendered tallow: ρ ≈ 900 kg/m³,
melting ~45 °C) and a *pair-friction modifier*: wood-on-wood with a
tallow film μ ≈ 0.12 vs 0.4 dry. Modelling the film as a thin solid
body (§4 S6) keeps one friction law: the pair table gains
`(wood, wood)` dry and the film body between them reads its own pairs.
No "lubricated" flag on a gear — law 7.

**Wear.** Wood gear wear is abrasive/adhesive at the contact plus
embedment of grit. Cogs wear *in*: high spots polish and flatten over
the first weeks, backlash grows, noise drops. The game's Archard wear
already charges the striking head (`work.rs:112-116`); gear-flank wear
needs the same law driven by mesh sliding distance, removing flank
material as dust at the contact — a `Contact` in `apply_contact` terms
with Blunt profile and the mesh's sliding energy (§4 S6, deferred detail:
wear-in is cosmetic at G3.1 timescales unless tallow is forgotten, when
dry μ and heating must bite first).

### 1.6 Summary numbers for sizing

| Task | Per-stroke energy | Removal per stroke | Time (skilled, real) |
|---|---|---|---|
| Rough shave (drawknife, green spruce) | 40–80 J pull | 10–50 g (0.5–2 mm chip) | Shaft blank → round: 5–15 min |
| Finish shave (spokeshave) | 5–20 J | 0.5–3 g (0.05–0.2 mm) | +5–10 min with gauging |
| Hew to octagon (adze taps) | 10–40 J | 20–100 g scoop | 2–5 min per metre |
| Bore Ø25 × 100 mm (brace) | ~50 W × cranking | 4.9e-5 m³ total | ~15–30 s + chip clearing |
| Chop one cog mortise | mallet 5–15 J/blow | mortise 40×60×80 mm | 10–30 blows, ~1 min |
| Spring-pole turning a shaft | leg 50–100 W intermittent | Ø60→50 over ~10 passes | 10–20 min |

Shrinkage (green→seasoned): tangential 5–8%, radial 2–4%, axial ~0.2%
(Wood Handbook ch. 4) [M]. Green wood shaves and bores cleanly; seasoned
clogs and tears — the game should reward shaping green (it already
distinguishes green laws in the pack).

---

## 2. Prior work in games, engines and papers

### 2.1 Games and mods

| Game / mod | How it does shafts/gears/wood shaping | Verdict for Creëer |
|---|---|---|
| **Create** (Minecraft mod) | Shafts are 1-block axles; cogwheels snap-mesh at exact centre distances; rotation propagates through a stress network; belts are point-to-point. No tooth contact, no backlash, no wear. | Taken (ADR-0045): visible spinning shafts, auto-mesh, composability. Rejected: block grid, stress units, perfect mesh. Creëer's continuous 3D torque/inertia already supersedes it — but Create proves players *want* to compose drivetrains, which is the G3.1 loop. |
| **Teardown** | Voxel-brick solids; cutting separates 6-connected islands which fall under gravity. | Adapted (ADR-0046): island splitting over shared cell faces gives the same emergent separation without voxel blobbiness at 3 mm kerfs. Teardown's lesson: separation must be a *consequence* of the cut, never a script. |
| **Vintage Story / TerraFirmaCraft** | Blocky crafting: knapped tools, sawn planks, shaped items via GUI grids and recipes. Proportions/blockiness violate Creëer's art law; crafting is inventory conversion (LAWS 3/6 breach by our rules). | Rejected as a model; useful only as evidence that players accept slow methodical early-game tool progression. |
| **Medieval Engineers / Space Engineers** | Gears/rotors as rigid assemblies with authored ratios; blocks snap to grids. | Rejected: grid + authored ratio is the catalogue-part trap ADR-0045 refuses. |
| **Besiege** | Brace-built machines with free hinges/axles/wheels, torque from motors. | Taken in spirit: mount primitives on arbitrary frames, feel reaction loads. Besiege axles are ideal; Creëer's shaft twist/bearing drag is the realistic version. |
| **Stormworks** | Gearboxes/wheels from formula (ratio from teeth counts, torque curves). | Adapted: ratio-by-counting is right; formula-only (no shape) is not — Creëer derives ratio from the *made* wheel's measured pitch radii and counts (§4 S6). |
| **Valheim / Enshrouded** | Wood shaping is placing pre-shaped timber pieces; no material removal. | Rejected: violates "what you see is what is simulated" and law 3. |
| **Factorio** | Assembler recipes convert inputs to outputs off-screen. | Explicitly rejected by G3 (`docs/milestones/g3-plan.md:8`): no magic boxes. Factorio is the art-style reference only. |
| **BeamNG / physics sandboxes** | Beam-breakable everything; deformable beams with fracture. | Prior work for bonds: cohesive beam failure is the model ADR-0059 adapts (traction–separation), though Creëer derives bonds from cell faces, not a hand-authored beam net. |

### 2.2 Engines and papers

- **Sutherland–Hodgman clipping (1974) / Ericson, *Real-Time Collision
  Detection* §8.3** — exact convex clipping, the core of `crates/creeer_sim/src/solid/clip.rs`.
  Taken (ADR-0046). Deterministic `f64`, no manifold failure modes.
- **Atkins, *The Science and Engineering of Cutting* (2009); Franz
  (1958) chip types; McKenzie & Cowling (1971) √r edge law** — wood
  cutting force = fracture energy (`r_par/r_perp`, `tau`) + friction +
  edge-radius term. Already the basis of `MatterLaw` cutting fields and
  `edge_multiplier` (`calibration.rs:69-71`). A pull-shave is Franz
  Type I/II (splitting ahead) at low speed — same law, continuous feed.
- **Kováč et al. (2024), knife-through-wood forces 1.1–59.6 kN** — a
  hand edge never severs a section in one push; it chips incrementally
  (via `docs/research/tool-work-calibration.md` §3). Why shaving works:
  the chip is freed by splitting ahead, not by crushing through.
- **Eurocode 5 (EN 1995-1-1)** — section moduli of arbitrary polygons,
  joint embedment/peg laws. Taken (ADR-0046/0033): `slice_section`
  polygons feed both FEA sections and (proposed §4) gear pitch
  measurement.
- **Wood Handbook (FPL-GTR-190, chs. 4–5)** — shrinkage, friction bands
  (wood-on-wood 0.3–0.5 dry), strengths vs grain angle (Hankinson).
  Source of most pack numbers in `data/materials/engineering.ron`.
- **Gibson Surface Nets / Ju dual contouring (2002)** — rejected for
  discrete parts (ADR-0046): 1.5–2 cm voxels erase 18 mm planks and
  3 mm kerfs; SDF stays terrain-only.
- **Gear geometry (involute theory, ISO 6336)** — metal gear standards
  assume machined involute teeth at µm tolerances. Wooden mill gearing
  historically used *cycloidal-ish* profiles laid out by rule of thumb
  (cog tips rounded, gaps generous) — the *geometry* Creëer needs is
  "measured pitch radii + tooth count + backlash", not involute
  synthesis. The existing trapezoidal `spur_gear_contour` is fine as a
  *drawing guide* (the pattern the player saws toward); the simulation
  must read the *cut* result, not the guide.

**What others fake that we must not:** perfect mesh (Create), recipe
conversion (Factorio/Vintage Story), grid snapping as physics (SE/ME),
shape-free ratios (Stormworks). **What to copy:** Create's composition
joy, Teardown's emergent separation, Besiege's mount-anywhere frames,
Atkins/Franz sizing, Eurocode section/joint laws.

---

## 3. Mapping onto Creëer — what exists, what is missing

Verified by grep/read on this branch. "Exists" means production code with
tests on the `g3` line, not plans.

### 3.1 Exists and is load-bearing

| System | Where | Relevance to shafts/gears |
|---|---|---|
| Compound-convex solids, shape-is-truth | `crates/creeer_sim/src/solid/mod.rs` (`SolidBody{shape: Recipe\|Cells, material, density, grain, pith, revision, external}`), `clip.rs`, `shapes.rs`, `ops.rs` (`apply`), `section.rs` (`slice_section`, `CrossSection`) | A shaft blank is a `CurvedStem` recipe (20-sided, area-exact); a gear blank is a `Box`. Every cut turns it to cells; `slice_section` at a station gives the cross-section polygon — the measurement primitive for octagon→round checking and for gear pitch derivation. |
| One contact planner | `solid/work.rs:99` `apply_contact(SolidBody, MatterLaw, SolidHit, Contact)`; sizing in `solid/work/sizing.rs` (Auger→`Bore`, Chip, Toothed→bounded `Plane`, Wedge→`Cleave`/`Notch`/`Peel`, glance rules) | Drawknife/spokeshave/adze/chisel are all `Wedge(Edge)` contacts; brace is `Auger`; saw-to-size is `Toothed`. No tool-name branches (law 7 enforced: profile+geometry decide). |
| Contact profiles from held pieces | `crates/creeer_sim/src/items/contact.rs` (`ContactProfile::{Blunt,Wedge,Toothed,Auger}`, `WorkingEnd::{Toothed,Auger,Point}`, `profile_of`) | A made drawknife's head piece with an `Edge` *is* a drawknife contact; a brace's `WorkingEnd::Auger` *is* a bore. Tools are items (W3-4, ADR-0046 addendum): catalogue spawn = recipe (`data/tools.ron`, `Recipe::item`). |
| Material law per material | `data/materials/engineering.ron` `law{...}` rows; `Densities::law`; `data/friction.ron` pair table | Green spruce/pine/birch/oak laws carry `g_split`, `r_par/r_perp`, `tau`, `u_saw/u_bore`, Hankinson strengths — everything shaving/boring sizing reads. Wood-on-wood μ=0.5, steel-on-wood μ=0.3 already in the table. |
| Cohesive bonds + external bonds | `solid/bonds.rs`, `bonds_tick.rs`; `Fastener::law` → Eurocode-5 `JointLaw` (`data/fasteners.ron`: nails, 25 mm peg, bast lashing) | Cog-in-mortise = internal cells of rim solid + external peg/wedge bonds; shaving-horse clamp = external bond whose capacity is foot force × lever. Chip-out on sever (`chip_out::release`) already frees the chip between two cuts. |
| FEA for built structures | `creeer_building::assemble`, `Section` from `slice_section` (W3-10); Timoshenko beams, plastic hinges | Shaving horse, lathe frame, spring pole are built structures; a shaft in service is a beam element whose section follows its cuts (re-sliced every blow, W3-10). |
| Mech primitives + drivetrain solver | `crates/creeer_sim/src/mech_world/` (`MechKind×8`, `topology.rs` island rebuild on `dirty` only, P4); `crates/creeer_mech/src/drivetrain.rs` (`Element::{Shaft,Gear,Belt,Clutch,Bearing,Planetary}`, energy ledger, heat) | Bearings/posts/shafts/gears/belts/cams/saws exist as *mounted primitives*. The solver is deterministic `f64`, islands rebuilt only on edit — the perf shape §4 needs. |
| Extruded ideal contours (visual + guide) | `crates/creeer_render/src/extrude_shapes.rs` (`spur_gear_contour`, `saw_blade_contour`, `cam_lobe_contour`, `grooved_pulley`), `extrude.rs` (`extrude_polygon`, `revolve_profile`); client cache `mech_meshes.rs` | The *drawn* gear. Today the mesh comes from the ideal contour, not the cut solid — §4 S6 closes this by meshing the solid's cells (LAWS 4). |
| Drafting + radial pattern guide | ADR-0044 (Folio, staking, snapping to in-world aids); `crates/creeer_building/src/carve_pattern.rs` (`CarvePattern::gear_guide/cam_guide/wheel_guide`, `full_contour`) | The paper pattern the player scribes onto the blank and saws toward. Guide only — by law 8 it may guide placement because it exists in the world; it must never *be* the gear. |
| Powered saw/cam contacts | ADR-0062 (`MechKind::Saw/Cam` emit `Contact`s into `apply_contact`); server `mech_saw.rs` | Precedent: a machine motion source feeding the one planner. A lathe spindle is the same pattern (§4 S4). |
| Measuring tape (client) | G3.0 (`docs/milestones/g3-plan.md:30`) | Exists as a readout aid; physical calipers (§4 S3) are the in-world-tolerance version — complementary, not a replacement. |

### 3.2 Missing (gap list — each becomes a plan step)

1. **Pull-shave sizing.** Grazing wedge contacts on fresh wood glance
   (`sizing.rs:190-201: "glanced off the surface"`); on bark they peel
   bark only (`sizing.rs:176-187`). There is no shallow continuous
   scrape of sapwood that follows a drawknife stroke. *This is the
   single blocker for hand shafts.*
2. **Shaving tools as recipes.** `data/tools.ron` has 4 rows (pick,
   shovel, axe, bow saw). No drawknife, spokeshave, adze, brace, auger
   bit, spoon bit, caliper. Each is data (a `Recipe` row + piece sizes)
   once (1) exists — no new code paths.
3. **Shape-derived mech recognition.** No code converts a cut solid
   (cells, `slice_section` polygons, material) into `Element::Gear`
   ratio/efficiency/backlash or `Element::Bearing` drag. `MechKind`
   densities/efficiency/backlash are constants in `types.rs`/`topology.rs`
   (LAWS 2 breach, audits). The mounted-primitive mounting UI
   (`Tab` palette, ADR-0045) also presupposes catalogue parts.
4. **Cut-solid meshing for mech parts.** `mech_meshes.rs` draws ideal
   contours. A hand-cut gear must draw its actual cells (LAWS 4: drawn
   = simulated). `SolidBody` cells already mesh for logs/stems
   (`solid_view`); mech parts need the same path.
5. **Mortised-cog / lantern assemblies as bonded solids.** Rim + cogs +
   hub + spokes are today one ideal `Gear` mesh. The real article is
   several solids joined by peg/wedge external bonds (JointLaw exists;
   the *assembly* construction — mortise chopped by wedge contacts into
   the rim solid, cog solid seated, peg driven — is player actions on
   existing systems, but needs a play scene to prove it and recognition
   (3) to run it.
6. **Reciprocating lathe composition.** No treadle/spring-pole play
   scene; the spindle-as-contact-source pattern exists for saw/cam
   (ADR-0062) but no lathe spindle emits wedge contacts under a held
   chisel. P4 island rebuild already handles topology edits.
7. **Tallow as material + greased pair friction.** No tallow row in
   `data/materials/engineering.ron`; no greased wood pair in
   `data/friction.ron`. Bearing/gear drag constants (§3.1) are unloaded
   placeholders.
8. **Moisture/shrinkage.** Green→seasoned shrinkage is not simulated
   (recorded limit). Shafts shaped green will not shrink in-game; see
   open questions (§6) — G3.1 can ship without it if shaping is framed
   as "shape dry-ish, or accept oversize", but the wheelwright sequence
   (§1.2 step 6) wants it eventually.

### 3.3 What must stay generic (law 7 guardrails)

- No `is_drawknife` / "shaving mode" / "turning mode" branches anywhere.
  Sizing reads `ContactProfile`, aim/edge vs grain, surface tag, law.
- A gear's name ("12-tooth cogwheel") is a *description* computed from
  measured shape+material for display only (law 7). Logic reads pitch
  radii, tooth count estimate, backlash, pair friction — numbers, not
  kinds.
- The lathe is bodies + bonds + belt; the shaving horse is bodies +
  bonds. If a step needs a new `MechKind`, it is wrong: compose.

---

## 4. Implementation plan (ordered, one branch each)

Each step: files, data, physics model + equations, tests that fail first,
perf budget (worst server tick 5 ms on the dev machine; typical 2–3 ms),
save/protocol impact. Steps are sized for one agent branch each and land
in order; S6 is the only step allowed to touch `mech_world` topology
numbers. All steps gate on `cargo xtask fast` + the named play scene.

### S0 — Data: shaving/boring tool recipes + tallow (no new code paths)

- **Files:** `data/tools.ron` (new `Recipe` rows: drawknife, spokeshave,
  adze, brace, auger bits Ø10/16/25, spoon bit Ø20, calipers);
  `data/materials/engineering.ron` (tallow row: ρ≈900 kg/m³, melt ~45 °C,
  `law` with low hardness; greased pairs in `data/friction.ron`:
  wood/tallow/wood handled by a tallow film body — pair rows
  `(spruce_green, tallow)`, `(oak_green, tallow)` etc. μ≈0.12 [E band
  §1.5]); `data/models/models.ron` entries if authored meshes are wanted
  (spawned tools currently draw as haft+head parts, ADR-0046 W3-4 limit —
  acceptable for G3.1).
- **Physics:** none new. Recipe sizing already solves piece radii from
  law densities (`Recipe::item`, W3-4). Edge data: drawknife edge
  ~250 mm × ~22° × tip 20 µm; spokeshave 55 mm × 28° × 15 µm (honed);
  adze 90 mm curved (approximated straight edge 90 mm × 35°); auger
  `WorkingEnd::Auger{radius, pitch}` (pitch = lead-screw feed 4 mm/rev).
- **Tests (fail first):** made-up-material style: spawn each recipe via
  `Command::HandTool`, assert mass/gyration vs the row (the existing
  `tools.rs` equivalence harness pattern); validator accepts new rows
  (`creeer_tools validate`).
- **Perf/save/protocol:** none (data only; content hash covers it).

### S1 — Shallow pull-shave in `apply_contact` sizing (the core step)

- **Files:** `crates/creeer_sim/src/solid/work/sizing.rs` (new sizing
  branch), `work/calibration.rs` (named process constants with units),
  `solid/work_tests*.rs` (tests). Optionally `ops.rs` if a bounded
  shallow `Plane` kerf needs a thinner-slab path (it already supports
  arbitrary `kerf` + `PlaneExtent`).
- **Model.** A wedge contact whose aim is near-tangent
  (`|aim·normal| < 0.5`, i.e. pulling along the surface) on a **fresh
  wood face** (not bark) sizes a bounded shallow plane cut:
  - Chip thickness `h` from energy: the stroke's fracture+ friction cost
    per unit volume is `u_shave = g_split·(2/h_eff) + τ·μ`-style Atkins
    balance. Pragmatic calibrated form (fitted jointly, labelled as in
    `calibration.rs`): removed area `A = E_useful / (g_split·k_f + τ_par·l)`
    … — simpler and defensible: reuse the existing specific-energy form
    `V = E_useful / u(θ)` with `u_along = law`'s Atkins `r_par`-derived
    gross energy (pack `r_par` ≈ 30 J/m² green spruce is the *net*
    separation work; gross measured shaving ≈ 5–15 MJ/m³ including
    friction [E band §1.2]). Set `u_shave` in the law as a fraction of
    `u_saw` (0.1–0.25, fitted) so no new material field is needed in
    G3.1; record the fit. Depth `h = V / (engaged_edge × stroke_len)`,
    clamped `[0.3 mm, 3 mm]` per pass (below 0.3 mm the dust floor in
    §0.2 governs; the clip's `removed_volume` accounting still conserves
    mass to chips/dust).
  - Engaged edge = existing `engaged` logic (`sizing.rs:262-269`).
  - Kerf = bounded `Plane{kerf: h, extent: stroke patch, surface:
    CutWood}` along grain when `grain_align` high, else the wedge path
    (cross-grain scraping still notches — correct: you cannot shave
    across end grain with a drawknife either; it tears).
  - Bark peel branch stays first for `FaceSurface::Bark`.
  - Glance branch stays for fresh faces at *steep* incidence with low
    energy; shave branch requires `energy > 0` and tangent aim — a
    light tangent tap shaves nothing (depth→0, no minimum, per
    ADR-0048's no-floor rule).
- **Tests (fail first, player-action style per LAWS 12):**
  - T1: drawknife pull (tangent, 40 J, along grain) on a green spruce
    shaft blank removes 0.4–2.5 mm over the patch; mass = removed chips
    (`removed_m3` + chips = before−after to 1e-9).
  - T2: same contact cross-grain (aim ⊥ grain) does **not** shave a
    clean plane (notch/tear path or refusal) — grain decides, no mode.
  - T3: spokeshave finishing pass (55 mm edge, 10 J) removes ≤0.3 mm;
    200 passes keep cell count ≤ `MAX_VISUAL_CELLS` after coalescing and
    volume monotone decreasing (no resurrection).
  - T4: octagon sequence: 8 plane kerfs at 45° on a round blank leave a
    measurable octagon via `slice_section` (area within 2% of analytic
    octagon); 16 further shaves bring the section's radial variance
    < 0.5 mm. *This test is the milestone in miniature.*
- **Perf:** one bounded plane clip per stroke; ADR-0046 measured
  `< 50 µs` per clip. Stroke rate ≤ 2/s. Budget impact < 0.2 ms worst
  tick. Save: cells already saved (`SOLI`); no format change.
  Protocol: none (reuses `Strike` → `Contact`).

### S2 — Holding work: shaving horse as built structure + clamp bond

- **Files:** play scene + tests only if the bond already expresses it;
  else `crates/creeer_building` joint law for a *clamp* bond kind is
  **not** added — reuse: treadle jaw is a body; workpiece held between
  jaw bodies by contact friction (physics bodies) + a `Bond` whose
  capacity derives from foot force. Server: `world/` holding code only
  if the treadle needs foot-force coupling (player stands on treadle →
  `sim::carry`/hands path already applies body weight to held things).
- **Model:** clamp force `F_clamp = F_foot × lever_ratio` (lever from the
  built geometry: jaw pivot distances, read from part positions — no
  constant). Pull resistance `F_pull ≤ μ_pair × F_clamp` (pair from
  `data/friction.ron`). If the drawknife pull exceeds it, the blank
  slips in the jaws (visible, physical) instead of cutting — the player
  presses harder or re-seats. No "clamped" flag.
- **Tests:** blank in horse, 60 J pull cuts (T1 through the horse);
  same pull with no foot pressure slips (blank moves, removal ≈ 0);
  treadle released → blank falls free.
- **Perf:** one extra bond + contact pair; negligible. Save: bonds
  already in `SOLI` external list.

### S3 — Gauges and calipers as held solids (measuring without HUD numbers)

- **Files:** `data/tools.ron` (caliper recipe: two legs + hinge piece,
  S0); client/server aim read path only if gap display needs it — the
  *reading* is the player's eyes: jaws closed on the shaft, gap visible
  where they don't touch. **No numeric readout in survival** (law 8);
  the existing client tape measure stays a creative/debug aid.
- **Model:** calipers are an `Item::Made` whose two leg pieces rotate
  about a hinge bond; squeezing the legs (`hold`/`turn` player actions)
  closes the jaws on the workpiece; contact stops them. The player
  transfers the setting to the next station (thickness is carried by the
  hinge friction — a real caliper's memory). A *gauge stick* (notched
  stick) is a single piece with a notch at shaft diameter: go/no-go by
  fit. Both are pure geometry reads over `SolidBody` cells via the
  existing raycast (`SolidHit`) — implement as test-visible functions in
  `sim` (`measure_across(solid, axis, station) -> f64` computed from
  `slice_section` extents) used by *tests and physics*, never rendered
  as a number in survival.
- **Tests:** octagon blank: `measure_across` at corner stations reads
  max, at flat stations reads min, spread = octagon corner-to-flat
  (≈0.08·R); after S1 finishing passes spread < 0.5 mm at 4 stations.
  Caliper item: hinge closes to shaft Ø and holds setting when carried.
- **Perf:** `slice_section` is O(cells); called on player action, not per
  tick. No protocol change (measurement is local read of replicated
  shape; the *setting* lives in the item's bond state, saved with items).

### S4 — Boring mortises with brace (auger + spoon bit)

- **Files:** sizing already exists (`sizing.rs:56-81`: `Auger` profile →
  `Bore{radius, depth=E/(π r² u_bore), sides:16}` clamped ≤0.25 m/pass);
  needs: brace recipe (S0), crank drive supplying energy per turn
  (player holds brace, `turn` action rotates; server converts crank
  angle × resisting torque `τ = u_bore·A·pitch/(2π)` … actually energy
  per rev `E_rev = u_bore · πr² · pitch`; torque `τ = E_rev/(2π)` —
  green spruce Ø25, pitch 4 mm: E_rev ≈ 15e6 × 4.9e-4 × 0.004 ≈ 29 J/rev,
  τ ≈ 4.7 N·m — comfortable, matches §1.1), chip clearing (existing
  `removed_volume` → chips; auger lifts its own chips in reality — in
  game they fall from the hole mouth, fine).
- **Model fixes:** (a) spoon bit: `Auger` profile with larger pitch and
  no lead screw — feed is player push, hole axis wanders with aim
  direction (already `axis: into`); (b) bore depth clamp 0.25 m/pass is
  per *contact*, and a brace turn is many contacts — fine;
  (c) 16-sided bore in a 50 mm shaft with `MIN_CELL_VOL` dust floor:
  Ø25 bore walls are exact planes; corner dust ≤ 2×`MIN_CELL_VOL` per
  ADR-0052 — acceptable, record it.
- **Tests:** brace Ø25 into rim blank: 30 rev-equivalents bore 100 mm ±10%
  (energy accounting), hole accepts a `peg_25` bond at JointLaw capacity;
  spoon bit at 30° off-axis bores an angled mortise that a straight auger
  refuses by geometry (axis check), proving two bit geometries differ
  physically, not by mode.
- **Perf:** bore clip = 16 half-space clips; measured-class ~100 µs.
  Crank contacts ≤ 2/s. Save/protocol: cells in `SOLI`; no change.

### S5 — Cog wheel and lantern pinion as bonded-solid assemblies (player-built)

- **Files:** no new sim systems expected. Construction is player actions:
  rim from lofted curved segments (existing `CurvedStem` segments bent?
  — if rim segments need curved boxes, that is `SolidBase` data, not new
  code: a rim segment is a `Box` placed on the circle, joined by peg
  bonds); mortises chopped by wedge contacts (S1/T4 machinery);
  cogs seated + wedged/pegged (JointLaw); lantern: two disc solids
  (`CurvedStem` short rings or `Box` discs — discs need a cylinder-ish
  base: use a short 20-sided `CurvedStem` with 2 rings, existing) +
  stave solids (short cylinders) between, pegged through discs.
- **Model:** all joints are external bonds (pegs/wedges) with Eurocode-5
  laws from `data/fasteners.ron` + new cog-peg rows if needed (S0-style
  data). A cog under overload shears/slips at its bond before the rim
  splits (bond `t_peak` from Hankinson at grain angle, ADR-0059) —
  failure order by numbers, not script.
- **Tests:** build a 12-cog wheel + 6-stave lantern in a play scene by
  driving `Strike`/`Join` actions only; assert: mass = sum of parts +
  chips to 1e-9; pull a cog radially → its bond fails, wheel otherwise
  intact and still one solid-component set minus that cog; lantern
  stave count/radius read back by S6 recognition.
- **Perf:** assembly = N solids (rim segs + cogs + hub ≈ 20 bodies);
  each ≤48 cells. Island/bond tick gating already recorded
  (`future-improvements`: gate by wake/near/loaded). Save: `SOLI` per
  solid + bonds — existing.

### S6 — Shape-derived drivetrain recognition (close the ADR-0045 promise)

The milestone step. Replaces constants with measurements.

- **Files:** `crates/creeer_sim/src/mech_world/topology.rs` (recognition
  on `dirty` rebuild), `types.rs` (delete invented densities from
  `MechKind::inertia()` — inertia from the solid's `mass_properties()`);
  `crates/creeer_mech/src/drivetrain.rs` (solver unchanged — slots exist);
  client `mech_meshes.rs`/`mech_view.rs` (draw cells, §3.2.4);
  `data/friction.ron` (greased pairs, S0).
- **Recognition (on topology rebuild only, P4):** for a mounted solid
  whose cells are coaxial with a shaft node:
  1. **Axis + stations:** shaft axis from the mount; slice sections at
     ≥3 stations along the face width (`slice_section`).
  2. **Pitch radii + tooth count:** from the slice polygon's radial
     profile r(θ): root radius `r_root` = 5th percentile, tip `r_tip` =
     95th, pitch `r_p = (r_tip + r_root)/2` (trapezoidal wooden teeth;
     involute pitch reading would need the true pitch point — the
     midpoint estimator is within the mm backlash budget, §1.5).
     Tooth count `N` = number of radial-profile peaks (autocorrelation
     or peak counting on r(θ) sampled at 4N_rev points; robust for
     trapezoidal cogs and round staves alike: a lantern's staves read as
     N=q cylindrical lobes at pitch radius, tips = stave surface).
     Ratio between wheels a,b: `ω_b/ω_a = -N_a/N_b` (external mesh) —
     *counted*, not declared.
  3. **Mesh eligibility (replaces GEAR_MESH_TOL constant):** centre
     distance `d` vs `r_pa + r_pb`: mesh if `d ∈ [r_pa+r_pb-2mm,
     r_pa+r_pb+3mm]` (oversize = backlash allowance §1.5) and faces
     overlap axially. Outside → no mesh (wheels visibly don't engage —
     the player moves a bearing post). Backlash (rad at b) =
     `(d - (r_pa+r_pb) + clearance)/r_pb` clamped ≥0.002 rad, fed to
     `Element::Gear{backlash}` (solver already turns free within play
     and clunks at flanks, `drivetrain.rs:43-45`).
  4. **Efficiency:** from pair friction at the pitch point:
     `η ≈ 1 - μ_pair·k_slide` with `k_slide` ≈ 0.25 (sliding/rolling
     mix for wooden cog-on-lantern [E band §1.4: dry μ=0.4 → η≈0.90;
     tallowed μ=0.12 → η≈0.97]) — one named process constant with unit
     and source, in `calibration` style, *replacing* the fixed 0.96.
     Tallow film body between the wheels changes the pair automatically.
  5. **Bearing drag:** journal radius `r_j` and radial load `N` (from
     host structure reaction, already computed) → Coulomb
     `τ_c = μ_pair·N·r_j`, viscous from film shear `τ_v = η_film·N·r_j²/
     h_film · ω`-form with film thickness `h` from the tallow body
     (fallback dry values when no film). Replaces 0.03/0.12 constants.
  6. **Shaft twist:** `Element::Shaft{stiffness: G·J_p/L}` with `G` from
     the shaft material's law (`g_par`/E/2(1+ν) — pack carries
     `shear_modulus`), `J_p` from the sliced section's polar moment
     (exact polygon, `section.rs`). Replaces 6000 N·m/rad.
  7. **Inertia/balance:** `mass_properties()` of the actual cells
     (unbalance from a mis-cut cog *is* in the tensor — a wheel with one
     short cog wobbles in the solver, and the mesh draws it). This is
     G3.1's "cut path affects friction/balance" made literal.
- **Tests (fail first):**
  - T-mesh: two hand-cut wheels (S5 scene) at counted ratio mesh and
    transmit torque at measured η within band; centre distance +5 mm →
    no mesh (gap visible); +2 mm → mesh with backlash (free play tappable
    by hand crank, clunk at flank).
  - T-tallow: same pair dry η∈[0.85,0.93]; with tallow film body
    η∈[0.94,0.99] and bearing drag drops ≥2×.
  - T-balance: wheel with one cog 5 mm short shows CoM offset in
    `mass_properties()` and a once-per-rev torque ripple in the
    drivetrain ledger; symmetric wheel: none.
  - T-jam: cyclic 3-gear loop that jams (existing `three_gear_loop_jams`
    lineage) still handled (brake clutch path unchanged).
- **Perf:** recognition runs on `dirty` rebuild only (P4): slicing
  ~3 stations × ~20 solids × O(cells) ≈ low ms one-off, amortised;
  steady tick unchanged (solver islands). Worst tick duringMount/edit
  must stay < 5 ms: cap recognition work (≤64 solids/rebuild, else
  defer to next tick — record if hit). **Save:** derived parameters are
  rebuilt from saved cells on load (deterministic) — *no new save
  section*. **Protocol:** `MechSpec` wire keeps `MechKind` as spawn
  encoding; derived params recomputed both sides from replicated cells
  (bit-identical `f64` path) — if client/server derivation can diverge,
  send the derived tuple instead; decide in-branch with a byte-exact
  test (protocol bump only then, in that branch).

### S7 — Reciprocating lathe (accelerator, after hand finishing works)

- **Files:** play scene composing S2 horse-structure idioms + belt +
  a spindle contact source modelled on ADR-0062's saw/cam emitters
  (`crates/creeer_server/src/world/mech_saw.rs` pattern): new emitter
  sends `Contact{Wedge(chisel edge), energy = tool_force × surface_speed
  × dt}` at the tool rest point when the workpiece surface passes under
  the held chisel on the drive stroke.
- **Model:** treadle lever + spring pole (FEA beam) + cord belt
  (`belt_capacity` capstan already in solver) → workpiece angular speed
  oscillates; cut only when `ω·r` and chisel bite align (wedge sizing
  decides; on return stroke the relative surface velocity reverses and
  the bite term refuses — physics, no stroke flag).
- **Tests:** shaft blank on lathe: 20 drive strokes × chisel contact
  rounds a station by ≥2 mm (S1 sizing through a moving workpiece);
  return strokes remove ~0; cord slip under overload (belt capacity)
  stalls turning visibly.
- **Perf:** one contact/stroke; belt/shaft elements already islands.
  Save/protocol: none new (bodies/bonds/belts saved as today).

### Ordering rationale

S0→S1→S3 is the playable core (make a shaft by hand, 1–2 min). S2 makes
it comfortable. S4 (mortises) + S5 (assemblies) make the wheel. S6 makes
the wheel *run as made* — the G3.1 payoff. S7 is polish/acceleration.
Each step's tests drive the world through player actions only (LAWS 12).

---

## 5. Player experience

**The loop (~90 s for a first shaft, faster later):**
1. Fell/saw a billet (existing loop), seat it in the shaving horse
   (built in G2 style from stood parts — S2), treadle clamped by standing
   on it.
2. Pull the drawknife: each pull is a 0.7–1.2 s two-handed stroke
   (player drives `Wedge` contacts along the blank; the aim *is* the
   stroke direction). Chips fly along-grain; the octagon facets from the
   hewing stage catch light differently — progress is *visible geometry*,
   never a percentage (law 8). Sound: the shave's tearing hiss vs the
   adze's thunk, from the same material-sound system as felling.
3. Rotate the blank, repeat. At ~16-gon the player swaps to the
   spokeshave for finishing pulls (shorter, lighter contacts — §1.2).
4. Step off the treadle, pick up calipers (S3): jaws close on the shaft;
   a high spot leaves a visible gap at one jaw, a low spot falls through.
Transfer the setting station to station; two or three more pulls per
station until the caliper feels equal all round. *That* is the "true"
moment — felt, not read out.
5. Bore the centre hole with the brace (S4: crank turns meter depth),
   fit the shaft to its bearing posts, grease the journal with tallow
   (rub a tallow lump — a `Bulk`/solid contact lays the film body).

**Gear loop:** scribe the paper gear pattern (ADR-0044 Folio, staked
guide — allowed aid) onto a slab, saw toward the ink (existing `Toothed`
contacts), bore the centre, fit cogs into mortised rim (S5). Mount on
posts, bring the lantern pinion to mesh: if centres are 2 mm oversize it
meshes with playable backlash you can *feel* by rocking the crank —
clunk-clunk across the play, then drive. Dry, it squeals and runs hot;
tallow it and it quiets (S6 efficiency/drag from the film). One short
cog from a careless saw stroke shows up as a once-per-rev thump and a
wobble — the player re-cuts that cog (it's a separate pegged piece:
knock it out, fit a new one). *Replaceability is the satisfaction.*

**Feedback without magic:** chip size/colour, facet light, caliper fit,
squeal vs hush, crank feel (backlash clunk, bearing drag), visible
wobble, tallow smear. Nothing numeric in survival. Creative mode may
show the derived gear params (debug view, clearly apart — LAWS 6).

**Why 1–2 minutes is right:** §1.2 real times are 15–30 min; the game
compresses by stroke generosity (S1 removes 0.8–2 mm/pass roughing vs
real 0.5–1 mm, cadence ~1 stroke/s vs real ~0.5) — a ~10× time
compression that still *reads* as methodical work. The G3 plan's
"~1–2 min per log/cog by hand" (`g3-plan.md:46`) is the target; S1 test
T4's numbers are tuned to land there (count strokes to round in T4;
assert 40–120 strokes for a 1 m Ø65→50 shaft).

---

## 6. Risks, open questions, deferrals

**Risks**
- *Cell floor vs finishing passes* (§0.2): sub-0.3 mm shaves become dust.
  Mitigation in S1 (≥0.3 mm passes, dust conserved). Watch cell-count
  growth over 200-stroke scenes (T3).
- *Recognition robustness* (S6): peak-counting tooth numbers from a
  badly mis-cut wheel must degrade to "no mesh" (safe), never to a wrong
  ratio that winds up the solver. Jam handling exists; keep it.
- *Bearing/shaft constants*: S6 replaces tuned placeholders with derived
  numbers — expect play-feel regressions; the derived values are *more*
  correct (177 vs 6000 N·m/rad twist, §1.4) but the showcase scenes were
  tuned around the placeholders. Re-tune scenes, not laws, if needed.

**Open questions for the user (decide before S1/S6):**
1. Moisture/shrinkage in G3.1, or shape-dry-only? (Green shaping without
   shrinkage is a visible simplification; full moisture is a sim system.)
   *Recommended: defer moisture (recorded limit); shape green, play dry —
   revisit with G3.2 heat work.*
2. S6: if client/server shape-derivation can diverge, send derived gear
   params on the wire (protocol bump) or force full-shape sync?
   *Recommended: derive both sides, byte-exact test; bump only if it
   fails.*
3. Hand-shaft time target: is ~1–2 min/shaft (§5) the right feel, or
   faster (30 s, more Create-like)? *Recommended: keep 1–2 min roughing
   incl. gauging; finishing passes optional for bearing fits.*
4. Tallow film as a physical thin body (S6 step 4–5) vs pair-friction
   modifier keyed on contact with a tallow lump? *Recommended: thin
   body — one friction law, no flags (law 7).*

**Defer (record in `docs/future-improvements.md` when lifting):**
- Moisture content + shrinkage (Q1).
- Gear flank wear-in/exact involute layout (S6 uses midpoint pitch +
  counted teeth; wear is Archard-at-mesh, cosmetic until dry-running).
- Powered rotary lathe with flywheel (S7 is reciprocating only).
- Metal gears/bearings (G3.2 casting; recognition must read them too —
  isotropic laws already in pack, no special case).
- Scroll-saw/carve-jig close-up UI beyond existing staking aids.

---

## Appendix A — Code landmarks (verified on this branch)

- Contact path: `crates/creeer_sim/src/solid/work.rs:22-36` (`Contact`),
  `:99` (`apply_contact`); sizing `solid/work/sizing.rs:27` (`plan`:
  Auger :56, Chip :87, Toothed :125, Wedge/Cleave/Notch/Peel :154-291);
  process constants `solid/work/calibration.rs` (`SEVER_PRESSURE_RATIO`,
  `BLOW_TRANSFER`, `edge_multiplier`).
- Solids: `solid/mod.rs:46-53` (`MAX_PHYSICS_HULLS` 8, `MAX_VISUAL_CELLS`
  48, `STEM_SIDES` 20); `solid/clip.rs:9` (`MIN_CELL_VOL` 5e-7);
  `solid/ops.rs:23` (`SLIVER_VOL` 2e-6), `:29` (`apply`:
  Wedge/Plane/Peel/Bore/Sever); cuts enum `solid/mod.rs:96-137`.
- Tool profiles: `crates/creeer_sim/src/items/contact.rs:31-47`
  (`ContactProfile`), `:7-22` (`WorkingEnd`); recipes `data/tools.ron`
  (4 rows today).
- Materials/friction: `data/materials/engineering.ron` (`law` rows:
  spruce_green `u_bore` 15 MJ/m³, `g_split` 250 J/m²; oak_green 28/300);
  `data/friction.ron` (wood–wood 0.5, steel–wood 0.3).
- Joints: `data/fasteners.ron` (`peg_25` Ø25, peak slip 10 mm);
  Eurocode-5 `JointLaw` (ADR-0033).
- Mech: `crates/creeer_sim/src/mech_world/types.rs:19-48` (`MechKind×8`,
  `:52-89` invented-density inertia); `topology.rs:11-25` (mesh tol
  0.035 m, bearing/shaft constants), `:303-309` (gear η0.96/backlash
  0.01); solver `crates/creeer_mech/src/drivetrain.rs:33-80`
  (`Element`), `:85` (`belt_capacity`); grip/backlash
  `crates/creeer_mech/src/elements.rs`, `grip.rs`.
- Ideal gear contours: `crates/creeer_render/src/extrude_shapes.rs:10`
  (`spur_gear_contour`); paper guide
  `crates/creeer_building/src/carve_pattern.rs:46` (`gear_guide`).
- Powered-contact precedent: ADR-0062; saw/cam emitters in server
  `mech_saw.rs` (via `SawHit`/`CamStrike`, `mech_world/types.rs:212-233`).

## Appendix B — Sources

Real craft & wood science:
- USDA Forest Products Laboratory, *Wood Handbook* (FPL-GTR-190):
  ch. 4 (moisture/shrinkage, friction), ch. 5 (strength/Hankinson).
  https://www.fpl.fs.usda.gov/documnts/fplgtr/fplgtr190/chapter_04.pdf
- Drew Langsner, *The Shaping Room Handbook* (Countryline) — shaving
  horse, drawknife/spokeshave practice, octagon method.
- R. A. Salaman, *Dictionary of Tools* — drawknife, spokeshave, adze,
  brace bit patterns and dimensions.
- Lucas & Wailes, millwright/windmill gearing literature — cog wheels,
  lantern pinions, tallow practice, centre-distance practice.
- Museum of English Rural Life (Univ. of Reading) collections —
  shaving horse and lathe examples.
  https://www.reading.ac.uk/merl

Cutting science (as already pinned in-repo):
- `docs/research/tool-work-calibration.md` (swing energies, Franz/
  McKenzie anchors, steel/stone ratios) and ADR-0048; Atkins (2009);
  Kováč et al. (2024) knife forces.

Engines/games surveys: ADR-0045 Prior work (Create, Besiege/KSP,
classical machine design); ADR-0046 Prior work (Sutherland–Hodgman,
Teardown, Surface Nets, Eurocode 5); `docs/research/unified-matter-prior-work.md`
(bond graph, costs).

Standards: EN 338 (timber strengths), EN 1995-1-1 (Eurocode 5 joints),
ISO 6336 (metal gearing — cited as the *contrast* for wooden practice).

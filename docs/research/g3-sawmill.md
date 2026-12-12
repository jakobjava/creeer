# G3.1 phase 4b — the first powered sash sawmill (water or wind driven)

- **Status:** research only (2026-12-12). Nothing is built yet. This document is the
  survey an implementation branch starts from; it follows `LAWS.md` (which overrides every
  other document), `plan.md` Phase B principle 14, `docs/milestones/g3-plan.md` G3.1
  phase 4, `ARCHITECTURE.md` §1–§2, and ADR-0045/0046/0049/0062.
- **Scope:** the historical up-and-down ("sash", "gate", "muley" in its lightest form)
  sawmill as the first *survival-built* powered lumber machine: Cornelis Corneliszoon's
  1593/1594 wind sawmill and the Zaanstreek mills that followed, New England water
  sawmills (flutter wheel → overshot wheel → turbine), the crank-and-pitman drive, the
  ratchet-fed log carriage, blade tension frames, wooden gearing (cog wheel, lantern
  pinion, wallower), waterwheels and wind sails as prime movers, and what breaks.
- **The decision in one paragraph:** Creëer already has almost everything this machine
  needs as *generic* systems — a drivetrain solver (`creeer_mech`), eight mounted
  primitives (`creeer_sim::mech_world`), one contact-work pipeline
  (`apply_contact`) that the powered circular saw and trip hammer already feed, and
  blade-element rotor torque for wind. A sash mill must **not** be a new "sawmill"
  machine, block, recipe or mode (LAWS 1, 7; ADR-0046). It is assembled from player-built
  matter — frame, gate, blade, pitman, carriage, wheels, gears, flume or sail stock —
  driven by **four small generic extensions**: (A) a prismatic (linear) drivetrain
  coordinate coupled to a crank by an exact crank-slider constraint, so rotation can
  reciprocate a gate; (B) face/lantern gear-mesh detection between perpendicular shafts
  (the wallower), reusing the existing gear element; (C) a flow-at-the-rotor sample
  (river/flume/wind) plus a bucket-rotor torque law, so overshot and undershot wheels
  are built shapes, not placed blocks; (D) a line-edge powered contact (the blade is a
  reciprocating edge line, fed by the carriage only on the blade's return stroke) whose
  resisting torque is computed from the workpiece's sawing specific energy, so feed
  rate, stall and dust all follow from the wood and the water/wind path that drives it.
  The carriage itself is a wheeled body on rails advanced by a player-built pawl and
  ragwheel (or, if a spike shows physical pawls are too jittery at 60 Hz, the same
  pawl-and-wheel geometry solved as a reduced intermittent constraint — never a
  "feed-rate" setting). Everything else — guide straightness, blade rake, gear ratios,
  belt slip, stalls, broken cogs — emerges.

A note on words, because LAWS law 7 is enforced by `cargo xtask fast`: the historical
vocabulary in this document ("sawing", "bucking" is not used, "sash", "gate") is prose
for the reader. **Implementation identifiers must not contain** `fell`, `buck`, `limb`,
`knap`, `lumber`, `carve`, `chop`, `rive`, `quarry` or `debark` as a substring — that
also traps innocent names (`buckle` contains `buck`). §5 proposes code names that pass
the check. The banned-words rule applies to simulation/server identifiers, not to this
markdown file, but the implementing branch should keep the discipline everywhere so the
research can be lifted into code verbatim.

---

## 1. The real thing

### 1.1 What the machine is, and why it appeared when it did

A sash sawmill is a **frame saw driven by a prime mover through a crank**. A thin,
wide, toothed steel blade (a "millsaw") is stretched vertically in a rectangular wooden
frame — the *sash* or *gate* — which slides up and down in guides. A crank on a rotating
shaft, connected to the gate by a long wooden link (the *pitman* or *connecting rod*),
turns rotation into reciprocation. The log lies horizontally on a wheeled *carriage*
that runs on rails and feeds the log slowly into the blade's plane; the feed advances
only while the blade is on its non-cutting (rising) stroke, so a board is separated one
stroke's worth of thickness at a time. One blade makes one cut per pass of the carriage;
the carriage runs back, the log is shifted sideways by one board thickness (the
*setworks*), and the next board is cut. Multi-blade "gang" gates (Britannica notes log
frames with 4 to 50 vertically reciprocating blades splitting a log into boards at one
pass) came later and are out of scope here (§7).

Before powered mills, boards were ripped by hand: a log was canted over a pit or on
sawbucks and two sawyers worked a two-man saw (one above, one in the pit below), or one
man worked a frame saw by hand at a bench. The bottleneck in shipbuilding timber
countries was not felling but *conversion*. Cornelis Corneliszoon van Uitgeest, a Dutch
windmill owner at Uitgeest, took out a patent (an *octrooi* of Holland and West-Friesland)
on 15 December 1593 for a wind-powered sawmill whose essential novelty was the
**crankshaft converting the windmill's rotation into the up-and-down motion of a saw
frame**; he built his first mill (*Het Juffertje*) in 1594, moved it to the Zaanstreek
in 1596, and patented a three-throw crankshaft in 1597. The Zaan district had 53
wind-powered sawmills by 1630; the Dutch peak was about 450 sawmills around 1731, 256 of
them in the Zaan. Contemporary and modern summaries repeat the claim that the wind
sawmill converted logs to planks "30 times faster" than pit sawing — that figure is a
*throughput in a shipyard* claim (one miller plus a boy replacing a gang of sawyers at
several pits, working whenever there was wind), not an energy miracle: §1.6 shows the
cutting energy itself is the same physics by hand or by mill; what the mill sells is
sustained power, straightness, and freed hands. Sources: the 1593 patent resolution in
the Nationaal Archief (The Hague) is reproduced in the Corneliszoon literature;
secondary summaries in the search results used for this research (History of Holland;
Superscout innovation summary, both fetched 2026-12-12) agree on the 1593/1594/1596/1630
dates and the Zaan counts. The engineering content — crank, pitman, gate, carriage —
is what matters for Creëer and is documented in operating mills (§1.2).

In New England the same machine was water-driven. Early colonial sash mills were
commonly driven by a small, fast **undershot flutter wheel** (a narrow paddle wheel in
the stream, §1.7) with the crank close to the wheel shaft; larger head sites used
overshot wheels and geared up; from about 1850–1880 cast-iron water turbines (the
Tyler turbine at Ledyard, Connecticut, is a worked example) replaced wooden wheels
because they kept working when the pit flooded and did not rot (§1.7; Ledyard Sawmill
site, "Water wheels and turbines"). The Ledyard up-and-down mill is the best-documented
operating example found for this research: a working sash mill, still sawing, whose
operators publish dimensions, speeds, feeds and blade-hanging practice. Its numbers are
used throughout §1 as the reference machine, cross-checked against the 19th-century
millwright literature it cites (Evans/Ellicott 1795; Craik 1870; Grimshaw 1882; Parsons
1856).

### 1.2 Anatomy and operating cycle (Ledyard reference mill)

Power path, water to sawdust, in the Ledyard mill:

1. **Headrace.** Lee's Brook is dammed into a mill pond (about 800 acres of watershed).
   Opening the headgate sends water through a channel in the dam into a holding tank.
2. **Prime mover.** A Tyler **water turbine** in the pit below the mill floor, fed from
   the tank. A handwheel beside the saw, geared to the turbine gate, throttles the flow.
   (For a Creëer phase-4b mill the equivalent built prime movers are a waterwheel or
   wind sails, §1.7–§1.8; the turbine matters because `creeer_fluids` already models
   exactly this machine, §3.)
3. **Line shaft and flywheel.** The turbine's vertical shaft is geared to a horizontal
   shaft carrying a **heavy iron flywheel and the crank** beneath the saw. A pulley on
   the same shaft can belt power to the carriage-return gear (§1.4).
4. **Crank and pitman.** A wooden pitman arm links crank pin to the wooden sash,
   converting rotation to reciprocation.
5. **Sash (gate), blade, guides.** The six-foot millsaw is fixed in the sash, cuts on
   the **downstroke**; the sash slides between vertical friction rods ("sliders").
   Hanging the blade (tension, rake, alignment) is §1.3.
6. **Carriage and feed.** Logs ride a wheeled carriage on rails. On each **upstroke**
   the carriage advances toward the saw by an adjustable 1/8″–3/4″ per stroke (§1.4).
7. **Return and setworks.** At the end of a pass the feed pawl is lifted, the carriage
   is reversed by a lever engaging a bevel gear to the feed wheel (belt-powered from
   the flywheel shaft), the log is shifted sideways for the next board, and the gate
   is throttled down for the return run.

Operating numbers from the same source: sash reciprocates at **about 100 strokes per
minute** with the turbine gate open; at the smallest feed (1/8 inch per stroke) the
demonstration sawing rate is **about one foot per minute**. Check: 100 × 1/8″ =
12.5″/min ≈ 1.04 ft/min — internally consistent, which is why these numbers anchor
§1.6. Millsaws are filed by hand and touch up after "a couple of logs".

Early (18th-century) sash mills were slower — 60–100 strokes per minute, limited by the
heavy wooden gate, which was about twice the width of a 4-foot log it had to clear —
and rarely exceeded about 1,500 board feet in a 10-hour day (secondary summary in
*Farm and Dairy*'s sawmill history, fetched via search 2026-12-12; treat the daily
figure as an order of magnitude: 1,500 board ft ≈ 3.5 m³ of boards per day). The
physics in §1.6 reproduces both figures from specific energy and available shaft
power, which is the test that the model is right.

### 1.3 The blade, the gate, and hanging the saw

**Blade.** A sash millsaw is a flat steel strip, toothed along one long edge, gripped
at both ends in the gate. Catalogue and surviving blades (Grimshaw 1882, cited by
Ledyard; 19th-century Disston/Sims catalogues are listed there too) run roughly
**1.5–1.9 m long** (the Ledyard millsaw is 6 ft ≈ 1.83 m), **0.18–0.25 m wide** (deep,
front-to-back in the gate), **1.5–2.5 mm thick**, with teeth filed at a pitch of a few
millimetres and set alternately so the kerf is wider than the plate — about
**3–4 mm** for a mill blade (compare the code's catalogue circular-blade kerf of
1.5–8 mm, ADR-0049). The teeth point *downward* in the gate: the blade cuts on the
downstroke. Ripping (cutting along the log's length, grain-parallel) is the normal
sash-mill duty, so the cut is almost always *with* the grain — the cheap direction in
`MatterLaw` terms (`saw_rip_factor` 0.65 for green spruce, §3).

**Gate (sash).** A rectangular timber frame, roughly twice the log width across so the
gate clears the largest log, with the blade stretched between its top and bottom
crosspieces. At Ledyard the blade is held by **iron stirrups** on both crosspieces;
**lug pins** pass through holes in the blade ends ("tabs" riveted to blade ends catching
frame hooks are the other period fitting), and **large nuts on the top stirrup tension
the blade**. The gate's mass matters: a heavy wooden gate at 100 strokes/min is a
reciprocating inertia the flywheel must absorb (§1.5). Historic gates are wood with
iron fittings; the blade is the only precision steel part, which is exactly the
progression hook for Creëer (§6).

**Hanging** is the millwright's alignment ritual, and every element of it is a *physical
adjustment the player can make with in-world aids* — squarely inside LAWS law 8
(drawings, string lines, plumb bobs and gauge sticks are aids the player puts in the
world):

- **Tension.** Nuts draw the lug pins apart; the blade must be drum-tight so it cannot
  bow sideways in the kerf. A slack blade "snakes", cuts a wavy board, and rubs.
- **Parallel to the sliders.** Wedges and set screws in the stirrups shift the blade's
  back relative to the gate's guide faces; a simple **gauge stick** compares top and
  bottom distances to the friction rods. The whole blade back must be equidistant.
- **Rake (liberty).** The blade is tilted so its **top teeth stand forward of the bottom
  teeth** — at Ledyard, measured with a **plumb bob**, 3/8″–1/2″ (9.5–12.7 mm) of rake at
  the smallest feed, more rake for larger feed per stroke. Ellicott (in Evans 1795)
  specifies "about half an inch more forward at the top". Parsons (1856) gives the
  fullest treatment of rake versus feed. The reason is pure geometry: during the
  upstroke the carriage pushes the log forward by the feed increment Δ; if the blade
  were vertical, its teeth would drag backward through the kerf wall on the rise. Rake
  ≈ Δ plus clearance guarantees the rising blade clears the fresh kerf face and the
  log has "room to push forward as it rises" (Evans' phrase, quoted by Ledyard).
  Rake is therefore *derived from the feed setting*, not a magic angle: rake > feed
  per stroke, both set by the same pawl throw (§1.4).
- **No twist.** Stirrup set screws align top and bottom of the blade parallel to the
  path of cut; Ledyard checks with a **string looped round the blade and tied to a
  marker nail in the tail block**, sighting along both faces like a carpenter's line.

For Creëer the lesson is that "blade wander" and "wavy boards" must be *buildable
faults*: gate guide play, unequal slider wear, wrong rake for the feed, or a slack
blade (bond tension in the gate) each produce a measurable board error, and the string
and plumb bob are the player's instruments to diagnose them — never a HUD warning.

### 1.4 Carriage, dogs, feed work, and setworks

The log is dogged to a **carriage**: a low timber frame on flanged wheels running on
two rails parallel to the blade plane. **Dogs** (dogs-and-tongs are the period name;
short spikes with a sliding jaw, hammered onto the log) clamp the log against the
carriage knees (uprights). The carriage's long axis is the feed direction; its knees
move sideways (the *setworks*) to index the log by one board thickness between passes.

**Feed work.** Feed is intermittent and synchronised to the stroke — the defining
mechanism of the sash mill. At Ledyard: as the saw rises, a connecting arm on top of the
sash drives a rocker, which rocks a pawl ("hand") against a **ragwheel** — a 4-foot
diameter (≈1.2 m) wheel rimmed with ratchet teeth, coaxial with large wooden teeth
(*cogs*) that engage a row of mortises under the carriage. Each upstroke advances the
ragwheel by one (adjustable) tooth and the carriage by **1/8″–3/4″ per stroke**. The
pawl throw is set by moving the rocker pin in its slot: a *physical* adjustment with a
*physical* consequence (§1.6: feed × strokes × engaged height × kerf × specific energy
= cutting power; turn the feed up past what the water can pay and the mill stalls or
the belt slips — the sawyer reads this in the sound and the slowing stroke, not a
gauge).

**End of pass.** The cut stops **3–4 inches short of the tail block**: the last part of
the log is never sawn through in the pass, because the unsawn tail and the weight of
already-sawn boards riding the carriage stabilise the log (§1.2). The pawl is lifted
off the ragwheel, a lever engages a small bevel gear driving the ragwheel from a belt
on the flywheel shaft, and the carriage **runs back** powered. The sawyer then shifts
the log sideways on its knees (setworks: hammered wedge knees, screw knees, or later
steam/hydraulic setworks — hand versions are a mallet, a wedge bar and patience), dogs
it again, and repeats. When the cant is sawn out, the boards are split off the
remaining tail, stacked, and the next log is dogged. Carriage dogs slipping, a log
rolling in its dogs, and a ragwheel tooth breaking under the carriage are ordinary
operating faults (§1.9).

Board thickness is set by the setworks index, and board *truth* (flatness, thickness
uniformity) is set by gate guides + dogs + feed steadiness. This is "precision is
technology" (plan.md): a hand-ripped board on sawhorses wanders by millimetres; a
well-hung sash mill holds a fraction of a millimetre because the ref­erence is a
planed timber guide, not a man's eye.

### 1.5 Crank, pitman, flywheel: kinematics and forces

Let the crank radius be `r`, pitman length `L` (pin to pin), shaft angle `θ` measured
from the gate's top-dead-centre line, gate displacement from crank centre
`x(θ) = r·cosθ + √(L² − r²·sin²θ)` (slider-crank, gate axis through the crank centre).
Stroke = `2r` exactly, independent of `L`. With `r = 0.22 m` (stroke 0.44 m) and
`L = 1.2 m`: `r/L = 0.183`; the pitman swings at most `φ_max = asin(r/L) ≈ 10.6°`, so
guide side thrust is `F_pitman·sinφ ≤ 0.19·F_pitman` — the guides are loaded sideways
by up to a fifth of the pitman force, twice per revolution, through the structure into
the frame (a racking load the mill framing must take — §1.9).

Velocity ratio: `dx/dθ = −r·sinθ·(1 + (r·cosθ)/√(L² − r²sin²θ))`, which is **zero at both
dead centres** and peaks near `1.05·r` mid-stroke. Two consequences the implementation
must respect:

1. **Torque transformation is position-dependent.** A cutting force `F` along the gate
   (opposing blade motion) reflects to the crank shaft as `τ = F·dx/dθ`. At dead
   centres the same force costs *no* shaft torque (and correspondingly a shaft torque
   there produces almost no gate force — the pitman just pushes the pin sideways).
   Any constant-ratio approximation ("resisting torque `14·R`", the current circular
   saw's placeholder, §3) is qualitatively wrong for a crank: the load torque must pulse
   with `dx/dθ`, vanishing twice a revolution and peaking mid-cut.
2. **Dead-centre force is real.** Pitman axial force `≈ τ/(dx/dθ)` blows up formally at
   dead centre; in practice gate inertia, pin play and timber compliance bound it.
   The pitman, its eye pins, and the crank pin are the most heavily loaded small parts
   in the mill — eye elongation and pin wear are the classic maintenance items, and a
   worn eye shows up as a *timing knock* once per revolution (audible, §6).

**Reciprocating inertia.** Gate + blade + pitman share ≈ 40–50 kg for a small mill
(estimate from timber frame volume at 600–800 kg/m³ plus steel blade; flagged as an
estimate). At 100 rpm (`ω = 10.5 rad/s`), `v_max ≈ 1.05·r·ω ≈ 2.4 m/s`, peak gate
kinetic energy `½·m·v² ≈ 130 J`, peak inertial pitman force `m·r·ω² ≈ 45 × 0.22 × 110
≈ 1.1 kN` alternating twice per revolution. The energy that must be absorbed and
returned each half-revolution is of order `ΔE ≈ ½·m·r²·ω² ≈ 120 J`. A flywheel holding
speed fluctuation `δ = Δω/(2·ω_mean) ≈ 0.1` needs `I ≈ ΔE/(δ·ω²) ≈ 120/(0.1 × 110)
≈ 11 kg·m²` — e.g. a 40 kg iron rim at 0.52 m radius (`I = m·k²`). That is why Ledyard
has a "heavy iron flywheel": it is not decoration, it is the speed-smoothing part that
lets a pulsating water/wind torque drive a pulsating load. With a wooden rim the same
inertia needs a bigger, heavier wheel — a real build trade the game should preserve
data-wise (inertia is computed from built parts' mass and radius, §5).

**Cornelis' three-throw crank (1597)** deserves a note: multiple throws 120° apart let
one shaft drive several gates (gang work) *and* smooths the inertia torque. In Creëer
terms that is three pin points on one shaft driving three prismatic gates — no new
solver concept beyond §5 step S1 run three times. Recorded as a later possibility,
not phase-4b scope.

### 1.6 Cutting power: what a stroke costs, and the stall boundary

Creëer's material law already prices sawing: `u_saw` is the gross specific energy
(J/m³ of kerf volume removed), with `saw_rip_factor` discounting grain-parallel rips.
Green spruce: `u_saw = 60 MJ/m³`, `saw_rip_factor = 0.65` → rip `≈39 MJ/m³`
(`data/materials/engineering.ron`, `spruce_green` law; calibration history in
ADR-0048). Seasoned spruce: `u_saw = 50 MJ/m³`. These sit inside the published bands
(ADR-0062 cites Hlásková et al. circular-sawing beech at 86–164 MJ/m³ gross; the
sash numbers here are *net kerf* energies and exclude the energy spent re-cutting air
in an open groove — the known patch-vs-chord inefficiency in the current code,
`docs/future-improvements.md` "Saw patch vs chord").

Worked board (green spruce, one pass): log 4.0 m long, blade engaged over 0.25 m of
log height, kerf 3.5 mm:

- Kerf volume `V = 4.0 × 0.25 × 0.0035 = 3.5×10⁻³ m³` → sawdust ≈ 2.8 kg at 800 kg/m³.
- Cutting energy `E = u_rip·V ≈ 39×10⁶ × 3.5×10⁻³ ≈ 137 kJ`.
- At Ledyard's smallest feed (1/8″ = 3.18 mm/stroke, 100 strokes/min → feed
  0.318 m/min): pass time ≈ 12.6 min, **mean cutting power ≈ 180 W**.
- At the largest feed (3/4″ = 19.1 mm/stroke → 1.91 m/min): pass ≈ 2.1 min,
  **mean cutting power ≈ 1.1 kW**.

Add reciprocating-guide friction, gear/bearing losses (§1.9) and the flywheel's churn
(§3: the code's no-load gearing loss is a known gap) and shaft demand is roughly
**0.3 kW at smallest feed, 1.3 kW at largest feed**, for this log. Per-stroke view
(same answer, more useful for the drivetrain): at 1/8″ feed each downstroke removes
`Δ·h·kerf = 3.18×10⁻³ × 0.25 × 3.5×10⁻³ ≈ 2.8×10⁻⁶ m³ ≈ 108 J`; spread over a
≈0.30 m effective cutting travel the mean cutting force is ≈360 N, reflecting to a
peak crank torque of order `F·(dx/dθ)_max ≈ 360 × 0.23 ≈ 83 N·m` plus inertia torque
(§1.5). At 3/4″ feed those numbers multiply by six: ≈650 J/stroke, ≈2.2 kN, ≈500 N·m
peak — beyond what a small wheel or a calm windmill can deliver at the crank, which is
exactly why historical feed settings are *limited by the site*, and why the sawyer
"opens the turbine gate" or "sets the feed finer" rather than the mill having a rated
speed. **The stall boundary is the gameplay**: feed is a physical pawl throw; power is
head × flow or wind² cubed; the drivetrain solves which one wins, every tick, in the
open. No feed-rate UI, no progress bar (LAWS 8).

Hand comparison (same board, hand rip saw): a strong man's sustained sawing output is
≈100–180 W at the blade (the code's hand-crank peak is 180 W, 40 N·m stall —
`mech_world/work.rs` `CRANK_PEAK_POWER`; arm-sawing over minutes is the same human
engine), of which perhaps half reaches the kerf after the return-stroke drag and
body losses. 137 kJ at ≈60–90 W delivered is **25–40 minutes of hard two-man work**
for this one board — against the G3 plan's phase-4a target of "methodical ~1–2 min per
log/cog by hand" for *short hand work* (cog slabs, short planks), not 4 m boards. The
mill's 12.6 min at smallest feed is not 30× faster in energy terms; the Cornelis claim
is throughput per crew and straightness (§1.1). In Creëer terms: phase 4a hand work
makes the mill's *parts*; the mill then makes *boards* at a rate hand work cannot
sustain, straight, while the player does something else — the progression payoff (§6).

### 1.7 Water power: undershot, flutter, breast, overshot

All water drives obey one identity:

```
P_shaft = η · ρ · g · Q · H        (overshot/breast: gravity on retained water)
P_shaft = η · ½ · ρ · A · v³       (undershot: kinetic flux through the floats)
```

with `ρ ≈ 1000 kg/m³` (1000.0–998.2 by temperature), `Q` the flow through the wheel
(m³/s), `H` the **head** — the drop from headrace surface to tailrace surface (m) —
`A` the float area immersed, `v` stream velocity (m/s), `η` the wheel efficiency
including its own leakage/spill, before gearing. The two forms are the same energy
accounted two ways (a flume concentrates `Q·H` into velocity); a built wheel in a
built flume must book one of them exactly once (§3, §5).

- **Undershot** (water strikes floats near the bottom): works with little or no head,
  in a fast shallow stream. Efficiency of a plain float wheel is poor — of order
  0.3–0.5 of the kinetic flux, best when float speed ≈ `v/3`…`v/2` (Poncelet's
  undershot theory); the wheel must turn at a fair fraction of stream speed, so the
  shaft is fast for its torque.
- **Flutter wheel**: the small, narrow undershot (or breast) wheel of the early
  American sash mill — a compact wheel with many thin floats, often direct-coupled or
  one gear from the crank, chosen because it suited a small stream and reciprocating
  duty (Ledyard site, "Flutter wheels" summary via Firgelli's mechanism library is
  secondary; the primary claim — flutter wheels commonly drove sash mills before
  turbines — is Ledyard's "Water wheels and turbines" page). Example: stream
  `v = 2.2 m/s`, floats 0.5 m wide × 0.35 m immersed (`A = 0.175 m²`):
  `½·1000·0.175·2.2³ ≈ 930 W` available, `η ≈ 0.35` → **≈330 W at the wheel shaft** —
  enough for §1.6's smallest feed on a small log, no more. Flutter mills are marginal
  by physics, which is historically accurate: they served small logs and fine feed.
- **Overshot** (water delivered over the top into buckets; the wheel turns by the
  *weight* of retained water): needs a real fall — the wheel diameter plus flume drop
  is the head — and turns slowly with great torque. A properly designed overshot wheel
  is the most efficient pre-turbine rotor: the literature summarised in the search
  results puts well-designed overshot wheels at **up to ≈0.85**, undershot at ≈0.75
  only under favourable measured conditions (ResearchGate summary of the overshot
  performance literature; treat 0.85 as a good-wheel ceiling, 0.65–0.80 as the band a
  player-built wooden wheel should land in — the bucket model in §5 derives η from
  spill and friction rather than assuming it). Example: `H = 3.0 m`, `Q = 0.30 m³/s`,
  `η = 0.75` → `P = 1000 × 9.81 × 0.30 × 3.0 × 0.75 ≈ 6.6 kW`. Wheel Ø4 m at rim speed
  ≈1.5 m/s turns at `ω ≈ 0.75 rad/s ≈ 7 rpm`, shaft torque `P/ω ≈ 8.8 kN·m`. Gear
  loss (two wooden meshes + bearings, §1.9) at ≈0.85 overall leaves ≈5.6 kW at a crank
  turning 100 rpm (`ω = 10.5 rad/s`, `τ ≈ 540 N·m`) — comfortably above §1.6's demand
  even at coarse feed. That surplus is why overshot sash mills could saw hardwoods and
  large logs and why the gearing, not the wheel, is the millwright's problem.
- **Breast / pitchback** (water strikes buckets below the top, pitchback near the top,
  water passing under): the compromise for heads too small for a full overshot wheel;
  same gravity accounting with a smaller effective `H` (the height at which water is
  delivered and leaves). Evans/Ellicott 1795 plates I–III draw the three forms, the
  source of Ledyard's typology page.

Operational failure modes that are physics, not scripting: **tailwater drowning** (a
flooded tailrace raises the lower surface, `H` collapses, and an overshot wheel's
buckets drag in the tail water it cannot discharge — Ledyard notes turbines won partly
because they were "not as susceptible" to a flooded pit); **ice** (a frozen flume or
wheel is a jammed shaft — the drivetrain sees it as a locked node, and the flume
sees it as a blocked link, both already representable); **rot** (a wooden wheel
squeezed dry-wet rots between seasons — in Creëer this is the ageing system, `docs/
art-style.md` §6b, plus strength loss data, not a wheel-specific rule); **spill at
speed** (run a bucket wheel too fast and water leaves before reaching the bottom —
η falls with `ω`, a curve the bucket model gets for free from fill/spill geometry).

### 1.8 Wind power: sails, reefing, yaw and the brake

Available power is `P = ½·ρ_air·A·v³·Cp`, `ρ_air ≈ 1.225 kg/m³` at sea level, `A` the
swept area, `v` wind speed, `Cp` the power coefficient. The Betz limit is 0.593 for any
rotor; traditional four-sail mills with common (canvas) sails work at `Cp ≈ 0.10–0.20`
at their best tip-speed ratio `λ = ωR/v ≈ 2–2.5` (textbook bands: Manwell et al.,
*Wind Energy Explained*; shell/patent sails reach higher λ and Cp — the game should
not hard-code Cp at all: the existing blade-element law in `mech_world/work.rs`
already produces a Cp curve from sail count, length, chord and pitch, peaking and then
falling to a natural runaway — §3). Worked example (the `--mech` showcase's scale,
radius 3.5 m, `A = 38.5 m²`, `Cp = 0.15`):

| Wind `v` | Stream power `½ρAv³` | Shaft at `Cp=0.15` | Rotor `ω` at `λ=2.2` | Shaft torque |
|---|---|---|---|---|
| 5 m/s | 2.9 kW | ≈0.44 kW | 3.1 rad/s (30 rpm) | ≈140 N·m |
| 7 m/s | 8.1 kW | ≈1.2 kW | 4.4 rad/s (42 rpm) | ≈275 N·m |
| 10 m/s | 23.6 kW | ≈3.5 kW | 6.3 rad/s (60 rpm) | ≈560 N·m |

At 7 m/s the windshaft turns at ≈42 rpm — the crank wants ≈100 rpm, so one cog set
stepping up ≈2.4× (§1.9) closes the gap, with ≈1.0 kW left after gearing: enough for
§1.6's board at fine-to-medium feed. At 5 m/s the mill saws slowly or not at all;
**the windmill sawyer's throttle is the canvas** — reefing:

- **Reefing.** Sail area is the throttle. The miller climbs the sails and spreads more
  or less canvas (or sets sail boards) so sail area matches wind strength and load —
  full canvas in light airs, successively reefed points as wind rises (the Illinois
  windmill site documents the reef points and the practice, §7 sources). In Creëer
  terms sail area is *built cloth area on the rotor* (the `Blades` count/length/chord
  are already geometry data), and changing it is the player untying/retying canvas
  boards — a hands task, not a slider.
- **Yaw ("winding").** The cap and sails must face the wind. Period mills use a tail
  pole hauled by a winch, or (Edmund Lee, 1745) an automatic **tail fan** — a small
  multi-blade rotor at right angles to the sails whose torque yaws the cap into wind.
  In Creëer the yaw axis is the host structure's rotation about vertical; a tail fan
  is a second `Blades` rotor on a perpendicular shaft geared to the cap — the same
  face-gear problem as the wallower (§1.9, §5 S3), and a lovely emergent governor:
  yaw error wastes power as `cos³(yaw)` on the main rotor while driving the fan that
  corrects it.
- **Brake.** A wooden band brake encircles the brake wheel on the windshaft; the
  miller *pulses* it — too fast and the sails' momentum tears the shaft free, too slow
  and the band smouldres (Illinois site). The existing drivetrain brake (a clutch to
  the housing with a capacity, `creeer_mech`) is exactly this part; its heat is
  already bookable to the thermal network (`Drivetrain::take_heat`). A hand brake
  lever the player hauls is the control; there is no "stop" button in the world, only
  the lever (law 6).
- **Storms.** Sails are unshipped or reefed bare, the cap is "quartered" 90° to the
  wind. A gust front on full canvas is a structural load case for the tower and sail
  stocks — which in Creëer is an FEA load case on a player-built structure, not a
  scripted storm event. (The current wind model is a single steady vector — gusts are
  a recorded gap, §7.)

### 1.9 Wooden gearing: cog wheels, lantern pinions, wallowers, bearings

Pre-industrial millwork is wooden gearing, and its forms are dictated by what a
millwright with a saw, adze, chisels and a boring brace can make and *repair*:

- **Cog wheel (pit wheel, brake wheel, great spur wheel).** A built-up rim (segmented
  felloes bolted together) on spokes and a hub, carrying **cogs**: individual teeth of
  hornbeam, oak or other hard, straight-grained wood driven into mortises around the
  rim face or edge and wedged. Each cog is a separate, replaceable part — a broken cog
  is knocked out and a spare driven in (Illinois windmill practice: millers keep spare
  cogs; teeth checked for cracks at every inspection). Tooth profile is approximate
  (moulding planes, spokeshaves, hand planes shape the blank); mesh tolerates error
  because contact is rolling-plus-sliding on generous clearances. Cogs are inserted
  slightly tapered and can be *rotated or replaced* as they wear — the wear distributes
  if stave/tooth counts are chosen coprime-ish (a 40-cog wheel with 7, 9, 11 or 13
  staves on its pinion, so the same cog does not always meet the same stave).
- **Lantern pinion (trindle, birdcage).** Two discs ("trindle boards") joined by round
  **staves** (rungs) set parallel to the shaft — a wooden cage. The staves *are* the
  teeth. It is the easiest gear to build (pins pressed into drilled boards, no tooth
  cutting), it sheds dust and flour paste between the staves instead of packing (a
  real failure mode of closed teeth in mills), and it tolerates sloppy centring. The
  Mills Archive glossary defines it as staves mortised between two wooden discs, the
  staves serving as cogs, engaging a spur or face wheel; survival-building summaries
  put typical stave counts at 8–16 — treat counts as "tens, not hundreds".
- **Face/crown mesh and the wallower.** To turn a shaft through 90° (horizontal
  windshaft/wheel shaft → vertical upright shaft, or the reverse), cogs stand on the
  *face* of a great wheel and engage a lantern pinion whose axis is perpendicular:
  driven by the brake wheel or pit wheel, the **wallower** (horizontal bevel gear or
  lantern pinion) turns the upright shaft and is the first driven wheel in the mill
  (Illinois cutaway: brake wheel → wallower → main drive shaft → great spur wheel →
  stone nuts). Ratios are modest per mesh: a brake wheel of 60–80 cogs driving a
  wallower of 20–30 staves steps ≈2.5–4×. An overshot wheel at 7 rpm therefore needs
  a *cascade* (pit wheel → wallower → spur rounds → crank shaft) to reach 100 rpm —
  or the flutter wheel's trick of running a small fast wheel nearly direct.
- **Bearings and shafts.** Great wooden shafts (often octagonal in section, shaved
  true by hand to round at the journals) turn in wooden pillow blocks ("plummer
  blocks"), later with iron/brass bushings, set in the mill framing. The journal is
  the friction centre of the mill: a dry or gritty journal at 8.8 kN·m of wheel torque
  eats kilowatts. Wood-on-wood (or wood-on-iron) journal friction coefficients are
  roughly μ ≈ 0.08–0.15 greased, 0.2–0.3 dry (handbook ranges; flagged as ranges, not
  data). **Lubrication is a consumable the miller applies by hand**: hog lard on iron
  journals and windshaft ends, sheep lard on the cap curb, **beeswax on cog teeth**
  (Illinois practice, §7 sources); tallow and rapeseed/linseed oils appear in European
  mill practice. Grease is worked into the journal with a rag on a stick while the
  shaft turns slowly — a player task with a visible consequence (the mill quietens,
  warms less, carries load) and a decay (sawdust makes a grinding paste; re-greasing
  is routine).
- **Mesh efficiency.** A well-set wooden mesh under grease runs ≈0.90–0.96 per mesh
  (handbook and restoration practice; iron teeth higher). Two or three meshes plus
  bearings is why §1.7 derates available wheel power by ≈0.85 before the crank. The
  code's spur-gear efficiency is 0.96 with 0.01 rad backlash (`topology.rs`) — right
  for iron, optimistic for wood; §5 S3 derives wooden-mesh efficiency and backlash
  from the built teeth's material law instead of a constant.

**What breaks** (the maintenance game, all emergent if modelled): a cog shears at its
root under a stall jerk (replaceable — the millwright's spare-cog box); staves split
along the grain or wear into flats (the pinion grows noisy, then knocks); a pitman eye
elongates (timing knock, §1.5); journal bearings brinell and run hot (smell, then
smoke — the thermal network can book bearing heat); the gate's sliders wear grooves
(blade wanders, boards wave); blade teeth dull and lose set (cut slows, force rises,
then the blade heats and snakes); the belt slips, squeals, glazes, then snaps at the
lace; a log dog tears out and the log shifts mid-cut (the board steps sideways — the
sawyer stops the feed, re-dogs, and accepts the step or scraps the board); the
ragwheel sheds a tooth (feed skips a beat); flood drowns the tailrace (§1.7); ice
locks the flume (jammed shaft, §1.7); a gust takes full sails (tower load, §1.8).
None of these is a scripted event: each is a bond, a contact, a material law, or a
drivetrain grip state failing under a load the player imposed.

### 1.10 How a millwright built it (the build sequence Creëer must allow)

In wood, in order: (1) site the mill at the fall — measure head and flow, or clear a
windy rise; (2) dam, leat/flume (trestled wooden channel on a surveyed grade — water
finds the level, so the flume *is* the measurement) and wheel pit, tailrace out;
(3) raise the mill framing — sills, posts, girts — braced for racking loads from the
crank and guides; (4) set the great shaft bearings true (line them with a millwright's
string — the same instrument as blade hanging); (5) build the wheel (rims, spokes,
floats or buckets, hub) or raise the sail stocks and bars; (6) cut the gearing —
pit/brake wheel with mortised cogs, wallower/pinion, spur rounds — meshing by
trial, packing bearings with wedges until the mesh runs quiet; (7) hang the gate:
guides line-true, blade tensioned, raked, string-checked; (8) lay carriage rails,
build the carriage, cut the ragwheel teeth and the mortise row; (9) link the feed
rocker to the gate; (10) grease everything, open the headgate a crack, and saw the
first board slow while listening. Every step uses phase-4a hand skills (hewn beams,
ripped planks, shaved shafts, bored bearing blocks, forged straps and the blade) —
which is the progression argument of §6 made literal: the mill is where hand-made
parts learn to work together under power.

---

## 2. Prior work in games, engines and papers

| Source | What it does | What works / what is fake | For Creëer |
|---|---|---|---|
| **Create** (Minecraft mod) | Rotating shaft networks: water wheels, windmills, cogwheels (auto-meshing at exact centre distances), belts, mechanical saws, crushers — the direct ancestor of ADR-0045's primitive set | Works: visible spinning shafts/gratification of composed power at a glance. Fake: block-grid placement, abstract "stress units" instead of torque, recipe outputs | **Taken already** (ADR-0045 Prior work): composability and auto-mesh *discovery*; refused: stress units and grid snapping. A Creëer sash mill is a Create-style composition solved with real torques |
| **Besiege / KSP Breaking Ground** | Attachable wheels, axles, spinning blades, bearings mounted on arbitrary frames; structures sag/snapping under reaction loads | Works: player-invented machines, emergent failure. Fake: arcade materials, no cutting physics (blades destroy by contact script) | **Taken**: mount anything on any frame, feel reaction torque in the structure (ADR-0045). The crank/pitman/gate must be *mountable matter*, not a placed block |
| **Stormworks, Space Engineers, Medieval Engineers** | Vehicle/machine sandbox building with rotors, pistons, grinding/cutting blocks | Works: pistons and hinges exist as mechanisms; players build saws/harvesters. Fake: cutting is a tool block with a rate; no kerf, no specific energy, no feed physics | **Avoid**: the "grinder block" pattern (rate in, items out). Creëer's powered circular saw already rejected this (ADR-0049/0062: cuts only by feeding, dust = kerf volume) — the sash blade obeys the same law |
| **Teardown** | Voxel-brick destructible solids; cutting through supports separates islands under gravity (the inspiration adapted in ADR-0046) | Works: emergent severance. Fake for us: voxel resolution cannot hold a 3 mm kerf; hardness tiers by tool table | **Adapted already**: connected-component splitting over convex cells (ADR-0046). A sash kerf is a `SolidCut::Plane`; the board separates when its bonds sever — no "cut complete" event |
| **Valheim, Enshrouded, Vintage Story, TerraFirmaCraft, farming/forestry sims** | Survival progression with hand tools; some (Vintage Story/TFC lineage) add wind/water mechanical power and hand sawing; forestry sims add machine harvesting | Works: the *feel* of hand-to-powered progression. Fake: conversion is recipe/time or a placed machine GUI; boards appear, power is a fuel or RPM number | **Copy the progression shape, refuse the mechanism**: hand-ripped boards first (§6 phase 4a), powered boards when the player *builds* the power path. No machine GUI will ever appear (g3-plan principle 1) |
| **F6 drivetrain + fluids turbines in this repo** (ADR-0012/0016) | Backward-Euler drivetrain with exact rigid constraints, capstan belts, backlash (plastic impact), energy ledger; Euler turbine `T = ρQ(aQ − r²ω)` coupled joule-exactly to a drivetrain (`sim::hydro`) | Works: stall, runaway, belt slip, brake heat are all emergent solver states, validated against analysis | **Taken wholesale**: the sash mill's crank load, gear cascades, brakes and a flume-turbine drive are this solver's home turf. The mill adds a prismatic coordinate and a better rotor flow sample (§3, §5) |
| **Wood-cutting mechanics literature** (Atkins; Franz; McKenzie; Hlásková et al.; Wood Handbook) | Specific cutting energy by grain angle and tool geometry; circular-saw beech measured 86–164 MJ/m³ gross; hand band 40–150, powered 5–35 MJ/m³ in ADR-0048's calibration bands | Works: `u(θ)` energy sizing is the honest way to price a kerf from material data | **Taken**: `MatterLaw.u_saw` + `saw_rip_factor` already price the sash kerf (§1.6). What remains is presenting the blade's *line-edge* contact to `apply_contact` with a patch sized by feed×engagement, not by a disc (§5 S5) |
| **Overshot-wheel performance literature** (Reynolds 1979/1983; Nuernbergk, overshot design flow, Springer 2025) | Bucket-wheel theory: torque from retained-water weight, spill/friction loss budget, optimum rim speed, η to ≈0.85 for good wheels | Works: efficiency *derived* from geometry (bucket volume, fill height, spill angle, speed), not assumed | **Taken as the model shape**: §5 S4's bucket torque law books fill/spill explicitly so a player's wheel earns its η. (Cited via Ledyard's bibliography and search summaries; the implementing ADR should re-read Reynolds directly.) |
| **Windmill restoration practice** (Illinois Windmills mill-operation record; Mills Archive glossary) | Reefing points, brake-pulse technique, cog/stave inspection, lard/beeswax lubrication, wallower anatomy | Works: operating *procedure* as the skill interface | **Taken as player experience** (§6): canvas, brake lever, grease rag and spare cogs are the controls. There is no throttle widget because there is no throttle in a mill |

The pattern across the survey: every successful treatment makes power *visible as
spinning matter* and failure *emergent from loads*, and every weak one hides conversion
behind a rate. Creëer's laws already choose the first camp; phase 4b is where that
choice gets its first *production* machine.

---

## 3. Mapping onto Creëer: what exists, verified in code

Every claim below was checked with grep/read on the branch tip at research time.
File paths are worktree-relative; line numbers are those read.

### 3.1 Systems that already cover most of the mill

| Mill need | Existing system (verified) | Notes for 4b |
|---|---|---|
| Shafts, gears, belts, brakes, bearings, stall/runaway/slip | `crates/creeer_mech/src/drivetrain.rs`: `Part{inertia,axis,speed,torque,load}`, `Element::{Shaft{stiffness,damping}, Gear{ratio,efficiency,backlash}, Planetary, Belt{capacity}, Clutch, Bearing{viscous,coulomb}}`, `belt_capacity` Euler–Eytelwein `(T₁−T₂)·r`, `T₁/T₂=e^{μθ}`; backward Euler, ledger booked at midpoint speeds; housing reaction torque | The whole power path except reciprocation is this solver. A crank-slider is a new *element* in the same frame (§3.3A), not a new solver |
| Mounted primitives, auto-mesh, islands | `crates/creeer_sim/src/mech_world/{types,topology,solver,work}.rs`: `MechKind::{Axle,Gear,Pulley,Crank,Blades,Winch,Cam,Saw}`; spur auto-mesh (parallel axes, centre distance `r_a+r_b ± 0.035 m`, axial ≤0.10 m, ratio `−t_a/t_b`, eff 0.96, backlash 0.01); coaxial shaft coupling (6000 N·m/rad, 60 N·m·s/rad); belt eff 0.94, capstan capacity; islands rebuilt only when `dirty` (P4), speeds preserved; 60 Hz step, angle write-back | Mounting, saving (`MECH` section), protocol (`MechSpec`, `Command::Mech`) all exist. 4b adds attachments/elements to this registry — it does not add a second machine registry |
| Rotor torque (wind sails) | `mech_world/work.rs::blade_aerodynamics`: 3-station blade element, flat-plate Cl/Cd soft-stall, natural runaway limit, axial thrust; `crank_torque` Hill curve (40 N·m stall scaled by arm, 180 W peak, ωmax 11 rad/s) | Sails already work this way (showcase station 1/3). Buckets/undershot need the flow sample + fill law (§3.3C), not a new rotor solver |
| One cut law for hand and powered tools | `crates/creeer_sim/src/solid/work.rs::apply_contact` + `work/sizing.rs::plan`: Toothed branch `V = E/u_saw` (rip factor along grain), `reach = √(V/kerf)`, bounded patch; `ContactProfile::{Blunt,Wedge,Toothed,Auger}` (`items/contact.rs`); Archard wear; server `world/mech_saw.rs::powered_contact` shared helper | The sash blade is a `Toothed` contact whose hit *line* moves; §5 S5 generalises the powered-contact presentation from disc to edge-line and sizes the patch by feed×engagement. No second cut planner (ADR-0062) |
| Materials (wood to saw, steel to cut with) | `MatterLaw` per material id from `data/materials/*.ron` (`creeer_materials`); green spruce `u_saw 60 MJ/m³`, rip 0.65; hardened tool steel law hardness 6.0 GPa (blade head material in `mech_saw.rs::HEAD_STEEL`) | Kerf energy, hardness gate, pair friction all data. A wooden-toothed blade would simply fail the hardness/specific-energy test against hardwoods — emergent, correct |
| Extruded gear/saw visuals | `crates/creeer_render/src/extrude.rs` + `extrude_shapes.rs`: `spur_gear_contour`, `saw_blade_contour` (circular), `cam_lobe_contour`, `grooved_pulley`; client `mech_meshes.rs` cache | Missing contours are listed in §3.3B/C (lantern staves, face cogs, bucket wheel, gate/blade are *built matter*, drawn from their solids, not catalogue meshes) |
| Structures that feel reactions | `creeer_physics` FEA + fastened joints (Eurocode 5 `JointLaw`); mech reactions applied as body loads in `world/mech.rs::mech_before/after`; hosts are `MountHost::{World,Entity}` | Crank/guide/bearing reactions must land on the player's frame (§5 S2/S4 record which reactions v1 reports). A flimsy frame racks and loosens — emergent |
| Drafting, staking, measuring | G3.0 folios on white paper, site staking, measuring tape (ADR-0044); radial-symmetry pattern data `creeer_building::carve_pattern` (gear/cam guides; the carving-jig consumer is phase 2, §5 S0) | The mill is first drawn as a folio (side elevation = crank geometry; plan = carriage/rails) and staked — law-8 aids, §6 |
| Sound from the simulation | ADR-0037: synthesis driven by material/velocity/break events | Stroke rhythm, pawl clicks, belt squeal, blade sing are *feedback*, §6. No HUD numbers needed |
| Save / network | `MECH` snapshot/restore (save v16+), `SOLI` solid shapes, protocol `MechCommand::{MountAxle,Attach,LinkBelt,HookWinch,Crank,ToggleBrake,Remove,SetWind}` (`world/mech.rs`, `creeer_net`) | New attachments ride the same sections with one protocol bump in the branch that adds them (§5) |

### 3.2 What exists but is wrong or placeholder for a mill (known limits, on record)

- **Water blades are a hack.** `work.rs` decides "submerged" by `world_pos.length()
  < sea_radius` (planet-centre distance!) and then uses `(ρ=1000, flow = wind × 0.25)`.
  The sea model is still water — "currents are a later phase's" (`aero.rs`, `sea/mod.rs`)
  — and there is no river/flume flow field at all. ADR-0045's Limits already record
  "Water-wheel current uses ocean immersion depth; flowing rivers/channels arrive with
  terrain hydrology later." A sawmill on a millpond excepted, **no honest water drive
  exists today** (§3.3C).
- **Saw resisting torque is a constant.** `work.rs` loads a saw shaft with
  `14·R_tree N·m` per engaged body regardless of species, depth or feed; the
  patch-vs-chord and feed-overtake defects this causes are recorded in
  `docs/future-improvements.md` ("Powered tools through the one cut law … what remains
  is the blade's resisting torque", "Saw patch vs chord, and feed overtake"). For a
  sash mill this placeholder *is* the missing physics — §5 S5 replaces it law-side
  for the edge-line contact (and the disc can adopt the same law afterwards).
- **Gears mesh only when parallel.** `topology.rs` requires `|axis_a · axis_b| ≥ 0.985`
  for spur auto-mesh. Every windmill/watermill wallower and every bevel-fed carriage
  return needs a 90° mesh that does not exist (§3.3B). There is also no lantern-pinion
  or face-cog attachment kind, so the most buildable historical gear cannot be made.
- **Bearing friction is two code constants** (`BEARING_VISCOUS 0.03`, `BEARING_COULOMB
  0.12` in `topology.rs`), not material-pair data — a LAWS-2 tension the audit already
  flags for friction generally (`docs/future-improvements.md` "Friction literals left
  in code"). Wooden journals need their (material, lubricant) pair values as data (§5 S3).
- **Wind is one steady vector** (`Sky{wind}` in `aero.rs`; sampled once in
  `world/mech.rs::mech_before`). No gusts, no yaw dynamics, no height gradient — the
  gust/sway/uprooting row in `docs/future-improvements.md` (ADR-0047 Limits) covers
  the tree side; the mill side needs at least yaw-by-host-rotation to *work*, which
  the host-pose plumbing already provides (a rotor on a yawing host yaws).
- **No prismatic drivetrain coordinate.** `Part` rotates about an axis; nothing in
  `creeer_mech` reciprocates. This is the one genuinely new solver element (§3.3A).

### 3.3 The minimal generic extensions (and nothing else)

Named so an implementer can lift them into branches. Each is a mechanism, not a
machine; each is reused by non-sawmill contraptions (pumps, bellows, trip levers,
hoists, treadles).

**(A) Prismatic node + crank-slider element (`creeer_mech`).** Generalise a drivetrain
"part" to carry either a rotation `θ` about its axis or a translation `x` along its
axis (a *prismatic part*: inertia = mass kg, speed = m/s). Add
`Element::CrankSlider{a: Node (rotary), b: Node (prismatic), crank_radius: f64,
pitman_len: f64}` enforcing `x_b = x_a0 + r·cosθ_a + √(L² − r²sin²θ_a)` as an exact
constraint (position-level, shaft-angle-driven), with torques/forces by virtual work:
`τ_a = −λ·dx/dθ`, `F_b = −λ` (up to the solver's sign conventions), booked at the
step's midpoint exactly as gear losses are. ∂x/∂θ = 0 at dead centres is handled by
the multiplier, not by division — the constraint Jacobian is `(−dx/dθ, 1)`, never
singular. The gate that rides the prismatic node is ordinary built matter (frame +
blade solid) whose *guide axis* is the node's axis; the pitman is drawn (and, in a
later generalisation, built) between the solved crank pin and gate pin positions —
what is drawn is what the constraint solves (LAWS 4). Also serves: water pumps,
bellows, trip-hammer drives, treadle lathes. *Spike decision gate:* if a physical
two-pin pitman body + pin joints proves stable and cheap at 100 rpm in a 20-second
bench, prefer the body (more things can break); otherwise the reduced element ships
and the pitman body is cosmetic-but-solved. Either way the *gate* is built matter.

**(B) Face/lantern mesh detection + lantern attachment (`mech_world` topology).**
Solver unchanged (`Element::Gear` is a scalar ratio whatever the shaft angle).
Add: (i) `MechKind::Lantern { staves: u16, radius: f64 }` — a stave cage on a shaft,
visual staves instanced around the pitch circle; (ii) mesh discovery between a
face-cogged gear (a `Gear` whose cogs stand on its face — a *placement datum* on the
existing kind, e.g. `Gear{…, face: bool}` or a separate `FaceGear` attachment reusing
`Gear{radius,teeth}` data) on one shaft and a lantern on a perpendicular shaft:
centre distance = face-gear pitch radius ± tolerance, staves overlapping the cog
circle axially; ratio `= ∓N_cogs/N_staves`, sign by handedness (which side the lantern
sits). Efficiency/backlash for wooden meshes from material data (S3), not the iron
0.96/0.01 constants. This single discovery rule builds windshaft→wallower→upright
shaft, wheel-shaft→pit-wheel→wallower cascades, and bevel carriage returns. Cog
replacement (knock out, drive in) is then just breaking/re-making the cog *solid*
bonds — the gear's teeth are built pieces, so a sheared cog is a severed component,
conserved as a chip (ADR-0046/0059), and the spare from the player's box is a new
piece placed in the mortise. v1 may ship cogs as one extruded contour (existing
`extrude` path) with per-cog solids as a recorded follow-up (§7) — but the *data*
(teeth count, cog material) must allow it from day one.

**(C) Flow sample + rotor laws for water (`mech_world` + surroundings).**
Replace the sea-radius hack with a per-rotor sample: the server supplies, for each
blades part each tick, `(flow_velocity: DVec3, density: f64, immersion: f64)` from a
*flow provider* — the same closure pattern as `host_pose`. Providers, in build order:
(1) wind (existing `Sky`, unchanged); (2) a **flume/penstock link** in the existing
pipe network (`creeer_fluids::pipes`, hydraulic heads) whose turbine curve
(`pipes/turbine.rs`: `T = ρQ(aQ − r²ω)`, joule-exact via `sim::hydro`) drives the
rotor node — for built conduits and leats modelled as links; (3) **open-stream
sample**: velocity at the rotor from the terrain channel the player has dammed/carved
(Manning estimate `v = (1/n)·R^(2/3)·S^(1/2)` from channel survey data the terrain
already knows — discharge `Q` from upstream catchment is deferred, §7, so v3 is
*local velocity given a marked stream*, honest about its boundary). Rotor torque laws
by *built geometry data* on the existing `Blades` kind (extended fields, §5):
sails/flat floats → existing blade-element law with the sampled `(flow,ρ)`;
**buckets** → fill/spill gravity torque `τ(θ) = Σ_buckets m(water in bucket)·g·(horizontal arm)`,
water mass from `Q`, bucket volume and spill angle (geometry data), η emergent.
Undershot-with-floats and overshot-with-buckets are then the same attachment built
differently — never two placed blocks. The sea provider returns still water
(`flow = 0`, buoyancy only), deleting the `wind×0.25` fiction.

**(D) Edge-line powered contact + law-driven cutting load (server).**
Generalise `mech_saw.rs::powered_contact` presentation: a reciprocating blade is a
toothed edge *segment*; each tick the gate's prismatic velocity gives blade speed and
direction; intersections of the blade line with solids (raycast at segment stations —
centre plus ends, to read twist) produce `Contact{profile: Toothed{kerf, pitch,
length: segment}, …}` contacts *only while the blade moves toward its cutting
direction through material*. Energy per contact is **not** invented: the server
computes the required cutting force from the measured feed advance and the workpiece
law (`F ≈ u_rip·kerf·(engaged height)·(feed per stroke)/stroke_travel`, §1.6 algebra),
reports it to `mech_world` as the crank node's load for that tick (through the
crank-slider Jacobian, so torque pulses correctly), and presents contacts totalling
`τ·ω·dt` joules. If the shaft cannot pay, `ω` falls *within the drivetrain step*,
feed advance per stroke falls with it (carriage advance is tied to gate upstroke
travel, §3.3E), and the cut thins — stall and recovery are emergent. Stationary
blade-in-kerf removes nothing (the ADR-0049 invariant, kept).

**(E) Intermittent feed from reciprocation (built pawl + ragwheel, with a spike).**
The carriage is a wheeled body on rails (ordinary physics). Feed drive: a rocker arm
pinned to the gate (or to the prismatic node's frame) oscillates a pawl over a
ratchet-toothed wheel coaxial with feed cogs engaging the carriage's rack mortises —
all built bodies with pin joints and contacts. *Spike gate (S6):* build it physically;
bench 60 s at 100 rpm; if pawl bounce/skipping or joint cost breaks the 5 ms tick or
determinism, fall back to a reduced `Element::RatchetFeed{driver: prismatic node,
driven: rotary node, advance_per_stroke}` whose constraint engages only while the
driver moves in its feed direction and the pawl-lever datum (a player-moved pin —
the physical feed adjustment) is engaged. The *geometry* (ragwheel, cogs, mortise
row, pawl stick) is drawn from solved angles either way. What must never ship is a
`feed_rate` field or a "sawmill" mode: feed per stroke is a *length* the player sets
by moving a pin, like rake (§1.3).

**(F) Screw coupling (optional, S7).** `Element::Screw{lead}` between a rotary node
and a prismatic node (`x = lead·θ/2π`) for setworks knees, sluice-gate hoists and
presses. Hand-setworks by mallet-and-wedge (pure contact/bond work) ships first;
the screw is the generic upgrade. Listed so the prismatic-node generalisation in (A)
is designed once.

**Explicitly not new:** a sawmill/waterwheel/windmill block or recipe; a "reciprocate"
activity; gang-saw logic; a feed-rate setting; a power HUD; a blade-wear *rate*
(Archard wear already charges the head per joule removed, `apply_contact`).

### 3.4 The outcome the player sees

A straight board (or a wavy one, if the gate is out of true) separates from a log they
dogged, at a kerf they can measure, with sawdust equal in mass to the kerf volume,
while a wheel they built turns at the speed the stream or wind allows; feed too fast
and the stroke slows, the belt squeals or slips, the blade sings higher and heats —
ease the pawl pin back a hole, or open the headgate, and the rhythm returns. That
sentence is the whole feature. Everything in §5 exists to make it true within budget.

---

## 4. Implementation plan (ordered, branch-sized)

Rules for every step: behaviour tests drive the world through player actions and check
physical outcomes in real-world ranges (LAWS 12); tests fail first; no test is weakened
to pass; files ≤400 lines; zero `unsafe`; deterministic `f64` (`libm`/`creeer_math::det`
trig); worst server tick ≤5 ms (aim 2–3 ms) measured, not asserted; identifiers pass
the banned-words check (suggested names below vetted: no `fell/buck/limb/knap/lumber/
carve/chop/rive/quarry/debark` substring — in particular avoid `buckle`, and do not name
anything `…lumber…`); an ADR addendum (prefer addendum to ADR-0045/0062 over a new
number, per brief) with a Prior work section lifting §1–§2 of this document, and every
rejected experiment in its Measured-and-rejected table. Save/protocol changes ride the
existing optional-section pattern (ADR-0049) with fixtures.

### S0 — Gate check (no code)

Re-grep on the branch base: `MechKind`, `Element`, `powered_contact`, `blade_aerodynamics`,
`TurbineLink`. Confirm phase-4a/phase-2 state of hand plank/cog making (g3-plan G3.1
phases 2–4) and of the carving jig (`carve_pattern` data exists; `CarveWorkpiece` was
deleted dead in W3-3 — the jig is *not* built). Decide the two spike questions (S1
pitman-body vs reduced element; S6 physical pawl vs reduced) and the blade-steel
sequencing question (§7 Q1) with the lead *before* S2+. Exit: spike plan recorded in
the ADR addendum's Prior work.

### S1 — Prismatic node + crank-slider element (`creeer_mech` only)

- **Files:** `crates/creeer_mech/src/drivetrain.rs` (Part gains axis-kind:
  `Rotary | Prismatic` — or a parallel `add_slider(mass, axis)` constructor keeping
  `Part{inertia}` as the generalised inertia), `elements.rs` (constraint row + virtual-work
  torques), `step.rs`/`solve.rs` only if the backward-Euler assembly needs the new
  Jacobian row shape (it should not: one scalar constraint, like a gear row).
- **Data:** none in packs (geometry is built shaft/gate data). Unit tests use
  `r=0.22 m`, `L=1.2 m`.
- **Model:** `x(θ) = r·cosθ + √(L² − r²sin²θ)`; multiplier `λ` from the implicit step;
  energy booked at midpoint `(θ, x)` speeds exactly as gear losses (`book.rs` pattern);
  dead centres regular because the constraint row is `(dx/dθ, −1)`.
- **Tests (fail first):** displacement matches analytic `x(θ)` to 1e-12 over a
  revolution (incl. dead centres); stroke `= 2r` for three `L/r` ratios; force→torque
  reflection `τ = F·dx/dθ` at θ=30°,90°,150° within 1e-9 relative; energy ledger closes
  over 10 s of free reciprocation (no gain at dead-centre crossing — the classic
  failure this guards); locked-rotor (brake) transmits no gate motion.
- **Perf:** O(1) per element; drivetrain budget unchanged (F6: 1,000 drivetrains
  0.17–0.21 ms projected, ADR-0012).
- **Save/protocol:** none (solver-internal until S2 mounts it).

### S2 — Gate, guides and blade as built matter; crank pin attachment (`mech_world` + server)

- **Files:** `crates/creeer_sim/src/mech_world/types.rs` (`MechKind::CrankPin { offset:
  f64 }` — a pin point on a shaft, geometry only; `MechKind::Gate` is *not* a kind: the
  gate is a built structure/rigid body whose prismatic node is created by mounting, see
  below), `solver.rs`/`topology.rs` (mount a prismatic node on a host entity with an
  axis; `attach_to_axle` crank pin; crank-slider edges discovered from pin-to-gate
  datum distances within tolerance, like gear mesh discovery), `persist.rs`;
  `crates/creeer_net/src/message/mech{,_codec}.rs` (`MechSpec::CrankPin`, one protocol
  bump); server `world/mech.rs` command plumbing; client `mech_view.rs` (pitman drawn
  pin-to-pin from solved positions; gate drawn from its solid/structure, which already
  renders).
- **Data:** none new. Blade = existing steel plate piece with
  `WorkingEnd::Toothed{kerf,pitch,length,tip}` (catalogue bow-saw blade data is the
  interim source; player-forged blade blanks arrive with G3.2 smithing, §7 Q1).
- **Model:** discovery mirrors gear mesh: crank pin on shaft A + gate prismatic node on
  host B with guide axis, pin-to-gate-pin distance ≈ pitman length datum ±0.08 m →
  `Element::CrankSlider`. Housing reaction includes the guide side-force
  `λ·sinφ` mapped to the gate host (recorded approximation if v1 reports crank-side
  reaction only — §7).
- **Tests:** mounted pin+gate reciprocates a built gate solid 0.44 m stroke at shaft
  speed; removing the pitman datum (move host out of tolerance) breaks the edge and
  the gate stops (no ghost drive through air — the bug-hunt class in
  `docs/audits/bug-hunt/mech.md`); save/load mid-stroke restores `θ` and gate phase
  bit-for-bit (angle is saved state; `x` derives from it).
- **Perf:** topology rebuild only on mount/remove/host-move (existing `dirty` pattern;
  host-move re-discovery is the known audit item — gate hosts are static structures,
  re-check on edit only).
- **Save/protocol:** `MECH` section gains pin/gate rows (bump with fixture); gate and
  blade solids save via existing `SOLI`/structure paths, unchanged.

### S3 — Lantern pinion, face mesh, wooden-mesh data (`mech_world` + packs + render)

- **Files:** `types.rs` (`MechKind::Lantern{staves,radius}`, `MechKind::FaceGear` as a
  `Gear` datum or sibling kind — decide in ADR, keep `MechSpec` symmetric),
  `topology.rs` (perpendicular mesh discovery, §3.3B; wooden efficiency/backlash from
  law), `work.rs` (nothing — gear element does the work); `data/materials/*.ron`
  (journal/mesh pair data: `mu_mesh_wood`, `mu_journal` per material + lubricant
  states — extend `MatterLaw` or a mech data table, validator ranges); 
  `crates/creeer_render/src/extrude_shapes.rs` (lantern stave instancing contour is
  client-side boxes/cylinders — no new extrude needed; face-cog contour = spur contour
  with axial cog datum, drawn from built cog pieces when they exist as solids).
- **Model:** mesh ratio `−N_cog/N_stave` (sign by side), efficiency/backlash from the
  cog/stave material pair (hornbeam-on-oak wooden pair ≈0.92, backlash ≈0.02–0.04 rad
  at the pinion — data, flagged estimates with sources); bearing viscous/Coulomb from
  journal pair + greased state (S7 owns the grease state; S3 wires the data path with
  `greased=false`).
- **Tests:** windshaft→wallower cascade ratio and direction correct from placed
  geometry alone (no command tells it); coprime stave count distributes wear markers
  (test reads per-stave contact counts — if wear is deferred, test the *ratio* only
  and record wear in §7); wooden mesh stalls a known torque where iron mesh
  (0.96) would not; jammed triangle of face meshes brakes safely (existing
  `three_gear_loop_jams` behaviour preserved).
- **Perf:** discovery is O(gears×lanterns) on edit only.
- **Save/protocol:** two new `MechSpec` variants — fold into S2's single protocol bump
  if the lead allows holding S2's bump until S3 lands; otherwise bump again (each bump
  is cheap if done in its own branch with fixtures).

### S4 — Rotor flow sample + bucket wheel (`mech_world`, server surroundings, fluids link)

- **Files:** `mech_world/types.rs` (`StepContext` gains a flow-sample provider trait/
  closure replacing `sea_radius`; `Blades` gains `rotor: RotorGeom::{Sail,Float,
  Bucket}` data + `bucket_count/bucket_volume/spill_angle` for buckets — final field
  names in ADR, banned-word-vetted), `work.rs` (dispatch sail/float law (existing,
  with sampled flow) vs bucket fill law; delete the `sea_radius`/`wind×0.25` path),
  server `world/mech.rs` (build samples: wind from `Sky` (unchanged); flume from a
  `TurbineLink` (`sim::hydro::prepare/finish`, pipe network must be stepped by the
  server — if pipe networks are not yet in the player loop, S4a ships *only* the
  provider interface + open-stream sample and records the flume link as the S4b
  follow-up, §7), stream from terrain channel survey); `crates/creeer_fluids` unchanged
  except reusing `turbine_curve`.
- **Model (buckets):** per bucket, fill fraction from inflow while under the flume
  lip, retained until spill angle, emptied at bottom; `τ(θ)=Σ m_i·g·a_i(θ)` with
  `a_i` the horizontal arm; leakage/spill fractions are geometry data (bucket depth,
  lip angle), so η emerges in the 0.65–0.85 band for sane wheels and collapses for a
  wheel spun too fast or drowned (tailwater above bucket lip → negative arm buckets →
  drag). Energy booked: shaft work ≤ `ρgQH` by construction of the fill integral —
  test asserts it.
- **Tests:** still stream → zero torque (sea regression); overshot example of §1.7
  (`H=3 m, Q=0.30 m³/s`, Ø4 m, 24 buckets) delivers 5.5–7.5 kW at its best speed and
  η falls when over-sped ×1.5 or drowned 0.5 m; undershot floats reproduce §1.7's
  ≈0.33 kW example within a stated band; runaway: buckets spill-limited (τ→small at
  high ω), sails runaway-limited by the existing law; flume link (when present):
  joule-for-joule closure with the pipe ledger over 60 s (the `hydro_tests` pattern).
- **Perf:** per-bucket loop is O(buckets ≤ ~48) per rotor per tick — trivial; samples
  are O(1) per rotor. Pipe network step (if S4b) is the F6 multi-rate budget, not the
  60 Hz tick.
- **Save/protocol:** `Blades` field additions bump `MechSpec`/`MECH` (fold with S2/S3
  bump if cadence allows); stream sample derives from terrain + edits (already saved),
  flume from pipe network state (its own save path, unchanged).

### S5 — Edge-line powered contact + law-driven cutting load (server) — *the* step

- **Files:** new `crates/creeer_server/src/world/mech_gate.rs` (≤400 lines; sibling to
  `mech_saw.rs`, reusing its `powered_contact` helper pattern — factor the helper if
  the two presentations diverge), `mech_world/work.rs` (gate work gathering: cutting
  load reported as crank-node load; new `StepOutput::gate_hits` analogous to `SawHit`
  carrying gate id, blade segment, `power_w`), `world/mech.rs` (probe extension:
  `BodyProbe` gains `material: String` (or law id) + engaged-height datum so the sim
  can price `u_rip` — sim must not read packs differently from server; pass the priced
  `u_rip` number, computed server-side from `Densities::law`, like `power_w` today).
- **Model:** per §3.3D. Downstroke only (gate velocity toward cutting direction);
  patch = feed-per-stroke (measured carriage advance since last downstroke) × engaged
  height, presented as one Toothed contact per segment with `energy_j` summing to
  `τ_cut·ω·dt` shaft work; dust = removed kerf volume (one heap at blade, existing
  `lay_sawdust` law); crown guard inherited from the hand path (a log still carrying
  branches is refused, worked by hand first — the ADR-0049 C5 invariant, kept).
  Blade rake datum (gate tilt, built geometry) enters as clearance: upstroke contacts
  are presented only if rake clearance ≤ 0 (blade dragged) — a mis-hung gate *drags
  and heats* observably.
- **Tests (the milestone's proofs):** gravity-fed rig (hand crank, 180 W) saws a
  0.25 m spruce log at fine feed and *stalls* when feed is tripled (power boundary,
  §1.6 numbers within bands); kerf dust mass = removed volume × density to 1e-9
  relative (stationary facts) with the known shared-commit drift tolerance documented,
  not hidden (ADR-0062 pattern); blade stationary in kerf for 100 cranks removes
  nothing (ADR-0049 regression); upstroke with correct rake removes nothing; upstroke
  with zero rake drags (removes kerf-wall material / heats — assert *something*
  measurable moves and the correct-rake control does not); board separates only when
  bonds sever (no completion event); hardwood (oak law) at same feed stalls where
  spruce passes.
- **Perf:** ≤3 raycasts per gate per downstroke tick; zero while gate speed is below
  clip resolution (existing 0.1 mm/tick gate pattern). Mill off (brake on, ω≈0): no
  contacts, drivetrain steps a sleeping island.
- **Save/protocol:** none (contacts are transient; solids save normally).

### S6 — Carriage feed (physical pawl spike → reduced fallback)

- **Files:** server/client built-matter spawn paths reuse existing placement (carriage
  = built structure on wheels; wheels = existing bodies with axle mounts); feed
  geometry drawn by client `mech_view` from solved/body poses. If reduced:
  `crates/creeer_mech` `Element::RatchetFeed`, `mech_world/topology.rs` discovery
  (gate prismatic node + ragwheel coaxial pinion + carriage rack datum).
- **Model:** advance per stroke is a *built length*: pawl pin hole position
  (physical: `feed_advance = pawl_throw × ragwheel_pitch / …`, data on the built
  rocker). Carriage advance happens only while gate moves in feed direction and
  pawl datum engaged (lever the player flips by hand — a clutch capacity, existing
  element).
- **Tests:** advance per stroke = datum ±0.5 mm over 200 strokes at 60 and 100 spm;
  zero advance on downstroke (blade-clearance invariant); pawl lifted → carriage
  free-wheels back under belt (existing winch/belt path) without feeding; feed
  datum changed mid-pass changes advance from the next stroke (no teleport).
- **Perf:** physical spike must hold ≤5 ms worst tick with gate+carriage+log bodies
  awake at 100 spm for 60 s (bench in `target/agent-tmp/`, numbers in ADR). Reduced
  element is O(1).
- **Save/protocol:** carriage/dogs/rails are structures/bodies — no new state; reduced
  element's datum is a `MechPart` field (rides S2 bump).

### S7 — Grease, wear and the millwright's round (data + small states)

- **Files:** `data/materials/*.ron` (journal/mesh μ pairs + lubricant μ by state),
  `mech_world/work.rs` (bearing pair lookup replacing topology constants — do this
  *with* S3 data), server contact path (hand-rubbing tallow onto a journal deposits
  state: `greased_until_tick` on the bearing part — deterministic tick count, saved in
  `MECH`), `docs/future-improvements.md` entries for what is deferred (cog-by-cog wear
  rates, blade flex, gang gates).
- **Tests:** dry journal stalls the §1.7 wheel example at rated torque; freshly
  greased it passes; grease state decays with shaft revolutions (not wall time — a
  stopped mill keeps its grease, a running dusty mill eats it); save/load preserves
  greased state.
- **Perf:** O(1) per bearing. **Save:** one field per bearing part (`MECH`).

### S8 — Starter folio, showcase station, play scene (no new systems)

- **Files:** starter folio RON (`data/` drawings: side elevation with crank geometry,
  plan with rails — the "Sawmill" folio beside ADR-0044's "Footbridge"/"Windmill &
  Winch"), `--mech` showcase gains a fifth station *or* a `--play-bench` scene
  `sawmill` (scripted: dam/flume stub (creative water), wheel, geared crank, gate,
  carriage, one log, N boards; gates on worst tick, boards/minute, dust conservation —
  the fell/knap bench pattern).
- **Tests:** bench scene green in `cargo xtask fast` perf gates; folio stakes and
  snaps a gate frame to dimension (law-8 aid test, ADR-0044 pattern).
- **Art:** Factorio-like per `docs/art-style.md` — timber tones, iron stirrups, worn
  blade steel (`steel` token, edge wear), hazard only where period-correct (none:
  mills predate hazard paint; keep to timber/iron/leather tokens, §8 of that file
  gains a sash-mill entry in the implementing ADR).

**Order rationale:** S1 (solver) → S2 (mounting) proves reciprocation of *matter*;
S3 (gearing) and S4 (water) are independent and may parallelise after S2; S5 (cutting)
needs S1+S2 and a prime mover (hand crank suffices — no water needed to prove the cut);
S6 needs S5's feed datum; S7/S8 polish. A hand-cranked gate (S5 with `Crank` drive,
180 W) is a legitimate intermediate milestone: the player can prove the whole cut/feed
loop before any dam is dug.

---

## 5. Player experience

**Phase 4a (by hand, the mill's parts).** As planned in G3.1 phase 4: the player brings
trees down and clears their branches by axe (emergent, current systems), hews beams flat with adze/axe,
rips planks and cog slabs on sawhorses along a chalk line they drew with chalk in hand
(law 8: a line *they* put in the world), shaves shafts round with a drawknife-type
contact, bores bearing blocks with an auger. Each plank is 1–2 minutes of methodical
work; a mill is dozens of planks — that tedium is *felt* as investment, and it is why
the folio (measure, draft, stake) matters: the player drafts the whole mill on paper
first (side sheet: crank circle, pitman length, gate stroke, wheel diameter; plan
sheet: rails, carriage travel, flume line), stakes it, and the chalk guides snap
placement while every part keeps real mass and FEA.

**Building the mill.** Dam and flume by terrain digging (the `Edits` brush log — earth
is the standing exception, ARCHITECTURE §2) or a trestled leat; wheel raising is a
winch-and-gantry lift (the existing winch primitive, now earning its keep); cogs are
driven into mortises one by one (each a placed piece, wedged with a mallet — timed
work, existing joining queue); the wallower is meshed by packing its bearing wedges
until the knock changes pitch; the blade is hung with gauge stick, plumb bob and
string (§1.3) — a player who skips the string check saws a wandering board and *sees
why* in the board's edge, not in a warning. First motion: headgate cracked open, wheel
creeps, flywheel gathers speed, gate starts its slow stroke, speed rises as inertia
falls out of the equation — the crank-slider's dead-centre pulses are audible as a
soft knock-knock under the water noise until the flywheel carries through.

**Running it.** The sawyer's hands: handwheel (gate) to set water, pawl lever to set
feed, mallet taps on the setworks knee between passes, cant hook to roll the log,
grease rag to the journals every so often, spare cog and file for the blade. Ears do
the instrumentation (law 8): stroke rhythm at ≈100/min, pitch drop as the blade bites
green spruce, pawl *tick* each upstroke, belt squeal when feed outruns power, knock
when a pitman eye has worn oval. Eyes: sawdust heap growing at the blade (one heap,
existing law), board edge coming straight off the gate, water at the buckets spilling
clean or drowning. The loop per board at fine feed is minutes, mostly *attended* —
adjusting feed as the log's heart is passed (grain changes, knots sing differently) —
which matches the plan's methodical register and the real sawyer's job. There is no
progress bar because the board *is* the progress, visible in the kerf shadow.

**Failure as teacher.** Every §1.9 failure is survivable and diagnosable by ear/eye/
hand: stall (ease feed or open gate), belt slip (re-tension or ease load), wandering
board (re-hang with string), dragging upstroke (add rake — move the gate's top
stirrup wedge), broken cog (knock out, drive spare — the downtime is the lesson the
spare-cog box exists for). The mill rewards the same attentiveness the historical
sawyer practised, which is the game's thesis in one machine.

---

## 6. Progression argument (why this is the milestone payoff)

1. **It is the first machine whose inputs are a *site*, not an inventory.** The player
   must measure a fall of water (tape + folio), choose overshot vs undershot vs wind
   from what the site offers, and gear what the site gives (7 rpm, 8.8 kN·m) into what
   the blade wants (100 rpm, ≈100 N·m cutting peaks). No other G3 system forces that
   full chain — measure → draft → stake → build → power → tune — in one loop. It is
   the G3.1 demo loop (`docs/milestones/g3-plan.md` G3.3) in miniature.
2. **It converts phase-4a tedium into leverage.** Dozens of hand-ripped planks become
   one structure that rips planks straight, unattended for minutes at a time, freeing
   the player's hands for the next structure (bridge mill housing, bigger frames).
   Straight boards unlock bigger spans; bigger spans unlock the G3.2 workshop and
   G3.3 demo. The mill is the game's first *capital good*.
3. **It creates the demand that pulls G3.2 into existence.** The one part the player
   cannot yet make well is the steel blade (and final iron gear teeth/bearings).
   A mill running on a catalogue blade makes the first smelted steel *matter* the
   moment it is poured (§7 Q1 sequencing).
4. **Precision becomes visible technology.** Hand boards wander; gate-guided boards
   are true, and the instruments that make them true (string line, plumb bob, gauge
   stick, planed guides) are world objects the player crafts and places. That is
   plan.md principle 13 ("precision is technology") demonstrated, not stated.
5. **It is historically first.** The sash mill (1594) precedes the circular mill by
   three centuries for sound physical reasons (wooden gearing cannot step a wheel up
   to circular-blade speeds cheaply; §7 Q2). Building it first is not nostalgia — it
   is the only powered saw a wooden-gear civilisation can build, which is precisely
   the player's position in 4b.

---

## 7. Risks, open questions for the user, and deferrals

**Open questions (the user decides; recommendations in bold):**

- **Q1 Blade steel before G3.2?** A survival sash mill needs a flat steel blade before
  smelting exists. **Recommendation:** phase 4b ships with the existing catalogue
  blade piece as *assembled matter* (the bow-saw blade data path), framed in the ADR
  as the part G3.2's first forge work replaces; alternatively pull a minimal
  bloomery/forge-weld task into G3.2's front. Never knapped-flint blades (the law
  gate would refuse hardwood work and teach the wrong lesson).
- **Q2 Circular vs sash emphasis.** A powered circular saw already exists (showcase,
  ADR-0062). **Recommendation:** sash is the survival progression machine; keep the
  circular saw as the creative/showcase + later speed upgrade (it needs iron gearing
  and step-up ratios wooden teeth cannot give — an honest tech gate, not a slowdown).
- **Q3 River hydrology depth.** Full catchment discharge (Q from watershed, seasonal
  variation) is a terrain-hydrology project. **Recommendation:** S4 ships provider
  interface + flume-turbine link + local-velocity stream sample from the player's own
  dam/channel geometry; catchment Q is deferred (below) and *stated* in the ADR.
- **Q4 Pitman body vs reduced element; physical pawl vs reduced feed (S1/S6 spikes).**
  **Recommendation:** spike both; ship reduced elements if the physical versions cost
  determinism or tick budget at 100 rpm — the drawn geometry stays honest either way.
- **Q5 Gang (multi-blade) gates?** Cornelis' three-throw crank invites it.
  **Recommendation:** defer — single blade proves the whole loop; gang is S1×3 + setworks
  discipline, a natural later branch.
- **Q6 Starter folio + bench scene scope.** **Recommendation:** ship the folio and a
  `sawmill` play-bench in S8; they are how the lead/user playtests without a dam-digging
  hour first.

**Deferrals to record in `docs/future-improvements.md` (with the ADR):** catchment
discharge/seasonal flow; blade flexure and prestress in FEA gates; per-cog/per-stave
wear rates (v1: breakage only); gear-mesh compliance and belt creep (already on
record, ADR-0012 — the mill inherits them); abstract (away) mill running — the
ADR-0020 rate-equation mode measured from a running mill is the later answer, and the
mill's very slow board rate makes it a poor early candidate; gust spectrum for wind
sites (shared with ADR-0047's tree gap); gate guide reaction reporting if S2 ships the
crank-side-only approximation; disc-saw adoption of the S5 law-driven load (the
`14·R` placeholder retires when S5's pricing moves into `mech_world/work.rs` for both
presentations — do it in S5's branch if the shapes align, else file it).

**Risks:** (i) 100 rpm reciprocation exciting the gate structure's FEA modes — mitigate
by flywheel datum and by the S1 spike measuring gate-frame response before S5;
(ii) pawl/feed determinism (S6 spike gates it); (iii) stream-sample honesty creeping
into a fake flow (guard: the provider returns measured-from-geometry values or zero —
never a tuned constant); (iv) line-count growth — the plan is four solver/attachment
mechanisms plus server presentation, estimated +600–900 production lines against the
deleted special cases it ultimately retires (the disc's constant-torque path);
(v) the banned-words trap in test/function names (`buckle`, `lumber`) — vet names in
review, `cargo xtask fast` enforces.

---

## Appendix A — Worked numbers (one-page summary)

| Quantity | Value | Basis |
|---|---|---|
| Reference mill speed | ≈100 strokes/min, stroke 0.44 m (r=0.22 m) | Ledyard operating practice; r illustrative |
| Feed range | 1/8″–3/4″ (3.2–19 mm) per stroke → 0.32–1.9 m/min | Ledyard ragwheel practice |
| Blade speed (peak) | ≈2.4 m/s (mean \|v\| ≈1.5 m/s) | `1.05·r·ω`, ω=10.5 rad/s |
| Kerf (mill blade) | 3–4 mm, plate 1.5–2.5 mm | period catalogues via Ledyard/Grimshaw |
| Board example energy | ≈137 kJ (4 m × 0.25 m × 3.5 mm, green spruce rip 39 MJ/m³) | `MatterLaw.u_saw·saw_rip_factor` |
| Mean cutting power | ≈180 W (fine feed) … ≈1.1 kW (coarse) | energy ÷ pass time |
| Cutting force / crank torque peak (fine) | ≈360 N / ≈85 N·m (+ ≈240 N·m inertia amplitude) | §1.5–§1.6 algebra |
| Flywheel | `I ≳ 11 kg·m²` for δ≈0.1 at 100 rpm (40 kg rim r≈0.52 m) | `ΔE≈120 J`, `I=ΔE/(δω²)` |
| Overshot example | H=3 m, Q=0.30 m³/s → 6.6 kW @7 rpm, 8.8 kN·m; ≈5.6 kW at crank after gearing | `ρgQHη`, η=0.75 |
| Flutter example | v=2.2 m/s, A=0.175 m² → ≈0.33 kW shaft | `½ρAv³η`, η≈0.35 |
| Wind example | R=3.5 m, v=7 m/s, Cp=0.15 → ≈1.2 kW @42 rpm | `½ρAv³Cp`, λ≈2.2 |
| Hand crank ceiling | 40 N·m stall, ≈180 W peak | `mech_world/work.rs` (existing law) |
| Daily output (historic) | ≲1,500 board ft / 10 h (≈3.5 m³ boards) | secondary summary, §1.2 — order of magnitude |
| Tick budget | worst server tick ≤5 ms (aim 2–3 ms) | plan.md Phase B gates |

## Appendix B — Glossary (period → Creëer mapping)

- **Sash / gate / muley** — the reciprocating blade frame. In code: built frame riding a
  prismatic drivetrain node; never a kind.
- **Millsaw** — the gate blade (flat, toothed, tensioned). In code: steel plate piece
  with `Toothed` working end, bonded into the gate.
- **Pitman** — crank-to-gate connecting rod. In code: solved pin-to-pin link (S2);
  pitman length is a built datum.
- **Ragwheel** — ratchet-toothed feed wheel (Ø≈1.2 m at Ledyard). In code: toothed
  wheel + cogs engaging carriage mortises (S6).
- **Carriage / knees / dogs / setworks** — wheeled log frame / sideways index posts /
  log clamps / thickness indexing. All built bodies and bonds.
- **Cog wheel / pit wheel / brake wheel / great spur wheel** — rim with inserted
  individual teeth. **Lantern pinion / trindle** — stave cage pinion. **Wallower** —
  the lantern/face wheel that turns the upright shaft. In code: `Gear`/`FaceGear` +
  `Lantern` attachments, `Element::Gear` solver (S3).
- **Flutter wheel / breast / pitchback / overshot** — undershot small wheel / mid-head
  wheel / gravity bucket wheels. In code: `Blades` with float/bucket geometry data
  under one flow sample (S4).
- **Hanging, rake, liberty** — blade tension/alignment ritual; top-teeth-forward tilt
  (≈3× feed per stroke). Player adjustments with string/plumb/gauge aids.
- **Reefing, winding, brake band** — sail-area throttle, cap yaw, band brake. Existing
  rotor + clutch-to-housing + host yaw.

## Sources

Verified by fetching during this research (2026-12-12):

- Ledyard Up-Down Sawmill (operating preservation mill) — "How the Ledyard Sawmill
  Works" and "Hanging the millsaw", `ledyardsawmill.org/sash-sawmills/…`: 100 strokes/
  min, 6-ft millsaw, feed 1/8″–3/4″/stroke, ≈1 ft/min at smallest feed, ragwheel
  Ø4 ft with mortise row, carriage return by bevel + belt, 3–4″ unsawn tail, stirrup/
  lug-pin tensioning, gauge-stick parallelism, plumb-bob rake 3/8″–1/2″, string-line
  twist check. <https://www.ledyardsawmill.org/sash-sawmills/how-the-ledyard-sawmill-works>
  and <https://www.ledyardsawmill.org/sash-sawmills/millsaws/hanging-the-millsaw>
- Ledyard — "Water wheels and turbines" (Evans/Ellicott wheel typology, flutter wheels
  driving sash mills before turbines, turbine vs wooden-wheel failure modes):
  <https://www.ledyardsawmill.org/water-turbines/water-wheels-and-turbines>
- Encyclopaedia Britannica — "Sawmill" (log-frame/gang reciprocating blades, 4–50):
  <https://www.britannica.com/technology/sawmill>
- Illinois Windmills (Thomas Haskell) — "Mill Operation" (brake wheel → wallower →
  upright shaft; spare cogs; hog lard / sheep lard / beeswax lubrication; brake-band
  pulsing; reefing points; quartering the cap; tail fan, Lee 1745):
  <https://www.illinoiswindmills.org/mill-operation>
- Mills Archive Trust glossary — "Lantern Pinion" (staves between trindle boards
  serving as cogs) and "Wallower" (first driven wheel, brake/pit wheel → upright
  shaft), via `millsarchive.org/glossary/a-z-glossary/` (search-indexed; direct fetch
  timed out during research — re-verify at ADR time).
- Cornelis Corneliszoon patent chronology (1593 octrooi, 1594 first mill, 1597
  three-throw crank, Zaan counts 1630/1731) — secondary summaries (History of Holland;
  Superscout) via search, cross-checked for date agreement; primary patent drawing in
  the Nationaal Archief resolutions of the States of Holland, 1593, as reproduced in
  the Corneliszoon literature. Wikipedia was rate-limited (429) throughout this
  research and no claim above rests solely on it.

Books and papers cited bibliographically (via the Ledyard bibliography and repo
research; read directly before citing numbers in the implementing ADR):

- Evans, O. (1795). *The Young Mill-Wright and Miller's Guide* (Ellicott, "Of
  Sawmills", Part V, saw hanging p.83, Evans addendum p.90; wheel plates I–III).
- Craik, D. (1870). *The Practical American Millwright and Miller*. Philadelphia:
  Henry Baird (saw hanging pp.210–212).
- Grimshaw, R. (1882). *Saws: History, Development, Classification…*. Philadelphia:
  Claxton, Remsen & Haffelfinger (millsaw catalogues pp.218–219).
- Parsons, S. E. (1856). *The Sawyers Companion* (rake vs feed, p.14,16).
- Reynolds, T. S. (1979). "Scientific Influences on Technology: The Case of the
  Overshot Waterwheel, 1752–1754", *Technology and Culture* 20(2); (1983). *Stronger
  Than a Hundred Men: A History of the Vertical Water Wheel*. Johns Hopkins.
- Hunter, L. C. (1979). *History of Industrial Power in the United States, Vol. 1:
  Waterpower in the Century of the Steam Engine*. Eleutherian Mills-Hagley.
- Nuernbergk, D. M. (2025). "Overshot Waterwheels: Design Flow and Calculation
  Examples", Springer (efficiency/loss-budget method for §5 S4).
- Manwell, J. F. et al. *Wind Energy Explained* (Cp/λ bands for traditional sails).
- Atkins, T. (wood-cutting mechanics); Franz, N. C. (sawing research) — via
  `docs/research/tool-work-calibration.md` and ADR-0048/0062 in this repo.

In-repo authorities relied on: `LAWS.md`; `plan.md`; `docs/milestones/g3-plan.md`;
`ARCHITECTURE.md` §1–§2, §5; `docs/adr/0045-composable-mechanical-power.md`,
`0046-unified-solid-interactions.md` (incl. W3-4/W3-10 addenda),
`0049-mech-persistence-and-powered-saw.md`, `0062-powered-contact.md`;
`docs/future-improvements.md` (powered-tool rows); `docs/art-style.md`;
`docs/research/tool-work-calibration.md`; and the verified code paths in §3
(`creeer_mech`, `mech_world`, `solid/work`, `world/mech_saw.rs`, `extrude_shapes.rs`,
`data/materials/engineering.ron`).




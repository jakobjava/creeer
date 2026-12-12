# G6 research: vehicles built from your own parts

- **Status:** research for a future milestone. No dates, no code. Written against
  `LAWS.md` (top authority), `plan.md`, `docs/milestones/future-roadmap.md`
  (G6 outline, lines 150–160, and P6, line 39), `docs/milestones/g3-plan.md`
  (what comes just before), `ARCHITECTURE.md`, `docs/art-style.md`,
  `docs/future-improvements.md`, and the ADRs this area touches (index:
  `docs/adr/README.md`). Every claim about today's code was checked by reading
  or grepping the file cited; line numbers are that file's lines at the time of
  writing.
- **Loop:** build a truck, boat or plane from parts you made, fuel it, drive
  it, crash it (`docs/milestones/future-roadmap.md:150-160`).
- **One-sentence recommendation:** a vehicle is not a new kind of thing — it is
  a built `Structure` (`crates/creeer_physics/src/structure/mod.rs:1` already
  names vehicles its subject) plus wheel bodies jointed to its nodes, a
  `creeer_mech` drivetrain mounted on it, and the existing air/water couplings;
  the genuinely new work is (1) a patch tyre contact law on the one contact
  path, (2) letting a jointed, deformable group take crash substeps, (3)
  driver prediction in multiplayer, and (4) soil as a contact material. Get
  those four right in the foundations already in flight, or G6 is a rewrite.

Conventions: SI units throughout. "Derived" numbers show their arithmetic in
Appendix A. Ranges are for the real devices named; they are design targets for
tests, never constants to bake into code (LAWS law 2,
`LAWS.md:31-37`).

---

## 0. What the laws already decide

These are not open for G6 to re-decide; they shape every section below.

1. **One kind of matter** (`LAWS.md:22-27`): everything is a body of a material held by bonds.
   A wheel is a body (solid, or built structure of felloes/spokes/hub), an axle a joint, a tyre
   the contact law of a material pair over a patch — not a raycast `VehicleWheel` (§2).
2. **Materials are data** (`LAWS.md:31-37`): no tyre coefficients or gear efficiencies in code;
   pack rows only (`crates/creeer_materials/src/law.rs:17-79`, `friction.rs`). An invented
   elastomer must roll correctly with no code change (made-up-material test).
3. **Conservation** (`LAWS.md:39-43`): fuel in = work + exhaust + heat; brake heat to a thermal
   node; cut-away tyre/hull matter becomes chips or leaks. The drivetrain already books this way.
4. **What you see is simulated** (`LAWS.md:45-51`): a tyre drawn flattened by load flattens by
   the same deflection the contact law used; a spoked wheel collides as round as it is drawn.
5. **One interaction chain** (`LAWS.md:57-63`): driving is a contact (the patch), steering a
   joint, crashing bonds and members failing. No "driving model" silo (Principle 14, ADR-0046).
6. **The player acts only through their body** (`LAWS.md:65-71`): the driver holds the rim,
   presses pedals, works levers — or the vehicle does not move. Keys aim hands/feet; they never
   apply torque. (Open question §6 Q2: today's character has one leg strut, no modelled feet.)
7. **No hidden knowledge** (`LAWS.md:83-97`): no readouts the world does not contain. A gauge the
   player built, needle driven by pipe or shaft, is a thing in the world and allowed.
8. **Fast and real together** (`LAWS.md:131-136`; `plan.md` Phase B principle 4): worst server
   tick ≤5 ms on the development machine (aim 2–3 ms, p99 ≤2 ms). The reference tick grows its
   vehicle load from G6 (`plan.md:58`).
9. **Precision is technology** (`plan.md:69`): paper drawings + G3 measuring tools make a vehicle
   straight enough to drive before G6; CAD comes at G7/G10. A crooked axle pulls crooked — a feature.

---

## 1. The real thing

### 1.1 The loop, as an energy chain

Every road vehicle is the same chain; a boat or plane swaps the last links:

```
fuel/air (or steam, or a battery)            chemical energy, MJ/L or MJ/kg
  -> engine cycle                            torque at a crank, reaction on its mount
  -> clutch                                  capacity N·m, heat when slipping (J)
  -> gearbox, shaft, differential           torque × ratio, losses per mesh (%)
  -> axle / half-shafts                     torque at each wheel (N·m)
  -> brake discs (when slowing)             torque to housing, heat to discs (J, K)
  -> tyre patch                             Fx longitudinal, Fy lateral, Fz load (N)
  -> ground                                 reaction; soil may sink, water/ air take drag
  -> chassis through suspension links       spring/damper forces, geometry changes
  -> driver, cargo, air pressure, fuel slosh   everything else is carried load
```

Two facts drive the whole milestone:

- **The only place the vehicle touches the world is four patches the size of
  a postcard** (each ≈ 0.15 m × 0.10 m for a car tyre). Everything the driver
  feels — acceleration, cornering, braking, wheelspin — is decided by how
  force grows with slip inside those patches (§1.2).
- **Torque is never free.** Every engine torque is paid for by a reaction on
  the mount, every brake torque ends as heat in a disc, every slipping clutch
  or spinning wheel converts fuel to heat at the patch. Creëer's drivetrain
  already books this exactly (§3.3); G6 must not let a shortcut (a "throttle"
  force at the wheels) reintroduce free energy.

Worked envelope (Appendix A): a 1,200 kg car needs only ≈12 kW at the wheels
at 100 km/h on the flat (road-load ≈420 N), but a 100–0 stop dumps 460 kJ
into its brakes and a 15 m/s crash presents ≈135 kJ to the chassis. A 12 t
truck needs ≈57 kW at the wheels at 80 km/h and ≈156 kW more on a 6 % grade.
The player's first engines (G4 steam, G5 combustion) must reach these sizes,
or the first vehicle is a hand-pushed cart — also a fine first slice (§5, S1).

### 1.2 Wheels and tyres: rolling is a contact, not a constraint

**The rigid wheel (first, and enough for the first vehicles).** A wooden wagon wheel is a built
`Structure`; a steel disc wheel is a solid. It rolls on an ordinary contact — normal force,
friction capped at μ·Fz, rolling resistance from the lever ahead of the contact centre. Creëer
already has the pieces: coupled Coulomb friction, drilling friction and a rolling-resistance
lever (capped at 4 mm point / 15 mm patch) in the rigid solver
(`crates/creeer_physics/src/world/tgs/contact.rs:345-377`), stick-offset springs in the implicit
path (`crates/creeer_physics/src/world/friction.rs:1` already says "wheels later"). What a rigid
wheel cannot do is *flex*: a point contact sticks or slides, so lateral force arrives instantly
with no progressive rise — honest for an iron shoe at walking pace, wrong for pneumatic tyres.

**The pneumatic tyre.** Six numbers describe it, all measurable on a tyre
test rig and all derivable, in principle, from rubber data + geometry +
inflation state:

| Quantity (car tyre, ≈205 mm wide, 4 kN load) | Typical range | Why it matters |
|---|---|---|
| Vertical stiffness | 150–250 N/mm (1.5–2.5×10⁵ N/m) | Deflection 16–27 mm at 4 kN; sets patch length and ride |
| Inflation pressure | 200–250 kPa gauge (truck: 700–900 kPa) | Stiffness, patch shape, heat; a *state*, made by a pump (G4/G5 pipes) |
| Peak friction μ (dry asphalt) | 1.0–1.2 (wet 0.4–0.7, ice 0.08–0.2) | Peak Fy or Fx ≈ μ·Fz; falls ≈10–20 % as Fz doubles (load sensitivity) |
| Cornering stiffness Cα | ≈700–900 N/degree at 4 kN (≈4–5×10⁴ N/rad) | Fy ≈ Cα·α for α ≲ 4°; the steering feel |
| Relaxation length σ | 0.3–0.6 m | Fy responds over ≈σ of rolling, not instantly (lag, shimmy) |
| Rolling resistance coefficient Crr | 0.008–0.012 car, 0.005–0.007 truck, 0.02–0.05 soft soil | Force ≈ Crr·Fz; power becomes heat in the carcass (§1.2, heat) |

Scaled the same way: a truck tyre at 10 kN has stiffness ≈800–1,200 N/mm, deflection 8–12 mm,
Cα ≈1,500–2,000 N/deg; a bicycle tyre at 0.7 kN ≈60–90 N/mm, ≈8 mm, μ≈0.6–0.9 on tarmac. These
are handbook ranges (Appendix C) — **validation targets**, never code constants.

**How force grows with slip (the brush picture).** Inside the patch, tread
elements stick to the road and deflect backwards (longitudinal slip κ) or
sideways (slip angle α) until the required shear reaches μ times the local
pressure, after which they slide. Integrating over the patch gives the
classic saturating curves:

- Fx = 0 at κ = 0; rises ≈ linearly (stiffness ≈ Cα-scale, tens of kN per
  unit slip), peaks near κ ≈ 0.1–0.2 at μ·Fz, then falls slightly to a
  sliding value (0.7–0.85 of peak on tarmac) — the fall is the driver's
  warning that the wheel is spinning.
- Fy = 0 at α = 0; rises ≈ Cα·α, peaks near α ≈ 8–12°, then falls toward the
  sliding value. Past ≈ 25–30° the tyre is sideways and grip is whatever
  sliding μ remains.
- **Combined slip:** the patch cannot exceed its friction circle/ellipse,
  √(Fx² + Fy²) ≤ μ·Fz (ellipse exponents vary by tyre). Braking in a corner
  spends the same friction as cornering; that single fact is most of vehicle
  behaviour. A point-contact Coulomb law gets the circle for free but none of
  the rise, peak placement, relaxation or load sensitivity.

The **brush model** (Fiala 1954; Dugoff et al. 1970) needs only physical parameters — bristle
stiffness (rubber shear modulus, tread depth), patch length (deflection, pressure), μ factors
(load sensitivity) — all pack data or geometry. It is the natural Creëer model (§4.2). The
**Pacejka Magic Formula** fits rig curves with ≈80–100 coefficients per tyre/load/pressure point:
*test output*, not material data — an excellent validation oracle, a poor runtime law for a tyre
the player moulds at an untested size, and per-tyre-name coefficients would break LAWS law 2.
Racing games use it because their tyres are catalogue objects (§2), which Creëer forbids itself.

**Heat, pressure, wear, failure.** At 100 km/h a car tyre dissipates ≈1.1 kW into ≈9 kg of
rubber (Appendix A), equilibrating at ≈60–85 °C; +10 K raises pressure ≈3.5 %. Underinflate by
20 % and deflection, heat and shoulder wear climb; sustained >120 °C degrades rubber and carcass
bond. A puncture decays pressure through the hole (Torricelli, as hull flooding already does),
deflection grows, rim meets road; a blowout's step change in patch and asymmetric braking must
emerge from the pressure state, not a script. Wear is tread volume leaving (Archard, as tool wear
works), changing radius and μ. No "tyre health bar" (LAWS 8): the player sees the sag.
**Off-road.** On soil the patch sinks (Bekker pressure–sinkage p = (kc/b + kφ)·zⁿ, n≈0.7–1.3,
bulldozing ahead; Crr to 0.05+). Creëer's contacts currently press as concrete (30 GPa,
`crates/creeer_physics/src/world/mod.rs:147`; recorded limit) — a wheel that cannot sink drives
on rock in a field. §4.2/§4.8 treat soil as a contact material with sinkage; rut-cutting is
deferred (§6 Q5).

### 1.3 Suspension and steering geometry

**Suspension** keeps the patch loaded while the chassis moves. Real numbers
for a car corner: sprung mass ≈300–400 kg, wheel rate (spring at the wheel)
20–30 N/mm → ride frequency ≈1.0–1.5 Hz (√(k/m)/2π), damper ≈1,500–3,000
N·s/m (damping ratio 0.25–0.35), travel 80–150 mm. Unsprung mass (wheel,
hub, part of each link) ≈30–50 kg hops on the tyre spring (200 N/mm) at
≈10–14 Hz — the judder after a bump. A truck corner: sprung ≈1,500 kg,
leaf-spring rate 60–120 N/mm, frequency ≈0.8–1.2 Hz, travel 100–180 mm.
Leaf springs, torsion bars and coils are buildable: a leaf's bending *is* the spring (no spring
constant); a damper is a piston forcing oil through an orifice (`creeer_fluids` physics), or a
strut-like element solved in the step before its internals exist (§3.2). Linkages (wishbones,
live axles, trailing arms) are closed loops of jointed bodies — camber/toe change emerges, at the
known price that jointed groups are the expensive path (ADR-0022). Four such corners plus steering
are exactly the load P6 (§4.8) must measure, not assume away.

**Steering.** Ackermann geometry (inner wheel turns more than outer,
cot δo − cot δi = track/wheelbase) is what a tie rod between two steering
arms produces if the arms are angled correctly — the player builds the
angle, the tie rod (a strut or a thin structure) enforces the rest. Caster
(3–7°) puts the kingpin's ground intersection ahead of the patch centre by
the mechanical trail (10–30 mm); the tyre's own lateral force acts behind
the patch centre by the pneumatic trail (20–40 mm at road speeds), and the
sum is the self-centring ("aligning") torque the driver holds against.
Scrub radius (kingpin axis to patch centre, ±30 mm) sets kickback and brake
pull. None of these numbers should exist in code: they are distances between
places the player put joints and patches. Steering ratio (wheel turns lock
to lock ÷ road-wheel angle, ≈12–20:1 in a car) comes from the rack/pinion
or box geometry the player built.

Historically the first vehicles steered a whole front axle on a fifth-wheel pivot with one hinge
(and a drawbar for trailers in the same joint). Build that first; modern corners are geometry
progression, not a new system (§5).

### 1.4 Clutch, gearbox, differential, brakes

All four already exist as `creeer_mech` elements with exact energy books
(`crates/creeer_mech/src/drivetrain.rs:33-80`, ADR-0012): compliant `Shaft`,
rigid `Gear` with ratio/efficiency/backlash, `Planetary` whose teeth = 1
*is* an open differential, `Belt` with capstan capacity
(`belt_capacity`, `drivetrain.rs:82-88`), `Clutch` (capacity set from
outside: a pedal), `Bearing`. The F6 benchmark already runs 1,000 complete
car powertrains — engine bearing, 400 N·m clutch, 5-ratio gearbox,
propeller shaft, open differential, two braked wheels, belt to alternator —
at 0.085–0.105 ms per tick on the development machine, 0.17–0.21 ms
projected to min-spec against a 0.3 ms budget
(`crates/creeer_tools/src/mech_bench.rs:1-92`, ADR-0012 Cost). The drivetrain
is **not** the performance problem and not the physics problem. The physics
it still lacks is listed in ADR-0012's own limits and in
`docs/future-improvements.md` (Heat/electricity/drivetrains): rigid meshes
(no tooth compliance), no belt creep below the slip limit, static = kinetic
friction (no Stribeck), no churning (no-load) losses, two machines on one
train coupled only a step apart, and a housing that feels only turning, not
the body's linear acceleration. For G6 the load-bearing three are:

- **Gear selection is a topology edit while running.** Which `Gear` elements mesh is state;
  building its factor on the tick thread is the "large networks' first step" cost class (20.7 ms
  for 20,000 nodes today). A gearbox is ≤10 elements, so the *pattern* matters more than the cost:
  build beside the tick, swap at a fixed tick (P4, `future-roadmap.md:37`); save/protocol must say
  which gear is engaged (§4.7).
- **Differential variants are compositions, not code.** Open: `Planetary{teeth:1}` — equal torque
  split, so one wheel on ice caps both (emergent classic). Locked: clutch across the side gears at
  full capacity. Limited-slip: the same clutch at preload. Bevel drive at the axle is a `Gear`
  mesh between perpendicular axes (`Part.axis`, `drivetrain.rs:92-102`).
- **Steered driven wheels break the fixed-axis assumption** (§4.3): a knuckle's axis turns with
  steering (real cars: CV joints). Either half-shafts are real jointed bodies whose angle the
  drivetrain node follows, or each corner carries its own drivetrain island on the knuckle node
  (`Mount`, `crates/creeer_sim/src/mount.rs:32-85`). Hardest modelling decision here; a live rear
  axle avoids it and is the right first slice.

**Brakes and clutch.** A disc brake is a `Clutch` wheel-to-housing with capacity from pedal
force × linkage (the bench's exact shape, `mech_bench.rs:69-75`): a car disc (r_eff 0.12 m,
μ≈0.35, clamp ≈20 kN) makes ≈1,700 N·m per wheel, four make the ≈0.8 g stop. Heat per 100–0 stop
≈580 kJ into ≈24 kg of iron ≈50 K adiabatic; repeated stops fade pads (μ falls >300–400 °C).
`take_heat` (`drivetrain.rs:282-285`) already feeds the thermal network — discs as thermal nodes
is plumbing. Drums are the same element with geometry-derived capacity. Hill-hold and parking
brakes emerge from capacity vs grade force; no assist is allowed. A clutch (Ø≈200 mm,
300–400 N·m for a 200 N·m engine) loses exactly ½·J₁J₂/(J₁+J₂)·Δω² engaging — a validated
`creeer_mech` identity — turning a 2 s launch's ≈10–30 kJ into plate heat: a burnt clutch is a
failure the driver can cause, through the same ledger.

### 1.5 Powerplants: what G4 and G5 hand to G6

G6 follows G4 (steam/electric) and G5 (fuels) (`future-roadmap.md:128-160`). Efficiencies set
what a vehicle can do; **reaction torque and starting behaviour** set how it feels. Demand on
G4/G5 (§4.4): each engine is a real crankshaft node in a `creeer_mech` drivetrain with its mount
reaction — not a torque black box — or lurch, stall and roll-back cannot emerge in G6.

| Prime mover | Brake thermal efficiency | Fuel energy | Specific consumption | Starting / character |
|---|---|---|---|---|
| Steam, simple road engine (G4) | 5–10 % | coal 24–30 MJ/kg; wood (dry) 15–19 MJ/kg | steam 10–20 kg/kWh (water! a tender problem) | minutes to raise steam; torque from rest, no gearbox needed; boiler 1.0–1.8 MPa |
| Steam, compound + condenser (stationary practice) | 12–20 % | as above | less water | the mill engine, not the lorry |
| Pre-1910 petrol (G5) | 15–22 % | petrol ≈34 MJ/L, 42–44 MJ/kg | ≈350–450 g/kWh | hand crank; stalls below idle speed |
| Modern Otto (reference only) | 30–38 % | as above | ≈250–290 g/kWh | — |
| Diesel (G5) | 35–45 % (large slow: ≈50 %) | diesel ≈36 MJ/L, 42.5 MJ/kg | ≈200–240 g/kWh | compression ignition; torque-rich, no throttle plate |
| Electric motor (G4) | 85–95 % at shaft | battery 0.1–0.26 kWh/kg (lead-acid ≈0.09, Li-ion ≈0.25) | — | full torque at 0 rpm; no clutch/gearbox needed; lead-acid mass dominates |

Worked consequence: the §1.1 truck cruise (≈57 kW at the wheels, ≈63 kW at
the shaft after driveline losses) burns ≈14 kg/h of diesel, ≈17 kg/h of
petrol at period efficiency, or ≈90 kg/h of coal at 8 % — which is why steam
lorries carried a bunker and a water tank and stopped often, a logistics loop
the player will feel in their legs. A lead-acid electric truck of the same
duty carries its energy at ≈0.09 kWh/kg: 63 kW for 2 h is 126 kWh ≈ 1.4 t
of battery. These masses are why the first G6 vehicles are what they are.

**Engine as built mechanism.** Reciprocating torque pulses (≈3× mean per cylinder firing),
ringing the drivetrain at its torsional frequency √(k(J₁+J₂)/(J₁J₂)) through a compliant shaft
and shaking the mount; stall emerges below idle speed as the cycle cannot complete. Steam (double
acting) starts from rest under load — why steam wagons needed only a 2-speed box. Black-box torque
curves from G4 would delete all of this from G6 (§4.4).

### 1.6 Water: displacement, resistance, propulsion

Creëer already floats bodies correctly at the hydrostatic level: exact
submerged volume of sphere/box/hull shapes, buoyancy −ρVg at the centre of
buoyancy, and flooding through an opening by Torricelli's law (ADR-0014;
`crates/creeer_sim/src/sea/mod.rs:1-16`, `sea/flood.rs:1-5`). What a boat
adds:

- **Resistance** = friction (ITTC Cf = 0.075/(log₁₀Re−2)²; 20 m hull at 3 m/s ≈0.6 kN on 60 m²,
  Appendix A) + wave-making (peak near Fr = V/√(gL) ≈ 0.4; "hull speed" ≈1.25√L ≈4.0 m/s for
  20 m) + form drag. Today: one quadratic drag on wetted projected area + heave radiation damping
  (`sea/couple.rs:31-107`). The friction/wave split must come from hull geometry.
- **Added mass is a tensor.** Sideways acceleration entrains far more water than forward (a ship's
  sway added mass can exceed its displacement). Today's isotropic ½ρV (`sea/mod.rs:32-33`) makes
  barges drift too easily sideways. The tensor is computable from hull shape moments — recorded
  as deferred in `docs/future-improvements.md` Fluids.
- **Propellers/rudders are aero surfaces in water** (`sim::aero` already treats submerged surfaces
  with sea as medium, `aero.rs:147-155`). A propeller is rotating pitched panels: thrust from
  panel lift, shaft reaction as a `creeer_mech` external load, efficiency 0.55–0.75, slip 20–40 %.
  Missing: inflow — panels must see water they themselves accelerate (one momentum ODE per
  propeller). Sails are the same panels stationary.
- **Seaway.** Waves, roll radiation damping, water over deck and sloshing are recorded limits.
  Sloshing matters once holed: today's flood water "lies on the floor" at a fixed centre
  (`sea/flood.rs:1-5`); a free surface running to the low side is what capsizes damaged boats.

### 1.7 Air: panels, stability, propulsion

Wing numbers a player-built plane must meet (derived, Appendix A): a
1,000 kg, 16 m² wing at CLmax 1.5 lifts off at ≈25 m/s; a Wright-scale
machine (340 kg all-up, 47 m², 9 kW) flies at ≈10–13 m/s on 12 hp. Finite
wings: lift slope ≈0.08–0.11/deg, induced drag CDi = CL²/(π·AR·e) (half a
small plane's drag in the climb), stall at 14–18° with CLmax 1.2–1.6 clean.
`creeer_fluids::aero` already implements attached flow by lifting line,
Viterna stall blend, Prandtl–Glauert/Ackeret compressibility, skin friction
and heating (`crates/creeer_fluids/src/aero/mod.rs:1-12`, ADR-0014), and
`sim::aero` applies each surface at its offset with a dashpot slope, in
parallel per node (`aero.rs:186-232`) — so a wing built from panels on a
flexible structure already feels its own bending. Recorded gaps that bite a
plane: **aero interference** (downwash on the tailplane, no pitching moment
about a panel's own centre, no wake) — without a pitching-moment term a
cambered wing trims wrong and stability must be faked by placement
(`docs/future-improvements.md` Fluids; ADR-0014). Propeller as in §1.6
(in air, efficiency 0.75–0.85 static-ish, thrust vanishes at pitch speed).
Ground effect (lift rise within ≈half a span of the surface) is absent from
the panel law and will make take-offs float wrong by ≈10–20 % of lift near
the ground — a stated limit, not a special case to add silently.

Stability is emergent or absent: if moment transfer (`Surface.offset` → torque arm) is exact, a
well-built plane flies hands-off and a bad one spins, with no augmentation code — the Principle-14
test S6 must pass before any flight-model tuning.

### 1.8 Crashes: energy, structure, occupants

A crash is a structure struck at speed, then a pile, then often a fire. The physics exists; the
cost is the problem (§4.1, §4.8):
- **Energy:** 1,200 kg at 15 m/s = 135 kJ; over 0.5 m crush ≈270 kN mean, ≈23 g mean. Absorbed by
  plastic hinges (≈2–3 kJ each; dozens must engage), fastener pull-out (Eurocode-5 laws exist),
  fracture past UTS, and pile friction.
- **Why substeps:** a 60 Hz step spreads stopping over 16.7 ms and never yields a stiff member —
  energy vanishes instead of crushing. Hence ≤0.5 ms impact substeps (`stepping.rs:1-14`; within
  1 % of analytic crush 5–20 m/s). The 10-car scene's struck tick measured 91 ms (P6 ≤5 ms, §4.1).
- **Emergent failures:** permanent set (frame steers crooked after), buckling splits, fastener
  withdrawal, bond severance (§3.1), wheel detachment (needs joint ratings — none exist, §3.2),
  blowout (§1.2), fuel leak (Torricelli), boiler burst (G4), fire (thermal + chemistry).
- **Occupants:** injury is already judged by deceleration/HIC/bone load (ADR-0023). The driver is
  a body in a member box; if interior shapes collide, injury follows. A seatbelt is a tension bond
  with a working buckle — the difference between survivable 23 g and the dashboard at 15 m/s.

---

## 2. Prior work: how games and engines do vehicles

What is real, what is faked, what performs, what players love or hate. The
pattern to notice: **every shipped vehicle system is a bargain between a
tyre/contact model someone could afford and a chassis model someone could
afford.** Creëer is unusual in already owning the expensive chassis
(implicit FEA + bond graph) and the exact drivetrain; its bargain must be
spent on the contact patch and the crash cost, not on inventing a vehicle
solver.

| System | Tyre/wheel model | Chassis/damage | Net/perf character | Verdict for Creëer |
|---|---|---|---|---|
| Unity PhysX `WheelCollider` | Raycast suspension (spring 35,000 N/m, damper 4,500 N·s/m defaults) + slip-curve friction (extremum slip 0.4, asymptote 0.8) [Unity docs](https://docs.unity3d.com/Manual/class-WheelCollider.html) | Rigid chassis | Cheap; the raycast wheel cannot be cut, burnt, detached or sink into mud; lateral load only through the raycast point | Reject the raycast wheel (violates LAWS 1/4/5); steal nothing but the numbers as sanity ranges |
| Godot `VehicleBody3D` | "Raycast vehicle system commonly found in physics engines"; docs warn it "has known issues and isn't designed to provide realistic 3D vehicle physics", no gears [Godot docs](https://docs.godotengine.org/en/stable/classes/class_vehiclebody3d.html) | Rigid chassis | The vendor's own disclaimer is the survey result | Reject; evidence that raycast vehicles are a prototype tool everywhere |
| PhysX vehicle (NVIDIA) | Raycast wheels + tire friction configs, Ackermann steering helpers; reduced-coordinate articulations as the general joint solver [PhysX SDK](https://developer.nvidia.com/physx-sdk) | Rigid/articulated | Industry "proven at scale" for games | Adapt the *articulation* idea (already ADR-0022's amendment path), reject raycast wheels |
| Bullet `btRaycastVehicle` / MuJoCo | Bullet: raycast vehicle demo lineage. MuJoCo: no vehicle system; general contacts with condim up to 6 (2 tangential + torsional + 2 rolling friction dims), soft-constraint impedance, elliptic cones [MuJoCo docs](https://mujoco.readthedocs.io/en/stable/modeling.html) | MuJoCo: rigid/articulated only | MuJoCo is the honest generalist: rolling resistance is a friction dimension, not a vehicle feature | Take MuJoCo's framing (our TGS already has drilling + rolling dims); our chassis is FEA where MuJoCo has none |
| BeamNG.drive | Tyre as a beam ring with pressure; vehicle = node-beam soft body, `beamDeform` (permanent set) and `beamStrength` (break) thresholds per beam, core at 2,000 updates/s, explicit [JBeam intro](https://documentation.beamng.com/modding/vehicle/intro_jbeam/) · [architecture](https://documentation.beamng.com/beamng_tech/architecture/) | Soft-body crash is the product; beams are axial-only, boxes need diagonal braces | Deterministic mode exists but "other sources of nondeterminism" remain [determinism](https://documentation.beamng.com/beamng_tech/deterministic_mode/); no server-authoritative netcode | Steal the two-threshold semantics (already taken into the bond graph, ADR-0059); reject 2 kHz explicit stiffness-capped matter (ADR-0035 §Prior work) |
| KSP (Unity) | Unity wheels; part joints break at `Joint.breakForce/breakTorque` vs solver force [Unity docs](https://docs.unity3d.com/ScriptReference/Joint-breakForce.html) (via prior survey) | Rigid parts; joint-break is the whole damage model | Per-joint reaction breaking is the minimal real bond | Take the principle (joint ratings from fastener data); reject "no stress field beyond the joint" |
| Stormworks / Brick Rigs / Besiege | Block-built vehicles, game-specific wheel/buoyancy fudges | Damage by block HP / detachment rules [unverified in fetched sources; Steam pages found 2026-12 survey] | Players love building; driving feel is arcade | Borrow nothing mechanical; borrow the lesson that *building* the vehicle is the game |
| Space Engineers / From the Depths | Wheels/props on rigid grids | Block HP sums; penetration subtracts HP [SE damage](https://spaceengineers.wiki.gg/wiki/Damage_Mechanics) | HP counters perform, and lie | Reject as laws (Principle 14); cited as the archetype fake |
| Teardown | Voxel-material vehicles | Face-adjacency connectivity splits the object; material hardness tiers vs tool table [modding docs](https://teardowngame.com/modding/index.html) | Fixed 60 Hz sim separate from render; MP is host-simulated, not deterministic replication | Connectivity-by-shared-face is what our bond graph derives from solids (ADR-0046/0059); tier tables rejected |
| Factorio / Satisfactory | No physical vehicles (trains on rails; cars are scripted sprites) | — | — | Irrelevant mechanically; relevant aesthetically only (art-style) |
| Create (Minecraft mod) | Rotational shaft network (speed/torque by gearing), no vehicle contact | Kinetic networks stop under overload (stress capacity) | The direct ancestor of G3/`creeer_mech`; players love the legibility | Already adapted (ADR-0012); G6 adds the ground back under the network |
| Rocket League (Psyonix, GDC 2018) | Arcade tuned, Bullet | — | **Server-authoritative physics with client prediction by re-simulation at fixed rate** — shipped at scale | The multiplayer template; Creëer's ADR-0025 bubble is the same idea, vehicle-island scope is §4.6 |
| BeamNG.tech deterministic mode | — | — | Vendor admits residual nondeterminism | Warning: determinism is a budget, spent on contact ordering and warm starts (§4.7) |

**Papers that decide the tyre law.** Fiala (1954) brush; Dugoff et al. (1970) combined slip;
Pacejka & Bakker (1991/92) Magic Formula from rig readings; Canudas de Wit et al. (1995) LuGre
(bristle state = relaxation brush with Stribeck). Only brush/LuGre parameters are material data;
Magic Formula is the validation oracle. Featherstone/RedMax (2019, in ADR-0022's amendment) is
the reduced-coordinate path if linkages prove slow; Faltinsen (1990)/Newman (1977) for hulls;
Anderson + [NASA Glenn lessons](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/learn-about-aerodynamics/)
for air. **Players** love *my* machine hauling/floating/flying and breaking where weak; they hate
invisible assists, raycast wheels bouncing off kerbs, exploding crashes and rubber-banding —
LAWS 8/9/10 forbid all but the kerb, which is why the wheel must be matter (§4.2).

---

## 3. What exists in Creëer already — and what is missing

Verified against the tree at the time of writing. "Exists" means code +
tests, not a plan.

### 3.1 The chassis: built structure or compound solid

- **Implicit beam FEA structures** (ADR-0004): nodes 6-DOF, Timoshenko
  elements (stretch/bend/torsion), plasticity, fracture past UTS, buckling
  splits, deterministic sparse-block Cholesky, Newmark/BDF2
  (`crates/creeer_physics/src/structure/mod.rs:1-96`).
  `creeer_building::assemble` turns fastened parts into one structure,
  elements ≤1 m (`LONGEST`, `crates/creeer_building/src/assembly.rs:18`),
  each element colliding as a prism split on its end nodes
  (`assembly.rs:163-176`), fastenings becoming joint elements with
  Eurocode-5 laws (`JointLaw`). A vehicle frame built G2-style is already a
  stepping structure.
- **Compound-convex solids** (ADR-0046/0057): a part may instead be a
  `SolidBody` — recipe or derived convex cells, faces tagged, current shape
  is the truth (`crates/creeer_sim/src/solid/mod.rs:46-48,159-189`).
  Physics uses **at most 8 merged hulls per solid** (`MAX_PHYSICS_HULLS=8`,
  visual cells ≤48) — a budget a detailed engine block will hit, so
  vehicles are many small solids, not one big one.
- **Bond graph** (ADR-0059): internal bonds derived from shared cell faces
  with `t_peak` (Hankinson × scatter, CoV 25 %) and `g_c` per face, `damage`
  0/1, `slip` always 0, `components()` by intact bonds, and a pure
  structural-tick severance function (`solid/bonds.rs:54-72`,
  `solid/bonds_tick.rs`). **Limits that bite G6** (ADR-0059 Limits):
  no cohesive softening between peak and severance; scatter re-rolls when a
  clip renumbers cells; external bonds exist in the codec but **production
  external lists are empty and fragments of a split carry no external
  bonds** — a wheel torn off a solid chassis part currently takes its
  attachments with it or none at all. The tick prices bond-row stations
  only, and ticking 200 stems costs 16–39 ms if ungated (ADR-0059
  Validation) — vehicle bond ticks need the same wake/near/loaded gating.
- **Self-collision of members** exists (ADR-0034) with recorded limits: a
  joint broken members stay skipped near it; bare frames can still fold
  through themselves (`docs/future-improvements.md` Structures). A crashing
  chassis will interpenetrate somewhat at the folds — acceptable first,
  measured (§6 Q7).
- **No shell elements.** Thin-wall local buckling and panel tearing are
  deferred (`docs/future-improvements.md`: "Local buckling of thin walls …
  Needs shell elements; members are beams"). A car body panel is, for G6, a
  board-profile member — bending yes, crumpling sheet no. The first
  vehicles (frame + planks/canvas) don't need sheet; a closed car body
  later does, and that decision is G6's to record, not to smuggle.

### 3.2 Contacts, friction, joints, struts

- **Shapes:** dynamic `Shape` is `Sphere | Box | Hull(Arc<Hull>)` only
  (`crates/creeer_physics/src/world/shape.rs:10-23`). There is no dynamic
  capsule/cylinder/torus: a wheel is a hull (prism, 12–32 sides) or a built
  ring structure. Chunky-vs-slender representation (beam vs rigid cells by
  an 8× rule) is target design (`ARCHITECTURE.md` §1.5), with the boundary
  still an open measurement (`docs/future-improvements.md` Structures).
- **Two solver paths, one contact definition:** rigid-only groups step by
  deterministic f64 TGS + split impulse, 4 substeps, coupled Coulomb,
  drilling friction, rolling resistance (`world/tgs/mod.rs:1-39`,
  `world/tgs/contact.rs`); deformable groups step by the implicit solver
  with Hertz/patch laws, stick-offset springs and an energy guard
  (`world/stepping.rs`, `world/friction.rs`, ADR-0005). Groups are formed
  by contacts+joints+struts and stepped in parallel (`world/pass.rs:47-177`).
  **Critical for G6:** crush substeps are disabled for jointed groups —
  `striking = !jointed && impact && …` (`stepping.rs:96-101`). A vehicle is
  jointed by construction (wheel hinges), so as the code stands its crash
  is stepped at 60 Hz and members may never reach yield (§4.1).
- **Joints:** `Ball`/`Hinge` only, with limits, damping, friction and a drive (`world/joint.rs:48-72`);
  exact constraints to 1 µm, saved with multipliers (`joint/save.rs`). **No prismatic joint, no rated
  distance joint, no break force/torque** — suspension slide, rack, piston and tie-rods have none today.
- **Struts:** one-sided push-only spring-dampers, direction frozen per step, **not saved**
  (`world/strut.rs:1-24`). A suspension can be re-derived each tick from its spring part (push-settle
  pattern), but a strut cannot be the saved spring, cannot pull (droop), and is no tie rod.
- **Grips** (`world/grip.rs`) are the driver's hands on a rim, plus a drive. **Rolling levers** are hard
  caps in code (4 mm / 15 mm, `tgs/contact.rs:160-169,345-377`); Bekker levers per soil pair are the
  recorded refinement.

### 3.3 Drivetrain and mounted machinery

- `creeer_mech::Drivetrain` (§1.4) with per-element heat and a closing
  ledger; `creeer_sim::Mount` puts its reaction on a body node with an
  owed-momentum correction (`mount.rs:1-12`); electric machines couple
  through `Drivetrain::response` (`sim/drive.rs`), turbines through
  `sim/hydro.rs`.
- `creeer_sim::mech_world` mounts eight primitives on structures (axle,
  gear, pulley, crank, blades, winch, cam, saw —
  `crates/creeer_sim/src/mech_world/types.rs:19-48`) and is saved as `MECH`
  (save v16). Its `inertia()` uses fitted effective densities in code
  (`types.rs:52-89`) — an interim debt a vehicle wheel/axle must not copy:
  wheel inertia must come from the wheel body's own mass tensor.
- **No engine, gearbox-as-built, clutch pedal, brake disc, wheel-speed
  coupling or differential-as-built exists.** The bench car is a benchmark,
  not a vehicle. Gear *selection*, clutch actuation and brake actuation by a
  driver's limbs have no input path at all today.

### 3.4 Air and water couplings

- Aero panels (`creeer_fluids`, §1.7) applied per surface with implicit
  dashpots, parallel by node (`sim/aero.rs`). Water: per-shape floaters
  (exact submerged volume, buoyancy, quadratic drag, isotropic added mass,
  heave radiation damping), flooding Torricelli (`sim/sea/*`, §1.6).
  `sim::surroundings` registers every body's shapes for air/sea drag and
  buoyancy automatically.
- Recorded gaps (all in `docs/future-improvements.md` Fluids): waves and
  roll radiation damping; sloshing; water over the deck; currents/wind
  field (uniform wind only); added-mass tensor; hull drag split; aero
  interference and panel pitching moments; transonic bridge (already
  linear, acceptable).

### 3.5 Character, LOD, orbits

- Character: one body + leg strut, 15-segment ragdoll, injury by deceleration/HIC/bone load
  (ADR-0023). No sitting, no two feet, no pedal targets — a driver today stands on the floorboards.
- LOD (ADR-0019): full physics within 2.5 km, asleep islands parked beyond 3 km bit-for-bit,
  woken ≤200/tick (`crates/creeer_sim/src/lod.rs:21-32`). **Awake bodies are never parked** — a
  vehicle driving 4 km away costs full price forever; rails (ADR-0007) cover space, not air.
  Abstract mode (ADR-0020) covers machines, not moving vehicles (§4.8, M12).

### 3.6 Networking, prediction, saves

- Server-authoritative; snapshots 30 Hz; quantized `BodyState` (1/1024 m, 1/256, 7-byte rotation,
  `crates/creeer_net/src/quant.rs:131-142`); interest by distance; pacer **256 kbit/s/client**,
  snapshot floor 192 B / most 1100 B (`net/channel.rs:5-33`). Adaptive interpolation (ADR-0050);
  own avatar predicted by replay (ADR-0008/0025).
- **Prediction excludes jointed bodies and bodies on structures** (ADR-0025) — a vehicle is both,
  so G6.6 driver prediction is net-new; today's replay worst client ticks reached 220–317 ms
  (*builders*/*log_bridge*, ADR-0025). Budget must be designed (§4.6).
- Structures replicate as node-0 frame + `Plastic` deltas; solids as spec + cut messages
  (`net/entity.rs:23-39,120-131`). Crash Plastic bursts are pacer-bound (§4.6).
- Saves v24 (`save.rs:79`): `WRLD` (joints+multipliers, solver history), `MECH`, `BILT`, `SOLI`,
  `PARK`, `SURR`. Tyre pressure/temp/wear, tank fuel, engaged gear are **not** covered — derive
  each tick or add a section (§4.7).
- Determinism: f64 + det trig + ordered rayon; TGS iterations scale with group size and group
  membership changes trajectories (`tgs/mod.rs:24-39`) — replay equality must be tested (§4.7).

### 3.7 Missing, numbered (referenced as M1… below)

| # | Missing | Evidence |
|---|---|---|
| M1 | Patch tyre contact law (brush, relaxation, combined slip, load sensitivity) on the one contact path | Point/patch Coulomb only; `friction.rs:1` "wheels later" |
| M2 | Prismatic joint + rated/distance joints; joint break force/torque | `joint.rs` Kind has Ball/Hinge only |
| M3 | Crush substeps for jointed deformable groups | `stepping.rs:96-101` `!jointed` gate |
| M4 | Cohesive softening (partial damage, slip) + external-bond partition at splits | ADR-0059 Limits; `bonds.rs:68-71` |
| M5 | Soil as contact material (surface modulus per ground point, sinkage) | `static_surface = CONCRETE`; future-improvements Contacts |
| M6 | Engine as crank node + reaction (from G4/G5); gear/clutch/brake actuation by limbs | bench only (`mech_bench.rs`) |
| M7 | Driver: sitting/feet/hands on controls, seatbelt bond, egress | Characters limits; no vehicle input path in protocol (`AvatarInput` is walk/thrust/hold) |
| M8 | Driver prediction of own vehicle island | ADR-0025 exclusions |
| M9 | Live topology edits in drivetrains (gear change) beside the tick (P4 pattern) | ADR-0012 factors rebuilt per step on tick thread |
| M10 | Added-mass tensor, hull resistance split, waves/slosh/current, aero interference + panel pitching moment | ADR-0014 Future; future-improvements Fluids |
| M11 | Propeller inflow state (air and water) | panels see still medium only (`aero.rs:147-155`) |
| M12 | Abstract/parked form for a *moving* distant vehicle | lod.rs: awake bodies never park |
| M13 | Rubber/tyre material data rows (MatterLaw has no elastomer viscoelastic, hysteresis or μ-load-sensitivity fields) | `law.rs:17-79` |
| M14 | Weld/bolt fastener laws as data (joint ratings for axles, hubs) | G2 fastener plan: lashings/pegs/nails first, welds/bolts "later data entries" (`future-roadmap.md:91`) |

---

## 4. What this milestone demands of the core

*The important section: each demand states the failure mode if today's foundation work gets it
wrong, and the cheapest correct shape.*

### 4.1 Solver routing for a vehicle island (the P3/P6 problem) — DEMAND 1

A vehicle in contact with the ground is one group containing: a deformable
chassis `Structure`, 4+ wheel bodies jointed to its nodes, the driver's
character touching it, and the ground. Today's routing
(`world/stepping.rs:74-110`):

- rigid-only group → TGS (fast, warm-started, no plasticity);
- deformable, unjointed, striking → implicit with 0.5 ms crush substeps;
- deformable **or jointed** → implicit at 60 Hz, **no crush substeps**;
- jointed groups additionally substep for swing (`JOINT_TURN`), capped.

Measured consequences (ADR-0035): a 12-node frame into a wall at 15 m/s —
495 Newton iterations in its struck tick, 17 ms worst; a bridge struck by a
10 t block — 32 ms worst, 34 substeps; the F7.5 ten-car scene — 91 ms
struck tick (`future-roadmap.md:39` P6 row). P3's conclusion stands: at 34
substeps, 5 ms is 0.15 ms per substep, and subcycling cannot help a small
frame struck whole — its cost is iterations and plastic splits, not size.

What G6 demands, in order:

1. **A spike, before any vehicle code:** can a jointed deformable group
   take crush substeps by (a) lifting the `!jointed` gate with a bounded
   substep count for jointed groups, (b) restricting later Newton iterations
   to the struck subgraph (measured potential ≈32→16 ms on the bridge,
   ADR-0035 — still short), or (c) Prakash–Hjelmstad subcycling (weeks;
   the named method for large structures struck at a few joints)? Gate:
   the ADR-0035 crash scene (12-node frame, 15 m/s) and a *vehicle-shaped*
   scene (frame + 4 jointed rigid wheels + ground, 15 m/s into a wall)
   both ≤5 ms worst tick on the development machine with crush energy
   conserved to the analytic value within the existing tolerance. If none
   reaches it, P6's target is renegotiated with measurements in hand — the
   gate does not move silently (plan principle 4).
2. **Island thread groups** (recorded: 4 bridges on 4 pools of 4 threads
   3.3 ms vs 4.2 ms shared, `docs/future-improvements.md` Solvers). Groups
   already step `par_iter_mut` (`pass.rs:170-177`); the missing piece is
   keeping a vehicle's group on its own workers across ticks so a convoy of
   8 islands uses 8 cores without wake-up thrash. This is P6's other half
   (`future-roadmap.md:39`: "Islands on their own thread groups; impacts of
   many crashing soft bodies (with P3)").
3. **Group-merge honesty.** Bumper-to-bumper convoy traffic merges islands
   into one group whose cost grows superlinearly. The spike must include a
   3-vehicle pile-up scene; if merged cost breaks the gate, the demand
   falls back to cheaper iterations (friction within Newton is already
   recorded as the big lever, ADR-0024) — measured, not assumed.

*Foundation-now flag:* the `!jointed` crush gate and the TGS/implicit split
are the two places where a one-line routing assumption decides whether G6
works at all. Decide with the spike above **before** G6 starts; a vehicle
designed around "rigid chassis on TGS" to dodge the gate would forfeit
crash deformation, which is the demo.

### 4.2 One contact path, extended to a patch (M1, M5) — DEMAND 2

Requirements for the tyre/ground contact, stated as physics:

- normal load Fz from patch deflection (tyre stiffness from rubber data +
  geometry, or rigid-wheel Hertz/patch as today);
- tangential force from slip state: Fx(κ), Fy(α) saturating, combined by a
  friction ellipse, with relaxation length σ (state per patch, history-
  dependent — must be saved or re-derivable, §4.7);
- rolling resistance moment from a material lever (Bekker per soil pair),
  replacing today's caps as data arrives;
- ground side: surface modulus and μ from the terrain material actually
  under the patch (geology at that point), sinkage on soil;
- the same law must feed **both** solver paths (TGS rigid groups and
  implicit structure groups), because a vehicle group may take either route
  (§4.1) and must not change handling when it does.

Two implementation shapes, following existing precedent:

- **(a) Coupling forces (the aero/sea pattern).** Each wheel patch computes
  (Fx, Fy, Fz, moments) from wheel state and applies them as node loads +
  a dashpot slope, push before the step / settle after — exactly
  `sim::aero::push/settle` and `sim::sea::push/settle`. Pros: no solver
  surgery; works identically on both paths; energy bookable like air work.
  Cons: stick is force-based, so a parked vehicle on a slope creeps unless
  the patch law has a true stick state; the implicit step treats the slope
  only through its damping part (the aero precedent's known approximation).
- **(b) True contact constraint (brush bristles in the contact law).** The
  patch enters `Law` beside Hertz/Patch with a deflection energy whose
  gradient is the brush force — exact in implicit groups, mapped into TGS
  manifold impulses for rigid groups. Pros: stick, saturation and energy
  are the solver's business, consistent with friction anchors. Cons: two
  solver integrations to equalise; relaxation state inside the contact
  complicates warm starts and saves.

Recommendation: spike (a) first on the rigid-wheel wagon (it likely suffices
at walking pace and proves the patch geometry, soil, rolling lever and
energy books), then decide (b) from the pneumatic-tyre handling tests
(slip-curve shape, slope creep, combined-slip braking-in-corner). Either
way, **the normal law for a road wheel must not be the terrain's concrete
surface**: ground material per point (M5) is needed for (a) and (b) alike,
and it benefits every contact, not only wheels. This is a foundation-now
item: terrain surface data at contact points is a `Ground` trait extension
(`world/ground.rs`) that is much cheaper before G6 builds on it.

*Rejected shapes:* raycast wheel (Unity/Godot, §2); Pacejka coefficients in
code (LAWS 2, §1.2); a separate `Vehicle` solver (LAWS 1/5, Principle 14).

### 4.3 Joints the vehicle needs (M2, M14) — DEMAND 3

- **Prismatic joint** (one translation free, five constrained, with limits):
  suspension slide, steering rack, piston guides, throttle linkages.
  Today a slider must be faked by a hinge + struts, which fights the solver.
  The joint machinery (exact rows, augmented Lagrangian, save codec) extends
  mechanically; the cost is a third `Kind` in `world/joint.rs` and its TGS +
  implicit rows.
- **Distance/rod constraint with a rating:** tie rods, drag links, tow bars,
  trailer hitches. A strut is push-only and direction-frozen per step
  (`strut.rs`); a rod is two-sided and must break at a rated force
  (fastener law). Cheapest correct shape: a thin built member (a structure
  element) between the points — it bends, yields and breaks with the rest of
  the chassis, exactly as a real tie rod does. Prefer this; add a rated
  distance joint only if the spike shows member-per-link too slow.
- **Joint break ratings:** wheel detach, steering-arm tear-off and hitch
  failure are `Joint` force past a rating derived from the fastener/bearing
  data (bearing race, bolt shear — M14 weld/bolt laws). Ratings live on the
  joint created by the builder's fastening, like `JointLaw` today. Without
  them a crash either never detaches (silly) or detaches by solver accident.
- **Steered driven wheels** (§1.4): decide in the spike — per-corner
  drivetrain islands on knuckle nodes vs half-shaft bodies. The decision
  constrains `Mount` (housing on a *moving, steering* node is already its
  model) and `Part.axis` (must follow the knuckle). Foundation-now: do not
  harden `Part.axis` as a compile-time constant in new vehicle code.

### 4.4 Engines and drivetrains as built things (M6, M9) — DEMAND 4

For G4/G5, recorded here because G6 inherits whatever they build:

- Every prime mover exposes a crankshaft `creeer_mech` node, a housing
  reaction on its mount, fuel/steam/air ledgers, and a starting procedure a
  player performs (crank, starter motor torque from a battery circuit,
  embers in a firebox). Torque-curve black boxes are rejected (§1.5): they
  cannot stall, lurch or shake, and a vehicle built on one cannot be
  repaired part by part.
- Gear selection and clutch/brake capacities are *state set by limbs*,
  changed beside the tick where topology changes (P4 pattern, M9). The
  drivetrain factorisation for ≤10 elements is microseconds; the demand is
  the swap-at-fixed-tick discipline and its determinism (same topology for
  same inputs on client prediction and server — §4.6), not speed.
- Drivetrain state in saves: part speeds derive from wheel/body angular
  velocities; twists and grips re-derive within a few ticks. Either save
  the small state in the vehicle section (§4.7) or prove re-derivation
  bit-identical after load — pick one in the G6 ADR, do not drift.

### 4.5 Solids and bonds under crash loads (M4) — DEMAND 5

- **Partial damage:** a bond that has yielded but not severed (BeamNG's
  `beamDeform` branch, taken as semantics in ADR-0059) is what makes a
  crumpled-but-intact frame stay one piece with a permanent set inside a
  solid (engine block, cast axle housing). Today damage is 0/1 and slip 0.
  The recorded blocker is bond identity through cell renumbering after a
  clip (geometric face matching). G6 needs this for solid parts in crashes;
  built-member vehicles (FEA plasticity) do not — another reason to build
  the first vehicles as structures (§5).
- **External partition at splits:** when a solid carrying external bonds is
  severed, each fragment must inherit the bonds whose endpoints lie in it.
  Recorded as not implemented and "correct only while production external
  lists are empty" (`docs/future-improvements.md` Editable solids). The
  first production external bonds in Creëer may well be a vehicle's axle
  mounts — this stops being theoretical the moment G6 writes one.
- **Tick gating:** bond severance pricing costs 0.08–0.2 ms per 12-cell stem
  (ADR-0059). A vehicle tick that prices every bond every tick will not fit
  5 ms with 8 vehicles; gate by wake/load/near, as forest stems must.
  Foundation-now: the gating predicate (loaded? awake? near a player?) is
  server policy, not sim law — keep the pure function pure.

### 4.6 Multiplayer: authority, prediction, bandwidth (M7, M8) — DEMAND 6

Authority stays server-side (ADR-0008); the player sends *body intents*
(hands to these rim points, feet to these pedals, this grip), never torques
directly — the server's character simulation applies them, so a cheating
client can at most move its character's hands faster than a body can.
What must be designed in G6:

1. **Driver prediction of the vehicle island.** Extend the ADR-0025 bubble:
   the driver's client predicts avatar + vehicle (chassis, wheels,
   drivetrain, character touching it), replays unacked inputs (steer,
   throttle/clutch/brake deflections as limb targets) on correction.
   Exclusions to lift, in measured order: jointed bodies (wheels), bodies on
   structures (the vehicle *is* the structure), structures in the prediction
   world (the G2.11 amendment's recorded limit). Cost control, from
   ADR-0025's measurements: replay cost = vehicle step × inputs replayed;
   at 100 ms RTT and 30 snapshots/s that's ≈15 steps per correction. If a
   vehicle step is 0.3 ms, prediction costs ≈4.5 ms per mispredicted
   snapshot on the client's main thread — over a frame budget. Mitigations
   in order: predict with the same code but coarser contact substeps only
   where the law allows (LAWS 4: same law, coarser resolution, invisible
   switching — a claim to *prove* in tests, not assert); cap bubble bodies;
   widen the smoothing (ADR-0050) so mispredictions slide instead of snap.
   Passengers and other drivers: interpolated (snapshot + run-on), never
   predicted — two drivers of one vehicle is then a server-arbitrated
   single-driver lock (hands on the wheel belong to one character).
2. **Bandwidth arithmetic (the convoy gate).** A moving `BodyState` costs
   roughly 25–45 encoded bytes (3 delta varints + 7-byte rotation + 6
   velocity varints). At 30 snapshots/s that's ≈0.8–1.4 kB/s per moving
   body. A vehicle is ≥5 bodies (chassis node-0, 4 wheels) ⇒ ≈4–7 kB/s
   (32–56 kbit/s) per vehicle seen. A client beside 7 other vehicles sees
   ≈28–50 kB/s — **at or over the 256 kbit/s (32 kB/s) pacer** before
   terrain edits, solids or Plastic deltas. The pacer will drop to stale
   listing and degrade others to interpolation; the convoy play scene
   (`future-roadmap.md:159`) must be measured and the allocation decided:
   lower snapshot rate for distant vehicles (interest already ranks by
   distance), wheel-spin rounding, or vehicle-island coding (chassis state
   + wheel angles relative to chassis, one baseline). This is a protocol
   design decision with a spike (bytes/step for a 5-body vehicle at 30 Hz),
   not a tuning knob.
3. **Crash delta bursts.** Plastic deltas during a crash are the largest
   messages a vehicle ever sends. The snapshot budget (floor 192 B) means a
   crashing vehicle others watch will smear its deformation over seconds
   under the pacer. Decide: priority boost for Plastic within the snapshot
   (interest weight), and client-side elastic-only rendering during the
   smear (ADR-0008 already draws elastic locally). Measure in the S4 scene.
4. **Fast vehicles and interest.** At 50 m/s a vehicle crosses the 600 m
   view radius in 12 s — fine — but snapshot baselines and parked-wake
   (`WAKE_PER_TICK=200`, §3.5) must not pop a fast-approaching vehicle into
   existence inside braking distance. Interest radius for vehicles needs a
   velocity term; record it in the net ADR addendum.

### 4.7 Determinism, saves, protocol (M12, M13 + tyre state) — DEMAND 7

- **Tyre patch state** (brush deflection, pressure, temperature, wear) and
  **tank contents** are slow history-dependent state. Options: save them in
  a new optional section (the `SOLI`/`MECH` pattern: bump VERSION from 24,
  missing = virgin) or re-derive on load (pressure from a pump action only —
  no: a parked vehicle's tyres must stay flat if they were flat). Save them.
  Size is trivial (per wheel ≈6 f64); the discipline is the oracle: load →
  simulate 60 s → bit-identical to pre-save run (the existing save tests'
  standard).
- **Relaxation/brush state** re-derives from rolling history within ≈σ of
  travel (<1 s of driving) — either save it (8 f64/wheel) or accept a
  documented half-second of virgin-patch feel after load. Prefer saving;
  it is the same pattern as joint multipliers (saved since v8).
- **Protocol:** driver intents join `AvatarInput` (quantised limb targets,
  like walk/thrust/hold today); vehicle spawn carries the parts (existing
  `Kind::Structure`/`Kind::Solid` + a drivetrain/tyre descriptor in the
  `MECH`-style spec); `Matter.predicted` gains a vehicle-island meaning.
  Every field deletion/bump rides the one protocol bump of its branch
  (`ARCHITECTURE.md` §4 discipline).
- **Replay equality test (new gate):** scripted drive (authored inputs:
  steer/throttle/brake sequence) → state hash after 60 s; save/load at 30 s,
  hash again; client-predicted run vs server run hashes per input (the
  ADR-0025 ensemble method for chaotic scenes). A vehicle that cannot pass
  its own replay test is not done, however it feels.

### 4.8 Performance budgets, worst tick 5 ms (P6) — DEMAND 8

Budgets on the development machine per `plan.md` principle 4 (worst ≤5 ms,
aim 2–3, p99 ≤2 ms), allocated from measured predecessors:

| System | Measured today | G6 budget share (convoy scene) |
|---|---|---|
| 8 vehicle structures (FEA) | reference tick structures ≈3.4–3.9 ms for 20k beams (ADR-0035); a vehicle chassis ≈100–400 elements ⇒ ≪0.1 ms each asleep-to-rolling | 8 × draft ≈0.5–1.5 ms total; measure in spike |
| Wheels/contacts (TGS or implicit patch) | ragdoll 15 bodies jointed in air 0.15 ms p50 (ADR-0022); ground contact on fine terrain is the expensive term (ADR-0025 amendments) | the spike's question, §4.1 |
| Drivetrains | 1,000 cars 0.085–0.105 ms (ADR-0012) | negligible; 8 vehicles ≈0.001 ms |
| Aero panels (plane) | 1,000 panels 0.19 ms projected (ADR-0014) | ≈0.02 ms/plane |
| Sea floaters (boats) | 200 bodies 0.14 ms projected (ADR-0014) | ≈0.01 ms/boat |
| Bond pricing | 0.08–0.2 ms per stem ungated (ADR-0059) | gated ≪0.1 ms |
| Net snapshot build | pacer-bound, §4.6 | ≤0.2 ms |
| **Crash struck tick (P6 gate)** | **10 cars pairs at 15 m/s: 91 ms** (`future-roadmap.md:39`) | **≤5 ms — the open problem (§4.1)** |

The honest summary: everything in G6 fits except the crash tick, and the
crash tick is the demo. P6 is therefore not a G6 add-on; it is on the
critical path before S3 (§5). Also client-side: prediction replay (§4.6)
and terrain streaming at driving speed (a vehicle at 50 m/s crosses a 1 m
voxel column per 20 ms; chunk wake cost is measured in the flyover scenes,
ADR-0021 — re-measure at road speed in the convoy gate).

### 4.9 Data packs and validation (M13, M14)

- **Rubber laws:** elastomer rows in the engineering pack — density, E
  (2–10 MPa class), hysteresis/loss factor, μ pairs vs road/soil materials
  (the friction table already carries μ ranges to 1.5), load-sensitivity
  exponent, heat capacity, temperature limits where μ collapses. A
  pneumatic tyre's pressure is *state*, its stiffness *derived* (geometry ×
  pressure × rubber law). The made-up-material test grows a tyre case: an
  invented elastomer + invented road material must produce cornering curves
  inside the handbook ranges for its class, with no code change.
- **Fasteners for vehicles:** bolts and welds as `JointLaw` data entries
  (M14) — shear/bearing/pull-out from fastener size/count/material, the G2
  pattern. Bearing ratings (radial load, friction torque vs load/speed) as
  data for `Element::Bearing`.
- **Validator:** tyre rows checkable (pressure range, deflection at rated
  load inside a sane band), drivetrain rows checkable (gear ratios mesh:
  teeth × module consistency), like the existing law checks
  (`MatterLaw::check`, `law.rs:207-261`).

### 4.10 Character, controls, instruments, art

- **Driver body:** needs sitting (hips flexed, spine against a seatback the
  player built), feet that can press pedals (needs the two-feet work already
  recorded), hands that grip a rim and turn it (grip + drive exists). The
  seat is furniture: a board + backrest fastened to the chassis; the
  character rests on it by contact/friction; a lap strap is a tension bond
  with a working buckle. Egress is standing up. All of it is G1/G2 machinery
  composed — but the sitting pose and foot targets are new character work
  that G6 must schedule, not discover.
- **Control mapping (client):** keys/buttons aim hands/feet (grab rim,
  press pedal to a travel, pull lever) through the existing intent system;
  the intermediate linkages (cables, rods, hydraulic pipes per G5) are
  player-built parts between limb and machine. No direct torque input.
- **Instruments:** physical gauges only (LAWS 8): a pressure gauge on a
  pipe, a shaft-driven revolution counter, a glass speedometer driven by a
  cable — each a small built mechanism with a needle. The Codex explains
  the physics (it already does this for other domains).
- **Art (`docs/art-style.md`):** vehicles get their §8 entry before first
  model (style board rule §11.6): painted steel, timber, rubber tokens;
  bevelled, smooth, never futuristic; a tyre's tread pattern and sidewall
  lettering are pattern-layer work, and its deflection is drawn from the
  same deflection the contact used (LAWS 4). Triangle budgets: a wheel is
  an item-scale asset (≤2,000 tris at mid LOD class, §7 table) — a torus at
  32×16 segments fine.

### 4.11 Foundation-now checklist

Decide or spike **before G6 starts** (each is cheap now, a rewrite later):

1. Crush substeps for jointed groups — spike §4.1 (gate: crash scene ≤5 ms).
2. Ground material at contact points (M5) in the `Ground` trait — benefits
   all contacts; do not let G6 invent a wheel-only ground.
3. Patch-contact shape (coupling vs constraint, §4.2) — spike on rigid wagon.
4. Prismatic joint (M2) — suspension/rack/piston all want it; adding a
   `Kind` after vehicles are built around strut fakes is the rewrite.
5. External-bond partition at splits (M4) — before the first production
   external bond is a vehicle mount.
6. Engine interface = crank node + reaction (§4.4) — a G4/G5 decision that
   G6 cannot retrofit.
7. Per-shape/per-node sea+aero registration is already the pattern — keep
   vehicle density/buoyancy derived from shapes, never per-vehicle constants.
8. Tyre/drivetrain state in save format — reserve the section pattern
   (optional section, missing = virgin) in the next VERSION bump's design.
9. Vehicle-island prediction scope (§4.6) — protocol fields for limb intents
   are cheap to add beside `AvatarInput` now, expensive to retrofit.
10. `Part.axis` following a steering knuckle (§4.3) — keep drivetrain axes
    runtime values, not constants baked into vehicle builders.

---

## 5. Candidate sub-milestones

Rough slices, each a playable loop in singleplayer first, multiplayer when
its slice says so. Scene gates use `future-roadmap.md:159` names where they
exist (*crash*, *convoy*, *harbour*, *airfield*).

### S1 — The wagon (rigid wheels, no engine)

- **Loop:** build a four-wheel wagon (timber frame structure, spoked or disc
  wheels as solids/structures, fifth-wheel front axle steering by drawbar),
  load it with ore/logs, pull it by rope or push it, brake by a hand lever
  on a drag shoe. Player is the engine.
- **New core:** rigid-wheel patch contact on hard + soil ground (rolling
  lever as data), hinge joints for axles (exist), drawbar as a member.
  No drivetrain, no prediction (pushing is walking).
- **Gates:** rolls 100 m straight within its build crookedness (measured,
  not zero); stops on a 10 % grade by brake alone; a wheel over a 0.3 m
  rock loads the opposite wheel by the linkage's geometry. Scene:
  *wagon-haul*.

### S2 — Steam traction (first powered vehicle)

- **Loop:** a steam wagon/traction engine (G4 boiler + engine on a crank
  node, §4.4) driving rear wheels through clutch + 2-speed box + open
  differential to a live axle; steering by front pivot axle or knuckles;
  hand brakes; stoke by shovel (Bulk coal/wood into the firebox).
- **New core:** engine coupling (G4 deliverable), gear selection beside the
  tick (M9), clutch/brake limb actuation (hands on levers — no feet needed
  yet), driver standing on a footplate (no sitting needed yet).
- **Gates:** hauls the S1 load up the 6 % grade in Appendix A at period
  road speed; stalls against the grade with clutch released (rollback
  emerges); steam consumption within 20 % of §1.5's table from first
  principles. Scene: *traction*.

### S3 — Road truck with suspension and pneumatic tyres

- **Loop:** leaf/coil suspension on real linkages, steering knuckles + tie
  rods, pneumatic tyres (brush patch, §4.2), Otto or diesel (G5) or G4
  electric drive, foot pedals, seat + belt, driver prediction v1
  (singleplayer in-process first, then hosted MP).
- **New core:** M1 patch law, M2 prismatic joint, M5 soil, M7 sitting/feet,
  M8 prediction, §4.6 bandwidth design.
- **Gates:** stopping distance 50–0 km/h on dry tarmac inside the handbook
  band for its μ; steady cornering lateral g ≤ μ·g with Fy(α) within 25 %
  of rig-curve shape (brush prediction vs §1.2 ranges); convoy scene
  (8 trucks, MP) worst server tick ≤5 ms, per-client ≤256 kbit/s measured.
  Scenes: *convoy*, *hauling* (the roadmap demo: diesel truck of your own
  steel hauling ore).

### S4 — Crash it, fix it (P6 lands here at the latest)

- **Loop:** crash tests at 15 m/s into wall/tree/another vehicle; inspect
  bent members, pulled fasteners, detached wheels; repair by cutting out
  and fastening new parts (G2 loop unchanged); drive away crooked or not
  at all.
- **New core:** §4.1 spike outcome (jointed crush substeps / subcycling),
  M4 softening + external partition, joint ratings (M2/M14), Plastic-delta
  bandwidth (§4.6.3).
- **Gates:** *crash* scene (10 cars in pairs at 15 m/s) worst tick ≤5 ms;
  crush energy conserved ±5 % vs analytic; mass conserved through every
  severance; replay-hash gate (§4.7). This slice is allowed to pull §4.1's
  spike earlier — it is the demo's second half.

### S5 — Boats

- **Loop:** plank/steel hull on a structure, propeller + rudder (or sails),
  leak by damaged bond, flood by Torricelli, pump/bail by hand.
- **New core:** M10 added-mass tensor + resistance split, M11 propeller
  inflow (water first), sloshing free surface. Waves deferred unless the
  harbour gate fails without them.
- **Gates:** *harbour* (5 boats in waves — waves at least as a height field
  the hull samples; recorded limit if not): draft by Archimedes exact,
  holed hull floods and sinks-capsizes by the free surface, propeller
  bollard thrust within 20 % of panel prediction.

### S6 — Aeroplanes

- **Loop:** built airframe (structure + fabric panels), propeller engine,
  three-axis control by stick/rudder pedals (limbs again), tailskid
  ground handling, take-off/landing on a field.
- **New core:** M10 aero interference minimal set (downwash + panel pitching
  moment), M11 propeller in air, ground-effect limit recorded.
- **Gates:** *airfield* (3 planes): lift-off within 20 % of Appendix A
  prediction; hands-off stability or honest instability from construction
  (no augmentation); stall break matches panel law. Rails handoff for
  >3 km flight is explicitly out (M12 recorded).

---

## 6. Open questions for the user

Each with a recommendation, in the style of `ARCHITECTURE.md` §6.

1. **Pneumatic tyre fidelity:** brush patch law (§4.2 recommendation) with a
   drawn deflection, versus a deformable-rubber solid tyre on the bond graph
   (partial damage/slip, M4 — months more, and the solid engine's convex
   cells are a poor torus). *Recommend brush patch; solid tyres revisit if
   the drawn/intended deflection mismatch becomes visible in playtests.*
2. **Driver controls through the body:** hands grip the rim, feet press
   pedals (LAWS 6 reading), versus keys applying control deflections
   directly (the industry pattern, and a LAW-6 amendment only you can make).
   *Recommend through-the-body; it is the game's thesis, and the character
   work (sitting, feet) is needed for boats/planes anyway.*
3. **Engine honesty:** G4/G5 engines as built crankshaft mechanisms (§4.4,
   recommended) versus torque-curve machines with correct ledgers plus a
   shaking mount. The second is cheaper and gets 80 % of the feel; it
   forfeits cylinders a player can bore, time and repair. *Recommend built
   mechanisms for steam (simple) and a hybrid (real crank + modelled
   cylinders) for Otto/Diesel — your call at G4's ADR, but G6 needs the
   crank-node interface either way.*
4. **Driver prediction scope:** full vehicle island (cost risk, §4.6) versus
   avatar-only with vehicle interpolation (rubber-band risk at speed).
   *Recommend full island with the ADR-0025 bubble machinery, gated by the
   replay-cost measurement; fall back to avatar-only per-vehicle if the
   client frame budget (ADR-0043) fails.*
5. **Soil:** sinkage + rolling resistance now (M5, recommended), rut-cutting
   by patch pressure later. Full rutting makes terrain edits a contact
   side-effect — powerful (a convoy ploughs its own road) but it touches
   the edits log, saves and determinism. *Recommend sinkage now, ruts
   recorded.*
6. **Waves:** sea-state height field + hull sampling in S5, or flat water
   with heave/pitch response only? *Recommend sampling a height field (the
   sea surface is one function away) and recording radiation-damping limits.*
7. **Crash self-interpenetration** at folded members (ADR-0034 limits):
   accept for G6, measure in S4's scene, or fix first? *Recommend accept
   and measure; a folded frame that rests is playable, one that explodes
   is not — the energy guard already forbids the explosion.*
8. **Tracks and springside oddities:** continuous tracks (many small bodies
   on a loop) are their own contact problem; recommend deferring past G6
   unless you want them in the demo. Same for airships (buoyancy is §1.6
   with ρ≈1.2 kg/m³ lift gas — actually cheap once S5 lands; your call).
9. **Autonomous far vehicles** (M12): parked-only until asleep (today) means
   a self-driving distant truck costs full simulation forever. Abstract
   form (rate-driven runner on terrain, like ADR-0020 machines) is a G6
   candidate *only if* a play scene needs it. *Recommend record and defer.*
10. **Trailer hitches:** drawbar member (S1) vs rated distance joint (§4.3).
    *Recommend member first; joint only on spike evidence.*

---

## 7. Risks and rejected alternatives

| Alternative | Why rejected (measured or law) |
|---|---|
| Raycast vehicle (Unity/Godot/Bullet pattern) | Wheel is not matter: cannot detach, burn, sink or be repaired; vendor docs disclaim realism (§2). Violates LAWS 1/4/5. |
| Pacejka coefficients as runtime law | Test-rig fits per catalogue tyre; no coefficients exist for player-built tyres; LAWS 2. Kept as validation oracle. |
| HP/damage counters (SE/FdD pattern) | Counters, not stress (Principle 14); the bond graph + FEA already answer "will it hold" physically. |
| BeamNG-style 2 kHz explicit soft body for vehicles | Stiffness capped by step size; vendor nondeterminism admission; ADR-0035 already rejected it for matter. Steal thresholds only (done, ADR-0059). |
| XPBD soft chassis (compliant joints everywhere) | ADR-0002 already measured XPBD too soft for steel at feasible substeps; a spongy frame fails §1.8's energy test. |
| Separate vehicle solver silo | LAWS 12 (one path) and Principle 14; every vehicle phenomenon above is a contact, a joint, a drivetrain element or a coupling the engine already has. |
| Magic driving assists (auto-center, grip scaling by speed, launch control) | LAWS 8 (no hidden knowledge; aids must be built things). A governor is a built flyball linkage — allowed, and delightful. |
| f32 factors / looser tolerances to fit P6 | Rejected repeatedly (ADR-0004/0021/0035): changes trajectories, breaks bit-identical replay. P6 is solved with iterations and subcycling or renegotiated with evidence. |

Principal risks, honestly stated:

- **The crash tick may not reach 5 ms** with any method short of
  subcycling (§4.1). Mitigation: spike first, renegotiate the P6 target
  with numbers if needed (plan principle 4 allows moving the package
  earlier, not the gate silently).
- **Linkage loops may be slower than feared** (maximal-coordinate joints +
  ground contact in one group was the ragdoll's documented cost,
  ADR-0022/0024). Mitigation: S1's pivot-axle wagon proves the cheap end;
  S3's corners are measured before convoy.
- **Driver prediction may blow the client frame** (§4.6). Mitigation:
  avatar-only fallback is a scope cut, not a redesign.
- **Soil contact** touches every wheel scene; if sinkage destabilises
  resting contacts (the rim-pole history warns how delicate soil contact
  is), S1's gate on soft ground is where it shows.

---

## Appendix A — Worked numbers (derived, not asserted)

All at g = 9.81 m/s², ρ_air = 1.225 kg/m³, ρ_water = 1,026 kg/m³.

**A.1 Road load at 100 km/h (car).** m = 1,200 kg, Crr = 0.0098,
CdA = 0.65 m², v = 27.8 m/s.
Rolling: 0.0098 × 1,200 × 9.81 ≈ 115 N. Aero: ½·1.225·0.65·27.8² ≈ 308 N.
Total ≈ 423 N ⇒ power at wheels ≈ 423 × 27.8 ≈ 11.8 kW. (The 26 kW in §1.1
is the same sum at 1,200 kg with a worse CdA/gross vehicle — the point is
the method; recompute per vehicle from its data. Grades dominate: 6 % on
12 t is 7.1 kN ≈ 156 kW at 22 m/s.)

**A.2 Brake stop.** ½·1,500·27.8² = 579 kJ. Mean decel 0.8 g ⇒ force
11.8 kN, distance v²/(2·0.8·9.81) ≈ 49 m. Per wheel (r = 0.32 m):
≈950 N·m. Disc heating: 579 kJ into 4 × 6 kg iron, cp 470 ⇒ ≈51 K/stop
adiabatic (air cooling neglected; repeated stops accumulate).

**A.3 Tyre heat.** Rolling power per car tyre at 100 km/h:
Crr·Fz·v = 0.01 × 3,900 × 27.8 ≈ 1.08 kW. Into ≈9 kg rubber (cp ≈1,700):
0.07 K/s adiabatic; measured equilibrium 60–85 °C with rim/air cooling.
Bottom line for design: heat is a kW-scale thermal-node input, not a
cosmetic.

**A.4 Ride frequency.** k = 25,000 N/m, sprung/corner 350 kg:
f = √(25,000/350)/2π ≈ 1.35 Hz. Damper for ζ = 0.3:
c = 2·0.3·√(25,000·350) ≈ 1,770 N·s/m. Wheel hop: tyre 200,000 N/m on
unsprung 35 kg ⇒ √(200,000/35)/2π ≈ 12 Hz.

**A.5 Gearing.** 200 N·m engine, 1st 3.5 × final 3.9 = 13.65, η = 0.85,
r = 0.32 m: tractive force ≈ 200 × 13.65 × 0.85 / 0.32 ≈ 7,250 N.
μ·Fz on a driven axle carrying 6,000 N at μ = 0.8 is 4,800 N ⇒ wheelspin
in 1st with a dumped clutch is *correct physics*, and the player's right
foot is the traction control.

**A.6 Hull.** L = 20 m, V = 3 m/s, ν = 1.19×10⁻⁶ (seawater ≈15 °C):
Re = VL/ν ≈ 5.0×10⁷; ITTC Cf = 0.075/(log₁₀Re − 2)² ≈ 0.0023.
Wetted ≈60 m² ⇒ friction ≈ ½·1,026·9·60·0.0023 ≈ 640 N (≈1.9 kW).
Hull speed: V ≈ 1.25√L ≈ 4.0 m/s (Fr ≈ 0.29 at 3 m/s, approaching wave
peak). Figures are the friction line only; wave+form roughly double the
total near hull speed — the split is §1.6's demand.

**A.7 Aeroplane.** m = 1,000 kg, S = 16 m², CLmax = 1.5:
Vs = √(2mg/(ρ·S·CLmax)) = √(19,620/(1.225·16·1.5)) ≈ 25 m/s (90 km/h).
Induced drag at CL = 0.5, AR = 6, e = 0.8: CDi = 0.25/(π·6·0.8) ≈ 0.017,
vs profile CD ≈ 0.03 — induced is over a third of cruise drag, half in climb.

**A.8 Crash.** 1,200 kg at 15 m/s: KE = 135 kJ. Over 0.5 m crush: mean
force 270 kN, mean decel v²/(2·0.5) = 225 m/s² ≈ 23 g. Per plastic hinge
(Mp ≈ 5 kN·m, θ ≈ 0.5 rad): ≈2.5 kJ ⇒ ≈54 hinge-equivalents must engage —
a real front clip does this with dozens of members bending together; a
vehicle whose members are too stiff/strong to yield at 60 Hz steps absorbs
*a tenth* of that and the occupants take the rest as a spike. This is why
§4.1 is Demand 1.

---

## Appendix B — Proposed verification gates (per LAW 12: tests play the game)

Each test drives the world through player actions (hands, feet, fuel) and
checks physical outcomes against §1's ranges. Numbers are ranges, never
tightened hashes, except replay-equality (§4.7) which is exact.

1. **Rolling:** wagon rolls 100 m; distance/speed loss matches Crr from its
   wheel/ground materials within 20 %; no creep at rest on 10 % grade with
   brake on.
2. **Tyre curves (rig):** patch law swept over κ ∈ [−1, 1], α ∈ [−30°, 30°]
   at 3 loads ⇒ Fx, Fy inside §1.2 bands (peak μ, Cα, relaxation by rolling
   distance), combined-slip ellipse respected within 10 %.
3. **Circle test:** steady 30 m radius at increasing speed ⇒ lateral g
   saturates at μ·g ±10 %, breakaway is progressive (force falls past peak).
4. **Braking-in-corner:** simultaneous brake+steer stays inside the ellipse;
   rear lockup yaws (no stability code present to prevent it).
5. **Stop:** 50–0 km/h on dry tarmac within handbook band for measured μ;
   disc temperature rise within 25 % of A.2 adiabatic minus measured cooling.
6. **Grade & stall:** S2 gate (§5): haul, stall, rollback all emergent.
7. **Float:** draft, righting arm sign vs GM geometry, holed-hull flood
   time by Torricelli ±15 %, capsize by free surface (S5).
8. **Fly:** lift-off speed ±20 % of A.7 prediction from built geometry;
   stall angle from panel law; no augmentation present (hands-off test
   shows construction's own stability, good or bad).
9. **Crash:** A.8 energy closure ±5 %, struck tick ≤5 ms (P6 gate), mass
   conserved through severances to 1e-9 (existing standard).
10. **Replay:** scripted drive hash equality: straight run = saved/loaded
    run = client-predicted ensemble median (chaotic scenes per ADR-0025
    ensemble method).

---

## Appendix C — Sources

**In this repository (verified locally):** `LAWS.md`; `plan.md`;
`docs/milestones/future-roadmap.md` (G6, P6); `docs/milestones/g3-plan.md`;
`ARCHITECTURE.md`; `docs/art-style.md`; `docs/future-improvements.md`;
`docs/research/unified-matter-prior-work.md` (BeamNG/Teardown/SE/KSP survey,
lines 121–131, 666–675); ADRs 0004, 0005, 0008, 0012, 0014, 0019, 0022,
0024, 0025, 0034, 0035, 0043–0046, 0050, 0059; code cited inline by path.

**Web (fetched for this document):**

- Unity WheelCollider reference (raycast suspension + slip curves, defaults
  quoted in §2): https://docs.unity3d.com/Manual/class-WheelCollider.html
- Godot VehicleBody3D (raycast vehicle; vendor realism disclaimer):
  https://docs.godotengine.org/en/stable/classes/class_vehiclebody3d.html
- NVIDIA PhysX SDK (vehicle dynamics, articulations, blast):
  https://developer.nvidia.com/physx-sdk
- MuJoCo modeling (condim friction dimensions, solver parameters):
  https://mujoco.readthedocs.io/en/stable/modeling.html
- Bullet Physics SDK repository (zlib-licensed prior engine):
  https://github.com/bulletphysics/bullet3
- BeamNG JBeam introduction (beamDeform/beamStrength, 2 kHz core):
  https://documentation.beamng.com/modding/vehicle/intro_jbeam/
- BeamNG architecture: https://documentation.beamng.com/beamng_tech/architecture/
- BeamNG deterministic mode (residual nondeterminism):
  https://documentation.beamng.com/beamng_tech/deterministic_mode/
- Teardown modding (voxel connectivity, material tiers):
  https://teardowngame.com/modding/index.html
- Space Engineers damage mechanics (HP-sum archetype):
  https://spaceengineers.wiki.gg/wiki/Damage_Mechanics
- Gaffer On Games, Networked Physics / snapshot interpolation (latency,
  extrapolation limits): https://gafferongames.com/post/snapshot_interpolation/
- NASA Glenn, Beginner's Guide to Aeronautics (lift/drag/thrust lessons):
  https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/learn-about-aerodynamics/
- Create mod wiki (rotational network prior art):
  https://wiki.createmod.net/

**Books and papers (bibliographic; handbook ranges in §1 are from these):**

- Pacejka, H. B., *Tire and Vehicle Dynamics*, 3rd ed., Butterworth-Heinemann, 2012.
- Pacejka, H. B. & Bakker, E., "The Magic Formula Tyre Model," *Vehicle
  System Dynamics* 21(S1), 1992.
- Fiala, E., "Seitenkräfte beim Rollen von Luftreifen," SAE, 1954 (brush model origin).
- Dugoff, H., Fancher, P. S. & Segel, L., "An Analysis of Tire Traction
  Properties and Their Implications on Vehicle Dynamics," SAE 700377, 1970.
- Canudas de Wit, C., Olsson, H., Åström, K. J. & Lischinsky, P., "A new
  dynamic model for tire-road friction," *IEEE Trans. Automatic Control* 40(8), 1995 (LuGre).
- Gillespie, T. D., *Fundamentals of Vehicle Dynamics*, SAE, 1992.
- Milliken, W. F. & Milliken, D. L., *Race Car Vehicle Dynamics*, SAE, 1995.
- Wang, B. et al., "RedMax: A Reduced Maximal-Coordinate Approach to
  Hybrid Rigid Body Dynamics" (articulations; already ADR-0022's amendment).
- Faltinsen, O. M., *Sea Loads on Ships and Offshore Structures*, Cambridge, 1990.
- Newman, J. N., *Marine Hydrodynamics*, MIT Press, 1977.
- Anderson, J. D., *Fundamentals of Aerodynamics*, McGraw-Hill.
- Cone, J. (Psyonix), "It IS Rocket Science," GDC 2018 (server-authoritative
  resimulation at scale; via ADR-0025's prior-work survey).

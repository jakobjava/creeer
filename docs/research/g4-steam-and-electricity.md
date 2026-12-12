# G4 research: heat engines and electricity — coal → boiler → steam engine → generator → grid

- **Status:** research document for a future milestone (no dates, no plan commitment).
  Authority: `LAWS.md`. Milestone outline: `docs/milestones/future-roadmap.md` §G4; preceding
  milestone: `docs/milestones/g3-plan.md`. Decisions this builds on: ADR-0009 (network kit),
  ADR-0010 (thermal), ADR-0011 (electrical), ADR-0012 (mechanical drivetrains), ADR-0013
  (chemistry), ADR-0014 (fluids), ADR-0016 (multi-rate coupling), ADR-0018 (data packs),
  ADR-0020 (abstract mode), ADR-0045/0046 (composable mech / unified solids).
- **Loop under study:** coal → boiler → steam engine (and turbine) → generator → grid →
  lights, motors, aluminium (electrolysis). Play scenes named in the roadmap: *powerplant*
  (three boilers, two engines, a 20,000-node grid lighting a base), *grid edit* (connecting
  and cutting a running grid), *potline* (an aluminium smelter's cells). Performance packages:
  P4 (networks beside the tick, grids + heat) and P7 (servers on VMs / real hardware).
- **How to read:** §1 is the real thing, with numbers. §2 is prior work in games and engines.
  §3 is what Creëer already has (every path verified in the tree). §4 — what G4 demands of
  the core — is the load-bearing section: most of G4's cost is decided by foundation choices
  made in G3 and earlier. §5 slices the milestone into playable loops. §6 lists open questions.

Conventions: SI units throughout. Pressures are absolute unless marked "(gauge)". Steam-table
values are rounded from IAPWS-95 / IF97 evaluations (see Sources); they are given to the
accuracy a game design decision needs, not as a substitute for the formulation (see §4.1).

---

## 1. The real thing

### 1.1 Fuel first: coal, charcoal, and what a boiler actually receives

A boiler does not receive "power"; it receives a fuel consumption rate. Everything
downstream — steam raised, shaft power, electricity — is bounded by the fuel's chemical
energy rate times a chain of efficiencies, each of which the simulation can in principle
compute rather than assume:

- **Lower heating value (LHV).** Bituminous coal: roughly 24–30 MJ/kg depending on rank and
  ash (the geology data already carries a coal rock row: `data/geology/rocks.ron` lists
  "coal" at 85 % "coal matter", formula CH0.8O0.08N0.015S0.005,
  `data/geology/minerals.ron`). Charcoal from G3's pyrolysis: about 28–33 MJ/kg, but made
  from wood at roughly 25–35 % mass yield, so its energy is concentrated wood energy, not
  new energy. Dry wood itself: about 18–20 MJ/kg.
- **Combustion.** In `creeer_chem` terms this is a reactor problem the engine already knows
  how to pose: fuel + air → CO2 + H2O + ash at an adiabatic flame temperature (coal/air
  with excess air: flame temperatures of order 1500–1900 K in a furnace, far below the
  stoichiometric peak because boilers run with excess air and heat is extracted as it burns).
  The real constraints on a hand-fired boiler are air supply (grate area, draught — chimney
  height drives a natural draught of Δp ≈ g·h·(ρcold − ρhot), of order 10–30 Pa for a
  10 m stack) and fuel-bed thickness. A stoker who fires too little coal, chokes the draught,
  or lets the bed go clinkered gets less steam — that behaviour must *emerge* from air and
  fuel rates, not from a "boiler power" slider (LAWS 6, 8).
- **Boiler efficiency.** Heat delivered to water ÷ fuel LHV rate. Small hand-fired coal
  boilers: 60–75 %. Well-run industrial watertube boilers: 80–90 % (LHV basis, with
  economiser). Losses: dry flue gas (the largest), moisture in fuel and from hydrogen
  combustion, unburnt carbon in ash, radiation/convection from the setting, blowdown.
  A game-faithful boiler needs at least: flue-gas exit temperature (rises with load and
  fouling), excess-air factor λ (from draught and damper), and unburnt fraction if the fire
  is starved. All three are computable from a lumped furnace + gas path model tied to
  `creeer_thermal` nodes and `creeer_chem` kinetics/equilibrium — no new solver family.

Worked link (used again in §1.15): 1 kg/s of 25 MJ/kg coal at 70 % boiler efficiency puts
17.5 MW into water. Raising steam at 10 bar from 20 °C feedwater costs
h(10 bar, sat. vapour) − h(20 °C liquid) ≈ 2778 − 84 ≈ 2694 kJ/kg, so that fire raises
about 6.5 kg/s (≈ 23 t/h) of steam. Numbers of this size — kilograms per second, megawatts
of heat — are the natural currency of G4; a village plant (§1.15) is three orders smaller.

### 1.2 Water and steam: the property formulation is the design

Steam plant simulation stands or falls on one question: how do you get h, s, v, T_sat,
quality x, cp, μ, k for water/steam at any (p, T) or (h, p), fast, deterministically, in f64?

- **Saturation line.** Boiling and condensing happen at T_sat(p). Reference points
  (absolute): 1 bar → 99.6 °C, h_f 418, h_fg 2257, h_g 2675 kJ/kg, v_g 1.69 m³/kg;
  10 bar → 179.9 °C, h_f 763, h_fg 2015, h_g 2778 kJ/kg, v_g 0.194 m³/kg;
  100 bar → 311.0 °C, h_f 1408, h_fg 1317, h_g 2725 kJ/kg, v_g 0.0180 m³/kg.
  Critical point: 647.096 K (374 °C), 22.064 MPa, ρ_c = 322 kg/m³ (the same constants
  already in `creeer_chem::real`, `crates/creeer_chem/src/real.rs`).
- **Latent heat dominates.** At 1 bar, evaporating 1 kg costs 2257 kJ — 5.4× the energy
  that heated that kilogram from 0 °C to 100 °C. Boiler and condenser sizing is mostly
  latent-heat accounting. Any model that carries only temperature (Factorio's, §2) throws
  this away and with it most of the interesting behaviour (level swell, priming, flashing).
- **Two-phase mixtures** are described by dryness fraction x (vapour mass fraction):
  h = h_f + x·h_fg, v = v_f + x·v_fg (v_f ≪ v_g, so mixture volume is essentially
  x·v_g up to 100 bar). A boiler drum at 10 bar holding water at x = 0.02 in the risers is
  already 4 litres of steam per litre of mixture — circulation, level measurement and
  "priming" (water carried over into the steam line) all follow from this.
- **The industrial formulation is IAPWS-IF97**, a sectorised set of polynomial regions
  (compressed liquid, vapour, superheated, two-phase boundary) fitted for speed at the
  cost of region-boundary complexity [Wagner et al.]. The reference formulation IAPWS-95
  (Helmholtz free energy, 56 coefficients) is more accurate near the critical point and
  roughly an order slower. CoolProp [Bell et al. 2014] exposes both plus fast tabular
  backends (bicubic / SVD-based interpolation on precomputed grids) — the standard
  engineering answer when you need property calls inside a time-stepping loop.
  §4.1 recommends a Creëer-specific subset: IF97-style accuracy in the boiler/engine range
  (0.01–25 MPa, 0–600 °C) via deterministic table interpolation on a fixed grid, generated
  from a published formulation at build/data-pack time, never from runtime fitting.

What Creëer has today (§3) is deliberately not this: vapour pressure from Gibbs energies
plus virial/Poynting corrections (`creeer_chem::vle`), saturated liquid density from
IAPWS's auxiliary equation, dilute-gas steam viscosity/conductivity (`creeer_chem::transport`).
That covers "where does water boil" to ~0.1 K and saturated densities well — but a boiler
needs enthalpy and entropy at pressure, superheat, and two-phase quality every tick.

### 1.3 Boilers: heat transfer, pressure, and failure

**Types a player can build by hand** (G4 is "build from parts", plan.md pillar: few designed
parts, parametric dimensions and materials):

- *Firetube* (Lancashire, locomotive): hot gas inside tubes surrounded by water. Simple,
  tolerant, large water inventory (slow to raise steam, forgiving of level), pressure
  limited by the big shell diameter.
- *Watertube*: water inside tubes, gas outside. Smaller inventory, faster response, higher
  pressures, needs feedwater quality and circulation design. Natural circulation is driven
  by the density difference between downcomer (liquid) and risers (two-phase) — computable
  from §1.2 mixture densities.
- *Vertical / return-flue* small boilers for a first village plant: the hand-built entry point.

**Heat transfer regimes.** Inside a boiler tube the water side goes through regimes as heat
flux rises: single-phase convection → nucleate boiling (h of order 5,000–50,000 W/m²·K) →
critical heat flux (CHF) → film boiling (h collapses to hundreds). The gas side (radiation
from flame + convection) usually limits overall duty (gas-side h of order 50–200 W/m²·K
with radiation dominant at furnace temperatures). Fouling/scale on the water side adds a
layer: 1 mm of carbonate scale (k ≈ 1–2 W/m·K) adds roughly the resistance of ~25–50 mm of
steel wall clothing the tube — and raises tube metal temperature toward creep territory.
Two-phase heat transfer is explicitly deferred in ADR-0010 ("waits for the integration of
F6.5's equilibria") and listed in `docs/future-improvements.md` (Heat, electricity,
drivetrains). G4 is where that debt comes due (§4, §5).

**Pressure and strength.** A cylindrical shell under internal pressure p, radius r, wall t
carries hoop stress σ = p·r/t (thin-wall; longitudinal stress half that). Worked example:
r = 0.5 m, t = 12 mm, p = 1.0 MPa (10 bar) → σ ≈ 42 MPa. Against S235's yield curve
(`data/materials/engineering.ron`: 235 MPa at 20 °C, falling with temperature per
EN 1993-1-2 Table 3.1 — 110 MPa at 600 °C) that looks comfortable, which is exactly why
real boiler codes (ASME BPVC Section I/IV, EN 12952) impose joint efficiencies, corrosion
allowances, and safety factors of order 3–4 on ultimate strength, plus mandatory
overpressure protection. In Creëer the honest model is: the shell is a structure (G2 FEA +
bond graph), internal pressure loads it through its inner surface, temperature derates its
strength through the same curves `MemberHeat` already applies, and failure is fracture —
no separate "burst pressure = X" constant (LAWS 2). The code's safety factor then emerges
as the player's margin, discovered by proof-testing, not granted by the engine.

**Explosion energy.** A ruptured boiler does its damage by flashing superheated water to
steam. Take 1 m³ of saturated liquid at 10 bar (180 °C): on sudden depressurisation to
1 bar, the fraction flashing is (h_f(10 bar) − h_f(1 bar))/h_fg(1 bar) ≈ (763 − 418)/2257 ≈
0.15, i.e. ~150 kg becomes steam occupying ~250 m³ at atmospheric density — a 250× volume
jump. The thermal energy involved is hundreds of MJ; the mechanical (blast/fragment) share
is of order a tenth of that, i.e. tens of MJ — comparable to several kilograms of TNT
(4.184 MJ/kg). The exact number depends on rupture mode, but the design conclusion does not:
**a boiler burst is a structural event in the physics world, not a health-bar effect.**
Fragments are shell pieces with real momentum; the steam jet/flash needs the impulse
treatment of ADR-0005's blast handling (P3 rechecked in G9 for explosions, `plan.md`).
Low water level is the classic killer: uncovered furnace tubes overheat as film boiling
takes over, lose strength per the EN curves, then fail at working pressure.

**Safety valve and level.** A spring-loaded safety valve lifts at set pressure and passes
steam mass flow ṁ ≈ C·p/√T (critical-flow nozzle behaviour when choked) — a computable
relief path, and the player's last line of defence before the shell's stress does the
deciding. Water level control, gauge glasses (a real instrument the player reads, LAWS 8),
and feedwater pumping (hand pump → injector → mechanical feed pump as capability grows)
complete the minimal honest loop: *fire, water, pressure, relief*.

### 1.4 The Rankine cycle at game fidelity

The ideal cycle: pump (1→2, liquid compression, small work), boiler (2→3, heat in at
rising then constant pressure, evaporation + superheat), expander (3→4, turbine or piston,
near-isentropic), condenser (4→1, heat out at constant pressure). Efficiency
η = (w_turbine − w_pump)/q_in, with each term a property difference — which is why §1.2's
formulation is the whole game.

Concrete evaluation (simple cycle, no reheat): boiler 10 bar / 300 °C superheated
(h₃ ≈ 3051 kJ/kg, s₃ ≈ 7.12 kJ/kg·K), condenser 0.1 bar (T_sat 45.8 °C, h_f ≈ 192,
h_fg ≈ 2393, s_fg ≈ 7.50). Isentropic exhaust quality x₄ = (7.12 − 0.65)/7.50 ≈ 0.86,
h₄ ≈ 192 + 0.86×2393 ≈ 2250 kJ/kg. Turbine work ≈ 800 kJ/kg; pump work ≈ v_f·Δp ≈
0.001×900 kPa ≈ 1 kJ/kg (even with irreversibility, ~0.2 % of turbine work — the liquid
pump's famous cheapness is why Rankine beats Carnot-engine steam approximations);
q_in ≈ 3051 − 202 ≈ 2849 kJ/kg. **η ≈ 28 %**, against a Carnot bound between 573 K and
319 K of 44 %. Specific steam consumption ≈ 3600/800 ≈ 4.5 kg/kWh.

What moves the number, in order of player leverage:

1. **Condenser pressure.** Dropping backpressure from 1 bar (atmospheric exhaust, no
   condenser) to 0.1 bar adds roughly 15–20 % more expansion work per kilogram and is the
   single biggest step a player can take — at the cost of a condenser, cooling water/air,
   and vacuum tightness. A locomotive-style non-condensing engine simply throws this away
   (and pays in water consumption: every kilogram of steam is lost).
2. **Superheat.** Drying the steam and raising temperature at constant pressure adds work
   and, crucially, reduces exhaust wetness (blade erosion, cylinder condensation). Cost:
   superheater surface and tube metal temperature.
3. **Boiler pressure.** Higher pressure raises mean heat-addition temperature but shrinks
   v_g (smaller cylinders/turbines per kW) and raises shell stress ∝ p. Diminishing returns
   above ~40–60 bar for reciprocating plant; turbines keep gaining to supercritical.
4. **Regenerative feed heating / economiser.** Bleeding steam to preheat feedwater raises
   η by several points at power-station scale; at village scale the economiser (flue gas →
   feedwater) is the accessible version and directly raises boiler efficiency (§1.1).
5. **Reheat** (expand partway, reheat, expand again): power-station practice, keeps
   exhaust on the dry side. Almost certainly beyond G4's playable scope; listed in §6.

**Fidelity choice for the game** (developed in §4.2): compute the cycle from properties
every tick for the *steady* operating point (drum pressure, superheat temperature, exhaust
pressure, mass flow), and let the expander's shaft torque come from the cycle work divided
by speed with its own friction/windage — exactly the coupling pattern ADR-0016 already uses
for water turbines (`creeer_sim::hydro`: torque linear in shaft speed at last-found flow,
solved at the step midpoint). Transient drum pressure/level dynamics ride on the inventory
balances (§4.3), not on a cycle re-solve per tick.

### 1.5 Reciprocating steam engines and governors

A piston engine is a *kinematic* machine first: crank radius, connecting rod, valve timing
(cutoff — the fraction of stroke admitted at boiler pressure before the valve closes threw
expansion) turn pressure into torque ω(θ) over the cycle. The indicator diagram (p–V loop)
gives mean effective pressure (mep) and indicated work; shaft torque varies strongly within
a revolution (near-zero at dead centres for a single cylinder — an engine that cannot
self-start from dead centre is a real failure mode worth keeping).

- **Cutoff and expansion.** Admit at p_boiler for the first fraction of stroke, then expand
  (approximately pv^κ = const with κ ≈ 1.3 for wet steam). Early cutoff = more work per
  kilogram, less torque smoothness, higher peak cylinder pressure bounded by boiler
  pressure. The player (or a linkage) setting cutoff is the throttle of the steam age.
- **Friction and condensation.** Piston/ring/valve friction (Coulomb + viscous, as in
  `creeer_mech` bearings), cylinder condensation on admission (cold walls condense incoming
  steam — the classic reason compound and uniflow engines exist), clearance volume.
  Indicated efficiency of good stationary engines reached ~15–20 % (fuel to shaft);
  the best test-plant results published historically reached ~31 % combined thermal
  efficiency with 91 % Rankine-cycle efficiency claimed for the cycle itself
  (see Sources, steam engine efficiency history). Small simple engines: 5–12 %.
- **Compound / multiple expansion.** Exhaust of the high-pressure cylinder feeds a larger
  low-pressure cylinder (and possibly a third). Smoother torque, better expansion ratio,
  more parts. Emergent from plumbing two kinematically linked cylinders — no new solver.
- **The governor.** Watt's flyball governor: sleeve height ∝ ω² (balls rise until
  centrifugal lift ∝ m·ω²·r·sinθ balances gravity and linkage load), closing the throttle
  via a linkage. Steady-state droop (speed rise from no-load to full-load) of 3–5 % is
  inherent to a proportional flyball; hunting (oscillation) appears if linkage friction/
  backlash and engine inertia conspire — a diagnosis the player can actually perform in
  game. Isochronous (zero-droop) control needs integral action, i.e. in G4 terms a
  sensibly designed mechanical/hydraulic governor or a later G7 Lua controller (§5 note).
  The governor must be *built*: balls, arms, sleeve, throttle linkage as parts on the
  drivetrain, driven by shaft speed through `creeer_mech`, its output moving a valve that
  is a body in the steam path. No hidden "speed = f(load)" function (LAWS 5–8).

**Starting and layout.** A horizontal mill engine with flywheel, eccentric-driven slide
valve (or Corliss-type drop valves), and belt to line shafting is the G4 icon — and it
bolts straight onto G3's `MechKind` primitives (`crates/creeer_sim/src/mech_world/types.rs`:
Axle, Gear, Pulley, Crank, Blades, Winch, Cam, Saw) as additional kinds or as compositions
of them. The crank throw, rod length and cylinder bore are part dimensions from data packs
(the player's built sizes), so torque, speed windows and even overspeed burst of a flywheel
rim (σ = ρ·v² at the rim, §1.13) emerge from geometry and material.

### 1.6 Steam turbines

A turbine replaces the piston's intermittent push with continuous momentum exchange.
Euler's turbomachine equation — already implemented for water in
`creeer_fluids::pipes::turbine` (T = ρ·Q·(a·Q − r²·ω)) — is the same physics with steam tables
in place of incompressible heads: shaft work per unit mass = Δh₀ (stagnation enthalpy drop)
across nozzle + blading, with velocity triangles setting torque vs speed and the
blade-speed ratio u/c as the efficiency peak (single-row impulse turbines peak near
u/c ≈ 0.45–0.5; reaction blading higher).

- **Impulse (de Laval / Curtis) vs reaction (Parsons).** Impulse: all pressure drop in
  fixed nozzles, jet at 200–400 m/s strikes buckets; simple, excellent small and at high
  pressure ratio, needs gearing down or many stages (speed!). Reaction: pressure falls
  across moving blades too; smoother, higher efficiency at large scale, more blade rows.
- **Why turbines win at scale:** no reciprocating mass forces, continuous torque (pairs
  naturally with a generator — §1.8), steam consumption ~4–6 kg/kWh at good size.
  Why they lose small: tip leakage, disc friction and windage scale badly; a village
  turbine is a poor machine next to a slower piston engine of the same power.
- **Governing:** throttle governing (valve before nozzles) or nozzle-group governing
  (shed nozzle sets by load) — the turbine analogue of cutoff. Overspeed protection trips
  the stop valve: a turbine rotor at 3,000 rpm with a failed load (generator breaker opens)
  accelerates in seconds; the trip gear and overspeed bolt are real parts with real margins.
- **Exhaust wetness:** last-stage blades run in wet steam (x ≈ 0.85–0.90); droplet erosion
  caps expansion ratio / mandates reheat at large ratings. In game terms: a wet exhaust
  visibly damages/gets coarser, and the condenser vacuum choice (§1.4) has a blade-life cost.

For Creëer the turbine is a *link* (like the water turbine) between the steam network and
a drivetrain part: mass flow and inlet/outlet states from the steam solver, torque curve
vs speed from velocity-triangle/efficiency maps in data, coupled at the midpoint-speed
pattern of ADR-0016. No blade geometry is simulated; efficiency maps are data (LAWS 2).

### 1.7 Condensers and cooling

- **Surface condenser:** exhaust steam condenses on water-cooled tubes; condensate is pure
  (returns as feedwater — mandatory at pressure, and it closes the water loop: a condensing
  plant consumes only makeup, a non-condensing plant boilers away its feedwater inventory).
  Heat rejected ≈ ṁ·h_fg at condenser pressure; cooling-water flow from its temperature
  rise. Vacuum is maintained against air in-leakage by an air pump/ejector.
- **Jet condenser:** direct contact mixing (simpler, contaminates condensate). Locomotive
  and marine practice differs; the game-level distinction that matters is *water loss* and
  *vacuum achievable* (≈ 0.05–0.15 bar surface vs ≈ 0.2–0.3 bar rough jet/air-cooled).
- **Air-cooled** (no water): bigger, hotter backpressure, winter/summer swing — a real
  siting constraint on a planet with a modelled atmosphere (`creeer_fluids::atmosphere`).

### 1.8 Generators: dynamo, alternator, and what "the grid" means physically

Faraday: EMF e = −N·dΦ/dt. Two machine families follow:

- **DC dynamo (commutator machine).** Rotating armature coils, commutator + brushes rectify
  mechanically. Output EMF ∝ k·Φ·ω; armature reaction distorts the field under load;
  brush drop ~1–2 V per brush pair and sparking limit current density. Simple, self-exciting
  (shunt) or separately excited variants; the natural first generator a player builds, and
  it pairs with DC distribution (§1.9) and batteries without conversion.
- **AC alternator (synchronous machine).** Rotating field (or armature) gives sinusoidal
  EMF at f = p·n/120 (p poles, n in rpm): 50 Hz needs 3,000 rpm (2-pole) or 1,500 rpm
  (4-pole). Field current (exciter) sets voltage; shaft torque sets angle. Two alternators
  in parallel must agree in voltage magnitude, frequency *and phase* — synchronisation is a
  physical act (synchroscope, lamps across the breaker), and paralleling out of phase is a
  shaft-breaking transient. This is the deepest new physics G4 adds to the grid solver (§4.3):
  the phasor `Grid` of ADR-0011 assumes sources; a playable grid needs each synchronous
  machine's swing equation d²δ/dt² = (P_mech − P_elec − D·dδ/dt)/J with
  P_elec = (V₁V₂/X)·sin(δ₁ − δ₂) emerging from the network solve.
- **Efficiency and losses.** Copper I²R, iron hysteresis/eddy (~frequency² and B^1.6–2
  scaling), windage/friction, exciter supply. Large machines: 97–99 %. Village scale:
  85–93 %. All computable if winding resistance (material ρ(T), §1.10), core mass and
  speed are known — data, not constants.
- **Prime-mover matching.** Governor droop (§1.5) and voltage droop share load between
  paralleled machines without communication — the emergent load-sharing that makes a
  multi-engine plant feel alive, and the reason droop must be a *linkage property*, not a
  script.

### 1.9 DC vs AC distribution, transformers, three-phase

- **Why AC won historically:** the transformer. V₂/V₁ = N₂/N₁ (ideal), power conserved
  (minus losses), so generation at ~10–25 kV, transmission at 110–400 kV, distribution at
  400/230 V (three-phase / single-phase, Europe) or 480/120 V (North America) is one
  passive device repeated. DC has no passive voltage changer: every level change costs a
  rotating converter or (later) power electronics. This asymmetry is *content* in Creëer:
  the player discovers that long-distance power wants AC + transformers, and local machine
  power wants DC + batteries, and that rectifiers/inverters bridge them (§4.3 average
  converter model, already named in ADR-0011/ADR-0016 as deferred).
- **Transmission economics.** For power P at voltage V, current I = P/(√3·V·pf) (three-phase);
  line loss ∝ I²R per conductor, so loss fraction ∝ P·R/V² — doubling voltage quarters loss
  fraction. Worked micro-example: 100 kW over 1 km of conductor totalling 0.5 Ω loop
  resistance: at 400 V (I ≈ 144 A at unity pf, three-phase equivalent differs but order
  holds) loss ≈ 10 kW (10 %); at 11 kV (I ≈ 5 A) loss ≈ 13 W. The game must make the
  player's first long low-voltage line visibly hot and lossy — that *is* the lesson.
- **Three-phase.** Three voltages 120° apart share conductors; balanced load current cancels
  in the neutral; √3 relations between line-to-line and line-to-neutral. Creëer's `Grid`
  (`crates/creeer_electric/src/grid.rs`) already solves the per-phase equivalent with
  line-to-line reporting — the balanced assumption is ADR-0011's stated limit ("unbalanced
  three-phase grids not modelled"), and G4 must decide how far to lift it (§4.3, §6).
- **Power quality at game scale:** voltage drop under load, motor starting dips, flicker
  from a large intermittent load (a trip hammer on the same feeder). These emerge from
  source impedance + governor/exciter droop if both are modelled; they are invisible in a
  power-balance model (§2).

### 1.10 Wire resistance, heating, and protection

- **Resistance from material and geometry** — already Creëer's law. Resistivity curves at
  temperature exist in `data/materials/engineering.ron` (copper C11000:
  `copper_c11000` row with resistivity vs temperature; aluminium 6061-T6 similarly;
  steel S235: 1.42e-7 Ω·m at 20 °C rising to ~1.16e-6 at 1000 °C). Copper at 20 °C
  ≈ 1.7e-8 Ω·m, temperature coefficient α ≈ 0.0039/K: R(T) = ρ₀(1 + αΔT)·L/A.
  Worked example: 100 m run (200 m loop of 2.5 mm² copper): R ≈ 1.36 Ω at 20 °C.
  At 10 A: drop 13.6 V (catastrophic on a 48 V battery bus, 5.7 % on 240 V), dissipation
  136 W along the run — a visible heater. At 500 °C absolute temperature rise the resistance
  roughly triples (runaway feedback toward melting if unprotected).
- **Ampacity is thermal, not electrical.** A wire's safe current is where I²R(T) heating
  balances convection/radiation loss at insulation-safe temperature (PVC ~70 °C, rubber
  older stock ~60–85 °C, bare copper in air much higher). Creëer already couples this
  exactly: `Kind::Wire` resistance follows the thermal network temperature and Joule heat
  returns via `take_heat` (ADR-0011 validation: "a self-heating wire settling where
  I²R(T) = G·(T − T_air)"). Insulation softening/melting, then short circuit to the next
  conductor or structure, is the failure the protection must pre-empt.
- **Protection.** Fuse: element melts at ∫i²dt (pre-arcing I²t) — in `creeer_electric`
  as `Kind::Fuse { melting }`. Breaker: thermal-magnetic inverse-time + instantaneous
  magnetic trip (`Kind::Breaker`) — both present since F6. Wire sizing, fuse rating and
  breaker curves are data; coordination (fuse blows before wire melts) is a checkable
  physical outcome, testable headlessly (§4.9).

### 1.11 Motors and lamps: where the electricity goes

- **DC brushed motor:** torque = k·I, back-EMF = k·ω (`DcMachine` in
  `crates/creeer_electric/src/devices.rs`). Stall current = V/R (the 0.25 Ω scooter motor:
  24 V stall ≈ 96 A — why starters need thick cable and why a stalled motor burns its
  insulation in seconds). Efficiency peaks mid-curve; a fan/pump load (torque ∝ ω²) and a
  hoist load (constant torque) stress the same motor completely differently.
- **Induction motor:** rotating field induces rotor currents; torque from slip
  (s = (ωs − ω)/ωs, 1–5 % at rated load); locked-rotor inrush 5–7× full-load current for
  ~1 s. `InductionMotor` per-phase equivalent exists for AC grids
  (`crates/creeer_electric/src/induction.rs`). The squirrel-cage motor is *the* industrial
  workhorse G4 should make buildable: no brushes, no commutator, cast rotor.
- **Synchronous motor / BLDC:** later-tier; BLDC needs electronics (G10 transistors per
  roadmap) — a power-electronics-free G4 should offer DC and induction only (§6 Q5).
- **Lighting efficacy** sets the village's night load: incandescent ≈ 10–17 lm/W
  (a 60 W lamp ≈ 800 lm), halogen 16–24 lm/W, good LED 80–150 lm/W. Arc lamps (bright,
  harsh, high maintenance) suit a potline yard; incandescent suits interiors. At 50 Hz,
  incandescent flicker at 100 Hz is perceptible in peripheral vision; LEDs on rectified
  supplies flicker differently. Flicker is cosmetic output from replicated power (§4.5) —
  but a lamp *dimming* when the trip hammer starts is physics output, and players read it
  as the plant's health.

### 1.12 Storage: batteries, flywheels, pumped water

- **Lead-acid** (the G4 battery, from real chemistry): Pb + PbO2 + 2H2SO4 ⇌ 2PbSO4 + 2H2O,
  ~2.0 V/cell nominal, specific energy 30–40 Wh/kg, Peukert exponent 1.1–1.3 (capacity at
  1C discharge ≈ 60 % of the 20 h rating). Creëer's `Battery` device
  (`crates/creeer_electric/src/devices.rs: lead_acid_12v_100ah`) already reproduces the
  rate effect *emergently* from Manwell & McGowan's two-well kinetic model with charge
  conserved (ADR-0011 rejected Peukert-as-derating for exactly this reason). What G4 adds
  is the chemistry link: electrolyte density ↔ state of charge (hydrometer — a real
  instrument, LAWS 8), acid consumption/production in a reactor, plates sulphating if left
  discharged, freezing point of weak electrolyte in winter.
- **Flywheel:** E = ½Iω². A steel rim's stress σ = ρ·v_rim² caps tip speed:
  S235 (235 MPa, 7850 kg/m³) → v ≈ 173 m/s at yield; practical rims with containment and
  fatigue margins run 80–150 m/s. A 500 kg rim at r = 0.5 m (I ≈ 125 kg·m²) at 100 m/s
  rim speed (ω = 200 rad/s) stores 2.5 MJ ≈ 0.7 kWh — seconds-to-minutes scale, perfect for
  ride-through and trip-hammer smoothing, hopeless for overnight storage. Containment is
  the player's problem: a burst rim on a 1915-style pit wheel vs a bursting flywheel
  through a wall is a structure-vs-fragment event (§1.3 pattern).
- **Pumped hydro:** E = ρgVh. Per m³ at 100 m head: 0.27 kWh. 1 MWh ≈ 3,700 m³·100 m.
  The powerhouse sandbox (`creeer_sim::powerhouse`) already demonstrates the turbine–
  generator–thermal loop at toy scale; G4 gameplay adds the reservoir-as-structure and the
  penstock burst (§1.3 pattern again: water hammer Δp = ρ·a·Δv, a ≈ 1,000–1,400 m/s in
  steel pipe, is listed deferred in `docs/future-improvements.md` Fluids and must be
  decided at G4 — §6 Q4).

### 1.13 Electrochemistry: aluminium (Hall–Héroult) and friends

Aluminium is G4's capstone load because it is unforgiving: continuous, huge, and
electrochemical rather than mechanical. The chain:

1. **Bayer (bauxite → alumina).** Bauxite (gibbsite/boehmite/diaspore in the geology data:
   "laterite bauxite" carrying gibbsite + boehmite, `data/geology/rocks.ron`) digested in
   hot NaOH (gibbsite ~140–150 °C, boehmite/diaspore to ~250–280 °C), insolubles rejected
   as red mud, liquor clarified, Al(OH)3 precipitated by seeding, calcined ~950–1,100 °C to
   Al2O3. Yield: ~1.9 kg bauxite (30–50 % Al2O3) and ~1.9–2.0 kg alumina per kg Al overall,
   with caustic losses to red mud. Chemistry needed: NaOH/aluminate equilibria and
   activity models for concentrated caustic — ADR-0013's stated gap ("solutions: activity
   models (slags, brines, aqueous chemistry)"), i.e. G4 forces the first activity model
   (§4.2). A G3/G4 simplification (digest only gibbsite, ideal-solution caustic) may be the
   playable slice; see §5–§6.
2. **Hall–Héroult (alumina → aluminium).** Alumina dissolves in molten cryolite
   (Na3AlF6, mp 1,011 °C pure, depressed to ~940–980 °C bath temperature by excess AlF3,
   CaF2 and Al2O3 ~2–3 %). Carbon anodes (consumable): net cell reaction
   Al2O3 + 3/2 C → 2 Al + 3/2 CO2. Key numbers (modern prebake practice):
   - Cell voltage 4.0–4.8 V; line current 150–600 kA per cell; cells in series in a potline
     (a *series* electrical load — one cell's anode effect or open circuit affects the line:
     G4's most distinctive grid exercise).
   - **Faraday floor:** 3 electrons per Al → charge per kg = 3F/(M_Al) = 2,980 Ah/kg.
     At 4.5 V and 95 % current efficiency: 4.5 × 2980/0.95 ≈ 14.1 kWh/kg — matching the
     industrial 13–15 kWh/kg range. The thermodynamic floor (thermoneutral ≈ 1.9 V with
     carbon anode, reversible ≈ 1.2 V; oxygen-evolving inert-anode cells would need
     ≈ 2.2 V reversible) shows where energy goes: roughly 40 % chemistry, the rest
     overpotentials, ohmic drop in bath/anode/cathode, bubble resistance and heat loss that
     the cell's own Joule heating must nonetheless replace to stay molten. A cold cell
     freezes: bath freeze is a plant-killing failure with a thermal cause.
   - Consumables per kg Al: alumina ~1.92 kg, anode carbon ~0.42 kg (CO2 ~1.5 kg/kg Al
     direct process emissions), cryolite makeup ~0.02–0.03 kg, fluoride losses to manage.
   - Current efficiency 90–97 % (losses: metal reoxidation, current bypass, slots in the
     cathode current distribution) — an emergent outcome of bath circulation and anode–
     cathode distance in reality; in game terms a data-driven efficiency vs (voltage,
     temperature, alumina feed) operating window, with anode effects (voltage spike to
     8–50 V excursions, PFC gas emissions) as discrete events the operator must work.
3. **Copper electrorefining** (the gentler electrochemical loop): impure Cu anodes dissolve
   in CuSO4/H2SO4 at 40–50 °C, pure Cu plates at the cathode; cell voltage only 0.25–0.35 V
   (decomposition ≈ 0 plus overpotentials/ohmic), current efficiency ~98 %+, slimes
   (Ag, Au, Ni, As…) fall to the tank floor. Excellent G4.5 material because it exercises
   `creeer_chem::electrolysis` (Faraday, reversible/thermoneutral voltages,
   `crates/creeer_chem/src/electrolysis.rs`) at aqueous temperatures with `Reactor::driven`
   extents — the machinery exists; the electrolyte activity model does not (§3).
4. **Electric arc furnace (steel remelt):** graphite electrodes, 300–400 V arc, transformer-
   limited power, ~400–500 kWh/t to melt scrap. Needs the converter/transformer model and
   radiation-dominated thermal coupling; a candidate late-G4 load (§5).

The plant-scale consequence: a 1 t/day aluminium cell line draws ~600 kW continuously
(14 kWh/kg × 1000 kg / 24 h ≈ 580 kW) at enormous current and derisory voltage — busbar
sizing, rectifier transformers and potline series discipline are the gameplay, and they
cannot be faked by a "consumes 600 kW" resistor without losing the milestone's point
(LAWS 3, 5).

### 1.14 Worked example: a village plant, end to end

Sizing sanity check tying §1.1–§1.13 together (orders of magnitude, for the play-scene
budgets in §5):

- **Load:** 40 houses' lighting (40 × 100 W incandescent ≈ 4 kW evening), workshop motors
  (2 × 2 kW), a small potline drawing 60 kW continuous, losses and margin → plant rating
  ~100 kW electrical, ~70 % load factor.
- **Shaft power:** ÷ alternator η 0.90 → ~111 kW shaft.
- **Steam:** at 10 bar/300 °C condensing (η_cycle ≈ 28 %, §1.4) → heat in ≈ 400 kW;
  steam flow ≈ 400/2849 ≈ 0.14 kg/s (≈ 500 kg/h). A non-condensing engine (η ≈ 12 % fuel-
  to-shaft at this size) triples fuel and feedwater use — the condenser pays for itself in
  coal within weeks of game time.
- **Coal:** heat in ÷ boiler η 0.70 ÷ 25 MJ/kg ≈ 0.023 kg/s ≈ 83 kg/h ≈ 2 t/day.
  A player with a barrow faces a real logistics loop (mine → haul → stoke), not a fuel
  number ticking down.
- **Aluminium:** 60 kW continuous ÷ 14 kWh/kg ≈ 4.3 kg/h ≈ 103 kg/day — enough for
  serious building (airframe plate, cable conductor, G8 tankage feedstock) at labour-
  plausible rates.
- **Distribution:** generate at 400 V three-phase beside the engines; the potline at the
  far end of a 300 m run wants a step-down rectifier transformer (4.5 V cells in series:
  e.g. 200 cells × 4.5 V = 900 V line, thousands of amperes — busbar cross-sections of
  hundreds of mm² are physical necessities, and their I²R heating is the thermal network's
  daily bread).

This is the scale at which G4's play scenes should be tuned (§5): kilowatts to single
megawatts, kilograms per second, tonnes per day — never Factorio-style gigawatts (§2).

---

## 2. Prior work: how games and engineering codes simulate this

Principle (plan.md §1.12, LAWS 12): adapt before inventing. The table below is the survey
G4's ADRs should start from. "Faked" means the behaviour players see is produced by a model
that does not conserve the quantities Creëer conserves; "real" means the governing
equations are the ones in §1.

| System | Steam/heat model | Electricity model | What performs / what players love or hate |
|---|---|---|---|
| **Factorio** (Wube) | Temperature-only fluid: boilers heat water to a capped 165 °C "steam"; steam engine (900 kW, max temp 165 °C) consumes 30/s at full power, demand-matched; steam turbine + heat exchanger at 500 °C for nuclear. No pressure, no latent inventory physics, no boiler failure. Optimal ratio 1 offshore pump : 200 boilers : 400 engines (wiki). | Single global power balance per electrically-connected region (copper wire/poles): satisfied vs demand, brownout scales consumption. No voltage, current, wire resistance, phase, or synchronisation. | Performs at thousands of entities trivially (it is bookkeeping). Loved for legibility (one satisfaction number). Hated (by the engineering-minded) for exactly that: nothing to design, nothing to fail. Creëer takes the *art* target (Factorio-like, `docs/art-style.md`) and rejects the model. |
| **Create mod** (Minecraft) | Boiler water-level/pressure stages raise a rotational-power budget ("stress units"); steam engine converts stages × speed to SU. No mass/energy balance, no water consumption model worth the name. | None (mechanical power only). | The direct ancestor of Creëer's G3 mech primitives. Proves players love visible rotating machinery and hate abstract power numbers — Create's SU succeeded by *showing* shafts/gears. Its steam abstraction shows the limit: with no inventories there is nothing to mismanage. |
| **Satisfactory** (CSS) | Fuel items burn for fixed time at fixed MW per generator tier; fluids are volumetric with flow rates, no pressure-loss design loop. | Flat MW balance (capacity vs consumption), no wires modelling beyond connectivity. | Legible factory game; engineers consistently ask for the missing failure/design depth. Confirms Creëer's differentiation: failures and sizing (§1.3, §1.10) are the product. |
| **KSP** (+ mods: RealFuels, Near Future Electrical) | No steam plant. Propellant thermo is equilibrium-chemistry based in modded play (RealFuels) — the closest popular precedent for `creeer_chem`-style modelling. | "ElectricCharge" resource units; solar/battery/fuel-cell bookkeeping. No circuits. | Proves players will learn real chemistry (Δv, mixture ratios) when the interface is honest tools (plan.md principle 13's ladder). Its electrical abstraction is the cautionary tale: nothing to build, so nothing learned. |
| **Stormworks** | Boiler + piston steam components with simplified pressure/temperature volumes; workable small steam vehicles, tuned for feel over cycle fidelity. | Simple battery/generator/consumption bookkeeping, vehicle-scale. | Shows demand for *buildable* steam in a physics sandbox; its simplifications (volumes without inventories) become visible above toy scale. |
| **Space Engineers** | Hydrogen combustion thrust; reactors/batteries as flat power sources (MW in/out). | Inventory-style power balance. | Structural physics strength (ships break apart) with electrical abstraction — the inverse of Creëer's bet (Creëer couples structure *and* circuits). |
| **Rust** (Facepunch) | None. | Component plug system: generators, batteries, solar, branches with voltage/current-ish ratings and trips at toy scale. | Survival players learn series/parallel and battery management from *components*, not equations — good evidence for G4's physical-switch/fuse/breaker parts (§1.10) over any circuit-builder UI. |
| **Oxygen Not Included** (Klei) | Packetised mass flow in pipes (1 kg packets) carrying temperature/enthalpy; steam turbine extracts work from temperature drop across it; aqua-tuners/heaters move heat at stated costs. Two-phase behaviour approximated by packet phase rules. | Wire watt ratings with overload breakage; no voltage/current. | Closest popular heat-engine analogue: players genuinely design power/cooling loops and diagnose failures (overpressure bursts are packet-conservation events). Packet quantisation artifacts (gas "deletion" at merges) are its known wart — Creëer's plug-flow content (`creeer_fluids::pipes::content`) is the grown-up version of the same idea. |
| **IndustrialCraft / GregTech / Mekanism** (Minecraft) | GregTech: fuels → steam (pressure tiers) → turbines with efficiency curves; Mekanism fission: heat → steam rate → turbine. Rate abstractions, tier-gated. | EU/RF "packets" per tick, voltage tiers, cable loss faked by packet splitting/loss rates. | Tier/voltage progression is beloved progression design but physically false (a packet is not charge). Creëer must get progression from *manufacturing capability* (wound coils, drawn wire, cast rotors — G3/G4 chain) instead (§5). |
| **Garry's Mod Wiremod** | No thermo. | Signal/power wires as typed values between gates; power is a number, not a network solve. | Shows the audience for circuit *logic*; irrelevant as a solver precedent (there is no solver). |
| **From the Depths / Besiege / Teardown** | FTD: steam turbines from boiler pressure/flow with simplified extraction. Besiege: toy steam/combustion. Teardown: destructible-body physics, no fluid networks. | FTD: battery/fuel flat. Besiege/Teardown: none to speak of. | Besiege/Teardown prove the joy of *visible* mechanism; FTD proves players accept simple turbine curves when boilers still need managing. None conserve energy across domains as Creëer does. |
| **BeamNG.drive** | Empirical Otto/Diesel torque curves with thermal/knock models at vehicle scale. | Simplified vehicle electrics (single-wire, alternator/battery bookkeeping). | Vehicle-scale precedent for G6 engines (§5 note); its curve-based approach is the right fidelity for *internal combustion by day* and the wrong one for *external steam plant by night*, where inventories matter. |

**Engineering codes and formulations Creëer already stands on** (each is a reuse-or-adapt
candidate, licence permitting per LAWS 12):

- **IAPWS-IF97 / IAPWS-95 steam tables** [Wagner et al.] and **CoolProp** [Bell, Wronski &
  Quoilin 2014] (IF97 implementation, tabular backends). The property source for §4.1;
  CoolProp's permissive licence makes its *approach* (and published validation ranges)
  directly adaptable, with tables regenerated in data-pack form.
- **EPANET** (US EPA, Todini–Pilati global gradient method) — already Creëer's liquid-pipe
  solver basis (ADR-0014). Steam lines need its two-phase extension, which EPANET does not
  provide; the homogeneous-equilibrium two-phase pipe model (§4.2) is the adaptation target.
- **SPICE/ngspice lineage** — modified nodal analysis with BDF2/trapezoidal companion models,
  pnjlim diode limiting: already Creëer's `Circuit` design (ADR-0011). G4 adds machine
  swing equations, not a new circuit method.
- **Power-flow codes (OpenDSS, pandapower)** — Newton–Raphson phasor power flow with
  generator PV/PQ buses and droop. Creëer's `Grid` is the same family at smaller scale;
  the adaptation needed is dynamic (swing + governor), which steady-state power-flow codes
  deliberately omit. IEEE reliability literature on load-frequency control is the source
  for droop/isochronous behaviour (§1.5, §1.8).
- **Plant simulation (Modelica libraries, TESPy)** — steady-state cycle calculation from
  property calls, exactly §1.4's method, then transient inventory ODEs around it.
  TESPy (open-source Python cycle simulator on CoolProp properties) is the clearest
  template: components are property-to-property maps with mass/energy balances, solved as
  a system. Creëer's `creeer_chem::Reactor` + property formulation are the same shape in Rust.
- **Boiler/pressure codes (ASME BPVC, EN 12952/12953)** — not simulation literature but the
  *data* literature: allowable stresses, joint efficiencies, relief sizing. In Creëer these
  become validation targets (§4.9), not runtime rules (LAWS 2, 5).
- **Real-time games research** relevant here is mostly negative-space: no shipped game
  conserves mass+energy+momentum simultaneously across boiler, engine, drivetrain, circuit
  and thermal domains at 60 Hz — which is why ADR-0016's powerhouse (a closed-loop
  hydro→generator→electrolysis→heat demonstration with ledgers closing to 1e-9) is, to our
  knowledge, the strongest prior result in this exact shape. G4 extends that result from
  water turbines to steam.

**Player-behaviour conclusions** (what to copy, what to refuse): visible rotating machinery
(Create), component-based electrics without a circuit UI (Rust), packet-conservation failure
diagnosis (ONI), honest chemistry with honest tools (KSP mods), and manufacturing-gated
progression (GregTech's tiers re-expressed as buildable parts). Refuse: magic power numbers
(Factorio/Satisfactory balance), packet electricity (IC2), and any "machine GUI with slots"
(plan.md: no Factorio/Satisfactory inventory-slot machines; G3-plan principle: composable
primitives over prebuilt boxes).

---

## 3. What exists in Creëer already — and what is missing

All paths below were verified in the tree at research time. The honest summary: **every
domain solver G4 needs already exists and is validated in isolation; almost none of it is
in the survival loop yet.** G4 is primarily an *integration and property-formulation*
milestone, not a new-solver milestone. That is the finding (§6, F1).

### 3.1 Domain solvers (F6, ADRs 0009–0016)

| Domain | Where | What it gives G4 | Key limits (own ADRs) |
|---|---|---|---|
| Network kit | `creeer_network` (`ledger.rs`, `exchange.rs`, `islands.rs`, `sleep.rs`); sparse solvers in `creeer_math::sparse` | Compensated `Sum`/`Ledger` closing to rounding; cross-rate `Exchange` (energy handed over exactly); `Schedule`; island split/sleep; deterministic LU (circuits/flow) + Cholesky (heat/mech), factor reuse | PCG/supernodal for large meshed islands deferred to P5 (ADR-0009) — G4's 20,000-node grid edit will meet this (§4.4) |
| Thermal | `creeer_thermal` (`network.rs`: Mass/Fixed nodes; Conductance/Conduction/Convection/Radiation links; `enthalpy.rs` with melting; `convection.rs` textbook correlations; `environment.rs` ISO 834 fire) | Lumped enthalpic nodes, backward-Euler Newton per island, parallel islands, sleep; Joule/friction/reaction heat in via `receive`; structural feedback via `creeer_sim::heat::MemberHeat` + `creeer_physics::structure::heat` (EN 1993-1-2 thermal strain + E/yield derating) | **Two-phase heat transfer (boiling/condensing) not modelled** (ADR-0010); pairwise radiation only; one node per member (no through-wall gradient — a boiler tube needs at least 2 nodes or a condensing/boiling boundary condition, §4.2) |
| Electric DC/transient | `creeer_electric::Circuit` (`circuit.rs`, `component.rs` `Kind`: Resistor, Wire(ρ(T)·L/A), Capacitor, Inductor, sources, Switch, Fuse(I²t), Breaker(thermal-magnetic), Diode/LED, Battery, Solar, Electrolyzer, DcMachine) | MNA + BDF2 (BE restart after switching), pnjlim Newton, GMIN; wire resistance follows thermal temperature, heat returns via `take_heat`; shaft work via `take_work`; islands in parallel; validated (divider, RC, RLC, diode 1e-9, LED, KC200GT solar 1–2 %, battery rates, fuse/breaker trips) | PWM is averaged; sub-tick transients settle (by design, ADR-0011). No alternator/synchronous machine kind; no converter (mixed AC/DC) |
| Electric AC phasor | `creeer_electric::Grid` (`grid.rs`: Line, Shunt, Source(EMF behind Z), Transformer(series Z + magnetising Y, ideal ratio), Load(constant power), Motor(induction); `induction.rs` IEEE per-phase equivalent) | Balanced three-phase per-phase phasor solve on complex LU, quasi-static per tick; 2,400-bus town grid 0.12 ms (ADR-0011) | **Balanced only; sources are imposed EMF** — no swing/frequency state, so paralleled alternators and load-frequency behaviour (§1.8) cannot yet emerge. No rectifiers/inverters |
| Mech drivetrain | `creeer_mech::Drivetrain` (`drivetrain.rs`: Shaft(k,c), Gear(ratio, η, backlash), Planetary(Willis), Belt(capstan), Clutch/Brake, Bearing; `response(node,h)` free+mobility; housing reaction) | Backward-Euler + multipliers, active-set friction, directional efficiency, exact energy bookkeeping; DC machine coupling via `creeer_sim::drive` (circuit↔drivetrain solved as one, midpoint work) | Two machines on one drivetrain lag one step; no-load churning losses unmodelled; rigid gear/belt grip (no compliance) — all ADR-0012 stated limits, acceptable for G4 with data-level losses added |
| Fluids: liquid pipes | `creeer_fluids::pipes` (GGM Newton on heads, Darcy–Weisbach/Colebrook exact slopes, pumps affinity, valves, tanks BE, dry-tank handling `dry.rs`) | Feedwater/cooling-water networks; content (species + enthalpy per kg) carried plug-flow with exact ledgers (`pipes/content/`, `carry.rs::of_mixture/temperature`) | Content carried adiabatically: **no heat exchange with surroundings, no friction heat to fluid** (future-improvements Fluids); incompressible quasi-steady (no water hammer) |
| Fluids: gas pipes | `creeer_fluids::pipes::gas` (`GasNetwork`: isothermal compressible, p_a²−p_b² law, Colebrook, store volumes BE, mass ledger) | Steam-line *shape* (stores = line pack) but isothermal ideal-gas physics at one fixed gas/temperature | **No enthalpy/temperature state, no phase change, no compressors** (future-improvements: "Compressors in gas networks; hydraulics take one fixed gas"). Steam needs the §4.2 replacement, not a tweak |
| Fluids: turbine link | `creeer_fluids::pipes::turbine` (Euler equation T = ρQ(aQ − r²ω), runaway/stall behaviour) + `creeer_sim::hydro` midpoint coupling | The exact coupling pattern a steam turbine link needs (§1.6): torque curve at last-found flow, solved at midpoint speed, work booked both sides | Water-only (incompressible heads); steam needs stagnation-enthalpy form |
| Chemistry | `creeer_chem` (NASA-9 species, 1,798 phases, `data/chemistry/species.ron`; Gibbs minimisation `equilibrium.rs`; Arrhenius kinetics + BDF2 `Reactor` with `driven` extents; VLE `vle.rs` Raoult + virial; `real.rs` water sat. density + critical data; transport `transport.rs` incl. IAPWS dilute steam) | Combustion equilibria/kinetics for the furnace; electrolysis Faraday/reversible/thermoneutral (`electrolysis.rs`); vapour pressure/boiling point for water to 0.1 K | **No activity models** (ideal solutions only) — blocks Bayer caustic and cryolite bath as chemistry (§1.13); no third-virial near-critical; alcohol/ammonia polar terms absent. **No h(p,T)/s(p,T) steam formulation** (§3.3) |
| Electrochem coupling | `creeer_electric::Electrolyzer` (`cell.rs`: Butler–Volmer symmetric, ohmic, reversible E set per-step) + `creeer_sim::electrochem` (prepare: E from reactor ΔG/zF + Nernst; finish: charge→extent, energy→reactor power) | Water electrolysis validated in the powerhouse (H2 by Faraday to 1e-3 with the cell averaging rule, O2 half to 1e-12) | Alkaline-cell constants are water-splitting specific; Hall–Héroult needs molten-salt data (exchange/ohmic vs bath composition) as data rows, same device shape |
| Rates / abstract | `creeer_rates` (stocks/processes, Heun-corrected stretches) + `creeer_sim::abstraction::Abstract<M: Machine>` (probe-measured rates, event-exact bounds, `fast()` byte state) | Away-plant behaviour (§4.6): boiler/engine/generator as a `Machine` with stocks (coal, water, heat, steam inventory…) probed from its own full sim | Only the powerhouse proves the pattern end-to-end; no plant `Machine` impl exists yet |

### 3.2 Integration already proven (the powerhouse)

`creeer_sim::powerhouse` (ADR-0016) is G4's design template made concrete: upper tank →
penstock → reaction turbine → compliant shaft → DC generator → rectifier → alkaline stack →
reactor, with thermal masses (generator iron, frame, coolant) and a Lua PI governor holding
150 rad/s. Ten simulated minutes close every ledger to 1e-9 across five domains, with pipes
at 60 Hz and at 10 Hz giving the same books. The couplings (`drive`, `hydro`, `electrochem`,
each `prepare`/`finish`) are the pattern §4 generalises: *slow domain's last answer as a
curve in the fast state, solved at the fast step's midpoint, one booked work number on both
sides.* G4's steam plant is this machine with fire instead of head.

### 3.3 Gameplay wiring (G3.1 onwards) — the gap

- **Mech primitives live:** `creeer_sim::mech_world::MechWorld` (kinds in `types.rs`,
  solver in `solver.rs`, persistence `persist.rs`, save section `MECH` v16) steps on the
  server (`crates/creeer_server/src/world/mech.rs`) with reactions onto structures/bodies.
  This is the mounting/host pattern G4's engine, generator and governor parts must join
  (new `MechKind` arms or hosts, same reaction/aim/save discipline).
- **Thermal members live only in sandboxes:** `MemberHeat` is exercised by tests/scenes,
  not by the survival build loop. A boiler shell whose members carry temperature and weaken
  (EN curves already in data) needs the same "born as structure, heat follows members"
  wiring G2 structures have — plus pressure loading (§4.3).
- **No electric/thermal *world* in survival:** `Circuit`/`Grid`/thermal `Network` are
  library-composed in benches and the powerhouse; there is no player-built wiring part,
  no save section for circuits, no replication. The `MECH` save pattern (optional section,
  ids never reissued, snapshot/restore) is the template (§4.5).
- **Materials data ready:** resistivity vs temperature for Cu/Al/steel and full EN thermal
  curves in `data/materials/engineering.ron`; coal/bauxite/mineralogy rows in geology data;
  wood species data for charcoal feedstock. Missing rows are enumerated in §4.7 (insulation
  materials with melt/soften behaviour, boiler steels are S235-family already, cryolite/
  alumina species exist in NASA-9 as condensed phases — verify phase coverage at G4 start).
- **Items carry temperature:** `Bulk` items hold mass + composition (+ temperature in the
  item model, `plan.md` §4); coal, hot clinker, molten metal and cryolite bath all ride
  this existing accounting. Source: `creeer_sim::items` (bulk/discrete split, ADR-0028).

### 3.4 Missing, stated plainly

1. Steam/water property formulation h(p,T), s, v, x, cp (§1.2, §4.1) — **the critical path**.
2. Two-phase heat-transfer boundary conditions (nucleate/film boiling, condensing) on
   thermal links (ADR-0010 debt).
3. Two-phase / enthalpy-carrying gas-pipe network to replace/augment isothermal `GasNetwork`
   (steam lines, vents, exhaust) (§4.2).
4. Synchronous-machine dynamics (swing equation, excitation) and paralleling; mixed AC/DC
   average converters; unbalanced three-phase decision (§4.3).
5. Compressible-flow machinery: choked relief/nozzle flow, compressor/pump curves for gases
   (feed pumps are liquid-side and exist as pipe links; air blowers for draught are gas-side
   and do not).
6. Activity models for electrolytes (caustic aluminate, sulphate refining, cryolite bath)
   — first one sized in §4.2.
7. Pressure-vessel structural coupling: internal pressure as load on a shell structure +
   level/inventory state (drum) as a saved, replicated entity (§§4.3, 4.5).
8. Gameplay parts: boiler, furnace/grate, engine cylinders/valve gear, governor linkage,
   condenser, alternator/dynamo, transformer, wire/insulator/busbar parts, switchgear,
   lamps, pot cells — as `mech_world`-style mounted parts + building parts, art per
   `docs/art-style.md` (painted steel, hazard markings, smooth bevelled forms, hot-metal
   glow from real temperature).

---

## 4. What this milestone demands of the core

*The most important section. Each subsection ends with what must be decided or built in
G3/early-G4 to avoid a rewrite.*

### 4.1 Steam properties: formulation, grid, determinism

**Demand:** a property module callable ~10⁴–10⁵ times per tick across all plant (boiler
zones, cylinders, turbine stages, condenser, lines) at negligible cost, deterministic in
f64 with `libm`/`creeer_math::det` transcendentals only, monotone and Newton-friendly
(small discontinuities at region boundaries must not stall drum/cycle iterations).

**Recommendation (to be recorded in the G4 ADR):** generate fixed tables at data-pack
build time from a published formulation (IAPWS-IF97 evaluations; CoolProp as the offline
reference implementation, licence-compatible for data generation with citation), and ship:

- Saturation table: T_sat(p), p_sat(T), h_f, h_g, s_f, s_g, v_f, v_g on a log-p grid
  (0.005–30 MPa), cubic/Hermite interpolation in (ln p, T) with C¹ continuity.
- Superheated/compressed-liquid singles: h(p,T), s(p,T), v(p,T), cp on (p, T) patches
  covering boiler/engine range (to ~600 °C, 25 MPa; supercritical excluded initially, §6 Q1).
- Two-phase mixture algebra from saturation values (h, s, v linear in x) — exact, no table.
- Inverse calls needed by solvers: T(p,h), (p,T)→(h,s,v), (h,p)→(x,T) flash, sound speed
  (for choked-flow checks, §4.2), μ/k/Pr for heat-transfer correlations (reuse
  `creeer_chem::transport` dilute-gas + saturated-liquid correlations where valid).

Validation gates: reproduction of §1.2 reference points to ≤0.1 % in h, ≤0.05 % in T_sat
(matching today's VLE accuracy claim), continuity/monotonicity sweeps over the whole grid,
and the §1.4 Rankine example reproduced to ≤0.5 % efficiency. Table generation lives in
`creeer_tools` (like `import-nasa9`) with the source formulation cited in the pack header
(ADR-0018 discipline); runtime code reads data only (LAWS 2 — a modder can supply a
different fluid's tables, e.g. ammonia ORC, with zero code change: the "made-up-material
test" for steam).

**Right-now flag:** `creeer_chem::real::water_density` and `vle.rs` already encode
IAPWS-consistent saturation behaviour. The table generator must *agree* with them on
overlap (boiling point, saturated density) or the boiler will boil at one temperature in
chemistry and another in properties. Decide the single source of truth at G4 start (§6 Q2).

### 4.2 Heat transfer and two-phase flow: the two solver extensions

**Boiling/condensing boundary conditions (thermal).** Add link physics to `creeer_thermal`
(or boundary-condition nodes consumed by it): inner-wall heat flux from a boiling curve
(nucleate correlation — Rohsenow/Cooper family — with CHF cap and film-boiling fallback;
condensing Nusselt film correlation for tubes), evaluated at wall temperature with the
steam-side saturation state from §4.1. Inputs are surface state (p, x or T_sat) + wall
temperature; output is flux/heat rate booked like every other link. Wall-temperature
iteration rides the thermal island Newton (ADR-0010 pattern: coefficients lagged, state
implicit). Dryout (level below tube) must be detectable: heat flux collapses to gas-side
only, wall temperature soars toward the EN derating cliff (§1.3) — the low-water failure
emerges from the same link.

**Steam/gas network with enthalpy (fluids).** Replace the isothermal `GasNetwork` for steam
duty with an enthalpy-carrying network: nodes hold (p, h, composition/mass); pipes solve
mass flow from (p_a, p_b, h) with friction (Darcy/Colebrook on homogeneous-equilibrium
mixture density — the standard first model for two-phase pressure drop: Lockhart–Martinelli
or homogeneous HEM with quality from flash at local (p,h)); stores step by backward Euler on
mass + energy jointly (the `Reactor` Holding::Volume pattern at network scale); choked-flow
limiting at vents/valves (critical mass flux from stagnation state, §1.3 safety valve).
Content carrying (species + enthalpy, plug flow in liquid sections) reuses
`pipes::content`; the liquid side keeps GGM (feedwater/condensate/cooling water unchanged).
Compressors/blowers enter as links with pressure-ratio/efficiency curves (affinity-style,
like liquid pumps), giving draught fans and refrigeration compressors (G5) the same home.

**Activity model (chem), sized for G4.** One electrolyte system done properly beats three
done thinly. Recommendation: start with aqueous sulphate (Cu refining + acid handling,
Raoult-plus-gamma with Pitzer-lite specific-interaction terms for H2SO4/CuSO4/H2O) because
it is measurable at room temperature and validates against hydrometer/conductivity data;
cryolite bath as a molten-salt ideal-plus-excess model fitted to published liquidus/
conductivity data, flagged as the G4.5 refinement (§5). Bayer caustic aluminate rides the
aqueous model with a silicate/iron rejection step as a `Reactor` + settler unit operation.
Each is a data pack + one `creeer_chem` module; the `Reactor::driven` electrolysis pattern
needs no change.

**Right-now flags:** (i) `GasNetwork`'s isothermal assumption is baked into its API
(`Gas { molar_mass, viscosity, temperature }` fixed) — G4 should *add* the enthalpy network
beside it and delete/retire the isothermal one for steam duty in the same branch (LAWS 12:
one path), keeping methane-pipeline salesmanship out of the engine path; (ii) thermal
`Link` enum is closed — boiling/condensing variants must be designed as data-driven
boundary conditions (surface objects with fluid+geometry refs), not as four more hard-coded
arms per device.

### 4.3 Plant state machines and couplings: drum, engine, turbine, alternator

G4's new *state* (beyond networks) is small and must be saved/replicated exactly:

- **Drum/boiler inventory:** water mass, steam mass (or (p, h_total) with level from
  §1.2 densities + swell/shrink from bubble volume), metal temperature(s) via thermal
  network, fuel on grate (mass + burn rate from chem), air/draught state. Step: mass +
  energy balances with flows from §4.2 network, heat from §4.2 boundary conditions,
  relief from choked-flow law. This is a `Reactor`-shaped lumped model with phase split —
  implement as a fluids/thermal composition, not a new bespoke solver.
- **Reciprocating engine:** kinematics (crank angle θ from drivetrain part speed — θ is
  *state* owned by `creeer_mech`) → cylinder volumes vs θ → admission/expansion/exhaust
  events from valve-gear geometry (data) + steam-network pressures at ports → instantaneous
  torque curve τ(θ, p_boiler, p_exhaust, cutoff) → drivetrain part torque (housing reaction
  via `Mount`, ADR-0012). Sub-stepping: cylinder events need resolution finer than 60 Hz at
  high rpm (a 300 rpm engine: 18,000°/s → 300°/tick — events cannot be sampled once per
  tick). Options weighed in §4.4: analytic cycle-mean torque (property-based, cheap,
  smooth) vs per-revolution integration on the mech side with steam pressures frozen per
  tick (ADR-0016 slow/fast pattern). Recommendation: cycle-mean with torque-ripple *shape*
  from kinematics (dead-centre behaviour preserved, energy exact per revolution) — details
  in the G4 ADR; the non-negotiable is that indicated work per revolution equals the
  property-cycle work booked to the steam network (one number, both ledgers, LAWS 3).
- **Steam turbine:** link in the steam network (§4.2) + torque curve on a drivetrain part
  (velocity-triangle/efficiency-map data), midpoint coupling via `hydro` pattern. Overspeed
  trip as a physical governor part (§1.5 pattern).
- **Alternator/dynamo:** new `Circuit` machine kind alongside `DcMachine` (same
  `set_shaft`/`response` coupling, `drive.rs` unchanged): DC dynamo = DcMachine with
  commutator ripple/limits as data; AC alternator = EMF behind synchronous impedance
  (Xd, X′d, armature R from winding data) owned by the AC `Grid` as a *dynamic* source:
  state (δ, ω, field/exciter) stepped by swing equation at 60 Hz, P_elec from the phasor
  solve each tick (quasi-static network, dynamic machines — the standard transient-
  stability split, and the only split a 60 Hz tick can afford). Exciter/governor droop as
  data on the machine + physical linkage parts. Paralleling, synchronisation and
  load-sharing (§1.8) then emerge; islanding (breaker opens → frequency runs to governor
  droop curve) is a topology event the network kit already expresses.
- **Mixed AC/DC:** average-value converter devices between `Circuit` and `Grid` networks
  (rectifier: DC voltage/current from AC power balance with efficiency map + ripple
  cosmetic; inverter; DC-DC: ideal transformer analogue with losses). ADR-0011/0016 named
  this deferral explicitly; G4 is where batteries meet grids, so it lands here (§5 G4.3).
  Unbalanced three-phase: sequence-component or full 3φ nodal is a solver-size decision —
  recommend *balanced + single-phase-laterals-as-separate-Circuits* for G4, revisit at G7
  (§6 Q3), because 3× unknowns on the 20,000-node scene breaks §4.4 budgets.

**Right-now flags:** (i) `Grid::factorise` nulls the solver on any `bus()`/`add()` — under
*grid edit* play (roadmap scene) every edit refactorizes synchronously; P4 (§4.4) must
cover grids before gameplay wiring, or the scene teaches players to fear switches.
(ii) `Circuit::set_shaft` exists for DC machines; alternator work must extend, not fork,
the `Shaft` response pattern. (iii) `MechWorld` parts have no entity-state save for
*process* state (valve positions, governor sleeve) — design the G4 part-state snapshot
shape now, beside `persist.rs`.

### 4.4 Performance budgets (worst tick ≤ 5 ms is a gate, not an aspiration)

Plan gates (plan.md Phase B §4): play-scene worst tick ≤ 5 ms on the development machine
(aim 2–3 ms), p99 ≤ 2 ms; reference tick ≤ 10 ms projected to min-spec. Measured domain
costs to build on (ADRs 0010–0016, projected min-spec): thermal 21k-node hall 0.63 ms/step
at 20 Hz; DC circuit 10k nodes 0.47 ms/tick (budget 1 ms); AC grid 2,400 buses 0.12 ms/tick;
mech 1,000 drivetrains ~0.1 ms/tick; liquid pipes 4,900 at chosen 10 Hz ≈ 0.48 ms/tick;
chem equilibria 500 furnaces ≈ 0.05 ms/tick. Sum of domains in the reference load:
1.75–1.88 ms projected — *the networks are not the problem; structures are* (ADR-0016).
G4's additions must fit inside the same envelope:

| New work | Rate | Budget (projected min-spec) | Method |
|---|---|---|---|
| Steam properties (§4.1) | per call | ≤ 20 ns/call amortised (table interp.) | Fixed grids, no iteration in inner loop; flash via saturation interp. |
| Boiler drum + furnace chem | 10–20 Hz (chem/thermal rates) | ≤ 0.3 ms/tick for a 3-boiler plant | `Reactor` warm starts; equilibrium only on grate/furnace composition changes |
| Steam network (≤ ~500 nodes plant) | 60 Hz small / 20 Hz large (schedule precedent) | ≤ 0.5 ms/tick | Structure-derived rate choice, deterministic (ADR-0014 pattern); HEM friction slopes analytic |
| Engine cycle-mean torque | 60 Hz | O(1) property calls + kinematics per engine | §4.3; no per-degree integration |
| Turbine link | 60 Hz (curve) | negligible (curve eval) | `hydro` pattern |
| Alternator swing + excitation | 60 Hz | negligible per machine | 2–4 ODEs/machine, BE semi-implicit |
| Grid edits / refactors (P4) | on edit | **0 ms on the editing tick** | Ordering/analysis/factorisation beside the tick, swapped in at a fixed tick (P4 definition, future-roadmap) |
| Large meshed electrical/thermal islands | 10–20 Hz | within shares | PCG/supernodal (P5) when meshing appears; rate schedule precedent |

Two known spikes must be lifted by P4 in G4, not rediscovered in play:
(1) first-step analysis of a 20,000-node network costs 20.7 ms today (future-improvements,
Solvers) — a player *building* a grid pays it per edit; (2) topology edits invalidate
factorizations synchronously in `Grid`/`Circuit`/thermal. P4's beside-tick swap-in (already
proven for pipe steps in `pipes/schedule.rs`) is the required mechanism, extended to
solver *construction*. Determinism rule from ADR-0016 stands: what a step is begun/ended
from are fixed ticks; thread timing never changes results; rate choice comes from network
structure with measured constants, never wall-clock (the pipes precedent — extend it to
steam/electric/thermal schedulers in one shared helper).

**Right-now flag (G3):** every G3 network-wiring convenience that calls `step()` inline or
refactorizes on edit becomes G4 debt. The `MechWorld` solver already had to learn
deterministic island assembly (`mech_world/topology.rs`); G4's electric/thermal worlds
should be built to the same shape from day one (§4.7).

### 4.5 Save, protocol, multiplayer

- **Save:** new optional sections (one per world: circuits/grids, thermal plant state is
  already member-anchored, steam inventories/drums, machine process state), version bumped
  once in the branch that lands them, fixtures for the previous version + new version
  (ADR-0057 discipline: fixtures v5–v16 exist, v12–v15 gaps must not repeat). Ledgers are
  *derived* (recomputed from stored state + initial stores, the `joined` pattern) — never
  saved as floating accumulators that drift. Abstract-mode stocks (§4.6) save with the
  machine (`Abstract::fast` byte pattern).
- **Replication (≤256 kbit/s/client typical, plan.md §2):** topology as events (part
  placed/removed, wire connected/cut — server-authoritative, ordered); telemetry as slow
  quantised snapshots (bus voltage magnitude/angle delta, branch power, drum p/level,
  fuel/water stocks, machine speed) at 2–10 Hz by distance/interest. Per-tick full-state
  replication of a 20,000-node grid is ~MB/s — categorically out. Clients render lamps,
  gauges (physical instruments show replicated values — the *instrument* is in-world,
  LAWS 8 compliant), steam/smoke effects and sounds from telemetry + local cosmetic
  interpolation; they never predict plant state (ARCHITECTURE §2: prediction is avatar +
  held load only). A player *operating* a valve/throttle acts through the body (LAWS 6):
  the action is a hand force on a part, replicated as body interaction, not a settings RPC.
- **Multiplayer failure symmetry:** boiler burst, breaker trip, potline freeze are server
  physics events replicated as world changes (fragments, opened breaker parts, frozen
  bath solids) — clients must reconstruct identical ledgers from the event stream; test by
  replay (LAWS 10 determinism test shape: same inputs → same hash, save→load→same hash).

### 4.6 Simulation LOD: the away plant

Per `Abstract<M>` (ADR-0020) and the roadmap's *away* scene pattern: a plant (boilers +
engines + generators + grid + loads as one `Machine`, or a few machines sharing stocks per
G3.8's "machines sharing stocks" lift) goes abstract when no player is near and steady.
Stocks: coal pile mass, feedwater inventory, drum water/steam energy, metal heat,
battery charge, pot bath inventory/temperature. Fast states (bytes): shaft speeds, valve/
governor positions, breaker states, controller memory. Probes measure rates from the full
sim (Heun correction, bounds exact: tank empty, boiler dry, battery cutoff, pot freeze all
end stretches as events). The hard G4-specific risk is *regime blindness*: an unattended
boiler at low water goes abstract-steady right up to the dryout event — the probe/
stretch machinery must treat dryout, relief lift and freeze bounds as stock bounds with
events, or away plants will explode silently and consistently (deterministically wrong).
Budget: probes are background work (P4 pattern); a returning player finds stocks within
the ADR-0020 claim (every stock within 1 % of full sim) — gate it in the *powerplant*
scene (§5).

### 4.7 What G3 must get right *now* (checklist for the lead)

Ordered by rewrite cost if missed. Each is cheap in G3, expensive in G4.

1. **Network-world shape.** Electric/thermal/steam "worlds" (island assembly, edit
   semantics, beside-tick construction) should follow the `mech_world` + `pipes/schedule`
   patterns from their first gameplay wiring — not grow as per-device inline solves that
   G4 must rip out (LAWS 12 one-path rule makes the rip-out mandatory anyway; do it once).
2. **Part-state snapshot/save shape.** `MechPart` + a general process-state blob per
   mounted part (positions of valves, governor sleeve, breaker state) saved atomically
   with topology. Retrofitting save sections mid-multiplayer-playtest is the expensive path.
3. **Materials data completeness for conductors/insulators.** Copper/aluminium resistivity
   curves exist; add insulation families (rubber, cloth braid, PVC-later, asbestos-cement
   board?) with softening/melt temperatures, emissivity and thermal curves as pack rows —
   validator-checked, no code constants. Wire parts then differ by data alone (LAWS 2).
4. **Bulk temperature carriage everywhere.** Hot coal/clinker/bath/condensate must keep
   temperature through inventory transfers (the `Bulk::of` constructor ARCHITECTURE §1.4
   already demands — cite it as a G3 blocker for G4 item flows).
5. **Pressure loading hook on structures.** FEA members already take thermal strain and
   loads; internal-pressure loading on shell-like assemblies (boiler barrel, pipe runs,
   tanks) needs one generic "pressure on inner surface" load path in `creeer_physics`
   before boilers exist, or every vessel becomes a special case (Principle 14 violation).
6. **Abstract-machine stock discipline.** G3.8's shared-stocks lift should adopt the
   rule "every slow inventory is a named stock from birth" — retrofitting stocks onto a
   tuned plant sim is notoriously the longest pole in LOD work.
7. **Art tokens for plant.** `docs/art-style.md` §8 gains G4 subjects (boiler/engine/
   dynamo/transformer/potline) *before* first models (its §11.6 rule): painted steel,
   hazard stripes at moving/hot parts, `hot` token from real temperature, signal lamps.
   Smooth bevelled forms, never futuristic — a 1910s power house, not a reactor hall.

### 4.8 Validation plan (analytic targets, tolerances stated)

Following plan.md §6 (physics validation suite), G4 additions each land with a closed-form
or published-data check:

- Steam tables: saturation points (§1.2), Rankine example (§1.4) vs IF97/CoolProp values.
- Boiler: hoop stress vs thin-wall formula; relief capacity vs critical-flow nozzle eq.;
  level swell on load step (qualitative bound from mixture densities).
- Engine: indicated work from p–V integration vs cycle properties (booked equality);
  governor droop line (speed vs load) vs linkage geometry.
- Turbine: Euler torque vs velocity-triangle closed form (the `hydro` test shape).
- Alternator/grid: two-machine paralleling load-share vs droop algebra; synchronisation
  transient vs swing-equation integration at fine step (offline oracle).
- Wire/protection: self-heating equilibrium (exists); fuse-before-wire coordination
  (I²t race with temperature-dependent R); voltage-drop example (§1.10) reproduced.
- Electrolysis: Faraday yield (exists for water); aluminium kWh/kg vs §1.13 industrial
  range at stated current efficiency; freeze-thaw energy closure.
- Conservation: every new coupling closes ledgers to rounding over 10⁴+ steps (the
  powerhouse test shape); determinism: parallel vs serial bits, save→load hash stability,
  beside-tick vs inline bits (ADR-0016 precedents).

---

## 5. Candidate sub-milestones (each a playable loop)

Slices assume G3 (mech primitives + first metals + casting) complete. Each ends playable
in single- and multiplayer per plan.md Phase B principle 2, with its play scene gated
(worst tick ≤ 5 ms). Performance packages travel with their first need (P4 in G4.2/G4.3,
P7 at first rented-server playtest).

- **G4.1 Fire and water (boiler without engine).** Grate + draught + hand firing;
  firetube boiler from built parts; drum level/pressure live; safety valve; water gauge;
  steam vented to air (the player *feels* latent heat as whistle/steam plume and coal
  consumption). Play scene: *raise steam* (cold boiler to relief pressure on weighed coal
  and water; dryout failure reachable). Lifts: steam properties (§4.1), boiling boundary
  (§4.2), pressure-vessel loading (§4.7.5). No electricity yet — deliberate: pressure
  discipline must be learned before it can hurt anyone through a wire.
- **G4.2 Shaft power from steam (engine + governor).** Piston mill engine kit (cylinder,
  valve gear, flywheel, flyball governor + throttle linkage as built parts) belted to G3
  line shafting; cutoff adjusted by hand linkage; non-condensing exhaust to air.
  Play scene: *mill run* (engine drives crusher/saw line for a weighed shift; overspeed
  and dead-centre starting are player-solved). Lifts: engine cycle-mean coupling (§4.3),
  governor parts, P4 for drivetrain edits under load.
- **G4.3 First electricity (dynamo + DC grid + light).** DC dynamo on the engine shaft;
  DC feeders with real wire parts (sizing, heating, fuses/breakers); incandescent lamps;
  lead-acid battery bank (chemistry-linked); hand switches. Play scenes: *light the base*
  (night load on weighed coal; a stalled motor trips correctly); *grid edit* (DC version:
  connect/cut under load, beside-tick rebuilds). Lifts: mixed-network save/protocol (§4.5),
  wire/insulator data (§4.7.3), P4 for circuits.
- **G4.4 Condensing plant and turbine (efficiency choices).** Surface condenser + vacuum,
  feed pump closing the water loop, superheater; optional small steam turbine alongside
  the piston engine. Play scene: *coal account* (same electrical output, condensing vs
  non-condensing: fuel and water ledgers compared — the §1.4 lesson as a playable A/B).
- **G4.5 AC (alternator, transformers, induction motors).** Synchronous alternator with
  exciter + governor droop; paralleling procedure (synchroscope/lamps as instruments);
  transformers; induction motors driving G3 machines electrically; average rectifiers
  bridging battery/DC loads. Play scene: *powerplant* (roadmap: three boilers, two
  engines, 20,000-node grid lighting a base; away/return within 1 % per §4.6). Lifts:
  swing dynamics (§4.3), P4 grids in full, P7 first rented Linux server playtest.
- **G4.6 Electrochemistry at scale (potline).** Bayer-lite (gibbsite caustic loop) →
  Hall–Héroult cells in series on a rectifier supply; copper electrorefining alongside;
  EAF remelt if schedule allows. Play scene: *potline* (roadmap: cells run a weighed
  day; anode effect worked by hand; a freeze event survived). Lifts: activity models
  (§4.2), series-line electrical discipline, cryolite inventory/thermal state.

Deferred explicitly (recorded, not silently dropped): reheat/regenerative cycles beyond
economiser feed heating, supercritical steam, BLDC/transistor drives (G10), unbalanced
three-phase (§6 Q3), water-hammer transients unless G4.1 play demands them (§6 Q4).

---

## 6. Open questions for the user

Each with a recommendation. Numbers match §7's report summary.

- **Q1 — Pressure/temperature ceiling for G4 plant?** Recommend: subcritical only
  (≤ ~40 bar, ≤ 450 °C superheat in data; tables generated to 25 MPa/600 °C for headroom
  but no supercritical gameplay). Higher pressures buy little below ~1 MW and cost shell
  mass quadratically through player-built plate.
- **Q2 — Single source of truth for water saturation?** Recommend: the §4.1 generated
  tables; `creeer_chem::vle` water results become a validation oracle for them (radio-button
  alternative: formulise IAPWS-95 directly in Rust — more code, slower calls, no benefit
  in the boiler range; rejected unless table accuracy gates fail).
- **Q3 — Unbalanced three-phase in G4?** Recommend: no (balanced phasor + single-phase
  laterals as DC-style Circuits). Full unbalanced triples grid unknowns and breaks the
  20,000-node budget; revisit at G7 with automation loads.
- **Q4 — Water hammer in G4?** Liquid pipes are quasi-steady today. Recommend: model
  *consequences* (penstock/steam-line pressure surges from Joukowsky Δp = ρaΔv with a from
  pipe elasticity data) as a lumped surge check on fast valve closure, excluding full
  transient wave simulation. Full method-of-characteristics is a G5+ Fluids lift.
- **Q5 — Motor zoo scope?** Recommend: DC brushed + induction (squirrel-cage) in G4;
  synchronous motors as alternators-run-backwards only where needed (potential later);
  BLDC/electronic drives wait for G10 transistors (roadmap already sequences this).
- **Q6 — Boiler failure violence?** Recommend: full structural burst (fragments + flash
  impulse through ADR-0005 blast handling, P3 recheck), no hit-point abstraction — but
  ship G4.1 with conservative shell data margins so first contact teaches discipline
  rather than griefing. (This is a *data* choice, not a code mercy rule; LAWS 9.)
- **Q7 — First activity model target?** Recommend: aqueous sulphate (copper refining)
  before cryolite melt (§4.2): measurable at ambient, validates the electrolyte machinery
  before molten-salt heroics. Bayer rides the same aqueous model.
- **Q8 — Potline current scale honesty?** Real cells run 150–600 kA. At game scale a
  4 kg/h cell line still wants kA currents. Recommend: keep amperes real (busbar sizing is
  the gameplay, §1.13), accept chunky conductors; do not scale currents down for comfort.

### Findings summary (for the lead)

- **F1.** G4 is integration, not invention: thermal/electric/mech/fluids/chem solvers and
  the powerhouse coupling pattern all exist and are validated; the missing centre is the
  steam property formulation (§4.1) plus two-phase boundary/flow physics (§4.2).
- **F2.** The swing-equation alternator (§4.3) is the only genuinely new dynamics; grid
  phasors, midpoint couplings and beside-tick construction keep it inside budget.
- **F3.** P4 (beside-tick network construction) is on G4's critical path for *playability*
  (grid-edit scene), not just performance: synchronous refactors teach fear of switches.
- **F4.** Save/protocol for networks must land with G4.3's first wires (topology events +
  slow telemetry), following the `MECH` precedent; retrofitting breaks multiplayer trust.
- **F5.** Failure modes (burst, dryout, freeze, trip coordination) all emerge from existing
  structure/thermal/ledger machinery if §4.7's hooks land in G3 — no special-case failure
  code (Principle 14).

---

## Appendix A. Quick-reference numbers

Saturation (absolute bar): 0.1 bar → 45.8 °C; 1 bar → 99.6 °C; 10 bar → 179.9 °C;
50 bar → 263.9 °C; 100 bar → 311.0 °C; critical 374 °C / 221 bar.
Superheated: 10 bar/300 °C h ≈ 3051 kJ/kg, s ≈ 7.12 kJ/kg·K.
Copper ρ(20 °C) ≈ 1.7e-8 Ω·m, α ≈ 0.0039/K. Aluminium ≈ 2.8e-8 Ω·m (pure; alloys higher,
see data rows). S235: yield 235 MPa (20 °C) → 110 MPa (600 °C) per EN 1993-1-2 Table 3.1
(already in `data/materials/engineering.ron`).
Faraday (theoretical charge): Al 2,980 Ah/kg (z=3); Cu 844 Ah/kg (z=2); H2 26.6 Ah/g
(z=2 per H2 molecule — use `creeer_chem::electrolysis` constants, do not hand-copy).
Sync speeds: 50 Hz → 3,000 rpm (2p) / 1,500 rpm (4p); 60 Hz → 3,600 / 1,800 rpm.
Incandescent ≈ 15 lm/W; LED (modern) ≈ 100 lm/W order.

## Appendix B. Sources

- plan.md (principles, budgets, roadmap); LAWS.md; docs/milestones/future-roadmap.md §G4;
  docs/milestones/g3-plan.md; ARCHITECTURE.md; docs/art-style.md; docs/future-improvements.md;
  ADR-0009/0010/0011/0012/0013/0014/0016/0018/0020/0045/0046 (docs/adr/README.md index).
- Wagner, W. & Pruß, A. (2002) The IAPWS Formulation 1995 for the Thermodynamic Properties
  of Ordinary Water Substance. J. Phys. Chem. Ref. Data 31(2). — saturation/density source
  already used in `creeer_chem::real`.
- IAPWS IF97 industrial formulation for water/steam (sectorised, for power-plant speed);
  IAPWS homepage and release documents: https://iapws.org/
- Bell, I. H., Wronski, J. & Quoilin, S. (2014) Pure and Pseudo-pure Fluid Thermophysical
  Property Evaluation / CoolProp. Ind. Eng. Chem. Res. 53. https://coolprop.org/
  (IF97 implementation + tabular backends; licence-compatible data-generation reference.)
- Cengel & Boles, Thermodynamics: An Engineering Approach (Rankine cycle analysis,
  steam tables, turbine/engine worked examples) — §1.4 numbers cross-checked here.
- Incropera et al., Fundamentals of Heat and Mass Transfer (boiling/condensation
  correlations, CHF, film coefficients) — §1.3 regimes; already Creëer's convection source.
- Todini, E. & Pilati, L. (1988) Global gradient method (EPANET basis, ADR-0014);
  US EPA EPANET: https://www.epa.gov/water-research/epanet
- Nagel, L. (1975) SPICE (MNA + device limiting lineage, ADR-0011); ngspice:
  https://ngspice.sourceforge.io/
- Kundur, P., Power System Stability and Control (swing equation, droop, paralleling);
  IEEE per-phase induction equivalent (already `creeer_electric::induction`).
- ASME Boiler & Pressure Vessel Code §I/§IV; EN 12952/12953 (pressure parts);
  EN 1993-1-2 (steel at temperature, already in data); EN 1991-1-2 (fire curves, ADR-0010).
- International Aluminium Institute, aluminium production (Bayer + Hall–Héroult):
  https://international-aluminium.org/ — cell voltage, kWh/kg, consumables ranges (§1.13).
  Totten & MacKenzie (eds.), Handbook of Aluminum, Vol. 1 (cell operation data).
- Factorio Wiki, Steam engine / Electric system / Power production (900 kW, 165 °C cap,
  30/s consumption, pump:boiler:engine ratios): https://wiki.factorio.com/Steam_engine
- Steam-engine efficiency history (Rankine-cycle and combined efficiencies, governor
  practice): summarised at https://en.wikipedia.org/wiki/Steam_engine (efficiency section
  and references therein) — used for historical ranges only, not design numbers.
- Manwell & McGowan (1993) kinetic battery model (ADR-0011; `creeer_electric::devices`).
- Villalva et al. (2009) PV single-diode model (already `SolarModule`).
- Poling, Prausnitz & O'Connell, Properties of Gases and Liquids, 5th ed. (virial/Rackett,
  already `creeer_chem::real`); Lemmon & Jacobsen / REFPROP transport comparisons (ADR-0013).
- Wood Handbook (USDA FPL) — charcoal/wood fuel data context for §1.1 (G3 chain).

## Appendix C. Verified code inventory (paths checked in-tree)

- Thermal: `crates/creeer_thermal/src/{lib,network,enthalpy,convection,environment,fluid,contact,island,kernel,step}.rs`;
  coupling `crates/creeer_sim/src/{heat,heat_tests,joule_tests}.rs`;
  structure heat `crates/creeer_physics/src/structure/heat.rs`.
- Electric: `crates/creeer_electric/src/{lib,circuit,component,devices,cell,induction,grid,grid_step,mna,nonlinear,solve,step,finish}.rs`;
  couplings `crates/creeer_sim/src/{drive,hydro,electrochem,controls}.rs` (+ tests).
- Mech: `crates/creeer_mech/src/{lib,drivetrain,elements,grip,solve,step,book}.rs`;
  world `crates/creeer_sim/src/mech_world/{mod,types,solver,topology,work,persist}.rs`,
  save `crates/creeer_sim/src/save/mech.rs`, server `crates/creeer_server/src/world/mech.rs`.
- Fluids: `crates/creeer_fluids/src/pipes/{mod,links,liquid,solve,friction,gas,turbine,carry,dry,schedule}.rs`,
  `pipes/content/{mod,step}.rs`; atmosphere `atmosphere.rs`.
- Chem: `crates/creeer_chem/src/{lib,system,species via creeer_materials,equilibrium,kinetics,reactor,shrinking,vle,real,transport,electrolysis,electrolysis_tests}.rs`;
  species data `data/chemistry/species.ron`; materials `crates/creeer_materials/src/{engineering,law,species,table}.rs`,
  data `data/materials/engineering.ron` (S235, hardened steel, aluminium 6061-T6, copper C11000 rows).
- Networks/rates/LOD: `crates/creeer_network/src/{lib,ledger,exchange,islands,sleep}.rs`;
  `crates/creeer_rates/src/{lib,network,segment,exact,throttle,held}.rs`;
  `crates/creeer_sim/src/{abstraction,abstraction_tests,content,save}.rs`,
  powerhouse `crates/creeer_sim/src/powerhouse/{mod,build,machine,readings,tests}.rs`.
- Geology/fuel data: `data/geology/{rocks,minerals,loose}.ron` (coal, laterite bauxite,
  porphyry copper rows); items `crates/creeer_sim/src/items.rs`.

# G5 research: chemistry and fluids

- **Status:** research document for a future milestone. No dates, no plan commitment.
  Authority: `LAWS.md` (one kind of matter, materials as complete data, nothing from
  nothing, every change through one interaction chain, behaviour emerges from physics,
  no hidden knowledge), `plan.md` (Phase B principles 1–14, §1 architecture, §5 budgets),
  `docs/milestones/future-roadmap.md` G5/G4/P5, `docs/milestones/g3-plan.md` (what comes
  just before), `ARCHITECTURE.md` (wave-3 matter model), `docs/art-style.md`,
  `docs/future-improvements.md`, ADR-0009/0010/0013/0014/0016/0020/0046.
- **The loop:** crude oil → distillation → fuels and plastics; air separation → oxygen;
  ammonia (Haber–Bosch) → fertiliser (`plan.md` Phase B table, G5 row).
- **Claims about this codebase were verified by reading the crates named below**
  (file and function names included). Claims about the world cite sources in §9.

## 0. One-paragraph verdict

Creëer already owns, from Phase A (F6–F7), most of the *solvers* G5 needs, each
validated against analytic or published references: a Gibbs-minimisation equilibrium
(`creeer_chem::equilibrate`, the NASA CEA method), Arrhenius kinetics reversible through
the equilibrium constant, a lumped batch/CSTR reactor stepped implicitly with full
mass and energy ledgers, Raoult-law vapour–liquid equilibrium with flashes, a liquid
pipe network by the global gradient method (Darcy–Weisbach/Colebrook, pumps, valves,
turbines, tanks), an isothermal compressible gas network, plug-flow content carrying
in both, a lumped thermal network, and an abstract mode that runs away factories by
rates measured from the machines themselves (`creeer_rates`, ADR-0020). What G5 is
*not* is “switch those on”: none of it is reachable by a player. There are no pipe,
tank, vessel, pump, compressor, column or reactor *parts* a player can build, hold,
join or burst; pipe networks exist only inside the F6.8 powerhouse sandbox
(`creeer_sim::powerhouse`) and the client’s water bench; they are not in the server
world loop, not saved, and not replicated. The phase-equilibrium, density and
viscosity data G5’s streams need (distillation-grade vapour pressures, cryogenic
liquids, activity coefficients, heavy-oil pseudocomponents) are missing or
explicitly deferred, and the two network solvers assume a *single fixed fluid*
(constant ρ, μ for liquids; constant molar mass, μ, T for gases) while a refinery
stream changes density by 30 %, viscosity by 10× and phase along one pipe. G5’s
real work is therefore, in order: (1) player-built vessels and pipes as ordinary
solids with ports, walls and bonds, so that pressure, levels and composition are
things the player *sees* on gauges and sight glasses (LAWS 8); (2) one stream state
— composition, temperature, pressure and phase — carried by one tracer through
liquid, gas and two-phase links, with densities and viscosities *computed* from it;
(3) separation and reaction units that *emerge* from stacked equilibrium stages,
heated tubes and catalyst beds rather than appearing as factory blocks (LAWS 1, 7;
Principle 14); and (4) the P5 performance package — a 2,500-junction meshed network
at 60 Hz inside a 5 ms worst server tick — which today is met only by stepping large
networks at 20 or 10 Hz beside the tick. Performance and realism together, never
traded (LAWS 11): every shortcut below is labelled as a *limit to record*, never as a
quiet simplification.

## 1. The real thing

### 1.1 Crude oil and what distillation actually separates

Crude oil is not a substance; it is a mixture of thousands of hydrocarbons (and
S/N/O compounds, salts and water) whose carbon number runs from methane (C1) to
asphaltenes (C40+). Nothing in a refinery “makes petrol” by recipe: the crude
distillation unit (CDU) heats the oil and lets *vapour-pressure differences* do the
separating, stage by stage, which is why the same unit, built once, separates any
crude — light Libyan crude and heavy Canadian bitumen differ only in the *yields*
the stages report. The numbers that define the unit (typical modern values;
Perry’s Handbook; Gary, Handwerk & Kaiser, *Petroleum Refining*; summarised at
<https://en.wikipedia.org/wiki/Petroleum_refining>):

| Cut | Approx. boiling range at 1 atm | Carbon range | Typical use in-game consequence |
|---|---|---|---|
| Dissolved gas / LPG | < 40 °C | C1–C4 | Store under pressure; petrol vapour-pressure control |
| Naphtha (light + heavy) | 30–210 °C | C5–C10 | Petrol feedstock after reforming; solvent |
| Kerosene | 150–275 °C | C10–C16 | Jet fuel, lamps, heating |
| Diesel / gas oil | 200–370 °C | C14–C22 | Compression-ignition fuel (G6 engines) |
| Vacuum gas oil (under vacuum) | 350–565 °C equiv. | C20–C35 | Cracker feedstock |
| Residue / bitumen | > 565 °C equiv., never boils | C35+ | Road material, roofing, fuel oil |

- The atmospheric column’s flash zone is about **360–375 °C** — hot enough that
  heavier molecules would crack if held there, which is why the residue goes to a
  **vacuum column at 5–10 kPa absolute** where the same molecules boil near
  350 °C without decomposing. “Heat it more” is therefore not a free design move;
  a player who overheats a reboiler *cracks* the charge thermally (unwanted
  olefins, coke on the tubes) because the kinetics in `creeer_chem` say so.
- Overhead pressure is only about **0.15–0.25 MPa absolute**; pressure drop is
  roughly **0.5–1 kPa per tray**, tray spacing **0.5–0.75 m**, Murphree tray
  efficiency **0.6–0.8** (structured packing: height equivalent to a theoretical
  plate, HETP, **0.3–0.6 m**). A crude column has 30–50 trays plus side strippers
  steam-stripped so the kerosene and diesel draws are not contaminated by naphtha.
- **Reflux** is the defining internal flow: condensed overhead liquid returned to
  the top tray. Reflux ratio (returned ÷ taken off) is typically **1–5** in crude
  service and 3–10 in a sharp laboratory fractionation. Without reflux a column is
  a single flash (§1.4) and makes wide, useless cuts. Fenske’s equation gives the
  minimum stages at total reflux, `N_min = ln[(x_LK/x_HK)_D (x_HK/x_LK)_B] / ln α`,
  Underwood’s equations the minimum reflux, and the Gilliland correlation the
  stage count between them (§6.3 on why the game must not shortcut to these).
- Before any of this, the crude is **desalted** (heated to 120–150 °C, mixed with
  wash water, electrostatically coalesced; salt from < 500 ppm to < 5 ppm) because
  salts + water + 350 °C = hydrochloric-acid corrosion. A player who skips
  desalting in-game should find the overhead system corroding — a materials-data
  consequence, not a scripted penalty.
- Typical straight-run yields from a medium crude (wt %): gas 3, naphtha 20,
  kerosene 12, diesel 25, gas oil 15, residue 25. *Cracking* then moves mass from
  residue/gas-oil into petrol-range molecules: fluid catalytic cracking (FCC) riser
  **500–540 °C**, catalyst regenerated by burning coke at ~700 °C, gasoline yield
  ≈ 45–55 wt % of fresh feed; hydrocracking **350–450 °C at 10–20 MPa hydrogen**
  over bifunctional catalyst; catalytic reforming **450–550 °C, 0.5–3.5 MPa** over
  platinum, converting naphtha (RON ≈ 50) to reformate (RON 95–105) plus hydrogen —
  historically an important *hydrogen source* for hydrotreating (§1.3).
- Fuel properties players will *feel* through engines and lamps, not through a
  tooltip: petrol LHV ≈ 44 MJ/kg, RON 91–98, Reid vapour pressure 45–90 kPa,
  flash point ≈ −40 °C; kerosene LHV ≈ 43 MJ/kg, flash point > 38 °C; diesel LHV
  ≈ 42.8 MJ/kg, cetane number 40–55, flash point > 55 °C. A “petrol” cut that is
  broad (poor fractionation) has both high vapour pressure (vapour-lock, tank
  breathing losses, fire hazard) and heavy ends (soot, fouling) — the quality
  signal is physical, in the fluid’s own bubble curve, so no quality meter is
  needed or allowed (LAWS 8).
- Scale reality check. A world-scale refinery is 100,000–1,000,000 barrels/day
  (1 barrel = 159 L ≈ 136 kg of crude). A player-built Creëer plant will be
  *hand-scale*: 10–100 L/h is already a serious small still. G5 must therefore be
  designed so the *physics* is scale-free (the same flash, tray and kinetic laws
  at 1 L/h and 1 m³/s) while furnaces, pumps and columns are sized by the parts
  the player actually built — a 200 mm column with 12 trays is a legitimate
  fractionator for a few litres an hour. This is the same argument G3 makes for
  furnaces: compose from primitives, never scale a magic block.

### 1.2 Air separation: nitrogen, oxygen, argon — and why it is hard

Dry air is (vol %) N₂ 78.08, O₂ 20.95, Ar 0.93, CO₂ ≈ 0.04. Normal boiling points
at 1 atm: N₂ **77.4 K**, Ar **87.3 K**, O₂ **90.2 K** — argon sits *between*
nitrogen and oxygen, so a simple column gives an Ar/O₂ mixture, and separating
argon needs a side draw and a small argon column (a real design feature, reachable
in-game only if argon is modelled as its own species, which `data/chemistry/
species.ron` already carries as gas `Ar`, Tc 150.69 K in `real.rs`).

The industrial answer since Linde (1895/1902) is the **double-effect cryogenic
column** (<https://en.wikipedia.org/wiki/Air_separation>): air is compressed to
≈ 0.55 MPa, CO₂ and water are scrubbed out *before* cooling (they freeze at
195 K and would plug the exchanger — a failure mode a player can reproduce),
cooled in the main exchanger against the cold products, and fed to a
high-pressure column (≈ 0.5–0.6 MPa, bottom ≈ 165 K) whose condensed overhead
nitrogen refluxes a low-pressure column (≈ 0.13 MPa, top ≈ 78 K) through a shared
condenser/reboiler. Liquid oxygen (density **1141 kg/m³**, latent heat
**213 kJ/kg**, bp 90.2 K) is drawn from the LP column bottom; liquid nitrogen
(−196 °C, 808 kg/m³) from the top. Key numbers:

- **Specific energy:** modern large ASUs use **0.20–0.35 kWh per kg O₂**
  (0.7–1.3 MJ/kg); small plants 0.5–1.0 kWh/kg. The thermodynamic minimum
  (exergy of separating ideal-gas mixture at 300 K) is ≈ 0.03 kWh/kg O₂
  (RT·Σxᵢ ln xᵢ), so a real plant is 7–10× the minimum — the gap is
  irreversibility in compression, throttling and heat exchange, all of which an
  honest simulation gets for free if the expander, throttle and exchanger are
  real parts (§2.2, §6).
- **The throttle is nearly useless for cooling air:** the Joule–Thomson
  coefficient of air at 300 K is ≈ +0.2 K/bar (cooling on expansion, weakly);
  most liquefaction work comes from **turboexpanders** (work-extracting adiabatic
  expansion, ΔT tens of kelvin per stage) plus regenerative heat exchange. A
  player who only throttles will make cold gas, not liquid — the simulation
  must know enthalpy as H(T,P,x), not assume it.
- **Contaminants explode:** hydrocarbons accumulate in liquid oxygen (they boil
  higher than O₂ and concentrate in the reboiler) and form shock-sensitive
  mixtures; acetylene in LOX is the classic ASU explosion cause. In-game this
  must be chemistry (species balances + a detonation criterion in the
  equilibrium/kinetics path), not a scripted “plant explodes after N hours”.
- **Boil-off is continuous:** heat leak through insulation (evacuated perlite,
  ageing, damage) boils roughly 0.1–1 %/day of a small tank’s contents. Cryogenic
  tanks need relief systems sized for fire case (§1.7); G8’s rocket tanks inherit
  this verbatim (`docs/milestones/future-roadmap.md` G8.1).
- Non-cryogenic alternatives exist and matter for *early* gameplay: pressure-swing
  adsorption (PSA, zeolite 13X separates O₂/N₂, product ≈ 90–95 % O₂ gas, energy
  ≈ 0.3–0.5 kWh/kg O₂) and polymeric membranes (permeance ratios O₂:N₂ ≈ 4–6,
  product enrichment to ≈ 30–45 % O₂, or N₂-enriched air ≈ 99 %). These are
  legitimately *lumped* separations (§1.5) and are the natural “first oxygen”
  before a cryogenic column is buildable — but they cannot make liquid oxygen,
  which G8 needs. The roadmap agrees: G5 lifts “cryogenic liquids, which G8
  needs”, and the jetpack’s nitrogen comes from here or from G4 compressors
  (`future-roadmap.md` G5.4).

### 1.3 Ammonia: Haber–Bosch, hydrogen supply, and the fertiliser chain

The synthesis reaction (code-validated at `crates/creeer_chem/src/reaction_tests.rs:166`,
ADR-0013 table: 0.30 % NH₃ at 700 K/1 bar, 36.7 % at 300 bar from a 3:1 feed):

```
N₂ + 3 H₂ ⇌ 2 NH₃        ΔH°₂₉₈ = −92.2 kJ per mol N₂ (−46.1 kJ/mol NH₃)
```

Equilibrium favours cold and high pressure; kinetics (breaking N≡N) favour hot.
Industry compromises at **400–550 °C and 15–30 MPa (150–300 bar)** over promoted
iron catalyst (magnetite reduced in situ to α-Fe; efficiency peaking 400–500 °C,
<https://en.wikipedia.org/wiki/Haber_process>). Per-pass conversion is only
**15–20 %**; the loop therefore *recycles*: converter effluent is cooled, ammonia
condenses out (NH₃ bp −33 °C at 1 atm; vapour pressure ≈ **1.0 MPa at 25 °C**, so
at loop pressure most ammonia liquefies in a water/air-cooled condenser), and
unconverted N₂/H₂ returns via a recycle compressor, with a small **purge** to stop
argon and methane (from the hydrogen plant) accumulating to choke the loop. Overall
conversion exceeds 97 %; modern plants use **28–35 GJ per tonne NH₃** (natural-gas
feedstock incl. fuel), against a stoichiometric minimum near 21 GJ/t. Ammonia
itself carries LHV 18.6 MJ/kg and is, awkwardly, both fertiliser feedstock and a
toxic, corrosive, flammable-when-confined gas (flammable range 15–28 % in air,
autoignition ≈ 630 °C, extremely soluble in water — leaks scrub themselves into
corrosive ponds, which the liquid simulation should show).

Hydrogen is the expensive half. Steam methane reforming
(<https://en.wikipedia.org/wiki/Steam_reforming>):

```
CH₄ + H₂O ⇌ CO + 3 H₂     ΔH = +206 kJ/mol, Ni catalyst, 800–900 °C, 2–3 MPa, S/C 2.5–3
CO + H₂O ⇌ CO₂ + H₂       ΔH = −41 kJ/mol  (water–gas shift, two stages)
```

followed by CO₂ removal (amine absorption or PSA, H₂ recovery 85–90 %) and
methanation of residual CO/CO₂ to < 10 ppm because they poison the synthesis
catalyst (as do sulfur compounds, water and oxygen — irreversibly for sulfur).
The Creëer-specific point: **G4 gives a second hydrogen route** already present in
the code — water electrolysis (`creeer_chem::electrolysis`, Faraday’s law, 1.229 V
reversible / 1.481 V thermoneutral at 25 °C, ADR-0013) fed by a G4 grid. At
≈ 50 kWh/kg H₂ (real electrolyser system) that is ≈ 9 GJ/t NH₃ for the hydrogen
alone before compression, competitive with small SMR and *buildable at player
scale* when SMR is not. G5 should not hard-wire either route; both feed the same
synthesis loop through the same gas network.

Downstream, the roadmap’s chain is ammonia → nitric acid → fertiliser, plus the
contact process for sulfuric acid (`future-roadmap.md` G5.4):

- **Ostwald process** (<https://en.wikipedia.org/wiki/Ostwald_process>):
  4 NH₃ + 5 O₂ → 4 NO + 6 H₂O over Pt–Rh gauze at **850–950 °C**, ΔH ≈ −227 kJ/mol
  NH₃, NO yield 93–98 % (side reaction to N₂ is the loss); then 2 NO + O₂ ⇌ 2 NO₂
  (exothermic, favoured cold and at pressure), absorbed: 3 NO₂ + H₂O → 2 HNO₃ + NO
  (NO recycled). Overall NH₃ → HNO₃.
- **Contact process** (<https://en.wikipedia.org/wiki/Contact_process>):
  S + O₂ → SO₂; 2 SO₂ + O₂ ⇌ SO₃ over V₂O₅ at 400–600 °C (two catalyst beds with
  intercooling, equilibrium conversion ≈ 99.5 %+, double absorption to reach it);
  SO₃ + H₂O → H₂SO₄ (in practice absorbed into 98 % acid/oleum — adding SO₃ to
  water directly makes a persistent mist, a nice physical detail that punishes
  the naive flowsheet).
- **Fertilisers and crops** are G9’s loop (food needs G5 fertiliser,
  `future-roadmap.md` G9.1), but G5 must produce *materials with data*: ammonium
  nitrate (hygroscopic, oxidising — its decomposition is an explosion hazard with
  real stoichiometry), urea (2 NH₃ + CO₂ ⇌ ammonium carbamate → urea + H₂O at
  180–210 °C, 14–25 MPa), phosphates from phosphate rock + sulfuric acid. Each is a
  `creeer_materials` row plus reactions, not a new code path (LAWS 2).

### 1.4 Phase equilibrium, the flash, and why Raoult’s law is not enough

Every separator in §1.1–1.3 reduces to the same question: at (T, P, liquid
composition x), what are the vapour pressure, the bubble/dew temperatures, and the
split if part of the feed vaporises? The engine that answers it is the
**flash calculation**: given feed mole fractions zᵢ, T and P, find vapour fraction
V and splits xᵢ, yᵢ with yᵢ = Kᵢ xᵢ, Σy = Σx = 1 — solved by Rachford–Rice,
Σ zᵢ(Kᵢ−1)/(1+V(Kᵢ−1)) = 0, exactly as `creeer_chem::vle::flash` does today
(`crates/creeer_chem/src/vle.rs:83`). Everything hinges on the K-values,
Kᵢ = yᵢ/xᵢ = γᵢ xᵢ φᵢ^L P°ᵢ^sat φ̂ᵢ^V / (φ̂ᵢ^V P) in general.

- **Ideal solutions (Raoult’s law, γ = 1) are wrong where it matters most for the
  player.** Benzene–toluene is nearly ideal (relative volatility α ≈ 2.4) and
  `vle_tests.rs` passes it to 10⁻⁹. Ethanol–water is not: activity coefficients
  γ ≈ 2–4 at dilution give a **minimum-boiling azeotrope at 95.6 wt % ethanol,
  78.2 °C**, so no distillation column, however many trays, makes absolute ethanol
  from dilute feed at 1 atm. A player must discover this from the *boiling
  curve the simulation reports through their thermometer*, exactly as in life
  (and exactly what `docs/future-improvements.md` Chemistry already scopes:
  “Activity models … and azeotropes: ideal solutions only … Raoult first”).
  The standard models are Wilson (good for miscible organics, no LLE), NRTL and
  UNIQUAC (handle liquid–liquid split), with temperature-dependent binary
  parameters (DIPPR/correlated data, §9). For aqueous electrolytes (amine CO₂
  scrubbing, ammonia absorption, fertiliser liquors) e-NRTL/e-UNIQUAC class
  models are needed — *large* by the future-improvements sizing, and the reason
  §7 recommends deferring electrolytes past the hydrocarbon core.
- **Vapour pressures must be distillation-grade.** Today’s VLE derives P^sat from
  NASA Gibbs energies with Tsonopoulos second-virial and Rackett liquid-volume
  corrections (`crates/creeer_chem/src/vle.rs`, `real.rs`, 12 substances). Measured
  against CRC boiling points it is 0.8 K (methanol) to **5.2 K (toluene)** high,
  and the code says so (`vle_tests.rs:59`); `docs/future-improvements.md` lists
  “Distillation-grade organic vapour pressures (NASA’s boil 0.8–5.2 K off)” as a
  G5 data item, and ADR-0013 repeats it. A 5 K error in either component changes
  α by ≈ 10–15 % near the top of a column — visible as wrong cut temperatures on
  the player’s thermometer. DIPPR Antoine/Wagner correlations (fit to ±0.1 % in
  P^sat over the distillation range) are the fix; they are *data*, per LAWS 2.
- **Near-critical and high-pressure behaviour** (Haber loop, supercritical CO₂,
  LPG storage) needs a real-fluid equation of state: fugacity coefficients from
  the second virial term (`real.rs`) fail as P → Pc. Cubic equations (Peng–Robinson,
  Soave–Redlich–Kwong) with Wong–Sandler mixing are the process-industry standard
  for hydrocarbons and are algebraic, deterministic and cheap — the right
  candidate for G5’s stream properties (§6.2), validated against REFPROP-class
  data for the dozen substances that matter (N₂, O₂, Ar, H₂, CH₄, NH₃, H₂O, CO₂,
  and the fuel cuts).
- **Enthalpy is not optional.** A flash at given (T,P,feed) needs only K-values;
  a *column* needs condenser and reboiler duties; an *expander* needs H(T,P,x)
  and its derivatives; a *reactor* needs heats of reaction (already in
  `creeer_chem::System::enthalpy`). The species polynomials (NASA-9,
  `creeer_materials::species`, 200–6000 K) give ideal-gas H and Cp exactly; liquid
  enthalpies follow from the same data plus heats of vaporisation from the
  Clapeyron slope of the (corrected) P^sat curve. This is bookkeeping, not new
  physics — but it must be *one* enthalpy function shared by reactor, column,
  pipe tracer and thermal network, or the ledgers will disagree by construction.

### 1.5 Reactors in the real plant: batch, stirred tank, plug flow, packed bed

`creeer_chem::reactor::Reactor` today is a lumped batch or CSTR at constant V or
P, BDF2-stepped, with Arrhenius kinetics reversible through K_c(T)
(`crates/creeer_chem/src/kinetics.rs`: r = k_f·(Πc_r^ν − Πc_p^ν/K_c),
k_f = A·T^β·exp(−E_a/RT)). That covers a stirred autoclave correctly. A refinery
and a Haber loop additionally need:

- **Plug-flow and packed-bed reactors.** A tube (SMR furnace tubes, Ostwald
  gauze is the limit of zero length, FCC riser is a pneumatic conveyor-reactor)
  is a CSTR *chain* along its length: discretise into N axial cells, each a small
  reactor with convection in/out and wall heat flux. In the limit it is the
  PFR design equation dFᵢ/dz = νᵢ·r·A_c. Packed beds add the **Ergun equation**
  for pressure drop and the **effectiveness factor** η (Thiele modulus
  φ = L√(k/D_e): interior of a catalyst pellet starves or overheats before the
  surface does — measurable in-game as “crushing the catalyst finer helps until
  pressure drop chokes the bed”, a real knob the player turns).
- **Heat removal is the design.** Adiabatic temperature rise
  ΔT_ad = (−ΔH)·c₀/(ρ·c_p) for a reaction starting at concentration c₀ tells the
  player immediately whether a tube needs a jacket: ammonia synthesis
  (−46 kJ/mol NH₃, ≈ 15 % conversion per pass in near-adiabatic beds) rises
  ≈ 150–200 K per bed, hence *quench* between beds (cold feed injection, a real
  part) or many small beds. **Runaway** is the Semenov condition: heat generation
  (exponential in T) outruns removal UA·(T−T_c); the safe operating question is
  whether the MTSR (maximum temperature of the synthesis reaction = T + ΔT_ad·X_accumulated)
  exceeds the solvent boiling point, decomposition onset, or vessel rating.
  The Bhopal disaster (1984) is the canonical numbers-bearing example: water
  ingress into a methyl-isocyanate tank triggered an exothermic hydrolysis,
  temperature and pressure rose past the relief design, ≈ 40 t escaped. In-game
  the same criterion must be computed from the reactor’s own UA, ΔH and kinetics
  so that runaway is *discovered*, not scripted (§1.7).
- **Residence-time distribution is measurable physics.** A CSTR’s exponential
  RTD vs a PFR’s plug is why conversion of order-2 reactions differs; a tracer
  step-test (the existing `Tracer` parcels, §3) through a player-built vessel
  shows it on a gauge. No new code: residence is geometry + flow.
- **Catalysts are materials with a life.** Activity, deactivation by sintering
  (hot spots), poisoning (sulfur on Ni/Fe/Pt — practically irreversible), coking
  (FCC catalyst is *continuously* regenerated by burning coke off, which is why
  the riser + regenerator are one machine). Data per catalyst: active phase,
  support, pellet size (→ Ergun ΔP and Thiele φ), poison sensitivities, sintering
  temperature. A poisoned bed must be *replaced by handling parts*, closing the
  loop with G2/G3 building skills.

### 1.6 Pipes, pumps, compressors, valves: the hydraulics a player feels

The liquid solver in the code is the standard one, and worth stating because G5’s
parts must expose exactly these laws (§3 verifies them in code):

- **Friction:** Darcy–Weisbach, Δp = f·(L/D)·ρv²/2, with Colebrook’s implicit
  f(Re, ε/D) turbulent, Hagen–Poiseuille f = 64/Re laminar, minor losses
  K·ρv²/2 per fitting (a 90° elbow K ≈ 0.9, a gate valve ≈ 0.15 at full open, a
  check valve several). `friction.rs` solves Colebrook by Newton from the
  previous step’s root (one logarithm per pipe per iteration) with Dunlop’s
  cubic through the transition — EPANET’s exact scheme
  (`crates/creeer_fluids/src/pipes/friction.rs`).
- **Global gradient method (GGA):** Todini & Pilati’s Newton on heads+flows with
  flows eliminated, leaving one symmetric positive-definite system in the heads
  solved by sparse Cholesky (`pipes/liquid.rs`), as in EPANET. Tank levels are
  backward-Euler states. Every joule is booked (pump work in, friction to heat,
  ρgHQ across reservoirs/consumers). This is the right solver; §6 is about its
  cost on *meshed* refinery networks, not its correctness.
- **Pumps (centrifugal):** head H = s²H₀ − r·Q|Q| at relative speed s (affinity
  laws Q ∝ ND³, H ∝ N²D², P ∝ N³), efficiency parabolic about best-efficiency flow
  (`pipes/links.rs:109`). Real best efficiencies: 60–85 % (large), 30–50 % (small
  hand/player scale). **Cavitation** sets the suction limit: available NPSH must
  exceed required NPSH, NPSHa = (p_suction − p_vapour(T))/ρg + z − h_f,suction;
  water vapour pressure is 2.3 kPa at 20 °C but 47 kPa at 80 °C, so hot-liquid
  pumps cavitate where cold ones do not — in-game, gravel-in-the-pump noise
  (sound from the simulation, ADR-0037), impeller pitting (wear data), and lost
  head, all emergent.
- **Water hammer** is the phenomenon the quasi-steady solver *cannot* produce
  and G5.1 already flags (“Water hammer and cavitation if pumps and valves show
  the need”, `future-roadmap.md`). Joukowsky: Δp = ρ·a·Δv with wave speed
  a ≈ 1400 m/s in water/steel pipe (1000–1400 depending on wall elasticity,
  a = √(K/ρ)/√(1+(K/E)(D/t)(1−ν²))…), so stopping 1 m/s suddenly adds
  ≈ **1.4 MPa (14 bar)** — enough to burst a light pipe or blow a joint. Wave
  round-trip 2L/a for a 100 m line is 0.14 s ≈ 8 ticks. §6.4 discusses the
  lumped-inertia compromise (method of characteristics on segments vs
  rigid-column inertia per link).
- **Gas pipelines:** p_a² − p_b² = (RT/M)·f·(L/D)·(ṁ/A)² (isothermal, Weymouth/
  Panhandle), exactly the code’s `GasNetwork` (`pipes/gas.rs`), with stores
  V·M/(RT)·dp/dt = Σṁ. Long lines are ≈ isothermal (the ground is a thermostat);
  short plant lines are not — Joule–Thomson cooling on pressure let-down of
  natural gas is tens of kelvin and freezes hydrates/CO₂. Compressors add
  polytropic work W = (γ/(γ−1))·p₁V₁·[(p₂/p₁)^((γ−1)/γη)−1] with intercooling,
  surge at low flow (flow reversal, vibration) and choke at high flow; none of
  this exists in today’s gas solver (no compressor links at all, §3).
- **Valves** are characterised by Cv (US) / Kv (EU): Q = Cv·√(Δp/SG) for liquids
  (water, °C, bar conventions aside). The code’s valve law `open/φ²` loss
  (`pipes/links.rs:45`) is the equal-percentage-ish caricature; G5 parts need
  per-valve-type characteristic curves as data (gate/globe/ball/check/relief),
  because “quarter-turn ball valve slams, slow gate valve throttles” *is* the
  water-hammer lesson.

### 1.7 Vessels, walls, relief, leaks, spills, fire: failure as physics

G4 already states the principle: “A boiler can burst: pressure in its wall’s
stresses, so a vessel fails as its structure does” (`future-roadmap.md` G4.1). For
G5 the same must hold for pipes, tanks, columns and reactor shells — these are
player-built solids (§1.1, ARCHITECTURE §1.4: hollow pieces are containers), so:

- **Hoop stress** in a thin cylinder σ = p·r/t (Barlow). Worked example the
  player can reproduce with a gauge and a tape measure: 10 bar (1 MPa) in a
  1 m diameter, 10 mm wall steel vessel → σ = 1e6·0.5/0.01 = **50 MPa**, against
  ≈ 250 MPa yield — factor 5. Halve the wall (scrap tube) and it is at yield.
  Thick walls use Lamé; nozzles and openings concentrate stress 2–3×. The
  existing beam FEA cannot represent a pressure membrane in a shell, so G5 needs
  a *ring-section capacity* (per unit length of vessel/pipe: burst pressure from
  material UTS, wall thickness and diameter, with a corrosion/age allowance as
  data) feeding the bond/structural tick — the honest interim until shell
  elements, already deferred to G10 (`docs/future-improvements.md` Structures:
  “Local buckling of thin walls … Needs shell elements”).
- **Relief devices are parts, sized by formulas the player can check:** spring
  relief valve (set pressure, rated capacity by API 520 for gas/steam/liquid),
  rupture disk (burst pressure ± tolerance), vent to flare/knockout drum. Sizing
  assumes choked gas flow through the orifice (mass flux ≈ C·p₀/√T₀·√(γM/RT₀)·…,
  critical pressure ratio (2/(γ+1))^(γ/(γ−1)) ≈ 0.528 for γ = 1.4) and fire-case
  heat input. An undersized or absent relief on a heated closed vessel is the
  classic BLEVE precursor; the simulation must let the vessel fail at its wall
  capacity if the player omits it — and let a correctly sized relief save it.
- **Leaks** are orifices: liquid Q = C_d·A·√(2Δp/ρ) (C_d ≈ 0.6 sharp-edged),
  gas choked or subsonic by pressure ratio. A weeping flange (bond damage →
  leak area as data) drips; a severed pipe jets; a tank leak drains to the leak
  elevation and then stops. Spilled liquid spreads as a **pool** (gravity-driven
  thin film on terrain: volume, spreading rate from viscosity and surface
  tension, evaporation by mass-transfer correlation, infiltration into soil as
  a porous sink), and the pool either evaporates safely or, with an ignition
  source, burns.
- **Fire:** pool-fire burning rate for petrol ≈ 0.05 kg/(m²·s) (mass flux),
  heat release = ṁ·44 MJ/kg, radiative fraction ≈ 0.3, flame height from Heskestad.
  The thermal network already has the ISO 834 fire boundary (α_c = 25 W/(m²·K),
  ε = 1, ADR-0010) that a pool fire can impose on what stands nearby; structures
  then weaken by EN 1993-1-2 factors already coded (`creeer_sim::heat`).
  **Vapour-cloud explosion** needs congestion + a flammable inventory between
  LEL and UEL (petrol vapour 1.4–7.6 vol % in air, autoignition ≈ 280 °C);
  energy by TNT equivalence (2–10 % yield is the honest uncertainty band — record
  it as data with a range, not a tuned constant) delivered as blast pressure on
  structures (G9 rechecks P3 struck structures for explosions,
  `future-roadmap.md`). **BLEVE**: a hot (>450 °C asset) or over-pressured LPG
  vessel fails, superheated liquid flashes ≈ (cp·ΔT_superheat)/h_fg of its mass
  to vapour in seconds, fireball + fragility. All three are *consequences* of
  fluid state + wall state + ignition, computable from the systems above; none
  is a “hazard event” script.
- **Materials compatibility is data:** wet H₂S and CO₂ corrode carbon steel
  (rates mm/year by partial pressure — the NORSOK CO₂ model is the usual
  correlation); hydrogen embrittles high-strength steels at Haber pressures;
  chlorides pit stainless; ammonia season-cracks stressed carbon steel. G5’s
  materials data (`creeer_materials`) needs corrosion/compatibility rows per
  material×environment pair, or “stainless everywhere” becomes optimal play and
  the lesson is lost. This is LAWS 2 applied to chemistry.

### 1.8 Plastics: the product that is a material, not a recipe

Polyethylene — the art palette already reserves `plastic` `#d8d2c4`
“Unpigmented polyethylene (G5)” (`docs/art-style.md` §3.2) — is made by
polymerising ethylene: steam cracking of naphtha/gas at **800–900 °C** with
≈ 0.1–0.5 s residence (dilute steam, tubes that coke and must be decoked) gives
ethylene + propylene + aromatics; polymerisation is either high-pressure radical
(LDPE, 100–300 MPa, 200–300 °C) or catalytic (HDPE/LLDPE, Ziegler–Natta or
metallocene, 60–80 °C, low pressure). The product’s properties are set by chain
length distribution (molecular weight), branching and crystallinity: density
0.92–0.97 g/cm³, melt 105–135 °C, Young’s modulus 0.2–1.5 GPa, and a melt
viscosity that shear-thins by orders of magnitude. What G5 owes the game is a
*material row* (`MatterLaw` + thermal/chemical data) whose modulus, strength,
fracture and softening come from the polymer the player actually made
(molecular weight from reactor temperature/pressure/catalyst), plus melt
handling (pelletising, sheet extrusion between rollers the player builds) —
not a “plastic item” spawned by a recipe. Condensation polymers (PET etc.) are
deferred (§7); PE suffices to prove the path.

## 2. Prior work: how games and engines simulate this

What players love and hate here is consistent across titles: they love
*legibility* (Factorio’s ratios, GregTech’s depth) and hate *opacity* (Satisfactory
head-lift arithmetic nobody can predict, pipes that silently mix or silently
refuse). Creëer’s LAWS are stricter than all of them — behaviour must emerge from
physics and be *seen* on instruments — so the survey below is about what to adapt
(LAWS 12, “adapt before inventing”), not what to copy.

### 2.1 Factory games (the direct ancestors)

| Game / mod | Fluid & chemistry model | What is real | What is faked | Perf lesson | Player sentiment (reported) |
|---|---|---|---|---|---|
| **Factorio** (+ Space Age 2.0 fluid rework) | Pipes/tanks/pumps as networks; one fluid type per segment; oil chain: crude → heavy/light oil + petroleum gas at fixed ratios, advanced oil processing and cracking recipes; steam engines/boilers | Mass conservation per segment is tight; pumps are one-way rate limits; the 2.0 rework removed the old smoothing that made flow unpredictable at scale | Fixed recipe ratios and times (no composition, temperature only in heat pipes, no pressure damage, no mixing of two oils except by recipe); fluids cannot be *contaminated* gradually | Segment/box model is O(segments), scales to belts-world size; the rework’s lesson: *predictability at scale beats local fidelity* | Loved: the oil chain is the genre’s benchmark progression. Hated (historically): fluid ambiguity in mixed networks — the motivation for the 2.0 rewrite |
| **Satisfactory** | Pipe flow limits (300/600 m³/h by mark), head-lift in metres, priority-flow junctions, cylindrical tanks with level | Buffers and prioritisation behave; tanks are honest liquid-level stores | No nodal pressure mesh — head lift is a per-pipe budget, flow direction by priority rules, fluids mix volumetrically; no leaks, no bursting, no temperature | Trivially cheap; the cost is player confusion, not CPU | Hated: “why is my pipe empty?” — head-lift arithmetic invisible to the player. Exactly the failure LAWS 8 forbids: give the player a gauge, not a rule |
| **Create mod (Minecraft)** | Rotational kinetic networks driving pumps/fans; fluid tanks with level, pipes with flow indicators | Mechanical drive coupling (shaft → pump) is the direct ancestor of Creëer’s mech couplings (ADR-0012/0016) | Flow is amount-per-tick through pipe limits; no pressure field, no composition | N/A (mod) | Loved: the *feel* of speed driving machinery. Creëer’s G3/G5 pumps must couple to `creeer_mech` the same honest way (`Network::shaft_power` already books ρgQH/η) |
| **GregTech / IndustrialCraft (Minecraft mods)** | Multi-block chemical plants: distillation tower, cracking furnace, electrolyser, vacuum freezer; fluid cells (1 L buckets); per-recipe voltage/temperature | Recipe *conditions* (temperature tier, voltage, vacuum) are genuinely chemistry-flavoured; the distillation tower’s fluid-output table mimics cut points | Fixed recipes/volume arithmetic; plasma/“hot” fluids abstracted; enormous recipe memorisation load (circuits as recipe selectors) | Trivial compute; cost is human | Loved by its audience for depth; hated for opacity. Creëer must keep the depth and delete the recipe book (LAWS 7) |
| **Rust (Facepunch)** | Oil nodes → pump jacks (L/s) → crude oil → low-grade fuel smelted in furnace/refinery building | Gathering loop is legible | Fixed ratios/times; oil is a token, not a fluid | Trivial | Fine as a survival loop; nothing to adapt beyond “the gathering must be physical work” |
| **Oxygen Not Included (Klei)** | Full grid cells (gas/liquid) with mass, temperature, phase change at boiling/melting points, conduction between cells and pipes | Phase change, condensation, petroleum boilers (counterflow heat exchange as emergent exploit) are *emergent* — the closest shipped game to Creëer’s ethos | Cell diffusion is a game grid (256²-ish at fine resolution), reactions are fixed-rate per building, no pressure-wave/hoop-stress physics | Grid cost is the whole game’s budget; players build “delete-by-pixel” exploits (liquid locks) | Loved: emergent heat/phase puzzles. Hated: precision limits of the grid leak through as exploits. Lesson: lumped networks (Creëer’s choice) avoid the grid, but must *state* the minimum parcel/cell size as a continuum limit, as the solids engine does (ADR-0052 dust limit) |
| **Stormworks** | Voxel vehicles with fuel/fluid volumes, liquid–liquid connections between vehicles, piston/hydraulic logic via microcontrollers | Fuel transfer and tank sloshing feel are present | Consumption and fluid properties are game numbers; no chemistry network | Cheap | Loved for vehicle building; fluid *systems* are not the draw |
| **Space Engineers** | Hydrogen/oxygen tanks filled by generators over conveyors, pressurised gas by volume | Tank pressure/fill is visible | No flow network, no composition, no leaks | Trivial | Neutral; nothing to take except “pressure you can watch is good” |
| **From the Depths / Barotrauma-style naval games** | Fuel consumption rates, engine blocks | — | Fuel is a scalar spend rate | — | Nothing chemical; skip |
| **BeamNG.drive** | Soft-body vehicles, fuel tanks that leak and burn in crashes | Crash → leak → fire *sequence* emerges from tank rupture | Tank contents are scalar fuel | Soft-body cost dominates; fluid is trivial | The *sequence* (rupture, spill, ignite) is the takeaway for §1.7, not the model |
| **Teardown** | Voxel destruction; smoke/fire particle fluid (Gustafsson’s Sprinkle-derived system); water as heightfield-ish volumes in places | Destruction-driven fluid release feels right | Water/fire are presentation fluid, not pressure networks | Presentation-grade only | Nothing to adapt technically; the *look* of released fluid matters (art-style: drawn shape = simulated shape, LAWS 4) |
| **Garry’s Mod Wiremod / expression chips** | Player-programmed chips/controllers on spawned props; fluids are prop volumes | Programmability | No physics of flow | — | G7’s Lua controllers inherit the “players will automate it” expectation; G5 sensors must be chip-readable from day one (§6.6) |

### 2.2 Real-time simulation prior art (engines, papers, software)

| Source | Method | Relevance / verdict for Creëer |
|---|---|---|
| **EPANET 2.2** (Rossman, US EPA) <https://en.wikipedia.org/wiki/EPANET>; Todini & Pilati (1988) global gradient algorithm | GGA Newton, heads+flows, eliminated to SPD heads; Lagrangian plug transport | **Already adopted** (`pipes/liquid.rs` header cites Todini & Pilati “as EPANET”). EPANET is the proof this solver is the industry workhorse for 10⁴–10⁵ pipe water networks at engineering fidelity. Keep. |
| **WNTR** (Water Network Tool for Resilience) | Python EPANET wrapper, water-quality (plug/Lagrangian) transport | Reference for extended-period simulation and quality (composition) transport semantics; algorithmic reading only |
| **Method of characteristics** (Wylie & Streeter, *Fluid Transients in Systems*; Chaudhry) | Water-hammer transients along pipe reaches: compatibility equations on a grid Δx = a·Δt | The rigorous answer for §1.6 hammer. Cost: grid per pipe ∝ L/(a·Δt) — at 60 Hz, Δt = 16 ms, a = 1400 m/s ⇒ 23 m cells, i.e. 100 m pipe = 4–5 cells. Feasible for *transient-active* links only (valve/pump events), dormant otherwise. Candidate design §6.4 |
| **OpenFOAM VOF / SPH fluid solvers** (e.g. Macklin et al., SPH for games) | Interface-resolving multiphase CFD | Wrong tool for network-scale plant at 60 Hz/5 ms. Relevant only for *local* phenomena (pool spreading §1.7 could reuse a heightfield/particle pool, meter-scale). Do not build a CFD core |
| **NASA CEA** (Gordon & McBride RP-1311; `github.com/nasa/cea`) | Gibbs minimisation, NASA-9 polynomials | **Already adopted** (`equilibrate`, species data ADR-0013). The game’s equilibrium *is* the reference implementation |
| **Cantera** <https://cantera.org> | Gibbs equilibrium, kinetics (gas + surface), transport; multiple EOS (ideal, Redlich–Kwong, Peng–Robinson) | Cross-check target: Creëer’s `System` lacks EOS mixtures and surface kinetics (catalyst!). Cantera’s *design* (phase objects with composition/T/P state) validates the §6.2 “one stream state” demand, but its C++ core and (CC-BY) terms mean *reimplement the ideas*, do not link |
| **CoolProp** <http://www.coolprop.org>; REFPROP (NIST) | Helmholtz-explicit EOS properties for ~information-rich fluids (air components, NH₃, H₂O, CO₂, CH₄…)  | The property oracle for validation data (cryo densities, JT coefficients, speeds of sound). Runtime property calls in-game should use the cheaper cubic EOS fit *to* CoolProp/REFPROP tables, so determinism (libm, no tables with platform-dependent interpolation) holds |
| **DWSIM** <https://dwsim.org> (open-source process simulator) | Sequential-modular flowsheets, rigorous MESH distillation (Boston–Britt inside-out), Wilson/NRTL/UNIQUAC, Peng–Robinson | The closest open algorithmic reference for a rigorous column. Licence is GPL-family for the code: read for the *algorithm* (public-domain textbook methods), implement clean. Its existence proves the inside-out column is a solved, implementable method |
| **Aspen HYSYS / rigorous column literature** (Seader, Henley & Roper, *Separation Process Principles*; Boston & Britt 1978) | Inside-out: energy/material balances with equilibrium staged outer loop; tridiagonal block Newton for MESH equations | The method to implement (§6.3): nested loops (T, duties) outside, linear/block-tridiagonal inside — warm-started, few-stage. Shortcut Fenske–Underwood–Gilliland only as *initialisation*, never as the answer |
| **Sparse direct solvers: CSparse/CHOLMOD (Davis), supernodal/multifrontal Cholesky** | Dense frontal blocks, SIMD kernels | P5 (§6.5): today’s up-looking Cholesky runs ≈ 1 GFlop/s (ADR-0014); supernodal is the recorded path to 60 Hz meshed networks. PCG with the existing factor as preconditioner (already the liquid solver’s iteration-2+ strategy) is the interim |
| **Kern / TEMA heat-exchanger practice; Perry’s Handbook** | UA methods, fouling factors, tray hydraulics (Francis weir, sieve-tray capacity correlations) | Data source for exchanger/tray parts: fouling resistance grows with service (a *state* per exchanger: scale/coke thickness from fluid composition and wall temperature) — heat transfer degrades measurably, a gauge the player watches |
| **API RP 520/521, ASME VIII** | Relief sizing, vessel membrane formulas, fire-case heat input | The codified formulas for §1.7 capacities. These are *standards to implement as data + formulas*, cited in the G5 ADR |

**Measured-and-rejected candidates worth recording now** (so G5 does not retry them):
grid-CFD/SPH for plant networks (wrong scale, §2.2); recipe tables for oil
(Factorio/GregTech prove legibility but violate LAWS 2/7 and cannot express
“your crude, your column, your cuts”); per-tick rigorous column Newton with
finite-difference Jacobians (cost §6.3 — inside-out with analytic flash
derivatives is the textbook answer); and *instantaneous* fluid transport
(no holdup — the existing plug-flow tracer already proves holdup and delay are
essential and conserved, ADR-0014).

## 3. What exists in Creëer already (verified) — and what is missing

### 3.1 Chemistry (`creeer_chem`, ADR-0013)

| Exists (verified) | Where | Limit for G5 |
|---|---|---|
| Species DB: 1,798 entries (1029 gas, 296 liquid, 473 solid), NASA-9 polynomials, H(298) = heat of formation | `data/chemistry/species.ron`, `creeer_materials::species::{Species,SpeciesTable}` (`h`, `cp`, `g_rt`, `covers`) | Cryogenic liquids **absent** (no `O2(L)`, `N2(L)`, `H2(L)`, `CH4(L)`, `NH3(L)`); heavy liquids sparse (C5–C8 present: `C6H14(L)`, `C7H16(L)`, `C8H18(L)`, `C6H6(L)`, `C7H8(L)`, alcohols); no C9+ cuts, no pseudocomponents |
| Gibbs minimisation equilibrium, fixed T,P or adiabatic H,P; condensed-phase add/remove with kinetics patience; warm starts | `creeer_chem::equilibrium::equilibrate` (CEA method, dense Newton) | Dense solve per equilibrium; mixtures are ideal-gas + pure condensed phases only — **no liquid-solution phase** (a liquid mixture is not in `System`) |
| Arrhenius kinetics, reversible via K_c(T) from species ΔG; element-balance checked at construction | `kinetics::Reaction::new/rate` | *Elementary/global step only* (one step, orders = stoichiometry). No catalytic surface rates, no pellet diffusion, no deactivation (§1.5) |
| Lumped batch (const V on U, const P on H), CSTR (feed + n/τ outflow), UA + power, externally driven reactions (electrolysis) | `reactor::Reactor::step` (BDF2, Newton on moles+T jointly, dense, finite-difference ∂/∂T) | Allocations per iteration (`vec!` in `step`); **no PFR/packed-bed**, no wall-temperature coupling per segment, no solids inventory (catalyst charge dissolving into moles is not represented) |
| VLE: vapour pressure from ΔG + virial/Poynting corrections, boiling point, Raoult bubble point, Rachford–Rice flash | `vle::{Volatile,flash,bubble_point}`, `real::SUBSTANCES` (12 substances: H₂O, C₆H₆, C₇H₈, EtOH, MeOH, n-octane, CO₂, NH₃, N₂, O₂, CH₄, Ar) | Boils 0.8–5.2 K off for organics; **no activity coefficients** (azeotropes impossible); NH₃ polar virial term missing (|B| low, `real.rs:115`); alcohols left ideal |
| Gas transport: Chapman–Enskog viscosity, modified-Eucken conductivity, Wilke mixing; steam dilute-gas | `transport` | Liquid transport absent (viscosity/density of liquid mixtures, §6.2) |
| Electrolysis chemistry: Faraday, reversible/thermoneutral voltage | `electrolysis`, `creeer_sim::electrochem`, `creeer_electric::Electrolyzer` | Ready to reuse as the G4-grid hydrogen route (§1.3) |
| Shrinking-core gas–solid model | `shrinking` | Useful for pellets/roasting; packed-bed needs the Ergun + effectiveness pairing (§1.5) |

### 3.2 Fluids (`creeer_fluids`, ADR-0014)

| Exists (verified) | Where | Limit for G5 |
|---|---|---|
| Liquid networks: junctions (demand), reservoirs, tanks (backward Euler, dry-tank handling); links: pipes (Darcy–Weisbach/Colebrook, laminar, minor loss, check), centrifugal pumps (affinity + parabolic η), valves (open/φ²), Euler turbines | `pipes::{Network,NodeKind,LinkKind}`, `liquid.rs` (GGA), `links.rs`, `friction.rs`, `dry.rs`, `turbine.rs` | **One fixed liquid** per network (`Liquid{density,viscosity}` consts — composition changes do not change ρ or μ). No wall/burst, no heat exchange with surroundings (content carried adiabatically; friction heat booked but not routed to thermal, ADR-0016), no water hammer/cavitation, no two-phase |
| Gas networks: isothermal p²-law pipes (Weymouth fixed-f or Colebrook), stores, Newton+LU | `pipes::gas::{GasNetwork,Gas,GasKind,GasPipe}` | **One fixed gas** (molar mass, μ, T consts; composition passive). No compressors, valves, throttles, heat exchange, or non-isothermal legs. Separate struct from liquid network — a stream cannot change phase between them |
| Content transport: `Tracer` with per-kg quantities (species moles/kg + enthalpy/kg via `carry::of_mixture`/`temperature`); liquid pipes = plug-flow parcels (Lagrangian, no smearing), junctions mix by mass, stores well-mixed, empty links pass upstream straight on; step split so no pipe flushes > ½ per part | `pipes::content::{Tracer,Holding}`, `pipes::carry` | The right architecture — but quantities are *passive*: they do not feed back into density, viscosity, phase or pressure. Gas-pipe holdup is lumped into stores (zero pipe holdup), fine for pipelines, wrong for a column condenser |
| Per-network rate selection (60/20/10 Hz) from structural cost estimate; slow steps run on a worker beside ticks, taken at fixed tick boundaries (deterministic) | `pipes::schedule`, ADR-0016 sounding constraints | Deterministic-by-construction ✓. Cost model assumes today’s solver; P5 changes the numbers (§6.5) |
| Atmosphere, aero panels, buoyancy/flooding | `atmosphere`, `aero`, `creeer_sim::sea/surroundings` | Flood water “sits low but does not move” (sloshing deferred); no spill/pool system yet |
| Pump/valve actuation API, turbine→drivetrain torque coupling at every tick from last network answer (midpoint-speed solve, books close) | `creeer_sim::controls::{Setting::PumpSpeed,ValveOpening}`, `creeer_sim::hydro` | The coupling pattern to copy for pumps/compressors (§6.4). Used today only by the powerhouse sandbox |

### 3.3 Thermal, materials, networks, rates

- **`creeer_thermal`** (ADR-0010): lumped enthalpy nodes (state = specific
  enthalpy, melting spread over 1 K), conduction/convection/radiation links,
  backward-Euler Newton per island, factorisation reuse, sleep. Two-phase heat
  transfer (boiling/condensing coefficients) is *explicitly deferred* awaiting
  “integration of F6.5’s equilibria into heat transfer”
  (`docs/future-improvements.md`, Heat). Fluids for convection correlations are
  air/water only (`fluid.rs`). **This is G5 work item #1 in thermal**: a
  condenser is a boiling/condensing surface; without two-phase coefficients a
  column cannot be built honestly.
- **`creeer_materials`**: species table (§3.1) + engineering materials
  (`data/materials/engineering.ron`: E, yield, UTS, thermal curves) + `MatterLaw`
  (wave-3, ADR-0056) for solids. Missing for G5: liquid/polymer property rows
  (density/viscosity/Cp vs T per mixture component), corrosion pairs, catalyst
  rows, human-readable cut definitions (TBP pseudocomponents).
- **`creeer_network`** (ADR-0009): islands, `Ledger`/`Sum` (compensated),
  `Exchange` (multi-rate energy passing, accumulated never sampled), `Schedule`,
  `Sleep`; sparse LU/Cholesky in `creeer_math::sparse` (deterministic stamp
  order, parallel subtrees bit-identical). Verified adequate as the shared kit;
  G5 adds domains to it, does not replace it.
- **`creeer_rates` + `creeer_sim::abstraction`** (ADR-0020): abstract mode by
  probing the full machine (5 s settle + two 10 s windows agreeing to 5 %),
  predictor–corrector stretches 60 s–2 h, stocks within 1 % of full. Measured
  probe cost 15–27 % of full while slow thermal states move (2 % target not met)
  — for a refinery in abstract mode the *composition* stocks dominate and
  probing a column per stretch is the cost risk (§6.7).
- **`creeer_mech`** (ADR-0012) + `creeer_sim::mech_world` (saved as `MECH`,
  save v16, ADR-0049): drivetrain network with reaction torques on bodies.
  Pump/compressor shafts must enter here (§6.4), following the turbine pattern.
- **Player loop integration today: none for pipes/chem.** Grep verifies the only
  sim-side users of `creeer_fluids::pipes` and `creeer_chem::Reactor` are
  `powerhouse`, `hydro`, `electrochem`, `controls` — all sandbox machinery.
  `creeer_building` has no pipe/vessel parts; the server world (`creeer_server`)
  steps machines only through the F7.4 abstraction host (`world/machines`);
  `creeer_sim::items::Bulk` (mass + composition fractions + T + cp + grain +
  bulk density, `items.rs:137`) is the loose-matter inventory type a *bucket*
  of oil would use, but there is no liquid-in-container fluid state (level,
  pressure, vapour) behind it. Saves (`save.rs` VERSION 24; sections META/
  EDIT/WRLD/ENTS/SURR/PARK/MACH/PEOP/AGES/ITEM/TREE/PITS/BILT/MECH/SOLI) have
  **no pipe-network or vessel-fluid section**; the network protocol
  (`ServerMessage::Machines`, 1 Hz list) carries sandbox machine summaries, not
  player networks.

### 3.4 What G3 and G4 hand to G5 (prerequisites, from their plans)

- **G3** (`docs/milestones/g3-plan.md`): composable mechanical primitives
  (shafts/gears/bearings that pumps and compressor drives will bolt to),
  smelting/casting of real parts (pipe stock, flanges, column shells cast or
  rolled from the player’s steel — properties from microstructure), measuring
  tools (pipe alignment, tank strapping table) on principle 13’s ladder, and
  pen-and-paper drafting of pipe routes (Folio sheets are the natural place to
  sketch a P&ID-like layout before staking pipe in 3D).
- **G4** (`future-roadmap.md` G4): steam plant with *two-phase pipe flow*
  (steam lines) and boiler bursting by wall stress — i.e. the first real
  two-phase network and the first pressure-vessel failure. G5 *inherits or
  replans* this; it cannot be designed twice (§6.2). G4 electrochemistry
  (Hall–Héroult cryolite bath containment, Faraday dosing) is also a
  molten-fluid containment problem in miniature. The G4 electricity grid is
  what makes electrolytic hydrogen (§1.3) and electric pump/compressor drives
  available at G5 start.

## 4. The units, physically: what a player constructs

Per Principle 14 and ADR-0046, G5 must not ship “Distillation Machine”,
“Oil Refinery” or “Ammonia Plant” blocks. The units below are *assemblies of
parts the player already understands from G2/G3* (tubes, shells, coils, trays,
packed sections, gauze, catalyst pellets, valves, gauges), whose process
behaviour emerges from the solvers in §3 plus §6’s extensions. Each row states
the primitive parts, the emergent behaviour, and the instrument by which the
player *sees* it (LAWS 8 — no progress bars, no hidden percentages; a sight
glass, a thermometer needle, a gauge, a sample cock and a bucket are the UI).

| Unit (name is description only, LAWS 7) | Built from (parts) | Emergent behaviour | Player instrument |
|---|---|---|---|
| Pipe run | Tube segments (hollow solids, §6.1) joined by flanged/threaded bonds; supports | Pressure/flow field by §1.6; lag and mixing by tracer parcels; hammer on sudden valve closure (§6.4) | Bourdon gauge at taps; sound (hiss/knock); leak at a bad joint |
| Pump | Volute casing + impeller on a shaft (mech/electric drive), suction/discharge ports | Affinity head curve; cavitation when NPSHa < NPSHr (noise, head collapse, wear) | Gauge pair (suction/discharge Δp), sound, delivered flow into a measuring tank |
| Compressor | Cylinder/piston or screw/turbo element on a shaft; intercooler coils | Polytropic rise, discharge temperature, surge if throttled into a dead end | Gauges, cylinder-head temperature (hand-feel/thermal), relief hiss |
| Tank / vessel | Shell sections rolled/cast, dished ends, legs/skirt, manway, nozzle necks | Level, vapour pressure over liquid, hydrostatic head; roof/vent breathing; boil-off if cryo | **Sight glass** (real: a glass tube on two taps), strapping table (paper aid), level stops |
| Heat exchanger / furnace tube | Tube bundle or coil in a shell/firebox; counter-current ports | UA duty from wall + fouling state; approach temperatures; tube skin temperature limit → thermal cracking above it (§1.1) | Outlet thermometers both sides; firebox glow; fouling shows as falling duty at same firing |
| Column | Vertical shell stack of *tray* or *packing* sections, top condenser, bottom reboiler (thermosiphon or kettle), side draws, reflux drum with pump | Staged separation (§1.5 flash per stage); flooding/weeping limits from vapour/liquid traffic; pressure profile ≈ tray Δp × count | Thermometer per section (the classic temperature *profile* — cuts are read off it), sight glasses on draws, sample cocks |
| Reactor vessel | Jacketed shell (steam/hot-oil/water jacket as an exchanger surface), agitator on mech shaft, catalyst basket or pellet charge, baffles | Batch/CSTR kinetics + thermal coupling (§3.1); runaway when generation > removal (§1.5); pellet effectiveness from charge size | Jacket and contents thermometers, shaft torque (agitator load ∝ viscosity — mixing failure is felt in the drive), sample cock |
| Packed-bed tube | Tube + graded pellet charge between support grids, quench rings | PFR conversion with Ergun ΔP; hot-spot migration with deactivation | Axial thermocouples (a rake of small gauges), Δp gauges |
| Condenser / separator | Shell + coil, boot (liquid draw), vent | Flash split (Rachford–Rice) at the vessel’s T,P; mist eliminator carryover if vapour velocity high | Level glass, vent gauge, draw gauges |
| Relief valve / rupture disk | Spring valve body in a nozzle neck; disk holder | Lifts at set pressure, chatters, reseats; disk bursts once | Audible/hiss, discharge piped to a *visible* safe place (a flare stack renders flame from real gas burn, not a HUD icon) |
| Gauge / sight glass / thermometer | Bourdon tube + needle; glass tube + taps; bimetal or alcohol column in a stem | The *only* knowledge channels (LAWS 8). Accuracy, lag and range are part data (a 0–25 bar gauge on a 200 bar line pegs and can burst its tube) | — |

Two consequences follow immediately. First, **ports and bonds are the core
building abstraction** (§6.1): every fluid part has 0..n ports (position, facing,
bore, pressure rating), and joining two ports with a flange/threaded bond
creates both a solid bond (ARCHITECTURE §1.3 external bonds) and a fluid path —
one act, two physical consequences, exactly as a nail creates structure.
Second, **a column is not a part**: it is a shell the player stacks tray sections
into, each tray a perforated plate (or a packing section) with a weir — the
stage count, and therefore the achievable separation, is literally countable in
the world, and replacing packing with a crude bubble cap changes efficiency
because the geometry changed. That is Principle 14 applied to separation.

## 5. Per-cell vs lumped: the resolution decision

The brief asks what is simulated per cell vs lumped. Creëer’s answer, consistent
with the solids engine (cells with a stated minimum size, ADR-0052/0057) and the
thermal network (one node per part, splitting is the builder’s job, ADR-0010):

| Phenomenon | Resolution | State per element | Why this is the honest limit |
|---|---|---|---|
| Network pressure/flow | Per **junction node**, per link law (§1.6 GGA / gas p²) | Head/pressure at node; flow per link | Quasi-steady: pressure waves either neglected (state it) or added per link as lumped inertance (§6.4). Wave travel *within* a long pipe is a delay, not a field |
| Composition/temperature transport | Per **parcel** in liquid pipes (plug flow, Lagrangian — already coded), per **well-mixed store** in tanks/vessels, per **stage** in columns/reactors | Moles/kg of each species + enthalpy/kg (tracer quantities) | Dispersion in turbulent pipe flow is small (axial Peclet 10²–10⁴): plug flow is *more* accurate than a smeared grid at this scale. Minimum parcel mass is a stated numeric limit (merge below it, like dust cells) |
| Vessel/tank contents | **Lumped well-mixed** (one T, one composition per phase) — with phase split by flash when both phases present | Liquid moles, vapour moles, T; level from volume | Stratification (thermal layers in a tank) is real but second-order for plant function; splitting a vessel into layers is a *builder* choice later (two stacked vessels with a connection), same doctrine as thermal nodes |
| Column internals | Per **tray/stage** (one flash + flows), packing as N equivalent stages per metre (HETP as data+geometry) | Tray T, liquid/vapour holdup, composition | The equilibrium-stage model is the industry rigorous model (MESH); tray hydraulics (weir height, hole velocity) sets efficiency and flood/weep limits as *correlations on the stage*, not CFD |
| Reactor volume | Batch/CSTR lumped; PFR/packed-bed as **axial cells** the player’s tube length implies (cell size = pellet-bed mix length, stated minimum) | Per cell: moles, T, catalyst activity state | Axial dispersion is represented by cell count; convergence in cells is a validation test (§8), like mesh convergence elsewhere |
| Pipe wall / vessel wall temperature | One thermal node per part (existing), plus 1-D radial wall conduction only inside exchanger duty calc | Wall T (node), fouling thickness state | Radial gradients matter for stress/condensation; model as resistance network, not field |
| Pool spill on terrain | Heightfield film over terrain cells (existing octree surface), cell ≥ jet size | Depth, composition, T per surface cell | Meter-scale presentation-free physics; below ~1 cm depth it is infiltration/evaporation bookkeeping. This is the *one* place a grid is honest (the ground is a continuum, ARCHITECTURE §2) |
| Fire/gas cloud in air | **Lumped cloud volume** around the leak (well-mixed box growing by jet entrainment correlations), not a CFD plume | Flammable mass in cloud, mean concentration vs LEL/UEL | Ignition probability/delay is uncertain physics; a box model with stated uncertainty band beats fake CFD. Smoke *particles* are render-only from the simulated burn rate |

Nothing above requires a per-voxel fluid field. The determinism and tick budgets
(§6.5) are what make this non-negotiable: a pressure network is a sparse linear
system (µs–ms), a CFD field is not.

## 6. What G5 demands of the core (the load-bearing section)

### 6.1 D1 — Fluid parts as solids with ports (the building demand)

Today `creeer_building` builds beams/parts for structures; `NodeKind::Tank` is an
abstract area/floor with no wall. G5 needs, and foundation work must not foreclose:

- **Hollow tube/shell solids.** ARCHITECTURE §1.4 already foresees hollow pieces
  (`wall > 0` containers, never contact-worked). A pipe segment, tank shell and
  column section are hollow `SolidBody`s (outer shape + wall + bore) whose
  `MatterLaw` gives density, yield/UTS (→ burst pressure, §1.7), thermal
  conductivity and corrosion behaviour. The bore is the fluid volume; the wall
  is a thermal node; the outside is collideable, paintable, rustable (art-style
  ageing already models steel rust rates).
- **Ports as bond endpoints.** A port is a datum on the solid (position in body
  frame, axis, bore Ø, rating). Joining ports = external `Bond` (fastener law:
  flange bolts/thread engagement from G2/G3 fastener data) **and** fluid
  connection node. Skills and documents: lap joints weep (leak area ∝ bond
  damage/misalignment), avoiding a banned special case: the leak is the bond’s
  gap conducting fluid by the orifice law (§1.7).
- **Vessel pressure loads into structure.** Internal pressure acts on the
  shell’s rings: axial load on head bonds, hoop capacity per ring as a
  *section capacity* alongside the FEA slicing of ARCHITECTURE §1.5. The interim
  model (§1.7) is a membrane check per ring; the solid’s `damage` severs the
  ring the way bonds sever (§1.3) — a burst is a structural failure, diagnosed
  by the same tools, not a fluid-side script. Foundation implication: **the
  structural tick must be able to price a pressure load on a hollow solid**;
  designing it now (a load term + ring capacity) avoids retrofitting shells
  into the beam model later. Shell elements proper remain G10-deferred.
- **Precision ladder applies to pipes.** Thread cutting, flange facing and
  alignment come from G3 measuring/marking tools (principle 13). A pipe run
  forced into alignment by bending the tube solid stores elastic strain (a
  bond load the player can *feel* as spring-back when unbolting — real fitters
  know this, and it is free once tubes are solids with bonds).

### 6.2 D2 — One stream state: composition, T, P, phase (the biggest demand)

Replace the three disconnected fluid descriptions (§3.2: `Liquid{ρ,μ}`,
`Gas{M,μ,T}`, passive `Tracer`) with **one stream state** owned by each node/
parcel/store:

```
StreamState { moles: Vec<f64> (per element or per species, §6.2a),
              enthalpy: f64,  // J, from species ΔHf (existing System::enthalpy)
              volume_or_pressure: ..., phase split cached }
```

- **(a) Elemental vs species composition.** Species vectors are sparse and
  plant-specific (a column needs 15, a Haber loop 6, a crude assay 30+ cuts).
  Elements are conserved by reactions and small (H, C, N, O, S, …). The tracer
  already carries species moles/kg for a fixed `System`; G5 generalises: each
  network declares its species list (a `System`), streams carry those species,
  and reactions/flashes move moles among them. Cross-network species mismatch
  (a C5+ cut meeting a Haber loop) is a *modelling* error to refuse loudly in
  validation, not silently drop — `creeer_tools validate` gains the check
  (ADR-0018 precedent).
- **(b) Properties from state, every step, cheaply.** Density, viscosity,
  Cp, speed of sound, fugacity/activity coefficients from (T,P,x) via: liquid
  density/viscosity mixture rules (Rackett volumetrics already in `real.rs` +
  Wilke/Chapman–Enskog for gas; liquid viscosity by e.g. Lucas/Refutas blending
  for oil cuts — correlations as data per pseudocomponent); EOS fugacity by
  Peng–Robinson for the gas/high-pressure path; activity by Wilson/NRTL for
  liquids. Each property function is a pure function of substitutes with the
  *same* `det` (libm) determinism as the rest. Cost control: properties are
  evaluated per link per Newton iteration today (friction hints already cache
  Colebrook roots); stream properties cache per node per step with
  “changed by > x %” refresh thresholds, the thermal network’s lagging doctrine
  (ADR-0010: coefficients lagged, temperatures implicit).
- **(c) Phase split inside vessels and links.** A node holding a mixture at
  (U or H, V or P, moles) splits liquid/vapour by the flash (§1.4) when inside
  the two-phase envelope. Links carry the *mixed* flow with a two-phase
  pressure-drop multiplier (Lockhart–Martinelli/Chisholm) and quality x
  (vapour mass fraction) advected as a tracer quantity. This is the G4 steam
  line requirement arriving in G5 (§3.4): **design the two-phase link law once,
  in `creeer_fluids`, used by both milestones** — the single most valuable
  foundation decision G5 asks for now.
- **(d) Enthalpy closure.** Streams carry enthalpy/kg (already the tracer’s
  last quantity, `carry::of_mixture`). Friction heat in pipes routes to the
  stream enthalpy (fixing ADR-0016’s “not routed to any thermal node” limit by
  making it *the fluid’s* heat, then pipe-wall exchange to the wall node);
  throttling (Joule–Thomson) drops T along H = const via the EOS; expanders
  drop H by extracted work. One enthalpy function (`System` + liquid
  corrections) shared by reactor, column, pipes and thermal nodes.

### 6.3 D3 — Separation and reaction solvers (algorithms and cost)

- **Distillation column (rigorous MESH, inside-out).** Unknowns per stage:
  T_j, x_ij, y_ij, L_j, V_j. Boston–Britt inside-out iterates: (i) assume T
  profile + duties, solve material/equilibrium (tridiagonal block system,
  Thomas algorithm, O(N_stages × C²) per sweep); (ii) re-solve energy balances
  for T and duties; repeat to tolerance. With warm starts (previous step’s
  profile — steps are 0.05–0.1 s, profiles move slowly) this is
  2–5 outer iterations steady-state. Cost estimate: 40 stages × 15 components:
  block-tridiagonal solve ≈ 40 × 15³ ≈ 135 kFlop + property/flash evaluations
  40 × (15 × Psat/γ) ≈ trivial; **tens of µs per column-step**. At 10 Hz and
  (play scene) a handful of columns, ≈ 0.1–0.3 ms/tick — inside budget if the
  *play scene* is honest. Tray efficiency: Murphree η from tray hydraulics
  correlations (vapour/liquid traffic vs flood/weep limits) converts equilibrium
  stages to physical trays as *data geometry*, not a fudge factor.
  The shortcut methods (Fenske–Underwood–Gilliland) are for **design
  initialisation and the Codex**, and for validating the rigorous solver on
  textbook cases (benzene–toluene, §8) — never as the runtime answer.
- **Reactor network tearing.** Recycle loops (Haber, FCC) are flowsheet
  convergence problems: sequential-modular with Wegstein/Broyden acceleration
  on tear streams (the recycle gas composition/flow), each unit solved in turn.
  The existing `Reactor::step` and `Tracer` are the unit solvers; the tear loop
  is a new small solver in `creeer_sim` (like `hydro`/`electrochem` couplings),
  deterministic with fixed iteration caps and warm starts. PFR/packed-bed:
  axial cells each solved as a mini-CSTR in a block-triangular sweep (lower
  triangular ⇒ one pass downstream per step, implicit in T coupling only).
- **Kinetics upgrade path.** Keep `Reaction` (global Arrhenius) for homogeneous
  steps. Add *catalytic* rate form as data: rate per catalyst mass/volume with
  pellet effectiveness η(φ) and deactivation state (activity a(t), poison
  inventory) carried per reactor charge — still the same `Reactor` Newton, with
  extra state variables. Mechanism-level elementary kinetics (GRI-Mech class)
  stays deferred (`docs/future-improvements.md` Chemistry, Large) — combustion
  in furnaces/engines can use global steps + equilibrium blending, as today’s
  adiabatic-flame validation does.

### 6.4 D4 — Transients: inertia, hammer, cavitation, surge

Quasi-steady GGA assumes flow adjusts instantly. G5 gameplay (slam a valve,
start a pump against a closed line, compressor surge) needs the cheap dynamics:

- **Link fluid inertia.** Each liquid link gains momentum state:
  (L/(gA))·dQ/dt = ΔH − h(Q) (+ pump/turbine heads). Coupled to GGA by treating
  it as the tanks’ backward-Euler analogue (Q as a state with relaxation time
  τ = 2L·v/(f·v²…) — for typical plant τ ≈ 0.05–1 s). Two or three damped
  oscillations after a valve slam, captured without MoC grid; full Joukowsky
  spikes need the wave term: add **MoC only on links experiencing fast events**
  (valve closure time < 2L/a), costed per active link (100 m ⇒ ~5 cells at
  60 Hz). Decision point recorded for the G5 ADR with bench numbers; default
  recommendation: inertance always, MoC behind event detection.
- **Cavitation / flashing** when link/node pressure falls below Psat(T, x):
  vapour void fraction grows (quality from flash), head collapses by the
  two-phase multiplier, pump η → damage counter (wear data). NPSHa computed
  from suction node pressure/head — a gauge the player can watch.
- **Compressor surge valve** (anti-surge recycle) is a player-built bypass;
  surge itself is the compressor map crossing the surge line (data curve):
  flow reversal at a rate the drivetrain feels as torque oscillation. The
  every-tick torque coupling pattern of ADR-0016 (`hydro::TurbineLink` curve +
  midpoint solve) generalises to pumps/compressors as drive couplings; books
  close the same way.

### 6.5 D5 — Performance: P5 and the 5 ms worst tick

Budgets (plan.md §5/Phase B principle 4): worst server tick ≤ 5 ms on the dev
machine (aim 2–3 ms), p99 ≤ 2 ms; reference tick ≤ 10 ms projected. Play scenes:
*refinery* (meshed 2,500 junctions with columns at 60 Hz), *chemical plant*
(100 reactors) (`future-roadmap.md` G5).

- **Today’s measured position** (ADR-0014): 4,900-pipe town grid 2.9 ms/step,
  picks 10 Hz ⇒ 0.48 ms/tick projected; 250 houses at 60 Hz 0.18 ms/tick;
  budget 1 ms/tick for pipes. Liquid solver factorisation of a 2,500-junction
  mesh ≈ 0.45 ms at ≈ 1 GFlop/s (up-looking Cholesky, ADR-0009/0014).
- **P5 work** (`future-roadmap.md`): supernodal Cholesky (SIMD dense frontal
  blocks from P2’s kernels) and/or PCG for large meshed islands (thermal/
  electrical share the factor). Target restated: 2,500-junction meshed network
  *at 60 Hz* within its share (≈ 0.2–0.4 ms/tick). Supernodal dense blocks are
  the credible 3–5× (frontal matrices 50–200² are SIMD-friendly); PCG with the
  existing factor as preconditioner already serves iterations 2+ of each GGA
  step — for a *meshed* network the win is factorising less often.
- **Topology edits beside the tick (P4 pattern, ADR-0016):** players connect/
  cut pipes on a running plant; ordering/factorisation must rebuild on workers
  and swap at a tick boundary (`schedule.rs` already does this for slow steps;
  a topology change mid-step must first *take* the pending step, as
  `Network::node/link` already do via `take_pending`). First-step cost after
  load/build (20,000-node thermal hall: 20.7 ms, `future-improvements.md`
  Solvers) is the hazard: **never factorise a large new island on the tick
  thread** — build solvers beside ticks from the first G5 network.
- **Reactor/column cost control:** analytic Jacobians replace `Reactor`’s
  finite-difference ∂/∂T and per-iteration `vec!` allocations (measure first:
  a 10-species reactor’s Newton is dense 11×11 — itself cheap, dozens of µs —
  but 100 reactors × 40 iterations × allocations is the budget risk). Cap
  species per `System` in validation with a perf-test gate, the way file
  length is gated today. Columns at 10–20 Hz (plan.md §1.5 multi-rate):
  chemistry/thermal at 10–20 Hz is the plan’s own rate; the *tick* sees only
  the coupling exchange (`Exchange`), accumulated energy, never sampled.
- **Abstract mode for refineries** (§6.7): the away-plant must not probe a
  40-stage column every stretch. Mitigation: column/reactor *lumped* abstract
  self = the same unit solvers with composition stocks (cuts, not 15 species:
  lump to 4–6 pseudocomponents for abstract purposes, §6.2a) — stocks within
  the existing 1 % gate vs full (§8).

### 6.6 D6 — Determinism, multiplayer, save (must be right *now*)

These are cheap to design into G5 and expensive to retrofit — the brief’s
explicit ask. Foundation work today (solids, bond graph, one contact path,
compound bodies, mech networks) must preserve:

1. **Stream state is saveable truth, solvers are derived.** Analogous to
   solids (ARCHITECTURE §1.1: shape is truth, hulls rebuilt): a network’s truth
   is its graph (nodes/links/ports), each node’s fluid (moles, enthalpy, volume
   or level), each link’s fluid/parcels, pump/valve settings, wall damage
   (in the solid spec, SOLI), temperatures via thermal nodes. Factors, orderings,
   hints are rebuilt on load *beside the tick* (§6.5). New optional save section
   (pattern of `MECH` v16 / `SOLI`): e.g. `PIPE`, own file `save/pipes.rs`,
   version bumped once in the branch that lands it, fixtures for the previous
   version, migration in one place (LAWS 12). Parcel queues (plug flow) must
   save *exactly*: a save/load must reproduce the next 10 minutes bit-for-bit
   (the determinism test pattern of ADR-0020’s MACH).
2. **Protocol: settings are commands, fluids are replicated state.** Pump speed,
   valve opening, relief setpoint: server-authoritative commands (like
   `Setting` today) — small, reliable. Fluid state: per-network *delta* at a
   few Hz (levels, pressures, temperatures, compositions quantised), inside
   the 256 kbit/s/client budget (plan.md §5) by interest management (only
   networks near the client, coarse when far). Full compositions are *not*
   per-tick (a 15-species vector × 2,500 nodes is the budget blow-up);
   the client predicts *nothing* about fluids (prediction is for the avatar/
   held load, ARCHITECTURE §2) and interpolates gauges smoothly — a needle
   moving smoothly is honest, a predicted composition would be hidden
   knowledge (LAWS 8/10). Sensor values for G7 logic are server-side quantized
   readings (accuracy/lag as instrument data), replicated as part of the delta.
3. **Determinism rules for new solvers:** fixed iteration caps with
   *converged-or-halve-step* semantics (never “take the iterate anyway” with
   thread-dependent counts); property evaluations via `creeer_math::det`
   (libm) only; parallel property/flash evaluation summed in fixed order
   (`Sum` compensated, ADR-0009); column tear iterations capped and
   warm-started from saved state (a save/load must not change iteration counts
   on the critical path — or must record them). No wall-clock anywhere in
   rate selection (the `schedule.rs` doctrine: structure-derived cost only).
4. **Multi-rate coupling pattern is settled** (ADR-0016): slow domains answer
   every tick as *curves* (pump head curve at last flows, turbine torque
   curve), solved at the fast step’s midpoint, energy booked once on both
   sides. G5 extends `hydro`-style couplings to pumps/compressors and to
   reactor↔thermal (jacket duties via `Exchange`), it does not invent new ones.
5. **Banned-words / one-path discipline:** no `distil_*`, `refine_*`,
   `synthesise_*` functions (LAWS 7 — also the xtask banned-words gate);
   separation is `flash` over stages, reaction is `Reaction` rates, transport
   is `Tracer`. The G5 branch should *shrink* total lines by generalising
   liquid+gas networks into one stream network (§6.2) — the LAW 12 test a
   reviewer will apply.

### 6.7 D7 — Data packs G5 ships (content is data, LAWS 2)

All of the following are `.ron` data + validator rules, proving the generic
systems with a few entries before any catalogue grows (Principle 12):

- **Pseudocomponent cuts** for crude: TBP assay per crude type (geology-linked,
  §7 G5.5): each cut = {TBP range, MW, SG/API, Psat Antoine coefficients,
  viscosity blending constants, sulfur}. The geology deposit model needs an
  oil/gas trap kind (porosity/permeability/saturation horizons in a
  lithology cell — `creeer_terrain::geology::DepositKind` today models solid
  ore lenses; a trap is a *fluid saturation* field, a genuinely new deposit
  kind to design, §7).
- **Distillation-grade vapour pressures**: Antoine/Wagner fits (DIPPR) for the
  ~25 substances of G5, replacing the NASA-ΔG derivation where they disagree
  (keep ΔG path for Gibbs/equilibrium; validate both, warn on drift).
- **Activity params**: Wilson/NRTL binary pairs for the pairs players meet
  (ethanol–water, water–ammonia, methanol–water, acetone–water as a teaching
  column; acid–water systems deferred).
- **Catalysts**: Ni (SMR), Fe (Haber, promoted), Pt–Rh gauze (Ostwald), V₂O₅
  (contact), FCC zeolite, Pt reforming: active phase, support, pellet size,
  rate parameters (A, E_a as today’s `Reaction` fields, plus orders), poison
  sensitivities, sintering temperature.
- **Equipment curves**: pump head/efficiency maps (BEP, shutoff), compressor
  maps (surge/choke lines), valve Cv curves by opening, relief capacities,
  tray/packing hydraulics (FRI-type capacity correlations as data tables).
- **Materials-compatibility rows**: corrosion rates per (alloy × environment)
  pair (§1.7), polymer rows for PE variants (§1.8) feeding `MatterLaw`.

Sizes (honest): pseudocomponents + Antoine + activity ≈ medium data work;
catalysts/maps ≈ small; corrosion rows ≈ small-but-measured (sources sparse —
flag estimates as estimates, ARCHITECTURE Q4 precedent).

## 7. Candidate sub-milestones (rough slices, each a playable loop)

Order follows dependency (parts → networks → units → chains), and each slice
ends playable with its own play scene gated at worst tick ≤ 5 ms. This is a
*research* slicing for when G5 is planned in earnest (its `g5-plan.md` will
re-cut it with the user, as G3 was); sizes are S/M/L by the standards of
`docs/future-improvements.md`.

| Slice | Playable loop it unlocks | Core work (§6) | Play scene / gate | Size |
|---|---|---|---|---|
| **G5.0 Pipes, tanks and gauges by hand** | Player builds a water line: tube segments + flange bonds, a tank on legs, a hand/mech-driven pump, valves by hand, sight glass + Bourdon gauges. Fills a tank, reads level/head, throttles, watches lag, springs a weeping flange leak and repairs it by re-making the bond | D1 ports+bonds on hollow solids; ring burst capacity; save `PIPE` v1 + protocol deltas skeleton (D6); two-phase *not* yet | *waterworks*: player-built line fills tank, leak at joint drains to leak elevation, mass conserved to rounding; worst tick ≤ 5 ms | L |
| **G5.1 Gas and compression** | Air/nitrogen pipework: compressor (mech drive), intercooler coil, receiver bottle, filling a jetpack bottle (the starting outfit has none — G1.9 note). Throttle cooling freezes a wet line (hydrate/ice plug) | D2 gas path unified (replace fixed-gas network); compressor map + surge; JT via enthalpy (§6.2d); gas relief sizing | *workshop air*: compressor charges receiver to 20 bar, player reads gauges, opens tap, hears adiabatic cooling whistle; tick gate | M |
| **G5.2 Heat exchangers and the jacketed reactor** | Coil-in-shell exchanger (fouling visible over hours); jacketed stirred vessel run as a safe exothermic demo (e.g. esterification or neutralisation heating water measurably); remove jacket coolant → temperature climbs toward MTSR and the player *sees* it on the thermometer and vents via relief | D2 thermal coupling, two-phase jacket coefficients (boiling/condensing in thermal, the ADR-0010 deferral lifted); D3 catalytic rate form | *runaway*: Semenov crossing reproduced; relief lifts and caps pressure; ledgers close | M-L |
| **G5.3 Batch still → continuous column** | First a pot still (one stage + condenser: ethanol from fermented wash teaches the azeotrope wall at 95.6 %). Then a stacked tray/packing column with reboiler + reflux drum separating benzene–toluene (near-ideal, textbook-validated): cuts read off the temperature profile, reflux ratio set by a valve the player opens | D3 rigorous column; distillation-grade Psat + Wilson activity data (§6.7); tray hydraulics | *column*: 20-stage benzene/toluene split matches FUG prediction ±5 % on cut composition; column temperature profile stable; 10–20 Hz step within share | L |
| **G5.4 Air separation** | Membrane/PSA first oxygen/nitrogen for breathing bottles and welding; then the cryogenic double-effect column for liquid O₂/N₂ (turboexpander part, precool exchanger). CO₂ freeze plug if scrubber skipped; LOX handling rules learned by gauge discipline | Cryo liquid data (§6.7 — new species rows from REFPROP-validated fits), EOS fugacity near critical, JT/expander enthalpy | *air plant*: from air + power to liquid O₂ at stated specific energy (acceptance band §8); boil-off rate matches insulation data | L |
| **G5.5 Oil: trap, well, desalter, crude column** | Geology gains trap deposits (saturation field); mech-driven pumpjack/borehole into a trap cell; desalter vessel; furnace-heated crude feed (tube coil with skin-limit); atmospheric column with side draws → kerosene (lamp demo), diesel (G6 engine fuel), naphtha, bitumen (road/strip material for G2 catalog) | D2 pseudocomponents; D3 multi-draw column; two-phase feed flashing into column | *refinery mini*: 2,500-junction meshed network at 60 Hz (P5 gate) with columns running; yield vs assay (TBP) closes ±1 % | XL |
| **G5.6 Cracking and plastics** | Steam-cracker tube furnace (short, hot, dilute — residence by tube length/flow); ethylene pipe to a polymeriser autoclave; pellets → sheet/parts whose `MatterLaw` (E, yield, softening) is the player’s polymer. FCC deferred unless demanded | Polymer kinetics (chain growth as lumped species: monomer → dead chains by MW moments, §1.8); tube-furnace skin/coke state | *plastics*: PE sheet rolled from own pellets bends/breaks at table values for its measured density/MW | L |
| **G5.7 Ammonia loop and fertiliser** | SMR tubes (externally fired, G3 furnace craft) *or* electrolyser hydrogen (G4 grid); shift + CO₂ wash bottle; synthesis converter beds with quench rings, recycle compressor, NH₃ condenser + purge; Ostwald burner option → nitric acid; fertiliser bags for G9 crops | D3 flowsheet tearing (recycle); high-pressure EOS; poison/deactivation states | *ammonia*: loop reaches steady state from cold start, NH₃ draw matches equilibrium-limited per-pass conversion ±10 %; abstract-mode away-plant within 1 % (§8) | XL |
| **G5.8 Hazards pass** (can fold into each slice) | Relief/fire engineering as building skill: sized reliefs, flare stack, bunds (spill containment walls — G2 structures!), pool-fire and BLEVE consequences emerge; gas detection by smell/sound + player-built alarm bells (G7 logic later) | D4 transients (§6.4); §1.7 pool/cloud/fireball lumped models; corrosion rows | *safety*: undersized-relief heated vessel bursts at Barlow prediction ±10 %; correctly relieved twin survives same fire | M |

Explicitly **deferred beyond G5** (record in `docs/future-improvements.md` when
planned): electrolyte activity models at scale (amine scrubbing beyond a
demonstration), rigorous electrolyte/lattice chemistry for fertiliser liquors,
mechanism-level combustion kinetics, shell-element vessel stress (G10),
vacuum column (until residue coking is a measured player problem), FCC riser
hydrodynamics, polymer families beyond PE, and CFD-grade spill/jet mixing.

## 8. Validation: what “done” must prove (numbers, not adjectives)

Following LAWS 9/12 and plan.md §6, every G5 claim needs an analytic or
published oracle, stated tolerances, and a play scene. Minimum set:

| Claim | Oracle | Tolerance / gate |
|---|---|---|
| Stream properties (ρ, μ, Cp, sound speed, H) for N₂/O₂/Ar/H₂O/NH₃/CH₄/CO₂ and fuel cuts | REFPROP/CoolProp tables | ρ ±0.5 %, H differences ±0.5 % over G5 ranges; near-critical stated wider |
| Flash + Raoult/Wilson VLE; benzene–toluene bubble/dew | CRC/Antoine; `vle_tests` (exists) | bubble T ±0.3 K (after Antoine data) vs today’s 5.2 K |
| Ethanol–water azeotrope 95.6 wt % / 78.2 °C appears (cannot be crossed by column stages) | Literature azeotrope | ±0.5 wt %, ±0.5 K; column simulation asymptotes there |
| Column: benzene–toluene 20 trays, distillate/bottoms vs FUG + textbook McCabe–Thiele case | Seaderworked example | compositions ±2 % abs.; duties ±5 % |
| Haber loop steady state: per-pass NH₃ vs equilibrium at converter T,P with measured rate | Fig. §1.3 (JANAF K_p, code test exists) | ±10 % relative on per-pass; overall closure ±1 % |
| Air separation specific energy & LOX purity | Industry ranges (§1.2) | energy within stated band for the *built* flowsheet (expander vs throttle comparison is itself a test) |
| Pipe hydraulics: GGA vs EPANET textbook networks; gas p² vs Weymouth | EPANET examples (exist in tests) | heads/flows ±0.1 % |
| Water hammer spike (inertance/MoC) vs Joukowsky ρ·a·Δv | Wylie & Streeter case | peak ±10 %, period ±5 % |
| Vessel burst vs Barlow/Lamé at ring capacity | Pressure-vessel textbook case | burst pressure ±10 % (membrane model stated) |
| Relief capacity vs API 520 choked-flow formula | API worked example | ±10 % |
| Conservation: elements, mass, enthalpy/energy ledgers over 10-minute plant run and save/load cycle | `Ledger` closure (existing doctrine) | rounding-level (≤1e-9 relative) |
| Abstract (away) refinery vs full over 24 h sim | ADR-0020’s 1 % doctrine | stocks within 1 %, dry/bound events exact-time ±1 % |
| Performance: *refinery* scene (2,500 meshed junctions + columns) and *chemical plant* (100 reactors at rate) | §6.5 budgets | worst tick ≤ 5 ms, p99 ≤ 2 ms on dev machine; chemistry+thermal steps inside Exchange shares |
| Determinism: replay + save/load bit-identical over 10 min plant run; parallel vs serial properties bit-identical | Hash tests (existing pattern) | exact |

Tests drive the world through player actions where the claim is player-visible
(LAWS 12): “build a column of N trays, set reflux by the valve, sample the draw
with a sample cock; distillate is ≥ 99 % benzene and bottoms ≤ 1 %” — not
“call `column.solve()`”. Bench-only solver tests (flash, tear convergence)
remain as unit tests underneath, as today.

## 9. Open questions for the user

1. **Two-phase scope order.** G4 needs steam lines before G5 starts. Confirm
   the two-phase link law (§6.2c) is designed once in G4/G5 jointly (recommended),
   accepting G4 carries the first cost, or accept a G4-only steam hack that G5
   must rip out (violates LAW 12’s “delete the old path in the same branch”
   spirit at milestone scale)?
2. **Water hammer fidelity.** Inertance-only (pressure spikes smeared, no wave
   reflections) vs event-triggered MoC (§6.4)? Recommendation: inertance in
   G5.0, MoC only if playtests show valve-slam bursts missing. What does the
   user want to *feel*?
3. **Crude representation.** Pseudocomponent cuts per crude assay (recommended,
   §6.7) vs a fixed species slate C5–C12+residue for all crudes (simpler, less
   geological)? The assay route makes geology matter again (traps differ);
   the slate route ships sooner. Which crude diversity does the user want at
   first oil?
4. **First column fluid.** Benzene–toluene (toxic, near-ideal, textbook-rich —
   recommended for validation) or ethanol–water (safe, teaches azeotropes
   immediately, needs Wilson activity first)? Possibly both: pot still on
   ethanol first (G5.3a), column on benzene–toluene.
5. **Hydrogen route emphasis.** SMR tubes (builds on G3 furnace craft, needs
   natural gas feed) vs electrolysis (needs G4 grid scale) — or is the choice
   itself the intended gameplay (both, priced by their real energy costs)?
   Recommendation: both, no code preference.
6. **Cryogenic ambition.** Full double-effect column with turboexpander
   (correct, hard, G8-enabling) vs single-column + expander delivering
   95 % O₂ gas and LN₂, liquid O₂ deferred? G8’s demo (“liquid oxygen and
   kerosene”, roadmap) needs LOX *liquid* by G8; G5 can choose how much column
   rigour precedes it.
7. **Hazard lethality dial.** Physics decides (LAWS), but *consequence mapping*
   (injury model G9, building damage) has dials: pool-fire heat flux on players,
   vapour-cloud yield fraction (§1.7 ranges). Confirm defaults are “realistic
   mid-band, recorded as data ranges” rather than tuned for fun in G5.
8. **Instruments as progression.** Gauges/thermometers accuracy classes
   (a Bourdon gauge reads ±1.6 % FS; liquid-in-glass ±0.5 K) — accept the
   simulation of instrument error/lag as part data (recommended; it makes
   “precision is technology”, principle 13, bite in G5), or exact readings?
9. **Membrane/PSA inclusion.** Are the lumped separations (§1.2) in G5, or is
   cryogenic the only air route with an LOX-shaped hole until then? Early
   oxygen changes G6/G9 breathing gameplay; recommend PSA in G5.4a.
10. **Save-format appetite.** A `PIPE` section (§6.6) plus trap-saturation
    fields in terrain saves (§7 G5.5) raise save size measurably (parcels,
    compositions). Accept the growth with the v-fixture discipline, or cap
    parcel counts harder (stated numeric limit, §5) at some fidelity cost?

## 10. Sources

Real-world numbers and methods (§1–2), in the order a G5 ADR should re-derive
them. Code-internal sources are the crates/ADRs cited inline.

- Perry’s *Chemical Engineers’ Handbook* (McGraw-Hill) — distillation, tray
  hydraulics, heat transfer, pump/compressor practice (library reference).
- Seader, Henley & Roper, *Separation Process Principles* (Wiley) — Fenske/
  Underwood/Gilliland, McCabe–Thiele, MESH equations, inside-out solution.
- Poling, Prausnitz & O’Connell, *The Properties of Gases and Liquids*, 5th ed.
  (2001), App. A — critical constants, acentric factors, Rackett parameters
  (already the source of `creeer_chem/src/real.rs`).
- Gary, Handwerk & Kaiser, *Petroleum Refining: Technology and Economics* —
  CDU/VDU/FCC/reforming operating ranges and yields; summary at
  <https://en.wikipedia.org/wiki/Petroleum_refining>.
- Fractional distillation and reflux practice:
  <https://en.wikipedia.org/wiki/Fractional_distillation>.
- Air separation (Linde double-effect column, energy):
  <https://en.wikipedia.org/wiki/Air_separation>.
- Haber–Bosch (K_p(T), 150–300 bar, 400–550 °C, recycle/condensation):
  <https://en.wikipedia.org/wiki/Haber_process>.
- Steam reforming (SMR + shift + PSA conditions):
  <https://en.wikipedia.org/wiki/Steam_reforming>.
- Ostwald process (Pt–Rh gauze, ~900 °C):
  <https://en.wikipedia.org/wiki/Ostwald_process>.
- Contact process (V₂O₅, double absorption):
  <https://en.wikipedia.org/wiki/Contact_process>.
- Water hammer / Joukowsky / method of characteristics background:
  <https://en.wikipedia.org/wiki/Water_hammer>; Wylie & Streeter,
  *Fluid Transients in Systems* (textbook).
- Cavitation / NPSH: <https://en.wikipedia.org/wiki/Cavitation>.
- EPANET (GGA as implemented in `pipes/liquid.rs`):
  <https://en.wikipedia.org/wiki/EPANET> and US EPA EPANET documentation via
  <https://www.epa.gov/water-research/epanet>.
- NASA CEA equilibrium program and data (already vendored with licence):
  Gordon & McBride, NASA RP-1311 (1994); `github.com/nasa/cea` as recorded in
  ADR-0013.
- CoolProp / REFPROP property validation targets: <https://coolprop.org>,
  NIST REFPROP (property oracle for §8).
- DWSIM rigorous flowsheet algorithms (reading reference, do not copy code —
  licence): <https://dwsim.org>. Cantera design reference:
  <https://cantera.org>.
- IAPWS formulations (water/steam properties, already used in `real.rs`):
  <http://www.iapws.org>.
- API RP 520/521 (relief sizing) and ASME BPVC VIII (vessel membrane rules) —
  standards to implement as formulas + data in the G5 ADR.
- Factorio’s fluid-system rework rationale (legibility at scale):
  <https://factorio.com/blog/> (FFF series; cite the specific fluid post in
  the G5 ADR when re-surveyed).

## 11. Risks and what foundation work must get right *now*

1. **The stream-state generalisation (D2) is the rewrite risk.** If G4’s steam
   work or G3’s furnace gas handling hard-codes “one fixed fluid” further
   (new `Liquid` copies, gas-only hacks), G5 pays twice. Foundation rule to
   adopt in G3/G4 reviews: any new fluid code must carry composition +
   enthalpy, or record itself in `docs/future-improvements.md` as the thing
   G5 generalises.
2. **Hollow solids and ports (D1)** must survive the wave-3 shape model
   (ARCHITECTURE §1.1–1.4): a tube is a `SolidBody` with `wall > 0`; port datums
   belong in the spec/save beside external bonds from the start, or G5
   retrofits the save format twice.
3. **Pressure as a structural load** on shells (§6.1) must not be designed out
   by the beam-only FEA (shells deferred to G10): the ring-capacity interim
   needs a load channel in the structural tick now.
4. **Save/protocol hooks (D6)** — network identity (stable ids across saves),
   parcel-exact truth, setting commands — are free now (new sections) and
   painful later (migration of live worlds).
5. **Two-phase heat transfer in `creeer_thermal`** is the ADR-0010 deferral
   whose lifting unblocks both G4 steam and G5 columns; schedule it as shared
   G4/G5 work, not G5 alone.
6. **Performance headroom (P5)** should be measured on a *player-like* meshed
   refinery network during G4 (steam/water meshes are the testbed), not
   discovered in G5.5.

*End of research document. No code was changed for this research; no cargo was
run (read-only brief).*




# G3.2a research — fire, charcoal, kilns, hearths and bellows

- **Status:** research only. No code in this branch, no build run (read-only brief).
  A later engineering agent implements from §8; the numbers in §2 and Appendix B are
  the acceptance bands its tests must hit.
- **Scope (brief `research-g3-fire-and-heat.md`):** combustion of wood and charcoal
  (energy content, burn rate vs airflow, flame/ember temperatures); making charcoal
  (clamp/mound and pit methods, yields, times); hearths; clay and stone kilns and
  furnaces (wall conduction, insulation, refractory limits); bellows, hand and
  water/shaft driven (volume per stroke, pressure, how airflow raises temperature);
  heat transfer to a crucible or workpiece (conduction, convection, radiation;
  blackbody glow colour vs temperature). Prior work in games, engines and papers.
  Mapping onto `creeer_thermal` (ADR-0010), `creeer_chem` (ADR-0013),
  `creeer_fluids` (ADR-0014), `creeer_mech` / sim mech world (ADR-0012/0045/0049),
  and render glow. Say exactly what is simulated per tick and what is lumped (§5.6).
- **Authority:** `LAWS.md` overrides this document. In particular: law 1 (one kind
  of matter), law 2 (materials are complete data), law 3 (mass/momentum/energy
  conserved), law 5 (contact → forces → material responds), law 6 (player acts only
  through body), law 7 (activities are names for outcomes, never code — there is no
  "make charcoal" function, mode or recipe), law 8 (no hidden knowledge: no
  progress bars, no temperature readouts in survival), law 10 (deterministic),
  law 11 (fast and real together), law 12 (adapt prior work, tests play the game).
- **G3 context:** `docs/milestones/g3-plan.md:49-53` (G3.2 outlined: fire and
  charcoal hearth / clay-stone kiln; bellows hand-pumped or shaft-driven raising
  temperature via real airflow; crucible melting and carbothermic reduction with
  visible blackbody glow, poured into moulds). This document is G3.2**a** (heat
  source). Melting/pouring/moulds are G3.2b and only bounded here (§8 step 8).
- **Method:** every claim about *this* code was verified by reading the file at the
  cited `path:line` on this branch. Every external number is either (a) fetched
  this session from the cited URL, (b) in a source already cited in a repo ADR or
  data row, or (c) derived in Appendix B from stated inputs. Fetch failures are
  recorded in §11.4 rather than papered over.

## 0. Decisions this research recommends (read this first)

1. **No fire system.** Build one generic *reaction volume*: a lump of gas
   (`creeer_chem`, moles + enthalpy at ~1 atm) exchanging air, heat and exhaust
   with its surroundings, plus fuel lumps (existing solids/`Bulk`) that dry,
   pyrolyse and oxidise in it. A hearth, a charcoal clamp, a pottery kiln and a
   forge are arrangements of matter around such a volume — never entity types,
   never a state machine (`lit → burning → done` is banned by law 7).
2. **Temperature is never prescribed.** Gas temperature comes out of the chem
   enthalpy balance and out of heat losses to wall/workpiece thermal nodes
   (§5.3). The existing structural-fire curve (`iso_834`, `FIRE_CONVECTION`) is
   for buildings in a room fire (ADR-0010) and must not be reused as a hearth
   temperature. MemberHeat's pattern (fixed-temperature fire node,
   `crates/creeer_sim/src/heat.rs:172`) is the *shape* to copy, with the fixed
   node replaced by a computed gas node.
3. **Airflow is the control the player actually holds.** Burn rate is capped by
   oxygen supply (§2.6): complete combustion of 1 kg charcoal needs 11.5 kg air
   (9.6 m³); of 1 kg oven-dry wood about 5–6 kg air. A hand bellows delivering
   ~300 L/min therefore caps charcoal burn at ~1.9 kg/h (~17 kW chemical) — the
   right order for a forge. Temperature peaks at modest excess air and *falls*
   with too much air (dilution) or too little (CO, smoke, unburned volatiles).
   That curve must emerge from the lumped balance, and the test in §8 step 3
   sweeps airflow to prove it.
4. **Charcoal is pyrolysis without enough oxygen, nothing more.** Wood heated
   past ~270–280 °C decomposes exothermically (FAO ch. 4); under inert cover it
   leaves char. Yield and fixed-carbon content are set by final temperature:
   42 % mass yield / 68 % fixed C at 300 °C, 33 % / 86 % at 500 °C, 30 % / 92 %
   at 700 °C (FAO Table 4, oven-dry basis, before the wood burned to heat the
   charge). A clamp that leaks air burns part of its charge to ash and leaves
   cold spots as brands — both must emerge from leak area, not from a timer.
5. **Bellows are a variable-volume chamber driven by matter, not a new machine
   kind.** Two boards, a leather bag, a nozzle: volume from board pose, pressure
   from hand force / board weight / shaft crank through the *existing* grip and
   drivetrain couplings, flow through a nozzle orifice law. Shaft drive loads the
   shaft by virtual work, `τ = Δp · dV/dθ` (the Cam pattern,
   `crates/creeer_sim/src/mech_world/work.rs:136`). Recommended over a special
   `MechKind::Bellows` (§6.4 gives the rejected alternative and why).
6. **Heat gets to the workpiece mostly by radiation above ~900 K.** At 1200 K a
   black surface emits 117 kW/m²; natural convection is ~10 kW/m² at ΔT 1000 K.
   Conduction matters through the crucible wall (worked example §2.7: ~0.4 kW for
   a clay crucible at Δp 200 K). The link set already exists
   (`creeer_thermal::Link::{Conduction, Convection, Radiation, Conductance}`,
   `crates/creeer_thermal/src/network.rs:33`); what is missing is per-solid
   temperature state in the player loop (§4.2).
7. **Glow is an instrument, not decoration.** Blackbody colour from real
   temperature above the Draper point (~525 °C / 798 K, `docs/art-style.md:116`)
   is exactly the feedback law 8 allows: the player *sees* temperature. Replace
   the ad-hoc sandbox ramp (`crates/creeer_client/src/physics_view.rs:313`) with
   Planck→sRGB × `ε·σ·T⁴` strength, driven by replicated temperature (§5.7).
8. **Per tick vs lumped (the perf answer):** every 60 Hz tick — shaft angle,
   board pose, swept air volume: analytic `O(1)`. At 10 Hz beside the tick —
   one gas-parcel equilibrium per active hearth, fuel-lump dry/pyrolyse/oxidise
   rates, one thermal-network step. Sleeping when cold and sealed. Budget
   arithmetic in §5.6: 16 active hearths cost < 0.05 ms/tick projected, because
   ADR-0013 already measured 500 warm-started furnace equilibria at
   0.13 ms per 0.1 s.
9. **Times are hours. That is the design problem, not a tuning detail.** Real
   clamp carbonisation is days (FAO: village mound cools in 2–3 days after
   several days burning; large pits 20–30 days + ~40 days cooling). A miniature
   clamp at player scale can finish in ~6–12 h of simulated time. Creëer has no
   sleep/time-warp for the player loop yet. §7 and open question Q1 put the
   choice to the user; this document recommends real time + small clamps +
   useful work meanwhile, and forbids silently time-lapsing gameplay heat
   (ADR-0010's time-lapse is sandbox-only).
10. **First slice is deliberately narrow:** forge hearth + hand bellows + one
    charcoal clamp, proven by a scripted play scene. Pottery kiln and shaft
    bellows follow on the same primitives. Slag, tar condensation, CO poisoning
    and player burn injury are deferred with entries (§10.3), not stubbed in code.

## 1. Scope, non-goals and law mapping

### 1.1 In scope for G3.2a

| # | Outcome the player sees | Physical content |
|---|---|---|
| a | An open wood fire that dies, smokes, or roars depending on wood moisture, piece size and air | Drying, pyrolysis gas burn, char oxidation in a gas lump (§5) |
| b | A charcoal clamp (stack, cover, vents, tend, seal, cool, open) yielding lump charcoal solids + brands + ash/fines `Bulk` | Pyrolysis under restricted air; leak area = uncovered surface (§7.2) |
| c | A forge hearth whose charcoal bed gets hotter with bellows work and cools when pumping stops | Airflow-capped oxidation, bed temperature from enthalpy balance (§2.6, §6) |
| d | A workpiece/crucible in the bed visibly heating through blackbody colours to a working glow | Radiation-dominated links, conduction through crucible wall (§2.7) |
| e | A clay/stone kiln enclosure that holds heat, loses it through walls and flue, and fails if overheated | Wall conduction nodes, buoyant draft, refractory limits (§2.4, §7.3) |
| f | Shaft-driven continuous blast (waterwheel/windmill via existing mech) freeing hands | Crank-driven chamber, torque by virtual work (§6.3) |

### 1.2 Explicitly not G3.2a (boundaries, so the slice stays small)

- Melting metal, moulds, pouring, bloomery reduction: G3.2b. Step 7 (§8) only
  proves a crucible *reaches and holds* a temperature with a representative
  charge enthalpy. No liquid metal bodies.
- Steam, boilers, blown engines: G4 (plan.md roadmap). The gas lump here is at
  ~1 atm, open or lightly drafted; pressure vessels are a different coupling.
- Player health from heat/CO/smoke: G9 survival. G3.2a emits the physical fields
  (radiant flux at the body, exhaust composition); *sensing* them is G9.
- Weather: gusts and wind field are deferred (`docs/future-improvements.md`,
  Fluids: "Currents and a wind field (uniform wind only)"). Chimney draft in
  G3.2a is buoyancy from the game's own `Surroundings` air (`sky.wind` may be
  zero; draft must work at zero wind).
- Fine pyrolysis chemistry (tar species, acetic acid, methanol as tracked
  species): lumped into one volatile stream with an element-balanced proxy
  (§5.2, Q2). Tar/oil recovery is a later chem milestone.

### 1.3 Law mapping (checked against `LAWS.md`)

| Law | Consequence for this design |
|---|---|
| 1 one matter | Logs, charcoal lumps, clay wall chunks, boards, leather: all `SolidBody`/`Bulk` with a material id and now a temperature node. The clamp cover is `Bulk` earth + solids. No `Hearth`, `Kiln`, `FuelBed` entity types in world truth; a reaction volume is a *derived registry* (§5.1), rebuilt from matter in contact, like FEA sections are derived (ARCHITECTURE §1.5). |
| 2 data, no constants | All fuel numbers are pack fields per material: moisture/proxy composition, HHV, pyrolysis yield vs final T, ignition/pyrolysis temperatures, char oxidation kinetics, refractory limit (§8 step 0, Appendix C). Code holds only laws (equations) and fitted *process* constants, labelled as ADR-0048 does. A made-up-material test must run a fake fuel through the whole path (§8). |
| 3 conservation | Every step books: elements (C/H/O/N/ash in = char + gas + ash, via chem `System`), mass (solid ↔ gas ↔ `Bulk`), energy (fuel chemical → gas enthalpy → thermal links → exhaust enthalpy). Reuse `creeer_network::Ledger` pattern; tests close ledgers to rounding, as thermal does (ADR-0010: 2·10⁻¹⁴). |
| 5 contact chain | Ignition help (future bow-drill) is friction power at a contact heating a fuel node — the contact path already delivers energy to matter (`apply_contact` family). Lighting a hearth is carrying a hot ember solid into the bed. No `ignite()` verb. |
| 6 body only | Player pumps bellows by gripping the handle board and moving hands; tends vents by opening/closing cover solids by hand; carries charcoal by grip. Shaft drive is machines pushing matter. No keys that directly set airflow or temperature. |
| 7 outcomes, not code | No functions named for activities; the banned-words gate (`xtask/src/banned/scan.rs` scans Rust identifiers only) must stay clean for new code — proposed names in §8 avoid the banned parts. Registry kinds are physical: gas lump, fuel lump, chamber. |
| 8 no hidden knowledge | Feedback is glow colour, smoke colour/density, crackle, wall radiant feel is *not* shown (no HUD). No "% carbonised", no temperature numbers in survival. Debug heatmap exists only on creative/test (`crates/creeer_render/src/heatmap.rs:1` engineering overlays). |
| 10 determinism | `f64`, `creeer_math::det` trig/exp, fixed iteration counts, id-sorted lump traversal (ARCHITECTURE §1.3 determinism rules). Gas equilibrium warm-started from last step (ADR-0013) — deterministic given the same step sequence. |
| 11 fast + real | Budgets in §5.6. No CFD, no voxel diffusion grid. Lumped where lumping is the proven method (SINDA/TRNSYS class, ADR-0010). |
| 12 adapt first | §3 surveys games/engines/papers; §4 reuses ADR-0010/0013/0014/0045 machinery rather than inventing. |

## 2. The real thing

Numbers below are for temperate softwood (spruce/pine — the game's species,
`data/materials/engineering.ron` `spruce_green`/`pine_green`/`spruce_c24`) unless
stated. Conversions: 1 MJ/kg = 1 GJ/t. Air at 20 °C, 1 atm: ρ ≈ 1.20 kg/m³.

### 2.1 Wood as fuel: composition, moisture, heat content

Dry wood (softwood, typical): cellulose ~40–45 %, hemicellulose ~25–30 %,
lignin ~25–30 %, extractives + ash 1–2 %. Elemental (oven-dry): C ~50 %,
H ~6 %, O ~43 %, N ~0.1–0.3 %, ash 0.3–1 % (bark higher). A usable proxy formula
per kg oven-dry wood is `CH₁.₄₄O₀.₆₂` + ash (molar: C 41.7 mol, H 60 mol,
O 25.8 mol per kg) — implementer fits species rows to this, not to a molecule.

Heating values (dry basis): higher heating value HHV ≈ 18–20 MJ/kg softwood
(lignin-rich/bar k higher); lower (net) LHV ≈ 17–18 MJ/kg dry. Charcoal:
HHV 29–36 MJ/kg by fixed-carbon content — FAO Table 7 samples: 29.9–35.6 MJ/kg
oven-dry basis (`https://www.fao.org/4/x5328e/x5328e0b.htm` §10.1.5, fetched).
Rule of thumb worth encoding in tests: `1 kg charcoal ≈ 1.65 kg air-dry wood
(15 % moisture) ≈ 2.5 kg green wood ≈ 7260 kWh` heat (FAO Table 2, same URL
set, ch. 1: `x5328e02.htm`). That is an *energy* equivalence; temperature is a
power/airflow question (§2.6), which is why charcoal in a forced bed is hotter
than wood in an open fire on the same energy.

Moisture is the first-order variable. Repo green woods carry sapwood moisture
120–160 % and heartwood 30–50 % (dry basis) for spruce/pine
(`data/materials/engineering.ron:484` comment). Net heat per kg *as charged*
(Appendix B.1, evaporating fuel moisture at 2.44 MJ/kg water, HHV_dry 19 MJ/kg):

| Moisture (dry basis) | Water fraction of wet mass | Net heat (MJ/kg wet) | Behaviour in a fire |
|---|---|---|---|
| 0 % (oven dry) | 0 | 19.0 | Reference dry fuel |
| 15 % (air-dry seasoned) | 13 % | 16.2 | Normal firewood |
| 30 % | 23 % | 14.1 | Slow start, steam smoke |
| 50 % | 33 % | 11.9 | Hissing, weak flame |
| 100 % (fresh sapwood) | 50 % | 8.3 | Hard to keep alight open |
| 150 % | 60 % | 6.1 | Mostly steam until dried by neighbours |

Drying is not free in time either: heating wet wood to 100 °C and evaporating
its water costs ~2.7 MJ per kg of water (sensible + latent + superheat to stack
temperature). In a clamp this energy is paid by burning part of the charge
(FAO ch. 4: green wood 40–100 % total water on oven-dry weight; seasoned
12–18 %). Design consequence: per-lump moisture state is mandatory, seasoned
vs green must play differently with zero special cases. Repo `Bulk` already
carries temperature + specific heat (`crates/creeer_sim/src/items.rs:137`);
solids do not (§4.2) — G3.2a adds it.

Thermal landmarks for wood (spark/ember ignition in air, minutes scale):

- ~100 °C: free water gone (surface drying front).
- ~200–300 °C: hemicellulose/cellulose pyrolysis begins; FAO: spontaneous
  breakdown from ~270–280 °C, exothermic, self-sustaining to ~400 °C with no
  external heat (ch. 4, `x5328e05.htm` §4.1).
- ~300 °C: repo data `decomposes: Some("300 °C")` for all woods
  (`engineering.ron:278` spruce_c24, `:520` spruce_green) — reuse as the
  pyrolysis-onset field's current value, refine per species in step 0.
- Piloted ignition (flame present): surface ~300–350 °C with gas-phase flame
  above; autoignition ~450–600 °C depending on piece size/airflow. These are
  *outcomes* of surface heat flux vs pyrolysis gas flux in the lumped model,
  not thresholds to hard-code as events — the gas lump either sustains flame
  burn (volatiles + O₂ reacting) or it does not (§5.2).

Charring of a log surface under fire exposure follows the structural-fire
rule already cited in repo data (EN 1995-1-2, `engineering.ron:291` sources):
one-dimensional char rate β₀ ≈ 0.65 mm/min for softwood (density-dependent,
0.5–0.8), with a zero-strength layer behind the char line. At player scale a
30 cm log therefore needs ~3–4 h of sustained fire exposure to char through —
the right order against clamp times (§2.3). The lumped model (§5.2) should
reproduce β within ±30 % by surface-node kinetics; that is a validation target,
not an input.

### 2.2 The open hearth and forge hearth

Geometry people actually use (pre-industrial to present-day forge):

1. **Open hearth:** fuel on ground/stones, air from all sides, flame — 80 %
   of heat up the flue-less plume. Cooking efficiency 3–5 % (FAO ch. 1).
   Bed surface ~600–900 °C in the flame zone, glowing char pockets to
   ~1000 °C locally where air reaches.
2. **Forge hearth:** raised stone/clay hood with a tuyere (nozzle) blowing into
   a charcoal bed under the workpiece; hood flue draws smoke. Bed core with
   blast: 1100–1300 °C is routine for welding heats (~1200–1300 °C for iron,
   1100–1150 °C for steel); a water-quench trough and slack tub sit beside it.
   Without blast the same bed idles at 600–800 °C — the player-visible effect
   of pumping, and the §8 step-3 test curve.
3. **Bloomery/hearth furnace:** shaft of clay/stone ~0.5–1 m, tuyeres at the
   bosh, ore + charcoal charged from top, bloom extracted at the front.
   Working zone 1100–1250 °C (iron does not melt; it forms a solid bloom in a
   liquid slag). Tylecote, *A History of Metallurgy* (1976), basin/bloomery
   chapters — archive record fetched:
   `https://archive.org/details/historyofmetallu0000tyle`. G3.2b's problem;
   G3.2a must reach its bed temperatures with a hand/shaft blast.

Natural draft (no bellows) is buoyancy: for a flue of height H with hot gas at
T_h and ambient T_a,

```
Δp_draft = g·H·(ρ_a − ρ_h) ≈ g·H·ρ_a·(1 − T_a/T_h)      [Pa]
```

Example: H = 2 m hood, T_h = 800 K, T_a = 288 K, ρ_a = 1.225 kg/m³ →
Δp ≈ 9.81·2·1.225·(1−288/800) ≈ 15 Pa. Through a 0.02 m² opening with loss
coefficient ζ≈2: v = √(2Δp/(ζρ)) ≈ 5 m/s hot → Q ≈ 100 L/s ≈ 0.12 kg/s air →
O₂-capped charcoal burn ≈ 0.6 kg/h ≈ 5 kW. That is a cooking fire, not a forge.
Hence bellows: 0.5–2 kPa, i.e. 30–100× natural draft pressure. (Appendix B.2.)

### 2.3 Making charcoal: clamp (mound) and pit

Chemistry (FAO ch. 4, `https://www.fao.org/4/x5328e/x5328e05.htm`):

1. Dry to 100 °C (endothermic; paid by burning some charge or external fire).
2. Heat dry wood to ~280 °C (still endothermic, external heat).
3. Pyrolysis: exothermic decomposition → charcoal + H₂O vapour + methanol +
   acetic acid + tars + non-condensable gas (H₂, CO, CO₂; plus N₂ from admitted
   air). Self-heating to ~400 °C unaided.
4. Drive off tars by further heating: final temperature sets yield/quality:

| Final T | Fixed carbon | Volatiles | Char yield (oven-dry wood) |
|---|---|---|---|
| 300 °C | 68 % | 31 % | 42 % |
| 500 °C | 86 % | 13 % | 33 % |
| 700 °C | 92 % | 7 % | 30 % |

(FAO Table 4.) Good commercial charcoal ≈ 75 % fixed C → final T ~500 °C;
optimum balance vs friability 450–500 °C. Ash 0.5–5 % (bark/earth pickup);
bulk density as-received 200–330 kg/m³, lump pieces 130–160 kg/m³ for conifer
charcoal from high-T earth kilns (Swedish kiln, FAO ch. 6 §6.6). Charcoal
reabsorbs moisture to 5–15 % in storage (FAO §10.1.1) — lumped `Bulk`/solid
moisture again, cheap to include, visible in burn behaviour.

**Earth mound / clamp (village type, FAO ch. 6 §6.2, `x5328e07.htm`):**
clear/level ~6 m circle; crossed-log grate ~10 cm dia forming a 4 m base;
wood stacked vertically (long pieces ≤2 m to centre pole, short to periphery),
gaps packed; cover = leaves/straw layer + 10–20 cm earth/sand (low-shrinkage
loam; plastic clay cracks — a *data* property: cover material shrink/crack
conductance); 6–10 base air inlets, ~20 cm top smoke hole; light from top with
burning wood/charcoal; operator feels cold/hot spots on the cover and opens/
closes base vents (never show red heat at a vent — close it); smoke goes dense
white → bluish → clear as the burn completes; seal all openings, cool 2–3 days
(small mound), open ~100 L water at hand for flare-ups. Yield good practice:
1 t charcoal from 4 t air-dry wood; common 1 t from 6 t (i.e. 17–25 % overall
on air-dry charged mass, against 33 % theoretical on oven-dry because the
charge also pays drying + heating + leaks). Burn time: days for the 4 m
mound; the Swedish improved kiln (100–250 m³, external chimney, circular plan)
ran 6 days carbonisation + 10 days cooling in a 24-day cycle at ~550 °C
(FAO §6.6). Casamance (reverse-draft chimney) states: heat to 100 °C,
dehydrate 100–120 °C, exothermic from 270 °C reaching 500–700 °C (FAO §6.3).

**Earth pit (FAO ch. 5, `x5328e06.htm`):** pit dug in deep loam (typical small
3 × 1.2 × 1.2 m; large 30 m³ holding 26 m³ charge); crib of logs on floor for
gas flow; lit at one end, burn progresses end-to-end (20–30 days large pit),
cover sinks as charge shrinks to 50–70 % volume, cracks sealed continuously;
cool ~40 days large; unload separating brands (uncarbonised) and ash.
Ratio fuelwood:charcoal 4.5:1 for the Guyana large pit (27–28 t charge → 6 t
charcoal per 82-day cycle). Miniature pits ≤1 m³: fire at bottom, fill, cover
20 cm leaves + 20 cm earth, openable in ≤2 days — the player-scale precedent
for G3.2a's first clamp (§7.1 sizes the game version from this).

Failure modes that must emerge, not be scripted (FAO ch. 5–6):

- Air leak → local burn to ash (white/grey fines, hole in charge).
- Cold spot → brand (wood merely torrefied/dried, still brown, must be
  re-charged or burned as firewood).
- Wet wood / rain on cover → acid washback, high volatiles, smoky charcoal.
- Opening hot → charcoal ignites in air (the 100 L water; in-game: opened
  clamp with hot lumps + air class (§5) flares — emergent from O₂ admission).
- Cover cracks on drying → leak conductance grows unless player patches with
  earth by hand (cover material shrinkage data; §7.2).

Labour scale check (for player-experience §7): Guyana pit crew of five,
22.5 man-days to dig/charge/cover/discharge + 8 man-days tending per 6 t
batch. A 200 kg-wood miniature clamp is proportionally ~1–2 h of player work
plus tending visits — matches the plan's ~1–2 min per log/cog methodical pace
only if pieces are player logs, not a pallet. Fine.

### 2.4 Kilns and furnaces: walls, insulation, refractory limits

Forms for G3.2a (all player-built from matter; no kiln entity):

- **Pit kiln / clamp kiln** for charcoal (§2.3) — walls are earth cover, the
  insulation is the charge itself + earth. Peak ~500–700 °C inside.
- **Pottery kiln:** clay/stone chamber, firebox below or beside, flue hole(s):
  earthenware fires 800–1000 °C, stoneware 1200–1300 °C, with a soak at peak.
  Rice, *Pottery Analysis: A Sourcebook* (2nd ed. 2015) — archive record:
  `https://archive.org/details/pottery-analysis-a-sourcebook-rice-prudence-2nd-ed-2015`.
  Heating over 12–36 h for a small kiln load is typical historically (slow
  candling through water smoking 100–200 °C and quartz inversion 573 °C).
- **Lime kiln:** limestone → CaO + CO₂, calcination equilibrium at 1 atm CO₂
  ≈ 880–900 °C (repo chem validates 1160 K ≈ 887 °C at 1 atm CO₂, ADR-0013
  table); practical kilns run 900–1000 °C hot zone for days. G3.2b+/chem, but
  the heat source is the same hearth lump — note the calcination is
  *endothermic* (~178 kJ/mol CaCO₃ = 1.78 MJ/kg) and will pull gas temperature
  down in the lumped balance if the charge is inside it. Good future test.
- **Crucible furnace:** small clay/stone enclosure, crucible in the fuel bed,
  bellows blast (§2.5–2.6). Copper melts 1084 °C; working pour 1150–1200 °C.
  Bronze similar. Iron bloomery hot zone 1100–1250 °C (§2.2).

Wall heat loss (conduction, the design equation):

```
Q_wall = k(T̄) · A · (T_in − T_out) / L        [W]
```

with `k` from material data (repo values: spruce 0.13–0.25 W/m·K,
concrete 0.6–1.95, granite 1.9–2.9 `engineering.ron:270,311,417`; fired clay
brick ~0.6–1.0, fireclay ~1.0–1.5 — step 0 adds rows with sources).
Worked (Appendix B.3): 2 m² wall area, ΔT 900 K:

| Wall | k (W/m·K) | L (m) | Q loss |
|---|---|---|---|
| Clay brick | 0.8 | 0.20 | 7.2 kW |
| Clay brick thin | 0.8 | 0.10 | 14.4 kW |
| Granite/stone | 2.5 | 0.30 | 15.0 kW |
| Earth cover (clamp) | 0.5 | 0.30 | 3.0 kW |

Stone is a *worse* insulator than clay brick at equal thickness and adds
thermal-shock risk (below). A kiln that must hold 1200 °C against 7–15 kW wall
loss needs a 10–30 kW fire — bellows territory, not open-fire territory. This
is why "clay or stone kiln" in the plan is a real player choice with different
fuel bills, emerging from `k` data alone.

Refractory limits (hard ceilings where matter softens, slumps or spalls;
encode as material data, fail by leak/collapse through existing strength-at-T
and bond machinery, §7.3):

| Material | Practical hot-face limit | Failure physics to encode now |
|---|---|---|
| Unfired clay / earth cover | ~500 °C (dries, cracks, shrinks) | Shrinkage crack → leak conductance (clamp cover) |
| Fired clay brick / earthenware | ~1000–1100 °C softening/slump onset | Strength-at-T → 0 (existing curves pattern, `engineering.ron` steel/concrete) |
| Fireclay brick (aluminosilicate) | ~1300–1400 °C service | Same, higher curve |
| Granite | melts 1215–1260 °C (repo `granite` row, `engineering.ron:423`); **quartz α→β inversion at 573 °C** with ~1 % volume jump → spalling/cracking on every heat/cool cycle through 573 °C | Inversion damage accumulator per cycle (data field); reason stone kilns are built thick and fired slow |
| Limestone | calcines from ~825 °C (equilibrium 887 °C at 1 atm CO₂) → crumbles to CaO + loses strength | Chem decomposition when in hot gas (G3.2b); for G3.2a: strength-at-T falls, CO₂ gas load if modelled |
| Green wood | pyrolyses 270–300 °C (§2.1) | Char layer rules; a wooden kiln form is fuel, not structure |

Thermal shock: a wall solid heated on one face develops gradient stress
σ ~ E·α·ΔT_grad/(1−ν) schematically; lumped to one node this is invisible, so
G3.2a splits thick wall solids into 2 thermal nodes (hot/cold face, §5.4) and
applies a *gradient* damage rate from data (`thermal_shock_k`, K across the
split) feeding bond damage (ADR-0059). Full thermo-mechanical FEA is deferred
(§10.3) — but the node split is cheap and makes 10 cm vs 30 cm walls crack
differently, which players will notice.

### 2.5 Bellows: geometry, volume per stroke, pressure

Types in historical order, all the same physics (variable chamber + nozzle +
non-return path):

1. **Hand wedge bellows (forge):** two boards hinged at the nozzle end,
   leather bag between, handles at the free end. Volume is a wedge integral:
   `V ≈ (1/3)·W·L·h_tip` max (W width, L length, h_tip opening at handle end;
   more precisely the integral of the linearly-varying gap). Typical forge
   bellows: L 0.6–0.9 m, W 0.3–0.45 m, h_tip 0.15–0.25 m → V_max ≈ 9–30 L,
   *delivered* per stroke (inlet valve timing, bag dead volume, incomplete
   closure) ~40–70 % → **5–18 L/stroke**. At a sustainable 20–30 strokes/min
   (one arm, or foot treadle): **100–500 L/min**. Worked mid-case §B.4.
2. **Double-action / great bellows with reservoir:** second chamber weighted
   with stones/boards smooths flow between strokes; continuous blast matters
   more than peak (bed temperature sags on every pause otherwise — emergent
   in §5, and the reason shaft drive is a progression unlock).
3. **Water-powered:** waterwheel → crank/cam → bellows boards (medieval
   bloomery/forge standard; Agricola, *De re metallica* (1556), books on
   smelting/furnaces — archive record fetched:
   `https://archive.org/details/deremetallica50agri`), or the **trompe**
   (falling water entrains air in a shaft, no moving parts, Δp from water head
   ~10–30 kPa possible but volumes large and wet). G3.2a implements crank
   drive (§6.3); trompe deferred (§10.3) — it needs a water path the fluids
   crate does not yet expose to matter (§4.3).
4. **Piston/cylinder blowers** (later, e.g. East Asian double-acting piston
   bellows): same chamber law with V(θ) = A·stroke·(1−cosθ)/2. The generic
   chamber (§6) must accept any V(pose) — wedge integral or piston formula is
   geometry of the built parts, not code branches.

Pressure: board force balance (quasi-static, air inertia negligible at these
flows):

```
p_chamber ≈ (F_hand + m_board·g + m_weights·g) / A_eff        [Pa]
```

A_eff ≈ board area × ~0.6 (pressure centre of a wedge). Hand push 100–200 N on
0.15 m² effective → **0.7–1.3 kPa**. A 30 kg stone on a great-bellows top board
(0.3 m²) → ~1.0 kPa. Human mechanical power is *not* the limit: pneumatic
power `p·Q` at 1 kPa × 300 L/min (0.005 m³/s) = **5 W**; even at 30 % pump
efficiency the arm supplies ~15–20 W. The bellows' job is oxygen *throughput*,
not energy — a point players grasp instantly when the bed roars under pumping
and sags when they stop to wipe sweat (in-game: stop to do something else).

Flow is set by the nozzle/tuyere orifice against chamber pressure:

```
Q = C_d · A_nozzle · √(2·Δp/ρ)        [m³/s],   C_d ≈ 0.6–0.65 sharp tube
```

Worked: Δp = 1 kPa, nozzle Ø 20 mm (A = 3.1×10⁻⁴ m²), ρ = 1.2 →
v ≈ 24 m/s (with C_d), Q ≈ 460 L/min. Ø 12 mm → ~170 L/min at same pressure.
Nozzle size is thus a *player-built* tuning knob (clay tuyere bore), and the
chamber pressure rises if the player pumps faster than the nozzle passes —
resisting the hand grip (existing grip force limits, ADR-0036) or stalling a
crank (drivetrain torque). Emergent both ways (§6.2).

Shaft budget check (repo numbers): crank peak human power 180 W, stall 40 N·m
(`crates/creeer_sim/src/mech_world/work.rs:7`); a small waterwheel via
`MechKind::Blades` in water gives order 100–500 W at the shaft. Bellows needs
~20–60 W shaft power at the crank (pneumatic 5–15 W ÷ linkage efficiency) —
comfortably inside a G3.1 drivetrain with gearing 2–4×. §8 step 6 tests the
torque trace, not just the airflow.

### 2.6 Combustion vs airflow: burn rate and temperature ceiling

Stoichiometry (complete combustion, air 23.2 % O₂ by mass):

| Fuel | Reaction (lumped) | Air needed | Air volume (20 °C) |
|---|---|---|---|
| Charcoal carbon | C + O₂ → CO₂ | 11.5 kg/kg | 9.6 m³/kg |
| Dry wood proxy CH₁.₄₄O₀.₆₂ | + 1.05 O₂ → CO₂ + 0.72 H₂O (per C mol) | ~6.2 kg/kg (5.1–6.2 by proxy) | ~5.2 m³/kg |
| Volatile gas (CO) | CO + ½O₂ → CO₂ | 2.46 kg/kg CO | 2.05 m³/kg |

(Appendix B.5 derives each from molar masses — no lookup constants.)
Consequences as hard caps in the lumped model (§5.2):

```
ṁ_fuel,oxidised ≤ ṁ_air / (stoich air per kg fuel)     [oxygen ceiling]
ṁ_fuel,oxidised ≤ k_s(T)·A_exposed·f(O₂ surface)      [surface kinetics]
Q̇_chem = ṁ_oxidised · LHV_effective(mode)            [heat release]
```

Modes share oxygen in priority order the physics dictates: gas-phase volatile
burn (fast, above bed) competes with char surface oxidation (at the bed);
under air starvation the bed gasifies: `C + CO₂ ⇌ 2 CO` (Boudouard,
endothermic +172 kJ/mol C, significant >700 °C; repo chem validates CO/CO₂
equilibrium vs Darken & Gurry, ADR-0013 table), and CO burns above the bed
with the blue flame FAO describes for charcoal (ch. 10 §10.2.1, fetched).
All three are `creeer_chem` reactions/equilibria already in the crate (§4.1);
G3.2a adds no new chemistry solver.

Temperature outcomes (gas-lump enthalpy balance, heat losses §2.7):

| Regime | Air (λ = actual/stoich) | Char bed / gas T | What player sees |
|---|---|---|---|
| Smothered clamp vent | λ ≪ 1 inside | 400–550 °C | Pyrolysis completes, no flame, smoke thins to blue/clear |
| Open wood hearth | λ ~2–5 (entrainment) | flame 600–1000 °C, char pockets ~1000 °C | Lazy yellow flame, steam if wet |
| Forge, natural draft | λ ~1–2 at bed | 700–900 °C | Dull red bed |
| Forge, hand bellows 300 L/min | λ ~1–1.3 at bed | **1100–1300 °C** | Bright bed, blue CO flamelets above, workpiece to welding glow |
| Forge, over-blown 900 L/min | λ > 2.5 | falls 100–300 K vs peak | Roaring but cooler; sparks; bed consumed wastefully |
| Bloomery bosh (reference) | λ ~0.9–1.1 staged | hot zone 1100–1250 °C | (G3.2b) |

The over-blown cooling is dilution + convective loss exceeding the extra
chemical power (extra air carries sensible heat out and quenches surface
kinetics): it must fall out of the enthalpy balance — if a test has to *assert*
it as a special case, the model is wrong (§8 step 3). Adiabatic ceiling for
reference: the chem crate equilibrates CH₄/air at 2224 K (1951 °C) stoich
(ADR-0013 validation) — real hearths never approach it because radiation +
wall + exhaust losses at 1400–1600 K are 100–600 kW/m² scale (§2.7). Raceway
temperatures ~1800 °C in blast furnaces use preheated blast + deep beds;
out of scope, noted so nobody "fixes" the hearth to match them.

Wood flame vs charcoal glow, for render/audio (§5.7): wood flame is burning
pyrolysis gas (yellow, luminous soot, ~800–1100 °C gas, flickers with volatile
flux); charcoal bed is surface oxidation + CO flame (mostly invisible blue
laminar flamelets, radiation from solid carbon at bed T). Smoke: white =
steam (drying), grey/blue = tar aerosol (pyrolysis front passing), clear =
complete. These three colours are the clamp player's instrument panel
(FAO mound practice) and cost nothing but a client function of sim rates.

### 2.7 Heat transfer to a crucible or workpiece

Three parallel paths, existing link types (`network.rs:33`):

**Radiation (dominant hot).** `Q = ε_eff·σ·F·(T₁⁴−T₂⁴)`, σ = 5.670374419×10⁻⁸
(`STEFAN_BOLTZMANN`, `network.rs:15`; grey-body exchange factor
`grey_exchange` in `environment.rs:105`). Blackbody flux σT⁴:

| T | °C | σT⁴ (kW/m²) | Wien peak λ | Visible colour (dark-adapted) |
|---|---|---|---|---|
| 798 K | 525 | 23 | 3.63 µm | first dull red (Draper point) |
| 973 K | 700 | 51 | 2.98 µm | dull red |
| 1073 K | 800 | 75 | 2.70 µm | cherry red |
| 1173 K | 900 | 107 | 2.47 µm | orange-red |
| 1273 K | 1000 | 149 | 2.28 µm | orange |
| 1473 K | 1200 | 267 | 1.97 µm | yellow-orange |
| 1673 K | 1400 | 444 | 1.73 µm | pale yellow → white |

(Appendix B.6.) A crucible (Ø ~0.12 m × 0.15 m, exposed outer area ~0.07 m²)
sitting in a 1400 K radiative cavity (bed + walls, view factor ~0.8–0.95,
ε_clay ~0.85): incoming ~0.85·0.9·444 kW/m²·0.07 m² ≈ 24 kW gross; net falls as
crucible heats — 1400 K → 1300 K net ≈ 8 kW. Convective comparison at
h = 25 W/m²K (fire value) ΔT 200 K: 0.35 kW. **Radiation exceeds convection by
an order of magnitude at working temperature; below dull red the reverse.**
Any model that heats crucibles by "hot air temperature" alone will be wrong by
10× on time-to-melt. The cavity approximation (surroundings at bed/wall
temperature, grey exchange) is the lumped method ADR-0010 already validates
for room fires; fireplace view-factor helpers exist
(`coaxial_discs`, `aligned_rectangles`, `perpendicular_rectangles`,
`environment.rs:69`).

**Convection.** Coefficients from `creeer_thermal::coefficient`
(Incropera correlations, forced + natural cube-sum,
`crates/creeer_thermal/src/convection.rs:113`): still air over a hearth hood
h ≈ 5–15 W/m²K; fire engulfment EN value 25 W/m²K (`FIRE_CONVECTION`,
`environment.rs:111`); tuyere jet impinging at 10–25 m/s on a Ø0.1 m crucible,
Churchill–Bernstein cylinder correlation → h ≈ 60–150 W/m²K (Appendix B.6).
Use the correlation with `speed` = jet velocity from §2.5 nozzle flow — no new
constants. Natural convection on the *outside* of the kiln (player-touchable
wall) gives h ~8 W/m²K — the wall outer node stays merely hot while the inner
face glows; another player-readable cue.

**Conduction.** Through crucible wall: clay k ≈ 0.8 W/m·K (fired), wall
L = 15–25 mm, wetted area A ≈ 0.05 m², ΔT across wall at melt ~150–250 K
(inside lags outside while charge melts):

```
Q_cond = 0.8 · 0.05 · 200 / 0.02 ≈ 400 W
```

Small vs radiation into the outer surface (~kW) — the wall gradient is mostly
the *inside* lagging while latent heat absorbs it (enthalpy node with melting
range, ADR-0010). Through a 200 mm kiln wall to ambient: §2.4 table (7 kW for
a small kiln) — conduction is the kiln's steady fuel bill, radiation is the
crucible's heating accelerator. Through a workpiece in tongs held in the bed:
contact + radiation to exposed surface; conduction along the bar to the tongs
is the heat leak that sets how much bar must be in the fire (every smith
knows the cold end stays cold — emergent with a 2-node bar, §5.4).

Blackbody glow as instrument (render §5.7): colour from Planck spectrum
integrated to sRGB, strength ∝ εσT⁴ through the existing Khronos PBR Neutral
tonemapper (ADR-0003). Below 798 K: exactly base colour (repo sandbox does
this, `physics_view.rs:316`). Between Draper and ~1000 K the visible-octave
tail is tiny — dim maroon, not orange; the existing sandbox ramp
(`physics_view.rs:319`, `[1.0, 0.22+0.32f, 0.07f²]`) is too orange too early
and is replaced (§5.7). Colour-blind players: glow *strength* still reads as
brightness; note as known limit (§10.3), colour-blind mode is already deferred
project-wide (`docs/future-improvements.md` Rendering).

### 2.8 Worked energy budgets (design targets for tests)

Full derivations Appendix B; headlines here (all ±30 % bands intended):

1. **Forge heat, 1 kg iron bar 20 → 1100 °C:** sensible ≈ 0.65 MJ
   (cp,avg ≈ 600 J/kg·K × 1080 K). At net 1.5–3 kW into the bar (radiation to a
   0.02 m² exposed surface at bed 1400 K), heat-up 4–8 min. Charcoal burned in
   that time at 300 L/min blast ≈ 0.15–0.25 kg of 32 MJ/kg — but bed also loses
   ~5–10 kW up the hood, so *fuel* burn over the heat is 0.3–0.6 kg. Test band:
   bar reaches bright-orange (≥1000 °C surface node) in 3–10 min of pumping at
   §2.5 mid-case, and stalls below 800 °C unpumped.
2. **Melt 1 kg copper in clay crucible:** metal enthalpy to 1150 °C ≈ 0.65 MJ
   (Appendix B.7); crucible 1.5 kg clay through +1000 K ≈ 1.2 MJ; furnace
   losses during heat-up dominate: at 5–15 % thermal efficiency, charcoal
   ≈ 0.5–1.5 kg, 20–45 min at blast. (G3.2b does the melt; G3.2a step 8 proves
   the crucible outer/inner nodes reach 1150/1050 °C in that window.)
3. **Miniature clamp, 200 kg air-dry wood (15 % mdb → 174 kg oven-dry):**
   theoretical char at 500 °C ≈ 57 kg; charge must also pay drying
   (26 kg water ≈ 70 MJ) + heat-up ≈ 174 kg × ~1.8 MJ/kg ≈ 310 MJ total, from
   burning ~12–18 kg of the wood/char (19 MJ/kg) plus pyrolysis exotherm.
   Realistic player outcome: **35–50 kg charcoal + 5–15 kg brands** in
   6–12 h simulated burn + cooling. Village-scale FAO ratio (4–6 t wood per t
   char) brackets this (200/6=33 … 200/4=50 kg). Test band §8 step 7.
4. **Pottery kiln, 30 kg ware + 80 kg clay walls to 950 °C:** ware sensible
   ≈ 30 × 900 × 930 ≈ 25 MJ; walls (one node avg ΔT ~450 K) ≈ 32 MJ; wall loss
   during a 6 h firing at avg 3 kW ≈ 65 MJ; flue gas loss comparable.
   Fuel ≈ 130–200 MJ ≈ **8–14 kg charcoal** (or 15–25 kg dry wood) over the
   firing. Slow is not optional: quartz inversion + moisture candling punish
   fast ramps via §2.4 damage.

## 3. Prior work: games, engines, papers

### 3.1 Games — what is fake, what to copy, what to avoid

| Game | Model (publicly documented) | Verdict for Creëer |
|---|---|---|
| **Vintage Story** | Per-fuel *burn temperature* cap (charcoal 1300 °C) + duration; firepit/bloomery/forge are slot GUIs; charcoal pit: sealed block shell, 30 s to seal, then a binary 18 game-hour timer, yield 4–7 per 32-firewood stack, empty spaces ruin it; bloomery needs fuel ≥1200 °C, runs 10 h, product exits at 900 °C (wiki API fetched §11). Temperature per *item* does heat and decay (900 °C → cool in an hour) — genuinely lumped-thermal in spirit. | **Copy:** sealed-enclosure charcoal intuition (cover completeness decides success), smoke-drift cue while burning, item temperatures that decay in air. **Avoid:** fuel-temperature tiers (a fuel has energy + kinetics, §2.6; temperature is emergent), slot machines, binary timers, "sealed within 30 s" magic (leak area is continuous here). Age-of-the-player is exactly what G3.2 forbids (`g3-plan.md:8`: no slot-based crafting GUIs). |
| **Minecraft** | Furnace/blast furnace: fuel has MJ-equivalent *smelt count*, fixed burn time, 2× rate in blast furnace, no temperature, no airflow (wiki API §11). | Reject as model; useful only as readability precedent (lit state, glow). A "blast furnace = 2×" multiplier is precisely a magic threshold (law 7/11). |
| **Factorio** | Fuel MJ values, trains inserters; no temperature/airflow in vanilla. | Reject physics; copy art discipline — Creëer art-style already derives from FFF (§1b). Fire/burner readability (flame size ∝ fuel flow) is the presentation pattern for §5.7 smoke/flame: rate-driven visuals, zero sim authority. |
| **Create mod (Minecraft)** | Mechanical fan over a campfire "blasts" it above a blaze burner; heat tiers (none/≥/superheated) gate recipes discretely. | **Copy the player-readable coupling:** visible airflow over fire → hotter fire → hotter workpiece, driven by shaft speed the player built. **Avoid:** discrete heat tiers as recipe gates (law 7 — tiers are outcomes here: glow colour + enthalpy state, §2.7). Our bellows chamber generalises their fan. |
| **Teardown** | Voxel grid: fire/heat diffuses cell-to-cell, materials have ignition/flammability per voxel, flames are particles from burning cells. Believable spread, famously expensive and blocky-bound. | **Copy:** nothing structural. **Avoid:** voxel diffusion for heat (§3.2 cost), block-bound fire. Note the contrast: Teardown pays per-voxel PDE; Creëer ADR-0010 chose lumped networks validated against the same textbook correlations at 1/100 the cost. Ember *particles* as client presentation of sim burn rate: copy (see §5.7). |
| **Space Engineers / Medieval Engineers** | Refinery/forge slot timers with power draw; heat is a UI bar. | Reject. No transferable physics; cited so the implementer does not reinvent slot smelting under time pressure. |
| **Valheim** | Smelter: insert ore + coal counts, wait, retrieve; charcoal kiln is a timed placement. | Reject physics; its *kiln as a placed object that finishes while you explore* is the UX pressure behind open question Q1 (unattended processes). Creëer answer must be parked-lump simulation (§8 step 9), not timers. |
| **TerraFirmaCraft** | Forge work requires workpiece temperature window; metals have melting ranges; charcoal pit / kiln processes exist. (Design-level precedent; numbers not re-fetched here — wiki mirror returned 502, §11.4.) | **Copy the principle:** temperature-gated work emerges when the workpiece node must be in a band the player can see (glow). TFC proves players accept "heat it until it looks right" as core play. Avoid copying its numeric windows as constants — ours derive from material enthalpy/melting data (repo steel melts 1495–1525 °C, `engineering.ron:78`). |
| **Enshrouded / Kenshi and other slot-crafters** | Timed inventory production. | Reject; no physics content. Listed for completeness of the survey. |

### 3.2 Engines and papers — the methods worth adapting

| Source | Method | Already in Creëer? | G3.2a use |
|---|---|---|---|
| SINDA/TRNSYS thermal networks (ADR-0010 prior work) | Lumped nodes, lagged coefficients, exact radiation, enthalpy state | Yes — `creeer_thermal` whole crate | Direct reuse; G3.2a adds nodes per solid, not a new solver (§4.2). |
| NASA CEA Gibbs equilibrium (Gordon & McBride RP-1311; ADR-0013) | Parcel equilibrates at fixed TP or HP; Boudouard, Ellingham crossovers | Yes — `creeer_chem::equilibrate`, validated vs CEA/JANAF | Gas parcel in the hearth equilibrates each 10 Hz step (lab `Furnace` pattern, §4.1). 500 furnaces measured 0.13 ms/0.1 s — cost solved. |
| Levenspiel shrinking-core (chem. reaction eng.) | Gas–solid rate = film + product-layer + surface reaction in series; conversion-time integrals add | Yes — `creeer_chem::shrinking::Particle` (`crates/creeer_chem/src/shrinking.rs:19`) | Char oxidation and log pyrolysis fronts per lump (§5.2). Spherical-particle assumption → lump radius from solid volume/area; note as approximation with test band ±30 %. |
| Di Blasi (2008), *Progress in Energy and Combustion Science* — pyrolysis modelling review (bibliographic; not fetched, §11) | Global single-step pyrolysis kinetics vs component (cellulose/lignin) schemes; drying front; char yield vs T | No | Justifies the §5.2 level: one global reaction fitted to FAO yield-vs-T table beats a 30-reaction scheme we cannot validate. Flaming vs glowing modes as competing sinks for volatiles/char. |
| Antal & Grønli (2003), *Ind. Eng. Chem. Res.* — charcoal production review (bibliographic) | Yield/quality systematics: severity (T×time) sets fixed C; retort vs earth methods | No (FAO covers same ground with field numbers) | Source for step-0 data fitting alongside FAO Table 4; not separately fetched. |
| Scott, *Fire* / FDS (NIST LES fire modelling) | Turbulent reacting flow CFD | No; `creeer_fluids` has pipe networks + aero panels only | **Rejected for G3.2a** on cost and determinism (LES at 60 Hz with replay bit-identity is a research project). Flame visualisation is client particles driven by lumped rates, as in Factorio/Teardown presentation. Revisit only if a playtest shows lumped gas mixing visibly wrong in large kilns (§10.3). |
| Voxel-diffusion heat (Teardown-style; also many jam games) | Explicit PDE on grid, CFL-limited | No (terrain SDF is matter storage, not a heat grid) | **Rejected:** cost (§5.6), blockiness (art pillar 9), and ADR-0010 already proved lumped networks match correlations within their ±10–20 % scatter. |
| Lumped emissive presentation (Planck→sRGB, e.g. Charity's blackbody table; Tanner et al. glow work) | Colour + radiance from T alone | Partial — sandbox ramp only (`physics_view.rs:313`) | §5.7: proper Planck integration shared ramp/planet code path, strength εσT⁴. |

The pattern across the survey: every shipped game that players praise for
fire (Vintage Story item temperatures, TFC temperature windows, Create's
fan-over-fire) is praised for a *readable coupling*, and criticised for slot
timers and fuel tiers. Creëer's laws already point at the copyable half.

## 4. Mapping onto Creëer (verified in code)

### 4.1 What already covers what

| Need | Existing system (verified) | Reuse verbatim / adapt |
|---|---|---|
| Lumped thermal step with ledgers, melting | `creeer_thermal::Network` — `NodeKind::Mass/Fixed`, `Link::{Conductance, Conduction, Convection, Radiation}` (`crates/creeer_thermal/src/network.rs:19,33`); `add_mass`, `set_source`, `receive` (joules from another domain, `:116,175,182`); enthalpy state with melting range (ADR-0010). Islands sleep; deterministic parallel step. | **Verbatim.** G3.2a builds small networks (hearth islands ~10–60 nodes) and steps them at 10 Hz. `receive()` is exactly the chem→thermal joule handoff. |
| Convection coefficients vs T, speed | `creeer_thermal::coefficient(medium, shape, surface, fluid, p, speed, g)` — Churchill–Chu/Lloyd–Moran/Churchill–Bernstein/Whitaker + cube-sum (`crates/creeer_thermal/src/convection.rs:113`) | **Verbatim** with tuyere-jet speed and `Shape::Cylinder/Sphere` for crucible/workpiece. |
| Radiation helpers | `grey_exchange`, view factors coaxial/aligned/perpendicular, `FIRE_CONVECTION=25`, `FIRE_EMISSIVITY=1`, `iso_834` (`crates/creeer_thermal/src/environment.rs:69,105,109`) | Helpers verbatim. **Do not** use `FIRE_*`/`iso_834` as hearth model (structural fire curve, ADR-0010) except as the *default engulfment* when a member is inside flame gas — even there, gas T comes from the chem lump. |
| Structure members heating/softening | `creeer_sim::heat::MemberHeat` — member-per-node network, joints conduct kA/(½L₁+½L₂), fire engulfment via fixed node, `set_temperature` feedback with refactor drift (`crates/creeer_sim/src/heat.rs:40,172,237`) | **Pattern copy** for kiln walls built as structures; but note the audit: MemberHeat is only used by client sandbox + tests, never the server player loop (`docs/audits/bug-hunt/structure-fea.md:256`). G3.2a wires heat server-side for solids (§4.2) — do not extend MemberHeat to logs. |
| Gas equilibrium (CO/CO₂/O₂/N₂, Boudouard, oxides) | `creeer_chem::equilibrate` (Gibbs, fixed TP/HP, condensed phases join/leave), `System` over NASA-9 species incl. `C(gr)` graphite (`data/chemistry/species.ron:1789`), CO, CO₂, … (ADR-0013; `crates/creeer_chem/src/lib.rs:36`) | **Verbatim parcel pattern:** lab `Furnace::tick` feeds a parcel, equilibrates at fixed T,P, keeps solids, discards gas (`crates/creeer_client/src/lab_runs.rs:126`). G3.2a's gas lump is that parcel with enthalpy closure (§5.3). |
| Reaction kinetics (Arrhenius, reversible via Kc) | `creeer_chem::kinetics::Reaction` — element-balance checked at construction, `rate_constant = A·T^β·exp(−E_a/RT)`, reversible through Kc (`crates/creeer_chem/src/kinetics.rs:26,69`) | Verbatim for char oxidation / volatile burn global steps; A/Ea are pack data fitted in step 0/2. |
| Batch/CSTR reactors with energy ledger | `creeer_chem::reactor::Reactor` — BDF2 Newton on moles+T together, H or U balance, feed/residence, ledger (`crates/creeer_chem/src/reactor.rs:29,186`) | Available; **spike decision** (§8 step 3): Reactor (kinetics-native) vs equilibrate-parcel (equilibrium-native). Recommendation: parcel for gas (fast, far from equilibrium only in mixing zone), shrinking-core rates for solids. |
| Gas–solid conversion | `creeer_chem::shrinking::Particle::convert(x, c, dt)` — film/layer/reaction times in series, driving concentration is excess over equilibrium (`crates/creeer_chem/src/shrinking.rs:31,54`) | Verbatim-ish: log lumps and char lumps as particles with radius from solid geometry; wood→char is *not* shrinking-core in chemistry (pyrolysis ≠ gas–solid), so pyrolysis uses §5.2 global rate; char oxidation uses `Particle`. Fitting in step 2. |
| Air surroundings (T, p, wind, density) | `creeer_sim::surroundings::Surroundings` + `Sky` (atmosphere hydrostatic, steady wind) (`crates/creeer_sim/src/surroundings.rs:21,47`; `sky.air(point)` used in `aero.rs:154`) | Verbatim as ambient boundary: hearth gas node pressure ≈ surface p + draft Δp; bellows inlet density from sky. |
| Pipe gas flow laws | `creeer_fluids::pipes::gas` — isothermal compressible Darcy/Colebrook, p²-drop law (`crates/creeer_fluids/src/pipes/gas.rs:1,80`); liquid network global-gradient (ADR-0014) | **Laws verbatim, network no:** single fixed gas (molar mass/T) and steady pipeline assumption suit neither hot pulsing blast nor open draft. G3.2a uses the orifice/draft equations (§2.5) with the same friction-factor function `darcy` (`friction.rs`) for tuyere/flue tubes. Heat exchange of pipes with surroundings is *deferred* in fluids (`future-improvements.md` Fluids) — do not attempt to close it here. |
| Shaft power, cranks, cams, gearing | `creeer_sim::mech_world` — `MechKind::{Axle,Gear,Pulley,Crank,Blades,Winch,Cam,Saw}` (`crates/creeer_sim/src/mech_world/types.rs:19`); `crank_torque` 180 W peak (`work.rs:8`); cam load torque + strike events (`work.rs:136`); `StepOutput::{reactions, strikes, saw_hits}` (`types.rs:237`) | Verbatim couplings; bellows drive copies the Cam torque-in-step pattern (§6.3). `creeer_mech::Drivetrain` is the sandbox drivetrain (ADR-0012) — player loop uses mech_world mirrors (ARCHITECTURE §6 "its mirrors stay as its sim-side view"). |
| Powered contact precedent | Saw/cam emit `Contact` into `apply_contact` (ADR-0062; `crates/creeer_server/src/world/mech_saw.rs:14`); server `contact_work.rs:147` | Pattern precedent for §6: machines emit through the one path; bellows emits *air*, not contacts — its output is a molar flow into the gas lump, booked like `SawHit.power_w` (`types.rs:228`). |
| Matter & reactions data | NASA-9 species 200–6000 K (`creeer_materials::species`, `data/chemistry/species.ron`); engineering materials with cp/k/ε/melting/decomposes (`data/materials/engineering.ron`); `MatterLaw` per material (ADR-0056) | Verbatim sources. Gaps in §4.3. Validator (`creeer_tools validate`) extended in step 0. |
| Loose hot matter | `Bulk { mass, composition, temperature, specific_heat, grain, bulk_density }`, merge by heat capacity (`crates/creeer_sim/src/items.rs:137,188`); saved in codec (`items/codec.rs:147`) | Verbatim for ash, char fines, earth cover *as a pile*. Note hand-built literals (288.15 K etc.) flagged in future-improvements (`Bulk::of` absent) — step 1 fixes its own call sites to read the law. |
| Glow colour plumbing | Palette `Shade::FromTemperature` (`crates/creeer_art/src/palette.rs:36`); art token `hot` (§3.5); sandbox `incandescent()` + `fire_bed()` (`physics_view.rs:310,328`); heatmap overlay (`heatmap.rs:1`) | Plumbing verbatim; ramp replaced (§5.7). `Material::emissive` exists (`crates/creeer_render/src/scene.rs:51`). |
| Multi-rate beside tick | Slow networks step on workers from snapshot, results taken at fixed ticks, bit-identical (`pipes/schedule.rs`, ADR-0016; thermal at 20 Hz, chem at 10 Hz plan.md §1.5) | Verbatim scheduling pattern for 10 Hz hearth step (§5.6). Exchange-by-accumulated-joules rule (ADR-0009) for mech→chem handoff. |

### 4.2 The central gap: solids have no temperature in the player loop

Verified by reading: `SolidBody` truth is `{shape, material, density, grain,
revision}` (ARCHITECTURE §1.1 table) — no temperature, no moisture, no char
fraction. `Piece` (held things) likewise has no temperature field (ARCH §1.4:
`Item::Piece { form, .. }`, hollow pieces are containers). Thermal state exists
only for (a) structure *members* via MemberHeat (client sandbox; "the server
never applies it to built structures", audit above), (b) `Bulk` piles, (c) F6
sandbox scenes (`physics_heat.rs`, powerhouse). A log in the player world
cannot be hot. Everything in §5 hangs off closing this:

- **Per-solid thermal lump(s)** owned by the server world registry (not in
  `SolidBody` spec? — decision in §8 step 1: recommended *in* the solid spec as
  derived-but-saved state like pose, because a hot log must stay hot across
  save/load and replicate to clients for glow; see §8 step 9).
- 1 node per small solid; 2 nodes (surface/core) for solids above a data
  threshold thickness (logs Ø > ~8 cm, crucible walls, kiln walls) — split by
  cells surface vs interior mass fraction, gradient damage uses the pair.
- Surface area for links from cells (`hull_surface` precedent,
  `surroundings.rs:241`) or analytic recipe area; volume from `mass_properties`.

### 4.3 Missing pieces (each mapped to a §8 step)

| # | Missing | Evidence | Step |
|---|---|---|---|
| m1 | Solid/piece temperature (+ moisture, char fraction) state | §4.2 | 1 |
| m2 | Fuel material data: proxy composition, HHV/LHV, pyrolysis yield-vs-T, ignition/decompose T, char ks, ash; charcoal + fired-clay + fireclay material rows | `engineering.ron` has woods (decomposes 300 °C) but no charcoal row, no clay rows (grep `id:` list §11.3) | 0 |
| m3 | Wood/char *species* for chem (element-balanced proxy; `C(gr)` exists as carbon stand-in) | `species.ron:1789` C(gr); no cellulose/char species | 0, 2 |
| m4 | Gas lump bound to a place/enclosure with air in/out (draft, leaks, bellows feed) | fluids pipes are networks of tubes, not open volumes; surroundings is ambient only | 3, 4 |
| m5 | Enclosure/coverage measurement (clamp cover fraction, kiln opening area) from solids/terrain | No such query exists; aim/cell machinery is the reusable base (`solid` cells, `FaceSurface` tags) | 4 |
| m6 | Variable-volume chamber (bellows) + nozzle orifice + flap valves; hand-pump coupling via grip; shaft coupling via crank | MechKind list has no chamber; grip/crank/cam patterns exist (`work.rs`) | 5, 6 |
| m7 | Flame/smoke/ember *presentation* driven by burn rates (client only) | No particle fire found in render/client (grep §11.3); smoke exists only as Vintage-Story-like cues in text | 4, 5 |
| m8 | Save/protocol for hot state; parked-kiln behaviour | `MECH` save v16 exists; no thermal/chem player-loop save (MemberHeat not saved server-side) | 9 |
| m9 | Player radiant/convective heating & CO field | Character injury exists (ADR-0023) but no heat/CO dose found in sim (grep §11.3) | Deferred G9 (§10.3) |

## 5. The generic model (what to build)

### 5.1 Reaction volume: a registry, not an entity

A **reaction volume** (name in docs only; code name e.g. `GasLump` — check
banned parts) is derived server-side state for a connected set of matter:

- **Gas:** moles of a small chem `System` subset
  `{O2, N2, CO, CO2, H2O, H2, CH4-proxy-volatiles, C(gr)}`, temperature T_g,
  pressure p_g ≈ ambient + draft/nozzle Δp (open volumes only; never a sealed
  pressure vessel in G3.2a).
- **Fuel lumps:** solids/`Bulk` piles whose cells/bulk are inside or forming
  the bed. Each carries (step 1 state) moisture mass fraction, dry-wood mass
  remaining, char mass, ash mass, temperature node(s).
- **Walls:** solids bounding the volume (thermal nodes; §5.4).
- **Ports:** air inlet paths (openings, vents, tuyere from a bellows chamber),
  exhaust path (flue/open top), each a conductance from opening area × loss
  coefficient (orifice law §2.5). Port areas measured from geometry (§7), never
  set by code constants per installation.

Formation rule (generic, physical): fuel lumps in mutual contact (cells/`Bulk`
within a data distance) on a non-fuel support share a gas lump; a second
separate pile is a second lump. A clamp is one lump whose ports are its vents
(cover coverage shrinks port area, §7.2). A kiln is one lump inside wall solids
with flue + firebox ports. No code asks "is this a kiln?" — it asks what
touches what (law 7). Registry rebuilt when solids move/sever (bond graph
components, ADR-0059) — same derived-data discipline as ARCHITECTURE §1.1(d):
cache, droppable when cold/far, rebuilt deterministically.

### 5.2 Fuel lump rates (per 10 Hz step, per lump)

State per lump: `m_wet, m_dry_wood, m_water, m_char, m_ash, T_surf, T_core`
(1-node lumps: T_core = T_surf). Rates, all from pack data per material:

1. **Drying** (surface heat flux driven, capped by heat into the lump):
   `dm_water/dt = −min( Q̇_into_lump / L_vap_eff , k_dry(T_surf)·m_water )`,
   L_vap ≈ 2.44 MJ/kg + sensible. Grey/white steam rate for render = this rate.
2. **Pyrolysis** (only where local T > onset data, `decomposes` today):
   global Arrhenius consumption of dry wood,
   `r_pyr = A_pyr·exp(−E_pyr/RT_surf)·m_dry` [kg/s], producing per kg dry wood
   consumed: `y_char(T_final_path)` kg char (fitted to FAO Table 4 via a
   severity integral — char yield is a function of the lump's *peak* temperature
   reached, step 0 fits `y_char(T_peak)` piecewise linear: 0.42@300 °C,
   0.33@500 °C, 0.30@700 °C, →0.25@1000 °C per FAO §10.1.2), volatile gas
   `(1 − y_char − y_ash)` kg with proxy composition (§8 step 0), ash stays.
   Pyrolysis is mildly exothermic above onset (FAO) — net heat of pyrolysis is
   a data field (MJ/kg, sign included); do not hard-code "exothermic".
   2-node lumps pyrolyse surface-first (front), 1-node lumps uniformly —
   stated approximation, test band §8 step 2.
3. **Char oxidation** (surface, O₂-film + kinetics in series → shrinking-core
   `Particle` with driving concentration = O₂ excess over Boudouard
   equilibrium): `C + O₂ → CO₂` (rate from data `k_char_ox(T)`, m/s class),
   plus `C + CO₂ → 2CO` handled by gas equilibrium (§5.3) at bed T — the solid
   loses carbon at the equilibrium-dictated rate when CO₂ is plentiful and
   hot. Ash shell: product-layer diffusivity from data (ash fraction grows
   layer resistance — Levenspiel series, already coded).
4. **Volatile gas burn** (gas phase, in the gas lump §5.3): volatiles + O₂ →
   CO₂ + H₂O with a fast global rate capped by O₂ availability and a kinetic
   cap `k_gas(T_g)`; unburned fraction exits as smoke/tar aerosol (render +
   exhaust enthalpy). Flame luminosity ∝ this rate.
5. **Smoulder/glow completeness:** char lump with T_surf > ~600 °C and O₂
   access oxidises glowing (radiation source = its thermal node, §5.4);
   below that, oxidation crawls and the lump reads as brand material.

Heat release bookkeeping: each rate carries its ΔH (from chem species
formation enthalpies where the species exist — C(gr) oxidation via `System`
enthalpy; wood proxy ΔH fitted so complete burn returns LHV data value).
The gas lump receives `Q̇_rxn` (gas-phase) + enthalpy of hot product gas from
surface reactions; solid lumps receive conduction/radiation from gas/bed via
thermal links. Ledger closes per §1.3.

### 5.3 Gas lump: parcel equilibrium + own enthalpy

Per active lump per 10 Hz step (the lab `Furnace` pattern, closed energetically):

1. Assemble feed moles: current gas moles − exhausted parcel (ports, this
   step) + air inflow parcel (composition from `Surroundings` air species:
   N₂/O₂/Ar lumped as N₂ with stated O₂ fraction data) + volatile inflow from
   fuel lumps + CO/CO₂ exchange moles from char gasification step.
2. `equilibrate(sys, feed, Fixed::Hp{ p_g })` — adiabatic at lump pressure:
   gives equilibrium T_ad and composition for the parcel *before wall loss*.
   (Fixed::Tp used only in lab demos; a hearth is HP — flue is open.)
3. Mix parcel enthalpy with lump inventory; then apply wall/workpiece/air
   heat losses over dt through the thermal network (`receive(−Q_loss)`,
   §5.4), updating T_g from inventory enthalpy (NASA cp via `System`, no
   constant-cp gas).
4. Exhaust parcel at T_g leaves via ports with its enthalpy (smoke rate =
   exhaust + unburned fraction). CO fraction computed here is the G9 input
   (m9) and the clamp's "blue smoke finished" cue (§7).

This is deliberately *not* `Reactor` BDF2 on the whole hearth: gas residence
time is seconds, kinetics of CO oxidation at >900 °C are sub-second, and the
equilibrium parcel is the validated fast limit (ADR-0013: warm-started
equilibria 1–7 iterations). The §8 step-3 spike must bench both on the test
hearth and record the choice in the ADR (law 12) — if parcel equilibrium
cannot reproduce the §2.6 over-blown cooling curve while Reactor can, take
Reactor; the *interface* (rates in, joules booked) is identical either way.

Airflow → temperature, emergent summary of §5.2–5.3: more air raises the O₂
ceiling (more char/volatiles oxidised, more Q̇) but also raises exhaust mass
flow (more enthalpy carried out) and convective surface loss; equilibrium
T_ad of a leaner parcel is lower. Peak bed T sits at λ≈1.0–1.3. No curve is
coded; the test *measures* the curve (§8 step 3).

### 5.4 Thermal links from the gas lump (per hearth island)

Nodes: gas lump is *not* a thermal node (its T comes from §5.3); it drives
links as a boundary:

- **Bed lumps ↔ gas:** convection `Link::Convection` with correlation speed =
  local gas velocity (port flow / bed cross-section; tuyere jet speed at the
  jet). Plus lump-to-gas radiation is *inside* the bed (lumps see each other);
  lump surface nodes radiate to cavity walls node (below).
- **Cavity:** one `Fixed` node at T_wall_avg per enclosure, or per-wall-solid
  `Mass` nodes (kiln walls built of solids: one node per wall solid chunk is
  the honest default; node count stays ≤ ~60/hearth, island solver trivial).
  Radiation lump↔wall: `Link::Radiation` factor `grey_exchange(A_lump_exposed,
  ε_lump, A_wall, ε_wall, F)` with F from §2.7 helpers or lumped cavity F
  (ε_eff·A, F≈1 for contents of a closed cavity — document the cavity
  approximation and its error: contents heat ~10–20 % fast vs view-factor
  network; ADR-0010 already accepts pairwise-only radiation, future-improvements
  "Radiation between many surfaces").
- **Workpiece/crucible:** outer node gets radiation (cavity) + convection
  (jet) links; inner node (charge) conducts through wall `Link::Conduction`
  k·A/L with L, A from the hollow piece geometry (wall thickness field,
  ARCH §1.4 hollow pieces) split into ≥2 nodes for thick walls.
- **Wall ↔ ambient:** conduction through wall nodes in series (inner→outer
  `Conduction` links) + outer convection/radiation to `Surroundings` air/sky
  (MemberHeat pattern, `heat.rs:125`).
- **Ground:** terrain contact conductance (soil k data; kiln floors lose real
  heat downward — pit kilns know it, models usually forget it).

All links are existing `Link` variants; a hearth island is an ordinary
`creeer_thermal::Network` stepped at 10 Hz (ADR-0010 rates: thermal 20 Hz
sandbox, 10 Hz fine here — time constants are minutes; BE is unconditionally
stable). Step function is today's `Network::step` — no new thermal solver.

### 5.5 Ports: draft, leaks, tuyere (one orifice law)

Every port (vent, flue, tuyere, leak gap) is:

```
Q_port = C_d·A_port·sign(Δp)·√(2|Δp|/ρ_gas_side)      [m³/s]
```

with Δp from: buoyancy column (chimney/flue height × density difference,
§2.2) for natural ports; chamber pressure (§6) for tuyere; wind pressure only
if/when wind fields land (deferred). `C_d` from opening shape data (sharp
hole 0.6, long tube via `darcy` friction at Re — reuse `pipes/friction.rs`).
Molar flow = Q·ρ/(M_mix) at upstream composition/T. Leak area for a clamp =
uncovered fraction × stack surface (§7.2); for a kiln = flue/door opening
cells area. Ports are recomputed when geometry changes (revision), not per tick.

### 5.6 Exactly what runs when (perf budget)

| Rate | Work | Cost driver | Budget |
|---|---|---|---|
| 60 Hz (every tick) | Mech world step (existing): shaft angles; bellows chamber volume/pressure from pose (analytic); hand-grip forces (existing). Air *volume* swept booked into an accumulator (joules/moles pattern ADR-0009: exchanged accumulated, never sampled rate). | O(chambers) trig-free (pose from parts) | < 0.01 ms |
| 60 Hz | Solids physics (existing) | — | unchanged |
| 10 Hz, spread beside ticks (ADR-0016 schedule) | Per active hearth: 1 parcel equilibrium (warm-started, subset ~8 species), fuel-lump rates (§5.2, analytic per lump), port flows (§5.5), exhaust bookkeeping | Chem: ADR-0013 measured 500 equilibria/0.1 s = 0.26 µs each projected min-spec ÷16 threads… per hearth ~2–5 µs. 16 hearths ≈ 0.08 ms per 0.1 s step ≈ 0.008 ms/tick. Thermal: island ≤60 nodes, factor reused; ≪0.01 ms/hearth/step. | **Cap: 16 simultaneously *active* (hot or reacting) hearths per 100 m radius trivially; total active hearths server soft-cap 256 with rate halving beyond 64** (structure-based schedule like fluids `schedule.rs`, deterministic, never time-based). Cold/sealed lumps sleep (thermal island sleep criterion exists). |
| On change | Registry rebuild (contact graph of fuel/walls), port areas, thermal node graph when solids sever/merge (MemberHeat `follow_splits` pattern, `heat.rs:209`) | Event-driven, small | Amortised; worst case a 60-node island rebuild ≪ 1 ms, and rebuilds are tick-spread if needed |
| 2–5 Hz replication | Quantised temperature per hot solid (u16, 0.5 K steps to 2000 K?) + gas-lump smoke/flame rates for presentation | ~4 B/solid/event, only on >5 K change | ≪ 256 kbit/s/client budget (plan.md §5) |
| Client per frame | Flame/smoke/ember particles from replicated rates; glow colour from replicated T | GPU particles, zero sim | Render budget unchanged; particle counts capped by rate |

Worst-tick statement for the gate: a tick that begins a 10 Hz chem step for
256-capped hearths runs that step beside ticks on workers (ADR-0016 pipes
pattern) — the tick itself only books accumulators. The play scene gate
(§8 step 7) measures worst tick ≤ 5 ms with 4 hearths active + forest scene,
same gate as other G3 scenes.

What is lumped (stated, not hidden): gas mixing (one well-mixed parcel per
volume), intra-lump gradients (≤2 nodes), flame shape (rate → particles),
turbulence (C_d suffices at these Reynolds numbers), soot/tar carryover
(unburned fraction scalar), radiation network (cavity approximation),
bed internal conduction (lump-to-lump contact conductance from cell contact
area × `contact.rs` joint conductance — existing law, `crates/creeer_thermal/src/contact.rs`).

### 5.7 Presentation from sim state (client only, zero authority)

- **Glow:** per solid instance temperature (replicated, §5.6) → Planck
  spectrum → sRGB × ε·σ·T⁴ emissive strength through existing tonemapper.
  Threshold 798 K (Draper) so cold things are pixel-identical (LAWS 4: no pop
  at LOD/temperature boundaries — strength is continuous from 0 at εσT⁴ vs
  sunlight scale; verify in style-board goldens). Replace
  `incandescent()` ramp (`physics_view.rs:319`): integrate Planck over
  380–780 nm bands (3×3-ish numeric integral, `det` math client-side is fine —
  client is not the deterministic sim, but keep it pure f32 like the rest of
  render) once per temperature step, cached in a 2048-entry LUT by quantized T.
  Embers (char lumps >600 °C) glow by surface node; a 2-node log glows at the
  charred end only — the single most readable change in the game, free from §5.4.
- **Flame:** particle emitter rate ∝ volatile burn rate (§5.2.4), length ∝
  gas velocity; blue CO flamelets ∝ CO burn at bed. No flame when volatiles
  burn out (charcoal bed) — correct and distinctive.
- **Smoke:** exhaust parcel rate × unburned fraction; colour by phase:
  white (drying rate dominant), grey-blue (pyrolysis tar), near-clear
  (complete). This *is* the clamp instrument (§7) — derived from sim rates,
  never a scripted sequence.
- **Sound:** crackle rate ∝ drying+pyrolysis rates; roar ∝ airflow×burn;
  bellows wheeze ∝ chamber flow. Audio synth exists by material/velocity
  (ADR-0037); new sources listed in future-improvements style at implementation.
- **No HUD numbers** in survival (law 8). Creative/test heatmap overlay
  (`heatmap.rs`) may show T — debug only, clearly apart (law 6).

## 6. Bellows as a generic chamber

### 6.1 The matter

Player-buildable from existing kinds: two board solids (hinged bond at nozzle
end — a `Bond` with hinge law, existing joint machinery), leather bag (solid
with flexible volume: modelled as volume between boards, §6.2 — the bag's own
cells are visual/structural; its airtightness is a leakage conductance data
field on leather), nozzle/tuyere tube (hollow clay/metal piece, bore = port
area), inlet flap (leather flap solid over inlet hole — check-valve behaviour:
opens inward under suction, seals under pressure; arising from contact +
gravity, no valve code), handles (grip points). Weighted top board: any solid
resting on it (stones) adds weight pressure (§2.5) — a player upgrade that is
just mass.

### 6.2 Chamber law (per tick, analytic)

```
V(pose)         from board poses: wedge integral of gap profile (§2.5), or
                piston A·x for cylinder builds — geometry of the actual solids,
                sampled at board stations (≤5 stations, no PDE)
dV/dt           finite difference of V over tick (booked, ADR-0009 style)
p_chamber       solves board force balance with nozzle flow (§2.5 orifice):
                hand-driven: p = F_grip/A_eff, flow follows, grip resists
                beyond force cap (existing grip law decides stall);
                weight-driven: p = (m_board+m_load)g/A_eff until V closes.
Q_out           orifice(p_chamber − p_gas_lump) into tuyere port (§5.5)
Q_in            inlet flap port from ambient when dV/dt < 0 (suction)
τ_load (shaft)  Δp · dV/dθ   (virtual work; §6.3)
```

Leakage: bag seam conductance (data per leather, aged worse) bleeds Q_leak at
p_chamber — a worn bellows audibly wheezes and under-delivers; repair is
re-covering (contact work), not a menu.

### 6.3 Drives

- **Hands:** player grips handle board (existing two-hand grip, ADR-0036),
  moves hands → board pose → §6.2. Sustainable rhythm emerges from grip force
  caps and arm reach, exactly as cranking does (`crank_torque` curve is the
  precedent for human power limits, `work.rs:20`).
- **Shaft:** crank pin (generic rod contact from `MechKind::Crank` +
  connecting rod solid) drives the free board; chamber contributes
  `τ_load = Δp·dV/dθ` to the axle load map (Cam precedent, `work.rs:266`:
  cam adds load torque per angle; bellows adds pressure×volume-derivative).
  Gearing sets cadence: 30 power strokes/min at 60 rpm shaft with 2:1… the
  drivetrain solver decides actual ω under load — stall is possible and must
  be (a jammed bellows with a closed nozzle stalls a waterwheel; correct).
- **Reservoir (great bellows):** second chamber between first and tuyere,
  top board weighted: its V integrates inflow−outflow, p_out from weight —
  smoothing emerges. Buildable from the same matter; no "reservoir" code.

### 6.4 Rejected alternative: `MechKind::Bellows`

Adding a ninth primitive (`MechKind::Bellows { size }`) beside Axle/Gear/…
(types.rs:19) is tempting and precedent exists (Saw, Cam are behaviour-bearing
kinds). Rejected as primary design because: (a) hand pumping — half the use —
does not fit a shaft-kind mould; (b) volume/pressure must track *built board
geometry* (law 2/§1: a big wedge bellows and a piston blower are the same law
with different solids); (c) reservoir smoothing needs chamber-to-chamber
coupling anyway. If the playtest shows the generic chamber unusable by hand,
the fallback is a *spawn-recipe* bellows made of the same parts (kit assembly
like catalogue tools, W3-4 pattern) — still not a physics kind. Record this in
the ADR's Measured-and-rejected if the fallback is ever taken (law 12).

## 7. Construction and player experience

### 7.1 The charcoal clamp at player scale (first slice)

Bite-size from FAO mini-pit/mound (§2.3): cleared ground disc, grate logs,
~0.5–1 m³ stack of split logs (player-cut pieces, existing solid pipeline),
leaf/grass layer (`Bulk` organic — existing bulk carry), earth cover 10–20 cm
(sandy loam `Bulk`/shallow solid shell pieces the player lays by hand or
basket), 4–8 base vents left open by *not covering* there, top vent.
Footprint Ø ~1.5–2 m, charge 100–250 kg dry wood. Expected: carbonisation
front completes in 6–12 h sim time, cooling 4–12 h sealed. (Mini-pit ≤1 m³
opens in ≤2 days real-world; game scale is smaller and drier wood chosen by
the player shortens it — §2.8.3 band is the test.)

Tending loop (all by hand, no UI): walk the mound, look at smoke colour,
feel/hear crackle near vents (audio), press earth into cracks (contact work
placing `Bulk`), open/close a vent by moving cover blobs, watch for glow
through a vent after dark = too much air there → cover it. Seal fully when
smoke clears (blue→invisible) and crackle stops. Wait/cool. Open from one
side with a rake-like tool (any held solid), water bucket ready (existing
carry) if lumps flare. Sort: black lumps (charcoal solids, new material),
brown brands (re-stack into next clamp or burn as wood), ash/fines `Bulk`.

### 7.2 Cover coverage → leak area (the one new geometry query)

Measure: sample points on stack log cells' outer surface (cells already carry
`FaceSurface` tags, ARCH §1.1f); a sample is *covered* if a cover solid/`Bulk`
pile surface lies within data distance (10 cm) outside it. Leak fraction =
uncovered share; vent port area = deliberately-open patches (uncovered samples
connected to base/top rings) + crack conductance from cover material
shrinkage state. This is O(samples) on rebuild only (revision events), a few
hundred raycasts against neighbouring solids — implementer reuses solid cell
queries; if no cheap query exists at step 4, fall back to *cover pieces'* own
footprints projected on the stack bounding cone (stated approximation, ADR
records it). Either way the number entering §5.5 is an area in m² from matter.

### 7.3 Kiln/hearth building

Forge hearth: stone/clay blocks (solids) forming hood + bed recess + flue;
clay tuyere tube from player bellows. Pottery kiln: chamber of fired-clay
bricks/slabs (player-made solids — firing the bricks is itself kiln work;
bootstrap order: pit firing → first bricks → kiln, a progression the laws
give for free), firebox mouth, flue hole. Failure by overheating: wall node T
above material limit → strength-at-T → bond damage → crack = new leak port →
gas lump loses heat/air → visible sag; total failure = ash/slag `Bulk` where
the hottest solid was. No "kiln destroyed" event (law 7). Quartz-inversion
cracking (§2.4) applies to stone walls on each 573 °C cycle crossing.

### 7.4 Minute-by-minute (what hands do, how long, what feedback)

| Task | Hands | Sim time | Feedback (no HUD) |
|---|---|---|---|
| Split + season wood (prep) | Existing cut/carry | Player-paced | Wood dries as solid state (mass ↓ water, colour is species-based — steam when burned green tells the rest) |
| Stack clamp | Carry logs, place | 10–20 min | Grate/stack geometry visible; gaps = future brands (skill!) |
| Cover + vents | Carry earth `Bulk` in baskets/hands, pat down | 10–20 min | Cover gaps visible before lighting |
| Light | Carry ember (from hearth/friction) into top vent | 1 min | White steam smoke → flamelets at vent |
| Tend (visits) | Patch cracks, adjust vents by eye/smoke | Every 30–60 min check; burn 6–12 h total | Smoke white→blue→clear; crackle; vent glow at dusk if leaking |
| Seal + cool | Cover last vents with clay/earth | Cooling 4–12 h unattended (parked lump, §8 step 9) | Smoke stops; mound sinks measurably (volume shrink 50–70 % FAO — visible!) |
| Open + sort | Rake out, carry water jar, sort lumps/brands | 10–30 min | Black vs brown pieces obvious; hot lumps glow, flare if opened early |
| Forge session | Pump bellows (hand) or start wheel; tongs workpiece | Heat 3–8 min/heat (§2.8.1) | Glow colour ladder §2.7; blue flamelets; bed brightness tracks pumping rhythm |
| Shaft bellows | Build wheel→crank→rod→board; gear for cadence | One-time build ~30–60 min | Freed hands; steady blast; wheel slows audibly under load |

Satisfaction levers (design intent, testable in playtest): smoke-colour
progression as a skill instrument; mound *sinking* as a progress cue that is
matter, not UI; the first bright-yellow workpiece heating under your own arm's
work; a clamp you sealed well yielding mostly black lump vs a leaky one full
of brands — quality readable in the hand, never as a grade popup.

## 8. Implementation plan (ordered, one branch each, tests fail first)

Discipline per branch (LAWS 12 / ARCHITECTURE §5): `cargo xtask fast` green,
tests written against §2/Appendix B bands *before* the code they pass, ADR
addendum (number `00XX` per parallel-agent rule) with Prior work = §3 of this
document, deferrals into `docs/future-improvements.md` (Heat/chemistry area).
Each file ≤ 400 lines; new files named below are proposals, split further if needed.

### Step 0 — Data rows + validator (no behaviour)

- **Files:** `data/materials/engineering.ron` (new rows: `charcoal_wood`
  (per species? start one softwood char), `clay_unfired`, `clay_fired`,
  `fireclay`; extend wood rows), `data/chemistry/species.ron` *only if* spike
  in step 3 needs a condensed char species beyond `C(gr)` (prefer reuse),
  `crates/creeer_materials/src/law.rs` + validator in `creeer_tools`.
- **Fields (Appendix C):** per fuel material — proxy composition (C/H/O/N/ash
  kg/kg), HHV/LHV, moisture as state not field, `pyrolysis_yield` table vs
  final T, `pyrolysis_onset_temp`, `heat_of_pyrolysis` (signed MJ/kg),
  `char_oxidation` (A, β, Ea or k(T) curve), `ash_layer_diffusivity`;
  per refractory — k(T), cp(T), ε (existing patterns), `service_limit_temp`,
  `thermal_shock_gradient_k`, `inversion_temp` (quartz-bearing stones).
- **Tests (fail first):** validator rejects yield table non-monotonic /
  composition not summing to 1 / negative rates; made-up-material row loads
  (LAWS 2 test pattern, `law2_tests.rs`).
- **Perf/save:** none (data only; content hash covers it, ADR-0018).

### Step 1 — Temperature state on solids (+ moisture/char fractions)

- **Files (new):** `crates/creeer_sim/src/heat_state.rs` (registry:
  entity → 1–2 thermal nodes, surface area, links to ambient fixed node),
  hooks in `world/solids.rs` commit path + `items.rs` for `Bulk`
  (replace literal temperatures at new call sites with law-read values).
- **Model:** lumped enthalpy node per solid via existing `Network::add_mass`
  on a per-hearth/world island; 2-node split when solid thickness (min cell
  extent) > data threshold (start 0.08 m): surface node mass = outer 25 %,
  link `Conduction` kA/L between nodes. Initial T = ambient (surroundings).
  Severed fragments inherit parent T nodes by mass fraction (MemberHeat
  split pattern); merged `Bulk` keeps heat-capacity-weighted T (existing
  `merge`, `items.rs:188`).
- **Tests:** cooling curve vs analytic exponential (ADR-0010 method);
  log held in 800 K surroundings: surface node crosses 300 °C within band
  from Appendix B.8 (conduction-limited estimate); severed hot log keeps
  enthalpy (ledger).
- **Save/protocol:** design now, implement in step 9 (spec field reserved in
  ADR). Perf: nodes sleep when |dT| < threshold (existing island sleep).

### Step 2 — Fuel lump chemistry (single lump, no enclosure yet)

- **Files (new):** `crates/creeer_sim/src/fuel.rs` (rates §5.2.1–2,5),
  `crates/creeer_chem/src/shrinking.rs` reuse for char (§5.2.3) behind a
  sim-side adapter; data from step 0.
- **Tests (bands from §2.1/2.3):** 1 kg oven-dry spruce proxy held in inert
  500 °C bath → char yield 30–36 %, gas elements balance to 10⁻⁹, energy
  ledger closes; wet lump (100 % mdb) delays pyrolysis onset ≥2× vs dry at
  same heat flux; char lump in O₂ stream oxidises at shrinking-core curve
  within ±30 % of Levenspiel closed form (existing shrinking tests pattern).
- **Perf:** analytic rates, ≤ ~200 flops/lump/step at 10 Hz.

### Step 3 — Gas lump + airflow sweep (the spike: parcel vs Reactor)

- **Files (new):** `crates/creeer_sim/src/hearth.rs` (gas lump §5.3, ports
  §5.5 with fixed test areas), test hearth scene in `creeer_server` play
  scenes following `--play-bench fell/knap` pattern.
- **Tests (the §2.6 curve, fail first):** charcoal bed, swept air
  0/100/300/600/900 L/min at fixed fuel → bed T: <700 °C at 0 (smoulder),
  peak 1050–1350 °C near 200–400 L/min, **falls ≥80 K by 900 L/min**;
  complete-combustion carbon balance: CO₂ (+CO) carbon out = char carbon in
  ±10⁻⁹ elemental; energy ledger (fuel ΔH in = gas enthalpy rise + wall
  losses + exhaust) closes 10⁻⁶.
- **Decision recorded:** parcel-equilibrium vs `Reactor` (§5.3) by measured
  curve match + ms/step at 10 Hz. Perf gate: worst tick ≤ 5 ms in scene
  with 4 hearths (chem beside ticks).

### Step 4 — Enclosure, draft, clamp v1 (hand-watered, no bellows yet)

- **Files:** `hearth.rs` registry from contact (§5.1), `crates/creeer_sim/src/enclosure.rs`
  (coverage query §7.2 or footprint fallback), terrain-pit reuse via `Edits`
  (digging law existing, ARCH §2). Smoke/steam presentation rates (§5.7)
  emitted as replicated rates (protocol in step 9; scene-local first).
- **Tests:** clamp with 0 % / 10 % / 40 % uncovered surface at same charge:
  yield + brand fraction monotonic in leak area; 40 % case burns ≥25 % more
  mass to ash (FAO failure mode); sealed clamp holds 450–550 °C core,
  cooling 12 h after seal without O₂ admission (no reheat); mound volume
  shrink visible in solid revisions (mass conserved into gas — ledger).
- **Play scene:** scripted stack→cover→vent→seal→cool→open (§7.1) asserting
  §2.8.3 bands (35–50 kg char from 200 kg air-dry, brands ≤ 30 %).

### Step 5 — Hand bellows chamber

- **Files (new):** `crates/creeer_sim/src/chamber.rs` (V(pose), pressure,
  orifice, leaks §6.2), grip coupling in server hands path (existing grip),
  tuyere port joins gas lump (§5.5). Parts are ordinary solids/items.
- **Tests:** volume delivery 5–18 L/stroke band for a §2.5 reference build
  pumped by scripted hand motion (player-action test, law 12: drive through
  grip inputs, not a chamber API); pressure ≤ nozzle-orifice curve;
  300 L/min sustained → forge bed ≥1100 °C (§2.6 test through the chamber,
  replacing step-3 forced flow); closed-nozzle pump stalls grip at force cap
  (no energy creation — ledger).

### Step 6 — Shaft-driven chamber

- **Files:** `mech_world/work.rs` pattern (load torque entry beside Cam),
  `mech_world/types.rs` `StepOutput` gains a generic chamber-flow record
  (moles booked, like `SawHit`), crank/rod via existing parts.
- **Tests:** waterwheel-driven (existing Blades in water) sustains
  ≥200 L/min into step-3 hearth with shaft power 20–80 W (torque trace);
  jammed nozzle (closed port) stalls drive (ω→0 under load torque, no
  NaN/energy gain); reservoir build (two chambers) halves flow ripple
  (stddev of Q over a cycle) vs single chamber at same mean Q.

### Step 7 — Kiln walls, crucible path, refractory failure

- **Files:** wall node construction from solids (§5.4 cavity links),
  hollow-piece 2-node crucible link, strength-at-T read (existing material
  curves) + gradient damage hook into bond damage; quartz-inversion cycle
  counter in heat_state.
- **Tests:** kiln wall loss within ±25 % of §2.4 conduction table (steady
  state); crucible inner node reaches 1050 °C while outer at 1150 °C in
  §2.8.2 window at bellows blast; granite wall cycled 20↔700 °C ×3 shows
  inversion damage > clay wall control; overheated clay wall (inner node >
  service limit) cracks → leak port appears → gas T sags (emergent chain,
  assert the chain, not an event).

### Step 8 — Play scene + perf gate + style goldens

- **Files:** play scene (forge heat + melt-ready crucible + clamp, scripted
  player actions), style-board entries for glow ramp (goldens user-approved,
  art-style §11.5), `docs/validation/` report.
- **Gates:** worst tick ≤ 5 ms (4 hearths + forest), p99 ≤ 2 ms;
  `cargo xtask fast`; determinism replay (same inputs → same hash);
  glow LUT matches Planck integration to ΔE < 2 (test in render).

### Step 9 — Save, protocol, parked hearths

- **Save:** new optional section (next version after current; migration =
  missing → ambient/cold, one place per ARCH §4 rule): per hot solid its
  node enthalpies + fuel fractions; per gas lump its moles/T/ports. Migrate
  nothing (no pre-G3.2 player hot state exists).
- **Protocol:** temperature + presentation rates in solid replication,
  quantised, change-gated (§5.6). Clients never plan burns (server-only chem,
  ARCH §2 prediction rule) — glow is drawn from replicated T, prediction
  shows grip/bellows motion only.
- **Parked:** cold/sealed lumps sleep (thermal islands already sleep);
  hot parked clamp steps at 1 Hz abstract rate (ADR-0020 measured-rate
  pattern: rates probed from the full lump) when no player within LOD radius,
  full 10 Hz on approach — identical outcomes within stated tolerance, no pop
  (LAWS 4: same law, coarser resolution; tolerance stated in ADR).
- **Tests:** save→load→continue clamp mid-burn: bit-identical continuation
  (LAWS 10); parked vs active 12 h burn divergent < 5 % yield.

**Total shape:** steps 0–4 are the critical path to a player charcoal clamp;
5–6 the forge payoff; 7–9 kiln/save hardening. Each step is one branch at
half-day scale *after* the spike (step 3) — the ADR from that spike is the
re-planning point.

## 9. Player experience (summary; detail §7.4)

- **Hands, not menus:** stack, cover, vent, patch, seal, pump, hold tongs.
  Every control is moving matter (law 6). Airflow is felt in the arms
  (grip resistance) and seen in the bed, never read off a gauge.
- **Time:** methodical by design — clamp cycle is mostly *waiting and
  checking*, forge heats are minutes of pumping. The game must give the
  player useful work in between (wood prep, kiln building, hauling) rather
  than a wait button. Q1 (§10.1) is the user's call if that proves wrong in
  playtest; do not preempt it by time-lapsing.
- **Satisfying:** smoke-colour instrument (§7.4), sinking mound, glow ladder
  on the workpiece, bellows rhythm → bed roar, wheel-driven steady blast as
  the automation payoff that mirrors G3.1's sawmill ("your first shaft-driven
  blast is a progression milestone", `g3-plan.md:46` pattern).
- **Feedback without magic (law 8):** glow, smoke, sound, mound shape, piece
  colour in hand (black char vs brown brand). A Codex entry may *explain*
  pyrolysis/stoichiometry (plan.md nerd UI) — explanation is allowed,
  live readouts are not.

## 10. Risks, open questions, deferrals

### 10.1 Open questions for the user (decide before step 4 / step 1 respectively)

- **Q1 — Multi-hour burns.** Real-time simulated hours (recommended first
  slice: small clamp 6–12 h, work meanwhile, parked lumps keep burning) vs a
  player sleep/fast-forward system vs abstract-rate acceleration when far
  (step 9 parked mode already bounds this). *Recommendation: real time +
  parked abstraction only; revisit after playtest, never silent time-lapse.*
- **Q2 — Pyrolysis chemistry depth.** Single fitted global reaction (§5.2,
  recommended) vs multi-species gas (tar, acetic acid, methanol tracked in
  chem). Global fits FAO yields; multi-species is a G5 chemistry project.
  *Recommendation: global now, species later behind the same interface.*
- **Q3 — Bellows identity.** Generic chamber (recommended §6.4) vs new
  `MechKind`. *Recommendation: generic; kit-spawn recipe as usability fallback.*
- **Q4 — Charcoal carbon species.** Reuse `C(gr)` graphite thermodynamics for
  char (recommended: enthalpies differ little at hearth T; kinetics are ours
  anyway) vs importing a proper char species row. *Recommendation: reuse,
  record the approximation in step-0 data comments.*
- **Q5 — Wall failure depth in G3.2a.** Leak-on-overheat + inversion damage
  (step 7) vs full thermo-mechanical stress in bonds. *Recommendation: first;
  full stress when a built kiln's collapse is playtested.*
- **Q6 — Player heat/CO effects.** Deferred to G9 (m9). Interim: none —
  a player can stand in a 1200 °C bed unharmed in G3.2a. Acceptable?
  *Recommendation: accept for G3.2a (survival is G9), but emit the fields
  from day one so G9 needs no rework.*
- **Q7 — Small-clamp minimum size.** Physics has no minimum; below ~0.3 m³
  the mini-pit precedent (≤2 days, §2.3) takes over. *Recommendation: no
  floor in code; let leak/heat-loss physics punish tiny clamps naturally.*

### 10.2 Risks

- **Gas-lump mixing in big kilns:** one parcel assumes well-mixed; a long
  kiln with cold end will misbehave (hot end overstates). Mitigation: split
  by enclosure zones only if playtest shows it (§10.3). Test kiln ≤ 2 m first.
- **Equilibrium parcel stiffness at ignition transients:** warm starts help
  (ADR-0013) but a cold clamp + sudden air slug can spike Newton iterations.
  Mitigation: step splitting (fluids content pattern), iteration cap with
  logged fallback to previous parcel (never silent wrong answer — test).
- **Coverage query cost** on big stacks: rebuild-only sampling (§7.2) with
  footprint fallback keeps it bounded; measure in step 4 scene.
- **Time-scale frustration** (Q1) is a playtest risk, not a code risk;
  flagged now so the milestone demo can judge it with eyes open.

### 10.3 Deferrals (to enter `docs/future-improvements.md` Heat/Chemistry at implementation)

| Deferred | Why | Recorded in |
|---|---|---|
| Multi-zone gas flow in large kilns; CFD/plume | One well-mixed parcel first (§10.2) | This §10.3; ADR step 3 |
| Tar/acid/methanol species tracking; condensate recovery | Global volatiles lump (Q2) | FAO ch. 12 processes |
| Trompe (water-jet air entrainment) bellows | Needs water→air coupling fluids lacks | §2.5.3 |
| Full thermo-mechanical wall stress (beyond gradient damage) | Q5 | ADR-0010 limits (gradients) |
| Player burn/CO/smoke dose | G9 survival (Q6) | m9 §4.3 |
| Slag formation, bloomery reduction, lime calcination in-lump | G3.2b+ (boundaries §1.2) | `g3-plan.md` G3.2 |
| Colour-vision-safe glow alternatives | Project-wide deferral already recorded | future-improvements Rendering |

## 11. References and verification log

### 11.1 Fetched this session (live text, numbers used above)

- FAO Forestry Paper 41, *Simple technologies for charcoal making* (1983/87):
  ch. 1 logistics/energy equivalences `https://www.fao.org/4/x5328e/x5328e02.htm`;
  ch. 4 carbonisation Table 4 `https://www.fao.org/4/x5328e/x5328e05.htm`;
  ch. 5 pits `https://www.fao.org/4/x5328e/x5328e06.htm`;
  ch. 6 mounds/Swedish kiln `https://www.fao.org/4/x5328e/x5328e07.htm`;
  ch. 10 charcoal quality/burning `https://www.fao.org/4/x5328e/x5328e0b.htm`.
- Vintage Story wiki (API extracts): Charcoal (pit seal/timer/yield, 1300 °C
  fuel cap), Bloomery (≥1200 °C fuel, 10 h, 900 °C exit), Firepit (slot GUI)
  — `https://wiki.vintagestory.at/api.php?action=query&prop=extracts&explaintext=1&titles=Charcoal&format=json`
  (same pattern for the other two titles).
- Minecraft Wiki API: Blast Furnace (2× rate, fuel counts)
  `https://minecraft.wiki/api.php?action=query&prop=extracts&explaintext=1&titles=Blast_Furnace&format=json`.
- Internet Archive catalogue records (identifiers verified via advancedsearch):
  Tylecote (1976) `https://archive.org/details/historyofmetallu0000tyle`;
  Agricola *De re metallica* `https://archive.org/details/deremetallica50agri`
  (identifier from search response);
  Incropera et al. *Fundamentals of Heat and Mass Transfer*
  `https://archive.org/details/fundamentalsofhe0000incr_d9u1` (identifier from
  search; the correlations themselves are already implemented and cited in
  `convection.rs`/`environment.rs`);
  Rice (2015) *Pottery Analysis*
  `https://archive.org/details/pottery-analysis-a-sourcebook-rice-prudence-2nd-ed-2015`.

### 11.2 Bibliographic (in repo ADRs/data; not separately fetched)

- Incropera, DeWitt, Bergman & Lavine, *Fundamentals of Heat and Mass Transfer*
  — convection/radiation correlations (`convection.rs:1`, `environment.rs`).
- Gordon & McBride, NASA RP-1311 (CEA equilibrium); McBride et al.
  NASA/TP-2002-211556 (NASA-9) — ADR-0013.
- Levenspiel, *Chemical Reaction Engineering* ch. 25 (shrinking core) —
  `shrinking.rs:1`.
- EN 1991-1-2 / EN 1993-1-2 / EN 1995-1-2 Eurocodes — structural fire values
  already in `engineering.ron` headers.
- FPL Wood Handbook GTR-282 — green wood values in `engineering.ron` comments.
- Di Blasi, *Prog. Energy Combust. Sci.* 34 (2008) pyrolysis review; Antal &
  Grønli, *Ind. Eng. Chem. Res.* 42 (2003) charcoal review — §3.2 survey basis.
- Charity, blackbody colour table — already cited at `physics_view.rs:320`.

### 11.3 Repo verification (grep/read this session)

- Thermal: `network.rs:15,19,33,116,175,182`; `convection.rs:113`;
  `environment.rs:69,105,109`; ADR-0010 (incl. limits: pairwise radiation,
  one node per part, two-phase deferred).
- Chem: `kinetics.rs:26,69`; `reactor.rs:29,186`; `shrinking.rs:19,54`;
  `lib.rs:36`; species `C(gr)` `data/chemistry/species.ron:1789`.
- Heat-in-structures: `crates/creeer_sim/src/heat.rs:40,125,172,209,237`;
  audit note server never applies it (`structure-fea.md:256`).
- Fluids: `pipes/gas.rs:1,16,80`; `surroundings.rs:21,47,241`;
  pipe↔surface heat exchange deferred (future-improvements, Fluids).
- Mech: `mech_world/types.rs:19,210,228,237`; `mech_world/work.rs:7,20,136,266`;
  `creeer_mech/src/lib.rs:1` (sandbox drivetrain, ADR-0012).
- Items/solids: `items.rs:137,188`; `items/codec.rs:147`; SolidBody has no
  temperature (ARCHITECTURE §1.1); `Bulk::of` absent (future-improvements).
- Render: `palette.rs:36` FromTemperature; `art-style.md:116` hot token;
  `physics_view.rs:310,313,328`; `heatmap.rs:1`; `scene.rs:51` emissive.
- Material rows present: steel_s235 `:14`, copper_c11000 `:185`, spruce_c24
  `:254`, granite `:404` (melting `:423`), spruce_green `:496`, pine_green
  `:540`, birch_green `:581`, oak_green `:629`. No charcoal/clay rows.
- Lab precedent: `lab_runs.rs:84,126` (Furnace species list + parcel tick);
  `lab.rs:49` calcination preset.
- Banned-words gate scans Rust identifiers, comments stripped
  (`xtask/src/banned/scan.rs:1`) — this markdown is out of its scope; proposed
  code names in §8 nevertheless avoid banned parts.

### 11.4 Fetch failures recorded (not cited for numbers)

Wikipedia (all titles) returned HTTP 429; Britannica 403; Create Fandom wiki
403; DuckDuckGo search challenge; TerraFirmaCraft wiki 502; FPL GTR-282 PDF
502; `thermopedia.com` bot wall; a guessed Stanford PDF URL 404. Where a claim
rested only on a failed fetch (TFC numeric windows §3.1, Di Blasi/Antal §11.2),
the text says so and no number is taken from it.

## Appendix A — Number cheat sheet for the implementer

| Quantity | Value | Source |
|---|---|---|
| Dry wood HHV / LHV | 18–20 / 17–18 MJ/kg | §2.1 |
| Charcoal HHV | 29–36 MJ/kg (by fixed C) | FAO Table 7 |
| Stoich air, charcoal / dry wood | 11.5 / ~5.1–6.2 kg/kg (9.6 / ~4.3–5.2 m³/kg) | App. B.5 |
| Pyrolysis onset / self-heating | ~270–280 °C → ~400 °C unaided | FAO ch. 4 |
| Char yield vs final T | 42 % @300, 33 % @500, 30 % @700 °C | FAO Table 4 |
| Good charcoal | ~75–86 % fixed C, final T ~500 °C | FAO ch. 4 |
| Mound yield (field) | 1 t char : 4 t good – 6 t common air-dry wood | FAO ch. 6 §6.2 |
| Mini-pit time | ≤ 2 days (≤1 m³) | FAO ch. 5 §5.1.1 |
| Forge bed with blast | 1100–1300 °C | §2.2/2.6 |
| Hand bellows delivery | 5–18 L/stroke; 100–500 L/min sustained | §2.5 |
| Bellows pressure | 0.5–2 kPa hand/weighted | §2.5 |
| Nozzle Ø20 mm @1 kPa | ~460 L/min | §2.5 |
| Clay wall k / stone k | ~0.8 / ~2.5 W/m·K | §2.4 |
| Draper point | 525 °C / 798 K | art-style §3.5 |
| Copper melt enthalpy (to 1150 °C) | ~0.65 MJ/kg | App. B.7 |
| Steel sensible to 1100 °C | ~0.65 MJ/kg | §2.8.1 |
| Human crank peak (repo) | 180 W; stall 40 N·m | mech_world/work.rs:7 |

## Appendix B — Worked calculations (inputs stated; recompute in tests)

**B.1 Wet-wood net heat.** Per kg oven-dry wood at moisture m (dry basis):
chemical HHV 19 MJ; evaporating m kg water costs m×2.44 MJ on top of dry-fuel
LHV accounting (using HHV here and charging full latent heat is the consistent
pair; LHV form: (HHV−2.44·m)/(1+m) MJ per kg wet — the §2.1 table).
m=0.15 → (19−0.37)/1.15 = 16.2 MJ/kg wet. ✓ matches table.

**B.2 Natural draft.** §2.2 formula: 9.81×2×1.225×(1−288/800)=15.4 Pa;
v=√(2×15.4/(2×1.225))≈3.5 m/s through ζ=2 opening… with hot density in the
duct the volume flux at A=0.02 m² ≈ 0.07–0.10 m³/s hot ≈ 0.05–0.07 kg/s cold
equivalent — order 100 L/s class as stated (ζ and areas vary; ±50 % honest band).

**B.3 Wall conduction.** Q=kAΔT/L: clay 0.8×2×900/0.2=7.2 kW ✓ (§2.4 table
recomputed identically).

**B.4 Bellows.** Wedge Vmax=(1/3)×0.35×0.75×0.20=0.0175 m³=17.5 L; delivered
×0.55 ≈ 10 L/stroke; ×24/min = 240 L/min; mass 240 L/min×1.2 kg/m³=17 kg/h;
O₂-capped charcoal 17/11.5=1.5 kg/h; chemical power 1.5×32 MJ/h=13 kW…
at bed efficiency losses (§2.6) net to load ~1–3 kW. ✓ consistent with §2.8.1.
Nozzle: Q=Cd·A·√(2Δp/ρ)=0.62×3.14e-4×√(2000/1.2)=7.9e-3 m³/s=475 L/min @1 kPa.

**B.5 Stoichiometry.** C+O₂: 12 g C needs 32 g O₂; air 23.2 % O₂ by mass →
32/12/0.232=11.49 kg air/kg C; ÷1.20 kg/m³=9.58 m³/kg ✓.
Wood proxy CH₁.₄₄O₀.₆₂ (per C: 12+1.44+9.92=23.36 g/unit): O₂ needed per C =
1+1.44/4−0.62/2=1.05 mol → 33.6 g O₂/23.36 g=1.44 kg O₂/kg → ÷0.232=6.2 kg
air/kg dry wood (table rounds ~5.5–6.2 by proxy choice; implementer fits per
species and tests the *fitted* value, band stated in step 0).

**B.6 Radiation/convection split.** σT⁴ at 1273 K: 5.67e-8×(1273)⁴=149 kW/m² ✓
table. Crucible convection at jet h=100, ΔT=300: 30 kW/m² — still 5× below
radiation gross at 1400 K cavity (444 kW/m²×εF≈0.75 → 333). At 800 K cavity:
75×0.75=56 vs convection (h25×ΔT200=5) — radiation still dominant; crossover
only below ~600 K. ✓ §2.7 claim.

**B.7 Copper melt enthalpy.** Solid cp≈385 J/kg·K avg to 1085 °C:
385×1065≈410 kJ; fusion 205 kJ; liquid cp≈490×65≈32 kJ → ≈0.65 MJ/kg ✓.

**B.8 Log surface heat-up (step-1 test band source).** Semi-infinite solid,
spruce k=0.25 W/m·K, ρ=450 (seasoned), cp=1600: effusivity e=√(kρcp)=424
J/m²K√s. Surface held at 800 K by radiation+convection (combined h_eff≈150
W/m²K at 1100 K gas — radiation-linearised 4εσT³≈4×0.9×5.67e-8×800³≈105 plus
convection) — lumped 2-node (step 1) vs this analytic surface-node solution
should agree surface T(60 s) ≈ 250–350 °C within ±25 %; test asserts the band,
not a point value.

## Appendix C — Proposed pack-data fields (step 0 spec)

All SI, unit strings per `creeer_materials` conventions, every value sourced
in-row (repo style). Fuel materials (wood species rows extended; `charcoal_*` new):

```
composition: (c: "0.50 kg/kg"? ) // better: element mass fractions + ash:
             carbon, hydrogen, oxygen, nitrogen, ash  (sum = 1, validator)
higher_heating_value: "19 MJ/kg"        // dry basis
heat_of_pyrolysis: "-0.3 MJ/kg"         // signed: + = absorbs heat (fit step 2)
pyrolysis_onset: "280 °C"               // exists today as decomposes (woods)
pyrolysis_yield_char: [("300 °C","0.42"),("500 °C","0.33"),("700 °C","0.30")]
char_oxidation: (a: …, beta: …, activation: "… J/mol")  // kinetics.rs form
ash_layer_diffusivity: "… m^2/s"        // shrinking.rs Particle.diffusivity
volatile_proxy: (co: …, co2: …, h2o: …, h2: …, ch4: …) // mass fractions of gas yield
ignition_surface_temp: "320 °C"         // informational: flame sustain check data
```

Refractory/wall materials (new rows `clay_unfired`, `clay_fired`, `fireclay`;
extend `granite`):

```
conductivity / specific_heat / emissivity   // existing curve fields
service_limit: "1100 °C"                    // strength→0 anchor; curves carry shape
thermal_shock_gradient: "400 K"             // across 2-node split before damage
inversion: Some(("573 °C", "0.01"))         // quartz-bearing only; (T, ΔV/V)
shrinkage_crack: "0.15 m^2/m^3·K"?          // earth covers: leak growth (step 4 fits)
```

Validator: fractions sum to 1±1e-6; yield monotonic non-increasing in T;
rates ≥0; onset < service limits; every fuel row element-balances against
its volatile proxy + char + ash at 500 °C reference point (the §5.2 closure).

## Appendix D — Test matrix (fail-first list for §8 steps)

| Step | Test (player-action or headless scene) | Expected band (source) |
|---|---|---|
| 0 | validator rejects broken fuel rows; made-up fuel loads | §8 step 0 |
| 1 | hot solid cooling; sever keeps enthalpy; insulated log heats surface-first | analytic ±10 %; ledger 10⁻⁹ (ADR-0010 method) |
| 2 | inert pyrolysis yield @300/500/700 °C; wet vs dry onset delay | FAO Table 4 ±3 pts (B.1) |
| 3 | airflow sweep peak + over-blown fall; C/E ledgers | §2.6 table; 10⁻⁶ closure |
| 4 | clamp leak sweep; sealed hold; play-scene yield | §2.8.3 (33–50 kg/200 kg) |
| 5 | hand-pumped volume/pressure; stall on closed nozzle | §2.5 bands (5–18 L, ≤1.3 kPa hand) |
| 6 | shaft drive flow + watts; jam stall; reservoir ripple halved | §2.5, §6.3 |
| 7 | wall steady loss; crucible inner/outer; inversion damage; crack→sag chain | §2.4 table ±25 %; §2.8.2 |
| 8 | worst tick/p99; determinism hash; glow LUT ΔE | ≤5 ms / ≤2 ms; bit-equal; ΔE<2 |
| 9 | save/load mid-burn bit-equal; parked vs active yield | LAWS 10; <5 % divergence |

*End of research document. Implementation starts at §8 step 0 with an ADR
addendum citing this file as prior-work survey.*





# G3.2b — Smelting and casting metal: research for implementation

- **Status:** research only (2026-12-12, branch `agent/research-g3-metal-casting`).
  No code is proposed as written; §4 is a plan a later engineering agent implements
  branch by branch. Authorities: `LAWS.md`, `plan.md` (Phase B principles 13–14),
  `docs/milestones/g3-plan.md` §G3.2, `ARCHITECTURE.md` §1–2, ADR-0010 (thermal),
  ADR-0013 (chemistry), ADR-0016 (multi-rate coupling), ADR-0046 (one solid/contact
  system), ADR-0056 (one material law), ADR-0057 (shape is truth), ADR-0059 (bonds),
  ADR-0062 (powered contacts). Every file/function claim below was verified with
  read/grep on this branch tip; line-level pointers are given where they matter.
- **Decision in one line:** copper and bronze are **crucible melts of reduced metal**
  (reduction and melting in one fire, in one vessel the player tips by hand);
  iron is a **bloomery sponge that is never melted**, consolidated by hot hammer
  work through the existing trip-hammer contact path. Both are the *same* generic
  machinery — a heated charge of `Bulk` matter in a container, reacted with
  `creeer_chem`, heated with `creeer_thermal`, poured/solidified into a mould
  cavity, and born as a `SolidBody` whose material law is synthesised from its
  **composition and porosity** (pack-data curves, no per-metal code, LAWS 2/7).

## How to read this (and what "estimate" means)

Numbers are in SI. A number labelled **[pack]** already exists in this repo's data
(file cited). A number labelled *(measured)* is a published/handbook value.
*(experiment)* is from replica smelts. *(estimate)* is my calculation from first
principles — the implementing branch must replace it with a measured source or a
play-bench calibration and say so in its ADR. Temperatures are °C unless K shown.

---

## 0. The laws, applied to metal

1. **No "smelting" feature (LAWS 1, 7).** There is no smelt button, recipe, furnace
   GUI or output slot. There is a clay vessel (a container piece), a charcoal fire
   (bulk carbon burning in air), ore (bulk mineral matter) and a mould (a solid
   with a cavity). "Smelting", "casting", "alloying" are words for what the
   chemistry and heat transfer do to that matter. A branch that adds a
   `smelt_*(material)` match is wrong on arrival.
2. **Mass and energy close (LAWS 3).** Every kilogram dug is accounted: metal,
   slag, gas (CO/CO₂/H₂O off the top), crucible loss to the fire's ash. Every
   joule of charcoal is booked by the thermal/chem ledgers that already exist
   (`creeer_network::Ledger` in both solvers).
3. **No magic knowledge (LAWS 8).** No temperature readout, no "% melted", no
   alloy-ratio HUD. The player reads glow colour (blackbody, art token `hot`,
   `docs/art-style.md` §3.5), flame, smoke, slag crust and the sound of the fire —
   exactly what a smith reads. A paper drawing or a marked mould *is* allowed:
   it is a thing in the world.
4. **Precision is technology (plan principle 13).** First bronze is judged by eye
   and by bar weight in the hand; a balance, a marked scoop and a paper pattern
   are later tools, each with data-pack accuracy. Nothing snaps a pour.

---

## 1. The real thing

### 1.1 Fire, air and the temperature ladder

All of G3.2 is one problem: **get carbon to burn where the charge is, hot enough,
long enough, without blowing the charge away**. The chemistry is combustion plus
reduction; the engineering is airflow and insulation.

| Fire | Air | Peak useful temperature | What it can do |
|---|---|---|---|
| Open wood fire | natural | 600–850 °C in the flames; ~600 °C at a pot | cooking, drying, pottery bonfire firing |
| Charcoal hearth, no blast | natural draught | 900–1000 °C local | melt tin (232 °C), lead, solder; barely copper with a small charge |
| Charcoal hearth + hand bellows | forced, ~10–40 L/s pulses | 1100–1350 °C at the tuyère zone | **copper/bronze crucible work; forge welding heats** |
| Bloomery shaft + bellows | forced, steady | 1100–1350 °C in the reduction zone; slag liquid at ~1200 °C | **iron bloom (never melted)** |
| Blast furnace (deferred, §6) | forced, tall shaft, coke/limestone | >1400 °C at hearth; iron liquid (eutectic ~1154 °C) | pig iron — a later milestone's machine |

Why charcoal, not wood *(measured)*: dry wood ≈ 15–19 MJ/kg (about half water and
volatiles by mass in a green log; effective ~8–12 MJ/kg as burned in an open fire).
Charcoal is 75–90 % fixed carbon, ≈ 28–33 MJ/kg, burns with almost no flame
(radiant, smokeless once lit), and — decisively — its bed does not collapse into
ash the way wood does, so air passes through it. Pure carbon to CO₂ releases
393.5 kJ/mol (32.8 MJ/kg); to CO only 110.5 kJ/mol (9.2 MJ/kg). A hearth's job is
to burn to CO₂ *in the bed* (releasing the heat where the crucible sits) and let
the CO do reduction work above, burning to CO₂ at the throat with the blue-tipped
flame smiths watch. Adiabatic flame temperature for charcoal in air is ≈ 2000 °C
in theory; real hearths lose most of it to walls, radiation and cold charge,
which is why the ladder above tops out where it does. No code constant decides
this: it falls out of `creeer_chem` equilibria + `creeer_thermal` losses.

**Charcoal making is a predecessor, not part of this topic's scope but a stated
dependency:** earth-covered stacks or pit pyrolysis convert ~20–25 % of dry wood
mass to charcoal *(experiment)* (1 t dry wood → 200–250 kg charcoal), taking
half a day to two days unattended. G3.2's first play scene should be able to run
on a creative/test supply of charcoal; survival charcoal-making is one generic
process (heat wood in low oxygen; `creeer_chem` pyrolysis is a bigger kinetics
job — record in `docs/future-improvements.md`, do not fake it inside G3.2).

### 1.2 Copper from malachite: the first metal

Copper is first because it is forgiving: its melting point (1084.6 °C **[pack]**,
`data/materials/engineering.ron` `copper_c11000`) is reached in a bellows hearth,
its common oxide/carbonate ores reduce easily, and the metal is castable in
simple moulds at ~1150 °C pour.

**Ores.** Realistically available to a first player, in order of ease:

1. **Native copper** — metallic Cu already; needs only melting (and de-oxidation).
2. **Malachite** Cu₂CO₃(OH)₂ — the brief's ore. Green hydroxycarbonate.
   Molar mass 221.1 g/mol; Cu fraction **57.5 %**; density 4000 kg/m³ **[pack]**
   (`data/geology/minerals.ron:26`), Vickers hardness 2.0 GPa **[pack]**.
3. **Cuprite/tenorite** Cu₂O/CuO in oxidised zones — Cu fractions 88.8 % / 79.9 %.
4. **Chalcopyrite** CuFeS₂ in porphyry ore — the world's common copper ore and
   this game's generated porphyry copper rock **[pack]** (`rocks.ron:54`, graded
   chalcopyrite/bornite/molybdenite) — but a **sulphide**: it needs roasting and
   matte smelting (§1.2.4). Deferring it is a worldgen problem, flagged in §6:
   today *no rock in `data/geology/rocks.ron` contains malachite at all*
   (verified §3.4), so the first-loop ore must be added as data.

#### 1.2.1 Step by step (crucible route, the G3.2 default)

1. **Sort and crush** the ore to nut-size (5–20 mm). Crushing is already generic
   contact work; particle size later sets reduction rate via the shrinking-core
   model (§1.5.2 in `creeer_chem/src/shrinking.rs`).
2. **Charge the crucible**: crushed malachite mixed with charcoal pieces and a
   little crushed siliceous rock (quartz sand) as flux. Typical historic and
   replica ratios for oxide/carbonate ores: roughly **1 part charcoal to 3–5
   parts ore by mass** in the charge, *plus* the fuel that keeps the fire going
   around the crucible (§1.2.3). The crucible is then buried in glowing charcoal
   in the hearth — it is heated from outside; it is not a pot on a flame.
3. **Heat and calcine** (≈300–400 °C): malachite decomposes before it reduces:
   `Cu₂CO₃(OH)₂ → 2CuO + CO₂↑ + H₂O↑` (endothermic, ~0.35 kg CO₂ + gas per kg Cu
   recovered — computed §A). The charge froths and settles; this is visible.
4. **Reduce** (≈600–1100 °C, CO atmosphere from the charcoal bed):
   `CuO + CO → Cu + CO₂` and direct `CuO + C → Cu + CO`. Copper oxide is reduced
   by CO at temperatures as low as ~200–300 °C thermodynamically; in practice
   the rate needs the charge hot and the CO/air balance right. Solid copper
   prills form inside the charge and coalesce as it passes 1085 °C.
5. **Melt and collect** (1085–1200 °C): copper melts, sinks through the charge,
   and pools under a thin slag skin. Silica flux + gangue + unreduced oxide form
   that slag (a Cu₂O–SiO₂–FeO melt; liquid well below pure SiO₂'s 1713 °C).
6. **Skim and pour** (or lift the copper prills): tap/skim the slag, then tip the
   crucible with tongs into the mould (§1.7–1.9). A real smith *poles* or covers
   the melt to stop re-oxidation; green wood poles stir dissolved oxygen out as
   steam — visible bubbling, and the cause of the classic Cu/Cu₂O "steam"
   embrittlement if overdone (§1.9.3).

#### 1.2.2 Mass balance (computed, §A) — per 1.00 kg Cu recovered

| Stream | Amount | Note |
|---|---|---|
| Pure malachite in | 1.74 kg | 57.5 % Cu; real sorted ore at 30–50 % Cu → **2.0–3.5 kg ore** |
| CO₂ from calcination | 0.35 kg | plus 0.08 kg H₂O vapour |
| Carbon consumed by reduction (stoichiometric) | 0.19 kg C | as `CuO + C → Cu + CO`; via CO the same carbon leaves as CO₂ |
| Slag out (gangue + flux + losses) | 0.3–1.0 kg | depends on ore dress; rich malachite → little slag |
| Copper yield (replica smelts of oxide ores) | **75–92 % of ore Cu** *(experiment)* | losses to slag (entrained prills) and crucible skull |

Energy lower bound (computed): heating 1 kg Cu 20→1085 °C ≈ 480 kJ, fusion
205 kJ/kg **[pack]**, superheat to 1150 °C ≈ 30 kJ → **≈0.72 MJ/kg**, plus
calcination/reduction enthalpy and heating the gangue. At 30 MJ/kg charcoal that
is 0.024 kg of charcoal *in theory*; a real small crucible in an open hearth
turns over perhaps 5–15 % of fuel energy into the charge (radiation from the
crucible at 1400 K is ≈5 kW for ~0.03 m² exposed at ε≈0.8 (σ ε A(T⁴−T₀⁴)); conduction
into the hearth and heating the crucible itself (0.5–1 kg of clay) dominate).
Replica copper crucible smelts therefore burn **≈1–3 kg charcoal per kg copper**
*(experiment, order of magnitude — implementing branch: calibrate in the play
bench and record)*. The lesson for the plan: **fuel is a cost the player feels**
(~2 kg of charcoal ≈ 8–10 kg of wood burned down), and a bigger, better-insulated
hearth is measurably thriftier. That must emerge from the thermal network, not
from a recipe constant.

#### 1.2.3 Sulphide copper (chalcopyrite) — why it is deferred

CuFeS₂ does not reduce in a crucible; it must be **roasted** (oxidised, driving
off sulphur as SO₂ — poisonous gas the game has no lung model for yet) to a
mixture of oxides, then matte-smelted (FeS–Cu₂S melt) and converted. That is a
two-furnace industrial chain (plan.md already places sulfide roasting/matte in
a later milestone, `docs/milestones/future-roadmap.md` G3.5). G3.2 uses oxide/
carbonate/native ores only. The generated porphyry-copper rock stays in the
world; it is simply not a first-loop ore. (Flagged as a known limit, §6.)

### 1.3 Tin and bronze: the first alloy

Bronze is Cu + Sn (typically 5–12 % Sn for tools; bells 20 %+). Tin itself comes
from **cassiterite** SnO₂ (Sn fraction 78.8 %, density 6950 kg/m³, hardness
11 GPa **[pack]**, `minerals.ron:39`) by the same carbothermic reduction:
`SnO₂ + C → Sn + CO↑` (0.10 kg C per kg Sn to CO₂; 0.20 kg to CO — §A), at
temperatures the metal itself (m.p. 232 °C *(measured)*) makes easy — the
difficulty is keeping it from oxidising and losing tin to slag. As with copper,
*no rock in the current pack is graded in cassiterite* (verified §3.4) — a data
gap for the implementing branch, not a code problem.

**Alloying practice** (historic and modern foundry alike): melt the copper,
skim, then add the tin (as metal, or cassiterite + charcoal to reduce in the
melt) and stir with a carbon/wood rod. Tin dissolves fast; the melt's colour
and skin change visibly. Bronze Age smiths often co-smelted copper and tin
ores; the result is the same liquid, with more slag.

**Why 10 % tin (measured, Cu–Sn phase diagram / ASM):**

| Property | Pure Cu (cast) | Bronze 5 % Sn | Bronze 10 % Sn | Bronze 12 % Sn |
|---|---|---|---|---|
| Liquidus | 1085 °C | ~1050 °C | ~1000 °C | ~990 °C |
| Solidus | 1085 °C | ~950 °C | ~830 °C | ~800 °C |
| Freezing range | 0 K (sharp) | wide, mushy | ~170 K, very mushy | wider |
| Pour temperature (small work) | 1150–1200 °C | 1100–1150 °C | 1080–1150 °C | 1050–1120 °C |
| Density (solid) | 8940 **[pack]** | ~8840 | ~8750 | ~8710 *(computed §A)* |
| As-cast UTS / yield | 150–220 / 40–70 MPa | 200–280 / 80–140 MPa | 250–350 / 100–180 MPa | 280–380 / 130–200 MPa, brittle rise |

*(ranges: ASM Handbook vol. 2 / Callister-type compilations; implementing branch
must pin one alloy row to one cited table — §4 step S0.)*

Two facts drive the whole casting design:

- **Freezing range.** Pure copper freezes at one temperature (a skin grows
  inward, feeding is easy). 10 % bronze freezes over ~170 K: a wide mushy zone
  of dendrites + liquid that cannot feed shrinkage well → **porosity unless fed**
  (§1.9). The wide range is also why bronze casts beautifully into detail
  (long mushy freezing = fluid in the mould longer, at lower pour temperature)
  and why it **segregates**: the last liquid is tin-rich ("inverse segregation" /
  tin sweat on bells). In-game this must be *cooling-rate and composition*
  physics, not a quality die-roll.
- **Workability.** Cast bronze is hardenable by cold work (hammering the edge
  after casting) and annealable (heat to dull red, cool — copper alloys do not
  quench-harden; annealing softens). A cast bronze axe blank is therefore
  finished by the same hot/cold hammer contacts as any other solid (§4 S7).
  Pure copper is too soft for an edge (annealed yield 69 MPa **[pack]**) — the
  player *feels* bronze as progress through `apply_contact` sizing, with no
  tier list anywhere in code.

### 1.4 Iron: the bloomery (reduction without melting)

Iron is the hard case and the reason G3.2 has two different processes that are,
underneath, one: **a gas–solid reduction reactor whose product is a solid
sponge, plus a slag that is liquid**. Pure iron melts at 1538 °C; a charcoal
hearth with hand bellows cannot reach it inside a clay crucible, and clay that
could would be fluxed by iron oxide. Every pre-industrial iron tradition solved
this the same way: **don't melt it**.

#### 1.4.1 The shaft furnace and its zones (emergent, not coded zones)

A bloomery is a clay shaft (0.5–1.5 m tall, 0.3–0.6 m across), tuyère(s) near
the base driven by bellows, charged from the top with alternating ore and
charcoal. Gas rises, solids descend. The classic zone picture is a *result* of
counter-current heat and mass transfer, and in Creëer it must remain a result
(nothing in code may name a zone):

- **Top/drying (200–400 °C):** ore dries; goethite/limonite loses water.
- **Reduction zone (700–1200 °C):** rising CO reduces the ore in stages
  (§1.4.2). Incoming ore is preheated by the exhaust gas — this counter-current
  exchange is why a shaft furnace is fuel-thrifty and a crucible is not.
- **Slag zone (~1150–1250 °C at the tuyères):** gangue + FeO form liquid fayalite
  slag (§1.4.3) which drips down past the bloom; the bloom itself stays solid.
- **Combustion zone at the tuyère:** C + O₂ → CO₂ (heat), then CO₂ + C → 2CO
  (Boudouard, endothermic, >~700 °C) regenerating the reducing gas.

#### 1.4.2 Reduction sequence and its temperatures

From hematite down (Ellingham / Gaskell; the repo's chem tests already walk this
exact ladder — `reaction_tests.rs:194` "hematite and magnetite, magnetite …
wüstite and iron", verified §3):

```
3 Fe₂O₃ + CO → 2 Fe₃O₄ + CO₂     (begins ~300–400 °C, fast >600 °C)
 Fe₃O₄ + CO → 3 FeO + CO₂        (wüstite stable only >~570 °C)
 FeO   + CO → Fe + CO₂           (needs >~700 °C for useful rate; equilibrium CO fraction rises with T)
overall (via CO):  Fe₂O₃ + 3 CO → 2 Fe + 3 CO₂   ΔH ≈ −25 kJ/mol (≈ thermoneutral)
overall (direct C): Fe₂O₃ + 3 C → 2 Fe + 3 CO    ΔH ≈ +493 kJ/mol = 4.41 MJ per kg Fe
```

The last line is the energy truth of the bloomery: if carbon does the reducing
directly it costs 4.4 MJ/kg Fe of reaction heat *plus* all sensible heating —
but in a shaft furnace most reduction is by CO, which is regenerated by the
Boudouard reaction lower down and paid for by combustion heat at the tuyère.
Either way the books close in `creeer_chem` if the reactions and the thermal
network share one enthalpy ledger (ADR-0016). Stoichiometry per kg Fe in the
bloom (computed §A): 1.43 kg pure Fe₂O₃ (ore at 60 % Fe₂O₃ and 70 % recovery →
~3.4 kg ore), 0.32 kg carbon minimum to CO (0.40 kg as 80 %-carbon charcoal) —
and real furnaces burn **2–5 kg charcoal per kg of bloom iron** *(experiment)*,
the rest being heat losses, heating 100+ kg of furnace and charge, and CO
escaping unburned at the top. Recovery of ore iron into the bloom is typically
**50–75 %** *(experiment)*; the rest is lost to slag as FeO (which is also
necessary: slag *must* carry some FeO to stay fluid).

**Time.** Replica bloomeries run **6–12 hours** for a 10–30 kg bloom
*(experiment: Crew's and others' experimental furnaces)*. That is the single
biggest player-experience problem in G3.2 (§5, §6): a real-time 10-hour smelt
is not a game loop. The honest solution is the existing simulation-LOD idea
(ADR-0020 abstract mode): the furnace is a slow thermal/chem island that keeps
stepping while tended, and runs abstracted while the player is away — never a
timer that "completes" a recipe.

#### 1.4.3 Slag: the liquid that makes solid iron possible

Gangue is mostly SiO₂. With FeO it forms **fayalite** Fe₂SiO₂₄ (2FeO·SiO₂),
melting at **1205 °C** *(measured)* — conveniently inside bloomery range and
~500 K below pure silica. Bloomery slag is a fayalite–wüstite melt carrying
30–55 % FeO; its viscosity at 1200–1300 °C is ~0.5–5 Pa·s (100–1000× water),
it is denser than the bloom's effective density once the bloom is solid, and it
either taps out a side hole (tap-slag furnace) or pools around/under the bloom
(block slag furnace) to be broken off after. Limestone flux (CaO) is *not*
typical in early bloomeries (it makes slag more fluid but also attacks the
furnace and is a later blast-furnace practice) — do not add it to G3.2.

Player-visible slag behaviour the simulation must produce: a glowing runnel
that freezes in strings where it lands; a crust over the melt in the crucible;
slag that *must* be got rid of (it is mass stolen from the bloom, and slag left
in the iron is a weld defect §1.4.4). Slag is its own material (fayalite glass,
brittle, hard, dense ~3.5–4.0 g/cm³ solid) with a `MatterLaw` like any other —
dug slag heaps are archaeology, and in-game they are a readable record of
whether the run was hot enough.

#### 1.4.4 The bloom and its consolidation (hammering is a process step)

What comes out of the furnace is a **bloom**: a fist-to-head-sized sponge of
nearly pure iron particles welded at their contacts by temperature and pressure,
shot through with slag veins, carbon content anywhere from 0.02 % to ~0.5 %
(higher near the tuyères where CO carburises hot iron), porosity 20–40 %.
It is useless until consolidated:

1. **Reheat** to welding heat, 1100–1250 °C (bright yellow-white; §1.1 ladder —
   the forge hearth, not the bloomery shaft).
2. **Hammer** (hand hammer, then trip hammer): each blow compacts pores,
   squeezes liquid/slushy slag out (it sprays and drips — mass leaves as slag
   Bulk/droplets), and pressure-welds iron particles. Two to five reheat cycles
   turn a sponge into a dense bar (*experiment*). The hammer *sound* changes
   from dull thud (porous) to ring (dense) — a real smith's test, and a perfect
   no-HUD feedback (§5).
3. Result: **wrought/bloom iron** — fibrous (slag stringers along the work
   direction), E ≈ 190–210 GPa, UTS ~270–350 MPa, yield ~180–250 MPa,
   elongation 20–40 % *(measured ranges)*. Soft, tough, weldable, rust-prone.
   It is *not* the pack's `steel_s235` (a modern mild steel: yield 235, UTS
   360 MPa **[pack]**) and must not silently become it: bloom iron gets its own
   data row (§4 S0) so a made-up-material test can prove the row is data.

**Failure modes a player can cause (all emergent):** too cold a run → slag never
fluid, bloom is a cold sponge full of unreduced ore ("a hot lump of gravel");
too much blast → bloom oxidises/burns back to FeO at the tuyère side; too
little → reduction stalls; slag not tapped → it chills around the bloom and
the run ends with bloom and slag fused (§6 abstract-mode note). Each is a
temperature/composition outcome, never a rolled failure.

#### 1.4.5 Crucible iron and steel — explicitly not in G3.2

Melting iron in a crucible (1538 °C, carbon-saturated in a closed clay pot to
make crucible steel, Huntsman-style) needs coke furnaces and refractory
technology two milestones away. plan.md places pig iron/steel in G4
(`docs/milestones/future-roadmap.md` G3.7/G4). G3.2's iron ends at consolidated
bloom iron bars/blanks. If a player builds a hotter hearth, the physics should
still refuse gracefully (clay crucible fluxes and fails — a thermal/chemical
outcome of the crucible material's data, §1.6), not a "not yet unlocked" popup.

### 1.5 Crucible melting vs bloomery: one decision table

| | Copper/bronze (crucible) | Iron (bloomery) |
|---|---|---|
| Product phase | liquid metal in the vessel | solid sponge in the furnace |
| Charge | ore + charcoal + flux, *in* the crucible | ore + charcoal *in the shaft*, air blown in |
| Vessel's job | contain liquid; survive 1200 °C; be tipped | contain a 1200 °C gas/solid reactor; be broken or tapped |
| Reduction | mostly in the melt/percolating CO | gas–solid, shrinking cores (§1.4.2) |
| Heat source | charcoal *around* the crucible | charcoal *in* the charge (same material, two geometries) |
| Output handling | pour (§1.8) | pull the bloom, hammer it (§1.4.4) |
| In Creëer code | container piece + pool + Reactor | built solid cavity + Reactor + shrinking-core ore |

The last row is the design: **the same charge/reactor/thermal machinery, two
vessel shapes**. A crucible is a hollow piece; a bloomery is a stack of solids
with a cavity. Neither is a machine type.

### 1.6 Crucibles and tongs (the unglamorous critical path)

- **Crucible material:** fired clay (kaolinitic, grog-tempered) for copper/bronze;
  clay–graphite for modern foundry work. Real limits: thermal shock on first
  heat (preheat beside the fire or it cracks — a *materials* failure the game can
  show as a crack/leak of the pool), flux attack by litharge/slag (crucibles are
  single-use to few-use: 1–5 melts), capacity 0.5–5 kg metal for hand work
  (a 1 kg Cu crucible is ~15 cm across, ~0.7 kg of clay). Iron oxide eats clay
  fast — another emergent reason iron doesn't go in crucibles.
- **Data needed:** thermal conductivity, specific heat, expansion, working
  temperature where it "decomposes"/fluxes — i.e. a normal engineering-material
  row (`fired_clay`), plus a *liquid-attack* note in its law (contact with
  molten Cu₂O/slag decays `wear`). No crucible-specific code.
- **Tongs:** two iron arms + ring, gripping the crucible rim. In Creëer terms: a
  tool `Assembly` (two rod pieces + binding) whose grip takes the crucible piece
  as a held load. Two-hand lift for ≥2 kg melts (the existing two-hand carry,
  ADR-0036). Heat: the carried crucible is a thermal node at 1150 °C next to the
  player's hands — radiant flux is computable (`creeer_thermal` radiation link);
  *burn injury modelling is out of G3.2 scope* (§6) but the glow, light and
  sound must be there (art token `hot`, §3.5).
- **Pouring posture:** tipping a 2–3 kg crucible at arm's length is a strength/
  steadiness task. The pour rate (§1.8) times the player's ability to hold the
  tilt decides stream vs dribble — skill lives in the hands, not a minigame.

### 1.7 Moulds: the shape comes from a hole

Four historic mould families, in the order G3.2 should support them:

1. **Open moulds** (two stone/iron blocks with a groove, or a flat stone with a
   carved trough): the first ingots, bars and plates. The cavity is open on top —
   the melt's top surface is flat (gravity), the bottom takes the groove's
   shape. *In Creëer:* the groove is a real cut in a stone solid (wedge/plane
   contacts already exist) or the gap between two solids; there is no "open
   mould" item type.
2. **Piece/clay moulds:** a pattern (wood, wax, bone, a finished part) is pressed
   into wet clay/sand; the clay is dried/fired; the pattern is withdrawn (or
   melted/burned out). Two-piece moulds with a sprue hole. This is exactly
   solid subtraction: pattern cells subtracted from a clay solid
   (`creeer_sim::solid::subtract` already exists for cuts) — **the cavity is a
   Boolean the engine already knows how to make**, and the casting is later
   born as the inverse cells (§4 S5).
3. **Sand moulds** (green sand: silica sand + bentonite clay + water, rammed
   around a pattern in a flask — two frames): cheap, permeable (gas vents
   through the sand), rough surface, reusable sand. The industrial default for
   gear blanks and tool heads. Patternmaker's shrinkage allowance (1.0–2.0 %
   linear by alloy *(measured)*) is a data number in the pattern's making — a
   real patternmaker makes the pattern oversize; the game must let the player
   do that by carving the pattern oversize, or accept a smaller casting.
4. **Lost-wax (cire perdue):** wax model invested in clay, wax melted out,
   mould fired, metal poured, mould broken. Unsurpassed detail; mould is
   single-use. Defer to after sand moulds (§6) — it needs the same subtraction
   machinery plus a burn-out step, so it is cheap to add later *because* the
   generic path exists. That is the test of generality.

**Mould material is thermal design.** Chill (iron mould) vs slow (dry sand)
cooling is set by thermal effusivity `e = √(kρc)` of the mould face and contact
quality: stone `e≈1500–2000`, dry sand `≈800–1200`, iron `≈14000`
J/(m²K√s) *(measured, order)*. The same bronze bar frozen in a stone mould is
coarser and more porous than in an iron mould — emergent from the thermal
network if the mould face is a node, which it must be (§4 S6).

Gating (sprue, runner, riser, vents) is geometry the player cuts/carves:
- **Sprue:** the pour hole. Stream enters here.
- **Riser (feeder):** a reservoir that stays liquid longest and feeds shrinkage
  (§1.9). Its modulus (V/A) must exceed the casting's — Chvorinov again.
- **Vents:** small channels so air/gas escapes ahead of the front; a sealed
  mould with no vent gives gas porosity and misruns that *look* like cold metal.
  In game terms: an unvented cavity is a sealed volume cut into a solid — the
  fill calculation knows it has nowhere for the air to go.

### 1.8 Pouring

A poured stream is a free-surface gravity flow: exit velocity
`v = C_d·√(2g·h)` (Torricelli; h = head above the lip, C_d ≈ 0.6–0.9 by lip
shape *(measured)*), mass flow `ṁ = ρ·v·A_lip`. For game purposes (§4 S5) the
stream itself is *not* simulated as fluid: the pot's tilt and lip geometry set
ṁ, the mould pool's mass/enthalpy receive it, and the client draws a stream
mesh + droplets whose width follows ṁ. What the player controls and feels:

- **Superheat** (pour temperature above liquidus): too little → misrun/cold shut
  (§1.9); too much → gas absorption, mould erosion, coarse grain, hot tears.
  Bronze at 10 % Sn: pour 1080–1150 °C for small work *(measured practice)*;
  copper 1150–1250 °C.
- **Fill time:** a 0.5 kg bronze gear blank (≈57 cm³, §A) poured through a
  8 mm sprue at 0.5 m head fills in ~2–5 s. Thin plates (3 mm) need the mould
  full before the front's temperature falls below liquidus — a race between
  ṁ and the mould's chilling, both computable.
- **Turbulence:** a falling stream entrains oxide films ("bifilms", Campbell)
  that become crack-like defects inside the casting. A bottom-fed or
  well-basin pour is calmer. Modelling bifilms fully is out of scope; modelling
  *fallback/height* as a porosity contributor is in scope and honest (§1.9).

### 1.9 Solidification, shrinkage, porosity and defects

#### 1.9.1 How a casting freezes

Heat leaves through the mould face; a solid skin grows inward; alloys freeze
through a mushy zone (dendrite arms + interdendritic liquid) whose width grows
with freezing range. Two classical, still-used engineering models are all G3.2
needs — both are *reductions* of the Stefan problem that `creeer_thermal`'s
enthalpy formulation already solves in lumped form:

- **Chvorinov's rule** *(measured, 1940)*: freezing time
  `t_s = B · (V/A)^n`, V/A = casting modulus (m), n ≈ 2 for sand moulds,
  B = mould+metal constant (s/m²). Doubling section thickness quadruples
  freezing time. A riser's job is `modulus_riser > modulus_casting` so it
  freezes last and feeds.
- **Enthalpy (Stefan) lump:** fraction solid `f_s(T)` from the alloy's
  solidus–liquidus interval — which `creeer_thermal::Enthalpy` already
  represents as latent heat spread over `[solidus, liquidus]`
  (`enthalpy.rs:41-49`, verified §3). A lumped casting node therefore *already*
  freezes over the right interval; splitting nodes by section thickness is the
  refinement path (future-improvements "temperature gradients within a part").

Cooling rate at the solidus sets dendrite arm spacing
`λ ≈ K·Ṫ^(−1/3)` (K ≈ 50 µm·K^⅓ order for Cu alloys *(measured)*), and λ sets
grain-size strengthening (Hall–Petch, §1.10) and segregation scale. Fast chill →
fine λ → stronger, but hot-tear prone. Slow sand cooling → coarse, softer,
more porous. All from section + mould, no quality roll.

#### 1.9.2 Shrinkage: three contractions, one pipe

1. **Liquid shrinkage** (~4–6 % vol for bronzes/steels, ~1–2 % for cast iron
   where graphite precipitation compensates *(measured)*): the level falls in
   the sprue/riser — fed automatically if the riser holds liquid above.
2. **Solidification shrinkage** (similar magnitude): concentrated where freezing
   ends last → **shrinkage pipe/cavity** at the thermal centre, or dispersed
   interdendritic **porosity** in wide-range alloys (bronze's curse).
3. **Solid contraction** (linear patternmaker's allowance, §1.7): the casting
   shrinks onto cores and off mould faces; if restrained (a core, a T-junction),
   it **hot-tears** while weak in the mushy state.

Feeding arithmetic the game can do honestly (lumped): required feed volume =
solidification shrinkage × casting volume; a riser supplies it while its own
modulus keeps it liquid (open to atmosphere or a hot top). If feed < required,
the deficit *is* porosity: `p = 1 − (mass_poured)/(ρ_solid·V_cavity·(1−shrink))`
— i.e. mass conservation over the cavity volume. Porosity then knocks down
strength/density by data curves (§1.10). No die roll anywhere.

#### 1.9.3 Defect catalogue (cause → player-visible cause)

| Defect | Physical cause | What the player did / can do |
|---|---|---|
| Misrun (incomplete fill) | front freezes before filling: low superheat, slow pour, thin section, cold mould | hotter, faster, bigger sprue, preheat mould |
| Cold shut (seam where two fronts meet) | two fronts arrive below liquidus / oxidised skins | single gate, hotter pour |
| Shrinkage pipe / porosity | last-to-freeze region unfed (§1.9.2) | riser with bigger modulus; pour hotter (more liquid feed time) |
| Gas porosity (blowholes) | H₂ in Cu (steam reaction with Cu₂O on freezing), wet mould steam, oxidised melt | dry mould, degas/pole the melt, keep stream calm |
| Oxide bifilm / slag inclusion | turbulent pour, slag carried over the lip | calm basin pour, skim, don't pour the last dregs |
| Hot tear | restrained contraction in mushy state (cores, T-junctions) | collapsible sand core, fillets (geometry!), gentler mould |
| Sand inclusion / burn-on | mould erosion at high velocity/temperature | bigger gates (lower velocity), better rammed mould |

Every row is a *diagnosable physical cause* the player can change next pour.
That diagnosability — not a defect minigame — is the gameplay.

### 1.10 Resulting properties: alloy + cooling → law

The finished casting is a solid whose `MatterLaw` (ADR-0056) must be *derived*
from (a) composition, (b) porosity, (c) grain/DAS scale from cooling rate,
(d) carbon (iron only). The derivation is pack data: property-vs-composition
curves (the existing `creeer_materials::Curve` type) with measured tables —
§4 S0/S6 specifies the rows. Indicative values the rows must reproduce
*(measured ranges; pin to one cited table when implementing)*:

| Material (state) | E (GPa) | Yield (MPa) | UTS (MPa) | Elong. | Hardness |
|---|---|---|---|---|---|
| Cu annealed **[pack]** `copper_c11000` | 117 | 69 | 220 | 45 % | 0.49 GPa |
| Cu cold-worked | 117 | 250–350 | 300–380 | 5–15 % | ~1.0 GPa |
| Cu cast (porous) | 110 | 50–90 | 130–200 | 10–25 % | 0.4–0.7 GPa |
| Bronze 10 % Sn, cast in sand | ~105–115 | 100–180 | 250–350 | 10–20 % | 0.8–1.2 GPa |
| Bronze 10 % Sn, chill-cast + worked | ~110 | 250–400 | 450–600 | 5–15 % | 1.5–2.2 GPa |
| Tin (white) | 50 | 10–20 | 20–40 | high (creeps) | ~0.1 GPa |
| Bloom/wrought iron, consolidated | 190–210 | 180–250 | 270–350 | 20–40 % | 0.8–1.1 GPa |
| Mild steel S235 **[pack]** (reference, not castable in G3.2) | 210 | 235 | 360 | 26 % | 1.5 GPa |

Notes the implementing ADR must honour:

- **E barely moves** with alloy/porosity (porosity −2 % E per 1 % porosity,
  data curve); **yield/UTS/elongation move a lot** (porosity and DAS). The
  solver-visible difference between a good and a bad casting is therefore
  *strength and toughness*, exactly as in life: a porous bronze gear blank
  meshes and then sheds a tooth under the trip hammer's load.
- **Hall–Petch:** `σ_y = σ_0 + k/√d`, d = grain size from cooling rate (§1.9.1).
  For Cu alloys k is small; the dominant terms are composition (Sn solid
  solution) and porosity. Implement the curve data, not a formula in code —
  if a formula is wanted, it belongs in `creeer_materials` as a *curve
  generator from measured points*, cited.
- **Carbon in bloom iron** (0.02–0.5 %) moves UTS ±30 % and hardenability;
  composition comes from the reactor's carburisation where the bloom sat
  (§1.4.4). A bloom's carbon is a *place* outcome (near tuyère vs top), which
  is why the bloom arrives as one solid with one mean composition in v1 — and
  why zonal composition is a recorded deferral (§6), not a v1 feature.
- **Fracture energies** (`g_split` etc. in `MatterLaw`): cast metals are
  ductile-tearing estimates like the existing steel rows (50 kJ/m² **[pack]**);
  porous castings scale down by the porosity curve. Flag every such number
  "estimate" in pack data, as the existing rows do.

### 1.11 What to cast first (and what not to)

G3.2's plan (`g3-plan.md:53`) lists "bars, plates, rods, gear blanks, tool heads,
nails". Ordered by mould difficulty and usefulness:

1. **Ingot/bar in an open stone mould** — the feedstock everything else needs;
   also the *test piece*: bend it, weigh it, quench it. (Open-mould groove cut
   into stone, or two blocks.)
2. **Plate/blank in a clay piece mould** — flat bar stock for straps, saw blades
   blanks, nail rod feedstock (nails themselves are forged from rod; casting
   nails is a later trick mould — defer).
3. **Disc blank for a wooden gear's metal hub / a cast gear blank** — the G3
   demo's payoff: a bronze disc cast in a sand/clay mould from a wooden pattern
   (pattern pressed = subtraction, §4 S5), teeth then *cut* by the same contact
   machinery as wood (hot bronze cuts harder — `MatterLaw.u_saw` earns its keep).
4. **Tool-head blanks (axe/pick/sword blanks)** cast in piece moulds, then
   finished by hammering/annealing — historically exact for bronze. Finished
   steel tool heads are *forged*, never cast, in this era; the catalogue steel
   tools stay creative-kit items.

Explicitly not first: finished gear teeth as-cast (pattern complexity + hot
tears), hollow castings (cores), lost-wax art pieces, cast iron anything.

---

## 2. Prior work in games, engines and papers

### 2.1 Games

| Game (source) | Model | What is real | What is fake / to avoid |
|---|---|---|---|
| **Vintage Story** — Casting, Bloomery, Crucible, Metal wiki pages (fetched 2026-12-12) | Nuggets → crucible GUI in a firepit; fuel has a temperature; melt pours into block moulds with tongs off-hand; iron "uncastable: must be bloomed", bloomery needs ≥1200 °C fuel, 10 h block timer, output at 900 °C; alloy ratios are *ranges* (tin bronze Cu 88–92 % / Sn 8–12 %, smelt 950 °C; copper 1084 °C; iron 1482 °C) | Tier gating matches reality (iron not crucible-castable); alloy *ranges* not fixed recipes; fuel-temperature gating; tongs in off-hand; bloom concept | GUI slots + magic temperature readouts (LAWS 8); nugget currency abstracts away ore mass/grade (a nugget is 5 "units" regardless of ore); block moulds; 10 h timer is a recipe with a clock; no slag, no porosity, no composition space — bronze is a named item, not Cu+Sn liquid |
| **TerraFirmaCraft** (GitHub repo, fetched 2026-12-12: "pottery and pit kilns, to charcoal production, producing iron with a bloomery, steel making") | Crucible/bloomery/steel chain over Minecraft blocks/fires; moulds and anvil working; alloy raising temperatures tier by tier | The *chain shape* is right (charcoal → bloomery → consolidation on anvil → carburise); progression gated by achievable temperature, which is our ladder (§1.1) | Everything voxel/interaction-level is slot-and-block; temperatures are item properties; no mass/energy books. Copy the tech-tree *shape*, none of the mechanism |
| **Factorio / Minecraft smelting** | Ore item in, ingot item out after a timer | — | The exact anti-pattern G3 already rejected (`g3-plan.md:8`: "no Factorio/Satisfactory magic boxes"). Noted only as a warning |
| **Kingdom Come: Deliverance** smithing | Timing-bar/hammer minigame at a forge | Hammering *feels* central | A rhythm bar is hidden knowledge + a progress mechanic (LAWS 8 forbids). Our hammer feedback is physical (sound, deformation, slag spatter) |
| **Medieval Engineers / Space Engineers / Besiege / Stormworks** | Crafting-menu metal, or none | — | No metallurgy to adapt; their value: none falsely claimed here. (Surveyed and rejected — recorded per ADR rules.) |
| **Teardown** | Voxel destruction, material tiers × tool table | Nothing for liquid metal | Voxel matter contradicts ADR-0046/0057; tier tables contradict LAWS 2. Rejected |

**Taken:** Vintage Story's two still-true ideas — (1) achievable temperature,
not a tech tree, gates what melts; (2) alloys are composition *ranges* the
player mixes, and the liquid's measured properties fall out of the mix.
**Adapted:** TFC's chain shape. **Rejected:** every GUI, timer, nugget currency
and block mould.

### 2.2 Papers, handbooks and simple solidification models

| Source | Result | Use in Creëer |
|---|---|---|
| Chvorinov (1940), freezing-time rule `t_s=B(V/A)^n` | §1.9.1 | Riser sizing + freezing-time sanity check for lumped nodes; B per mould/metal pair is pack data |
| Flemings, *Solidification Processing* (1974); Dantzig & Rapp (2009) review | Mushy-zone physics, feeding criteria (Niyama `G/√Ṫ`) | Porosity criterion shape: feeding fails when thermal gradient/cooling-rate ratio is low — implementable as a data-calibrated lumped criterion, §4 S6 |
| Campbell, *Complete Casting Handbook* (bifilms, turbulence) | §1.9.3 defect causes | The defect catalogue's causal structure; pour-height/turbulence porosity term |
| Gaskell & Laughlin, *Introduction to Metallurgical Thermodynamics* | Ellingham diagrams, Boudouard, reduction equilibria | Already the basis of `creeer_chem` equilibrium; reaction heats §1.4.2 from its tables |
| Levenspiel, *Chemical Reaction Engineering* ch.25 | Shrinking-core model | **Already implemented** (`creeer_chem/src/shrinking.rs`, verified §3) — ore reduction kinetics reuse it directly |
| Tylecote, *A History of Metallurgy*; Craddock & Crew experimental bloomery reports | §1.4 zone picture, run times, yields, charcoal:ore ratios | The numbers in §1.4; replica-experiment ranges, not single values |
| Stefan-problem / enthalpy methods (e.g. Bender & Orszag; Voller) | Enthalpy formulation conserves energy exactly through phase change | **Already the thermal core** (`Enthalpy` + ledger). No new solver needed for v1 |

**Invented from scratch:** nothing in the physics. The one genuinely game-side
invention is representing a *pour* as lumped mass/enthalpy transfer (§1.8)
instead of a free-surface fluid sim — justified because `creeer_fluids` pipes
are incompressible networks for water/air (ADR-0014), a liquid-metal stream is
ballistic for ~1 s, and the *outcome* (mass, enthalpy, time in mould) is what
the simulation must conserve. Recorded here as the survey's conclusion.

---

## 3. Mapping onto Creëer (verified in code on this branch)

### 3.1 What exists and covers what

| Need | Existing system (verified) | Verdict |
|---|---|---|
| Species thermo (Fe oxides, Cu, Sn, C, CO/CO₂/O₂, SiO₂, CaO) | `creeer_materials::species::Species` NASA-9 polynomials, `data/chemistry/species.ron`. Present: `Fe2O3(cr)`, `Fe3O4(cr)`, `Fe.947O(cr)`, `Fe(a/c/d)`, `Fe(L)`, `Cu(cr)`, `Cu(L)`, `CuO(cr)`, `Cu2O(cr/L)`, `Sn(cr)`, `Sn(L)`, `SnO2(cr)`, `C(gr)`, `CO`, `CO2`, `O2`, `N2`, `SiO2(a-qz/b-qz/b-crt/L)`, `CaO(cr/L)` | **Covered for gases/oxides/metals.** Missing species: malachite `Cu2CO3(OH)2` (no NASA entry — needs an estimated polynomial flagged as such, fitted to ΔHf° ≈ −1517 kJ/mol *(measured)* and measured Cp), fayalite `Fe2SiO4` solid/liquid (for slag), and any Cu–Sn *solution* phase (see below) |
| Reactions + equilibrium + kinetics | `creeer_chem::reactor::Reactor` (BDF2 Newton on moles+T, ledgers), `kinetics::Reaction` Arrhenius with detailed-balance reverse rate via K_c, `equilibrium::equilibrate`. Hematite→iron walk-down already tested: `crates/creeer_chem/src/reaction_tests.rs:194-252` (verified) | **Covered.** Reactor is batch/CSTR at constant P or V with `ua`+`power` heat exchange — a crucible charge maps onto it; a bloomery shaft needs the multi-node wrapper (§4 S4) |
| Gas–solid ore reduction rate | `creeer_chem::shrinking::Particle` (film/layer/reaction times in series, `convert(x,c,dt)`) | **Covered** — this is the ore-particle model. `Bulk.grain` supplies radius |
| Melting enthalpy (solidus→liquidus spread) | `creeer_thermal::Enthalpy` (latent heat spread over melting range, `MELT_SPREAD=1 K` for pure substances), `Material.melting: Option<Melting{solidus,liquidus,latent_heat}>` (`engineering.rs:36-43`) | **Covered for pure metals and, by setting solidus≠liquidus, for alloys** — bronze row gets `solidus≈830 °C, liquidus≈1000 °C`. Fraction-solid readback needs one new accessor (§4 S6) |
| Heat transfer furnace↔charge↔mould | `creeer_thermal::Network` (Mass/Fixed nodes; Conduction/Convection/Radiation links; `receive`, `set_source`), `sim::heat::MemberHeat` (members as nodes, drift-refactorise) | **Covered as a library; not wired into the player loop** (grep: server has no thermal/chem use; `heat.rs`/`powerhouse` are sandbox scenes). G3.2 wires a small awake-island network per hot site (§4 S2) |
| Material laws for products | `MatterLaw` (`law.rs`: density, E/G, strengths, G_c×3, Atkins, hardness, u_saw/u_bore, yield/UTS/elongation) + `Material` curves vs T (`engineering.rs`). Rows exist: `steel_s235`, `steel_hardened`, `copper_c11000`, `aluminium_6061_t6`, `titanium_6al4v` (`data/materials/engineering.ron`) | **Covered for fixed rows.** Missing rows: `bronze_sn*_cast`, `tin_white`, `iron_bloom`, `charcoal`, `fired_clay`, `slag_fayalite`. Missing *synthesis*: property-vs-composition curves → law (§4 S6) |
| Loose charge matter | `Item::Bulk{mass, composition: Vec<(name,mass_frac)>, temperature, specific_heat, grain, bulk_density}` (`items.rs:137-195`), merge/split conserving mass+heat | **Covered** — ore, charcoal, slag, prills are Bulks. `Bulk::of` constructor is still owed (future-improvements) — G3.2 should land it, it is the charge-maker |
| Solid products | `SolidBody{shape: Recipe(SolidBase)|Cells, material, density, grain, pith, revision, external}` (`solid/mod.rs`); `SolidBase::{Box, CurvedStem, Lump}`; cells via `solid/shapes.rs`; subtraction via `solid/subtract.rs`; `apply_contact` (`solid/work.rs:99`) | **Mostly covered, one gap:** shapes are *born* from recipes or by *cutting*. There is no "solid born as the inverse of a cavity" and no disc/cylinder recipe. Both are needed (§4 S5) — generic additions, not metal special cases |
| Hot hammer work (bloom consolidation) | `MechKind::Cam{lift,hammer_mass,arm_len}` (`sim/mech_world/types.rs:39`), `CamStrike` → `apply_cam_strikes` → `powered_contact(Blunt)` (`server/world/mech_saw.rs:296`) | **Covered path.** Today it chips rock / bruises timber via `apply_contact` sizing. Hot-metal plasticity is the missing material response (§4 S7), not a new hammer system |
| Temperature on matter | `Bulk.temperature` yes; `Piece` **no temperature field**; `SolidBody` **no temperature field** (verified §3.1 table) | **Gap.** A hot solid needs lumped enthalpy state. §4 S2 adds `temperature_k` to the solid spec (saved), thermal node per awake hot solid |
| Liquid metal | Nothing. `creeer_fluids` = atmosphere + water pipe networks (`fluids/src/lib.rs`) | **Gap, deliberately not pipes.** Lumped pool inside a container (§4 S1) |
| Alloy composition on a solid | `SolidBody.material: String` + frozen `density`; `Piece.material/density` frozen at make (`items.rs:58-72`) | **Gap.** Composition must ride on the solid (small element-fraction list) so the law can be re-synthesised after load/mixing (§4 S1/S6) |

### 3.2 The one hard modelling boundary: alloy liquid is not in the species table

`creeer_chem::System` (`system.rs:1-3`, verified) is "ideal gas, pure condensed
phases": liquid Cu and liquid Sn are *separate pure species*, so a Cu–Sn melt
has no activity model (ADR-0013 Limits, `docs/future-improvements.md` Chemistry:
"Activity models (slags, brines…) deferred"). Two honest options, in order:

1. **Element-mole pool (recommended for G3.2).** Track the pool as *element*
   moles (Cu, Sn, Fe, O, C, Si…) + enthalpy + T. Melting/freezing of the pool
   uses the alloy's `Melting{solidus,liquidus,latent}` curve (data). Reduction
   reactions run on the oxide/carbon species in the *charge* via `Reactor`
   before/during melting; once metallic liquid forms, elements just mix
   (mass/enthalpy conserved, no reaction). This needs no solution thermodynamics
   and loses nothing the player can observe at G3.2 fidelity.
2. **Slag/metal solution models** (proper `creeer_chem` activity work) — correct
   long-term for blast-furnace slags, far too big for G3.2. Record in
   `docs/future-improvements.md`; do not build.

The pool's *products* (cast solid) then get composition `(Cu 0.90, Sn 0.10)` by
mass — which is what `Bulk.composition` already is. The generic carrier exists;
only the liquid⇄solid transition state is new.

### 3.3 Ore availability in the generated world (data gap, verified)

- `data/geology/minerals.ron` has malachite, hematite, magnetite, cassiterite,
  cuprite-family minerals — good.
- `data/geology/rocks.ron` (93 lines, read whole): banded iron formation
  (hematite/magnetite) exists ✓; porphyry copper ore exists but is *sulphide*
  (§1.2.3) — usable only later; **no rock is graded in malachite/cuprite and no
  rock is graded in cassiterite**. A G3.2 player therefore cannot dig the
  brief's malachite or tin today.
- Fix is data (new oxide-copper deposit rock + cassiterite placer/vein rock,
  following the existing `graded` pattern), owned by the same branch as S0.
  Worldgen placement (near-surface oxide zone over porphyry) is a terrain-data
  decision for the lead — flagged §6. *(Estimates for grade: oxide copper
  surface ores 2–10 % Cu; cassiterite placers 0.5–2 kg/m³ SnO₂ — pin from a
  cited deposit model when writing the rows.)*

### 3.4 What must stay generic (LAWS 7 checklist for the implementer)

- No branch on material id anywhere in new code: behaviour comes from
  `MatterLaw`, `Melting`, composition readout and temperature. A test with an
  invented alloy row (e.g. Cu–Zn "brass_g3test") must cast and pour with zero
  code change (the LAWS 2 made-up-material test, extended).
- No identifier containing a banned activity word (LAWS 7 / ADR-0051 list) in
  new sim/server code — name things by the matter/heat state (`pool`, `charge`,
  `consolidate` is fine, `bloom` is a material word, fine).
- The pour, the freeze and the hammer blow are **contacts/transfers between
  existing kinds of thing** (container→mould pool, pool→solid, hammer→hot solid
  via `apply_contact`). If a step needs a new "mode", the step is wrong.

---

## 4. Implementation plan (ordered, branch-sized)

Rules for every step: tests fail first (`cargo xtask fast` green at each landing,
per repo rules — this research branch ran no cargo by instruction);
≤400 lines/file; deterministic f64; worst server tick ≤5 ms (plan gate) with the
hot-site budget below. Tick rates follow ADR-0016 multi-rate: physics/contacts
60 Hz, thermal+chem islands **10 Hz** (0.1 s steps — a furnace cannot change in
16 ms in any way the player can see), mould pools 10 Hz while liquid or freezing,
sleeping when cold.

**Hot-site perf budget (worst tick, 4 simultaneous furnace sites awake):**
thermal island (~20 nodes) <0.05 ms, chem Reactor (≤14 species) — cap iterations by step size: at 0.1 s steps with warm start the existing
solver converges in <10 iterations (ADR-0013 measured 0.04–0.05 ms/projected
tick for 500 furnace equilibria); budget **≤0.3 ms per site, ≤1.2 ms total**,
beyond 4 awake sites → distant sites drop to abstract rate (ADR-0020). Pour and
freeze events are O(cells) one-offs, not per-tick.

### S0 — Data only: species, materials, ores (no new simulation code)

- **Files:** `data/chemistry/species.ron` (add malachite + fayalite solid/liquid
  polynomials; malachite flagged estimate — build coefficients from ΔHf°/Cp
  tables, validator already checks ranges), `data/materials/engineering.ron`
  (rows: `tin_white`, `bronze_sn10_cast` as the *reference* 10 % row that S6's
  curves must reproduce, `iron_bloom`, `charcoal`, `fired_clay`, `slag_fayalite`),
  `data/geology/rocks.ron` (oxide copper rock graded malachite/cuprite; tin
  rock graded cassiterite), `data/friction.ron` pairs for new rows.
- **Physics:** none new. `bronze_sn10_cast.melting = (830 °C, 1000 °C, ~170 kJ/kg)`
  *(measured; pin)* — the wide range is the point (§1.3).
- **Tests (fail first):** validator accepts rows (existing data-integrity suite);
  new chem tests: malachite calcination equilibrium direction vs T; fayalite
  formation `2FeO+SiO2→Fe2SiO4` ΔG<0 at 1200 °C. Mass-balance *data* test:
  mineral Cu/Sn/Fe fractions recomputed from formulas (extends existing
  formula tests).
- **Save/protocol:** none. **ADR:** addendum to ADR-0056 (matter law) with the
  new rows' sources table.

### S1 — The liquid pool (composition + enthalpy carrier)

- **Files:** new `crates/creeer_sim/src/items/pool.rs` (≤400 lines): 
  `LiquidPool { elements: Vec<(String,f64) /*kg per element*/, enthalpy_j, temperature_k, host: ContainerRef }`
  stored inside a hollow `Piece`'s inside-items as a new `Item` variant? — *No:*
  LAWS 1 says solve with existing kinds. Store the pool as a `Bulk` whose
  `composition` is element fractions and whose `temperature`/`specific_heat`
  carry enthalpy, **plus** a phase flag. Cheapest honest encoding: add
  `phase_fraction_solid: f64` to `Bulk` (default 0 or 1 for all current bulks —
  wire-compatible via the existing codec, §save below). A pool is a Bulk with
  `phase_fraction_solid < 1`. Hearth charge (ore+charcoal+prills) is a Bulk with
  mixed species names — composition strings already allow this.
- **Physics:** pool enthalpy ↔ T via the *alloy* `Enthalpy` built from the
  composition-weighted `Melting` (S6 curves give solidus/liquidus vs Sn%… for
  v1, bronze Sn% from element fractions by data-curve lookup). Mixing two pools
  = `Bulk::merge` (already conserves mass+heat, `items.rs:170`) extended by
  element bookkeeping.
- **Tests:** pool merge conserves elements and enthalpy to 1e-9; freeze/thaw
  round-trip returns T; made-up-alloy pool (Cu–Zn) works with no code change.
- **Save/protocol:** `Bulk.phase_fraction_solid` in item codec + save (optional
  field, old saves default 1.0). Protocol bump in this branch only.
- **Also land:** `Bulk::of(material,mass,temperature)` constructor (owed,
  future-improvements) and use it for all charge creation.

### S2 — Hot sites: furnace/hearth thermal+chem island in the player loop

- **Files:** new `crates/creeer_server/src/world/hot_site.rs` (+tests sibling):
  a *site* is discovered, not built: the server groups awake hot matter —
  a container piece (crucible) sitting in/on a built hearth solid, its Bulk
  charge, the hearth's own mass — into one `creeer_thermal::Network` island +
  one `creeer_chem::Reactor` (charge species). Air in: a mass-flow source node
  whose rate comes from whatever moves air there (bellows piece pumped by hand
  = two-hand carry squeezing a bag piece; later a `MechKind::Crank`-driven
  bellows — the interface is `airflow_m3_s`, data-driven per bellows build).
  Charcoal burn: `Reaction(C+O2→CO2)`, `Reaction(2C+O2→2CO)`,
  `Reaction(CO2+C⇌2CO)` with Arrhenius A/Ea from pack data (new
  `data/chemistry/reactions.ron`? — reactions are code-built `Reaction`s today
  (`kinetics.rs:31`); keep a small data table in the hot-site module's pack file
  `data/hearth.ron`, validated like other packs).
- **Physics:** reactor `power` (W) ↔ thermal island exchange closes the books:
  reaction heat appears via `System.enthalpy` (heats of formation are in the
  NASA data), furnace losses via Conduction to built solids + Radiation to sky/
  room + Convection to the airflow node (air heats as it passes — the counter-
  current gift of §1.4.1 falls out of node placement). Burn rate is kinetics-
  limited: starve the air → CO rises, T falls (visible: flames lick, glow dims).
- **Tests (fail first, player-action style per LAWS 12):** charcoal bed + fixed
  airflow reaches a steady T within measured band for that airflow (analytic
  check vs adiabatic estimate minus lossed — pin band from §1.1 ladder);
  starved air → CO fraction up, T down; energy ledger closes to 1e-6 over 10 min.
- **Perf:** island ≤ ~25 nodes, Reactor ≤14 species; step at 10 Hz; site sleeps
  below 200 °C and no reactions (>600 °C threshold is kinetics, not a mode: rate
  →0 naturally; sleep is only a scheduler optimisation, state identical).
- **Save:** site is *derived* (like bonds): save only the pieces/bulks/solids and
  their temperatures (S1 fields). Rebuild island on load. No new save section.

### S3 — Crucible reduction (copper first, tin second, bronze by mixing)

- **Files:** `hot_site.rs` gains charge preparation: ore Bulk split by
  `shrinking::Particle` (radius from `Bulk.grain`, density from mineral,
  `film/diffusivity/surface` from pack data in `data/hearth.ron` per ore kind —
  *data, not per-ore code*: keyed by species name in the charge's composition).
  Reactions (data table): malachite calcination (→CuO+CO₂+H₂O), `CuO+CO⇌C+CO2`,
  Boudouard, `SnO2` reduction, slag formation `SiO2+2FeO→fayalite(L)` etc.
- **Physics:** conversion X per ore particle via `Particle::convert` with
  driving concentration `C_CO − C_CO,eq(T)` (the model's documented reversible
  form, `shrinking.rs:12-13`). Products accumulate as element pools (S1):
  metallic Cu prills → pool mass; unreduced CuO remaining in slag at pour time
  is *lost yield* (§1.2.2) — the player sees it as thin copper.
- **Tests:** 2 kg malachite charge at measured hearth conditions recovers
  55–65 % of Cu in 1 simulated hour (band from §1.2.2, tighten with bench);
  doubling airflow past the starvation knee raises yield; mass ledger:
  Cu in = Cu pool + Cu in slag + Cu in skull, to 1e-9.
- **Perf:** one `convert` per distinct (species, grain-class) per site-step —
  never per particle.

### S4 — Bloomery shaft (stacked nodes, same machinery)

- **Files:** `hot_site.rs` (shaft variant = vertical stack of 3 Reactor+thermal
  node groups sharing gas flow; solids descend by moving Bulk mass between
  node inventories at a rate from a *gravity data rate* — plug-flow approximation,
  stated in ADR) + built-shaft discovery (cavity in stacked solids with tuyère
  hole = solids arrangement, §1.5). Slag pool collects at base node; tap = player
  breaks clay plug solid (existing contact work) → slag Bulk lays as a runnel
  solid once cold (`slag_fayalite`).
- **Physics:** per-node CO/CO₂ from S2 reactions; reduction by shrinking-core on
  the ore inventory of the middle node; bloom pool = metallic Fe element mass
  with `phase_fraction_solid=1` but *porosity* carried as bulk-density deficit
  (a Bulk with low bulk_density + slag fraction in composition). Carbon pickup:
  `Reaction(3Fe+2CO→Fe3C+CO2)`-lite via element C dissolved in Fe pool — v1:
  mean C% from node temperature/CO exposure integral, data curve.
- **Tests:** 10 kg hematite (60 %) + charcoal at steady blast: bloom Fe recovered
  50–75 %, slag liquid (fayalite fraction >0) only while T>~1180 °C in slag node;
  cold-run test: halve airflow → unreduced ore in product (the §1.4.4 failure,
  reproduced).
- **Perf/save:** same budgets as S2/S3; shaft inventories are Bulks in container
  pieces (the shaft cavity holds them as laid items) — saved by S1 encoding.

### S5 — Moulds and pouring (cavity subtraction, lumped pour)

- **Files:** `crates/creeer_sim/src/solid/` — (a) new `SolidBase::Prism`
  (area-exact n-gon prism, generalising `cell_frustum`'s equal-area trick,
  `shapes.rs:49-57`) for discs/rods/gear blanks; (b) cavity operation:
  `subtract_cells(host, pattern_cells)` reusing `solid/subtract.rs` — pressing a
  pattern into clay is then literally contact work (pattern solid pushed into
  clay Bulk→solid? v1 simplification: pattern *placed* intersecting a clay solid,
  server subtracts pattern cells — record the simplification in ADR Limits;
  hand-pressing via carry contacts is the refinement). Mould face thermal node:
  the clay/stone solid hosting the cavity gets a hot-site-style node on pour.
- **Pour:** when a pool-holding container's tilt (pose vs gravity, lip height
  from its interior geometry) exceeds spill angle, transfer per tick:
  `ṁ = ρ·C_d·A_lip·√(2g·h)` (C_d, A_lip from container data/lip cut), capped by
  pool mass; enthalpy travels with mass; slag fraction retained in pot by a
  viscosity/tilt data rule (skimming is the player's crosshair+contact action —
  v1: slag transfers only in the last 10 % of pool mass, flagged Limit).
  Stream drawn client-side from ṁ (no sim entity). Mould pool = Bulk in cavity
  (S1) until S6.
- **Tests:** tilt below spill → zero transfer; 0.5 kg pool at 0.3 m head drains
  in measured band (§1.8); mass+enthalpy conserved pot→mould; cavity volume from
  subtraction == pattern volume to clip tolerance; sealed-cavity (no vent hole
  cut) refuses fill past gas-lock point — vent = a Bore cut by hand, emergent.
- **Save/protocol:** mould cavity is just the clay solid's cells (saved by SOLI);
  pool is S1 Bulk. No new protocol message: transfer is server-side, clients see
  pool mass via existing item replication + stream visual from pose (pose is
  replicated already).

### S6 — Solidification and the born casting (composition → law)

- **Files:** new `crates/creeer_sim/src/items/casting.rs`: pool→solid conversion.
  Per mould-pool thermal node (effusivity from mould material law): enthalpy
  integration gives `f_s(t)` through the alloy interval (S1 `Enthalpy` accessor
  `fraction_solid(temp)`); freezing time checked vs Chvorinov band (test only).
  At `f_s→1`: create `SolidBody` from cavity cells shrunk by alloy linear
  shrinkage (data), `material` = synthesised alloy id (below), density =
  poured_mass / cavity_volume (porosity implicit, §1.9.2), composition stored
  on the solid (new `SolidBody.alloy: Vec<(String,f64)>`, saved in SOLI spec),
  `temperature_k` = current T (then it cools as a normal hot solid, S2 nodes).
  Riser feed: if a riser cavity is connected & liquid at casting's freeze end,
  deficit porosity reduced by riser liquid volume (lumped modulus check §1.9.1;
  Niyama-style criterion as data curve — *estimate, flagged*).
- **Alloy law synthesis (the LAWS-2 core):** pack data
  `data/materials/alloy_curves.ron`: per property (density, E, yield, UTS,
  elong, hardness, G_c, solidus, liquidus, latent, shrinkage) a curve vs Sn%
  for Cu–Sn (and stub families Cu, Cu–Zn later — data grows, code doesn't).
  `Densities::law` gains `alloy_law(composition)` interpolating curves +
  porosity knockdown curves (data) + DAS from cooling rate (recorded at freeze:
  `Ṫ` at solidus → grain µm via data curve → Hall–Petch bump curve). The
  made-up-material test: invent `CuZn` rows in a test pack → castable, pourable,
  hammerable, no code change. **This step is the branch that proves law 7.**
- **Tests:** bronze 90/10 in sand mould: E/yield/UTS inside §1.10 bands;
  porosity: unfed casting mass-deficit == shrinkage deficit (conservation);
  chill mould (iron) finer DAS + higher yield than sand (same composition);
  misrun: pour 60 K superheat into thin plate mould → incomplete cavity fill
  refused (front freezes: fill stops when pool T < liquidus and f_s>0.3 —
  *criterion flagged estimate, calibrate*).
- **Perf:** freeze integration at 10 Hz per mould pool; conversion O(cells) once.

### S7 — Hot working the bloom (and anneals): plasticity through apply_contact

- **Files:** `crates/creeer_sim/src/solid/work/` sizing: hot-metal branch keyed
  *only* on temperature + law (flow stress vs T is already `Curve` data in
  `Material`): a blunt contact above ~900 °C on iron_bloom/copper alloys →
  plastic dent (existing `solid/plastic.rs` path), porosity/slag fraction of the
  struck solid reduced per blow by compaction model (data: Δporosity per
  plastic strain), slag shed as Bulk droplets (mass conserved). Hand hammer and
  `MechKind::Cam` trip hammer take the identical path — the Cam already emits
  blunt contacts (§3.1); a bloom under the trip hammer consolidates with zero
  hammer-specific code. Cooling between blows (S2 node) forces reheats —
  the 2–5 cycle rhythm of §1.4.4 emerges.
- **Tests:** porous bloom (30 % porosity) → N trip-hammer blows at 1150 °C →
  porosity <3 %, slag mass shed == porosity volume lost (conservation), UTS via
  S6 law rises into wrought-iron band; cold bloom under same blows: no
  consolidation (below flow-stress T) — hammer dents only. Hand-swing test same
  numbers (one path proof).
- **Save:** porosity/slag fraction ride in the alloy composition encoding
  (slag fraction as `(slag_fayalite, x)` entry) + S6 fields. No new section.

### Sequencing and gates

S0 → S1 → S2 → S3 (copper playable with open moulds from S5a) → S5 → S6 (bronze
castings real) → S4 (bloomery) → S7 (bloom iron real). Each lands with
`cargo xtask fast` green and its play-bench scene (new `--play-bench castcell`
scripted scene: dig→charge→heat→pour→bar, worst-tick gated ≤5 ms). An ADR
addendum per step (0046 for contacts, 0056 for laws, 0013/0010 for chem/thermal
limits) with Prior work = this document's §2 table.

---

## 5. Player experience

**First copper (~15 min, mostly waiting on the fire — which is the game):**
dig green-stained ore at the oxide outcrop (colour + heft, Codex explains
malachite), crush by hammer contacts, mix with charcoal in the clay crucible,
bury it in the hearth, pump the bellows (two hands, or a friend, or later a
crank-driven bellows off the G3.1 shaft — same airflow interface). The fire*'s
sound and the blue CO flame at the throat say "hot enough" long before the
crucible glows cherry, then orange, then the slag skin goes glassy. Lift with
tongs (two hands, heavy, careful), skim with a stick contact, pour a bright
stream into the stone groove mould — hiss, steam off a damp corner (a lesson),
bar clicks as it freezes and shrinks free of the groove. Pick it up: 0.4 kg of
copper that was green rock. Bend test at the anvil stone: it bends (soft) —
the game never says "copper is soft"; the bar does.

**Bronze (~10 min repeat):** re-melt copper bar stock + tin metal (from
cassiterite crucible reduction), stir, watch the skin change, pour a disc blank
from a clay piece mould pressed from a carved wooden pattern. The blank rings
duller than the copper bar. Hammer its edge cold with the hand hammer through
the normal contact path: resistance and edge retention are visibly different
from copper. No HUD ever says "+tin".

**Bloomery iron (a half-session job, shared or mechanised):** build the shaft
from clay/stone solids (drafted on paper, G3.0), charge ore+charcoal in layers,
run bellows in turns (or belt-drive the bellows crank from the windmill — the
G3.1 payoff), tap slag, pull the glowing sponge with tongs, and consolidate it
under hand hammer then trip hammer with reheats — dull thud → splatter of slag
→ ring. A usable iron bar exists. **Time:** the furnace runs in real sim time
at 10 Hz while tended (ADR-0016); while the player walks away it drops to
abstract rate (ADR-0020) — a 6–12 h real smelt becomes a tended 20–40 min
active run with abstract catch-up, and the *state* (bloom quality) is whatever
the temperatures/compositions actually did. Whether abstract catch-up may
*complete* a smelt unattended is a user decision below (§6) — physics says a
furnace left alone with a driven bellows keeps working; one left alone cold
does not retroactively smelt.

**Feedback, all physical:** glow colour by temperature (blackbody `hot` token),
flame shape by air starvation, smoke by charge moisture, slag crust and runnel
freeze-strings, hammer ring by density, stream width by pour rate, steam bursts
from wet moulds, the *weight* of bar vs ore in the hand (mass you can feel
through carry). Satisfying because every gram arrived by a cause the player
operated.

---

## 6. Risks, open questions, deferrals

**Open questions for the user (decisions, not research):**

1. **Bloomery duration.** Real-time 6–12 h smelts vs tended-run compression via
   abstract mode (§5). Recommended: tended real-time + abstract catch-up only
   while bellows are driven (mechanised or crewed); never a completion timer.
   *Accept?*
2. **Sulphide ores deferred** (§1.2.3): the generated porphyry copper rock is
   then decorative for G3.2. Recommended: add oxide-zone malachite rock +
   cassiterite rock as data (S0); sulphide chain in a later milestone.
   *Accept?*
3. **Burns/heat injury:** radiant heat at the tongs is computed; does G3.2
   include contact-burn injury (G9 needs system) or only "hot = drops it"
   behaviour? Recommended: defer injury; hot things are simply unholdable
   beyond a data temperature for bare hands (existing grip law).
4. **Slag skim fidelity:** v1 slag-retention rule (§4 S5) is a flagged
   simplification. Accept for G3.2, refine with playtest?

**Risks:** (a) Reactor Newton convergence at 0.1 s steps across calcination —
mitigate: warm-start + step-halving already in solver, cap species count;
(b) worst-tick with many hot sites — mitigated by the 4-site awake budget +
abstract fall-back; (c) mould-cavity subtraction robustness (clip tolerances
already bitten by the solid engine, ADR-0052) — mitigate: pattern volumes are
chunky, tolerances stated; (d) alloy-curve data quality — every curve row must
cite its table; estimates flagged, validator range-checks as with `MatterLaw`.

**Deferred (record in `docs/future-improvements.md` when implementing):**
sulphide roasting/matte/conversion; blast furnace + pig iron + cast iron;
carburisation to steel + quench hardening; solution thermodynamics for slags
and alloy liquids (ADR-0013 activity models); zonal bloom composition;
lost-wax moulds; die/centrifugal casting; hollow castings with cores (hot-tear
physics needs them — after v1); liquid-metal spill as a burning pool on the
ground (v1: spilled pool becomes a frozen splat solid + heat node — actually
cheap via S1/S6, do it if S5 lands early); heat-treatment beyond anneal-by-
reheat; mould vent gas-flow detail beyond sealed/not-sealed.

---

## Appendix A — Computed balances (method + results)

Computed 2026-12-12 with Python (molar masses Cu 63.546, Fe 55.845, Sn 118.71,
O 15.999, C 12.011, H 1.008). Malachite Cu₂CO₃(OH)₂ = 221.11 g/mol, Cu 57.5 % →
1.740 kg pure malachite per kg Cu; calcination CO₂ = 44.01/127.09 = 0.346 kg per
kg Cu. Reduction carbon: CuO+C→Cu+CO: 12.011/63.546 = 0.189 kg C/kg Cu.
Fe₂O₃: Fe 69.94 % → 1.431 kg/kg Fe; direct-C reduction 3C per Fe₂O₃ =
0.323 kg C/kg Fe (0.403 kg as 80 % charcoal); ΔH(Fe₂O₃+3C→2Fe+3CO) =
+(3·110.5−824.2)… = +492.5 kJ/mol Fe₂O₃ = 4.41 MJ/kg Fe; via CO:
ΔH ≈ −25 kJ/mol (thermoneutral). SnO₂: Sn 78.8 %; C/Sn = 0.101 (to CO₂) /
0.202 (to CO). Cu melt energy: cp̄≈450 J/kgK ×1065 K + 205 kJ/kg fusion +
liquid superheat ≈ 716 kJ/kg. Bronze density (inverse volume mixing,
ρCu 8940, ρSn 7310): 5 % Sn → 8841, 10 % → 8745, 12 % → 8707 kg/m³;
0.5 kg bronze ≈ 57 cm³. Thermal diffusion scale L²/α (steel α≈5×10⁻⁶ m²/s):
5 mm half-thickness ≈ 5 s, 25 mm ≈ 125 s, 50 mm ≈ 500 s — the timescale a
mould pool node must resolve at 10 Hz.

## Appendix B — Data to add (summary for S0/S6)

Species: malachite (estimate-flagged), fayalite solid+liquid. Materials:
`tin_white`, `bronze_sn10_cast` (reference row), `iron_bloom`, `charcoal`,
`fired_clay`, `slag_fayalite` — each a full engineering row + `law` block.
Alloys: `data/materials/alloy_curves.ron` (Cu–Sn family curves: solidus,
liquidus, latent, density, E, yield, UTS, elongation, hardness, G_c, shrinkage,
porosity knockdowns, DAS→grain). Hearth: `data/hearth.ron` (reactions with
A/β/Ea, shrinking-core film/diffusivity/surface per ore species, airflow-loss
coefficients). Rocks: oxide copper (malachite/cuprite graded), tin
(cassiterite graded). Friction pairs for all new ids. Every number with a
`sources:` string per existing pack convention; validator ranges enforced.

## Appendix C — Sources

- Vintage Story Wiki (fetched for this document): *Casting*, *Bloomery*,
  *Crucible*, *Metal* — https://wiki.vintagestory.at/Casting ,
  https://wiki.vintagestory.at/Bloomery , https://wiki.vintagestory.at/Crucible ,
  https://wiki.vintagestory.at/Metal
- TerraFirmaCraft repository (fetched): https://github.com/TerraFirmaCraft/TerraFirmaCraft
- Engineering ToolBox, *Metals and Alloys — Densities* (Cu 8940, Sn 7280,
  bronze ranges) — https://www.engineeringtoolbox.com/metal-alloys-densities-d_50.html
- ASM Handbook Vol. 2 (non-ferrous alloy properties, Cu–Sn tables) — as cited in
  `data/materials/engineering.ron`'s existing rows; implementing branch pins
  bronze rows to specific ASM tables.
- Gaskell & Laughlin, *Introduction to Metallurgical Thermodynamics* (Ellingham,
  Boudouard, reduction equilibria).
- Levenspiel, *Chemical Reaction Engineering*, 3rd ed., ch. 25 (shrinking core;
  already the basis of `crates/creeer_chem/src/shrinking.rs`).
- Chvorinov, V. (1940) freezing-time rule; Flemings, M. C., *Solidification
  Processing* (1974); Campbell, J., *Complete Casting Handbook* (defects/bifilms).
- Tylecote, R. F., *A History of Metallurgy* (bloomery practice); experimental
  bloomery literature (Crew & Moffatt and successors) for run times/yields.
- Callister & Rethwisch, *Materials Science and Engineering* (Hall–Petch,
  DAS–property relations, Cu–Sn property ranges).
- In-repo (verified): `LAWS.md`; `plan.md`; `docs/milestones/g3-plan.md`;
  `docs/milestones/future-roadmap.md` (G3.5/G3.7/G4 placement);
  `ARCHITECTURE.md` §1–2, §5–6; `docs/art-style.md` §3.5 (`hot`), §8;
  `docs/adr/0010`, `0013`, `0016`, `0046`, `0056`, `0057`, `0059`, `0062`;
  `docs/future-improvements.md` (Chemistry, Heat/drivetrains rows);
  `data/materials/engineering.ron`; `data/geology/minerals.ron`;
  `data/geology/rocks.ron`; `data/chemistry/species.ron`.

*End of research. Companion: `AGENT_REPORT.md` (uncommitted summary).*

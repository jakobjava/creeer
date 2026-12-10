# Material & tool data audit — `data/` vs real-world values

Date: 2026-12-10. Branch: `agent/data-audit`. Scope: every `.ron` data file in
`data/` that carries physical properties. **Report only — no data values were
changed.** Method: each value below was read from the current file (line
references are to the audited revision) and compared with the published range
of the cited authority. Where the file itself already cites a source, the
audit checks the transcription, the units, the green/dry (or temper/condition)
basis, and whether the value is a mean, a characteristic (5th-percentile)
value, or a minimum — those three are not interchangeable.

Verdicts: **OK** = inside the published range for the stated condition;
**OK–end** = inside, but at the top/bottom of the range (note the bias);
**off** = outside the range, with the percentage stated; **estimate** =
no authoritative source found / file admits it is an estimate;
**missing** = property absent where a unified contact/fracture model needs
it; **inconsistent** = two places in the project disagree.

## Headline findings (act on these first)

1. **Oak trees are birch in disguise — wrong material.**
   `data/flora/trees.ron:132` gives oak `wood: "birch_green"`, and oak reuses
   birch's branch/foliage biomass equations verbatim (`trees.ron:155-156`
   identical to `:125-126`). There is no oak material in
   `data/materials/engineering.ron` at all. Real European oak (seasoned
   ≈ 720 kg/m³, E ≈ 11–12 GPa clear, MOR ≈ 95–110 MPa dry) vs the birch-green
   values actually used when an oak is felled (fresh density 840 kg/m³,
   E 8.1 GPa, MOR 44 MPa): stiffness understated ≈ 30 %, dry breaking
   strength understated ≈ 55 %. This is a placeholder that escaped, not an
   estimate.
2. **Spruce bast `damping: 0.03` is in the wrong convention (≈ ×190 too big).**
   In `engineering.ron` the wood `damping` fields are stiffness-proportional
   coefficients c (seconds), calibrated so that η = c·ω matches the measured
   loss factor at 20 Hz (42–43 in the file: green wood c = 1.6e-4 s for
   η ≈ 0.02). Bast at line 317 has c = 0.03 s, which is η ≈ 3.8 at 20 Hz
   (impossible for a passive solid; the mode would be beyond critical) and
   η ≈ 0.19 even at 1 Hz — about 10–190× the woods' own loss. 0.03 looks like
   a loss factor copied into the c field. All non-wood `damping` values
   (metals 0.001 s, concrete/ice/granite 0.005 s) have the same problem in
   milder form: at 20 Hz they imply η = 0.13–0.63, i.e. 100–1000× the
   measured loss factors that `data/sound/materials.ron` itself lists
   (steel 3e-4, concrete 6e-3). At structural frequencies (< 1 Hz) the error
   is invisible, which is presumably why it survives. Either these are
   solver-stability parameters (then they should not live in a material
   table as if measured) or they should be η/ω at a stated reference
   frequency like the woods.
3. **Wood is missing most of what a unified contact/fracture model needs**
   (detail in §14): no tensile strength along the grain, no shear strength
   parallel to grain, no stiffness across the grain (E_R, E_T ≈ E_L/10 to
   E_L/30), no Poisson ratios (code derives an isotropic ν = E/2G−1 capped
   at 0.5 — for C24 that is ν = 0.5 with E along the grain, so pressing
   across the grain is modelled ≈ 9× too stiff), no fracture toughness or
   fracture energy in either grain direction, no hardness (Janka), and no
   moisture-dependence (only "green" and "12 %" endpoints). C24 additionally
   lacks `across` while the green woods have it, so the same spruce part
   changes its crushing behaviour depending on which entry a tree happens
   to use.
4. **Friction is not data at all.** There is no friction table in `data/`.
   Values are hardcoded constants scattered through code, and they disagree
   with each other: wood-on-wood is 0.4 in `data/fasteners.ron:47` (lashing
   clamp) but 0.5 in `crates/creeer_sim/src/making.rs:38` (bark lashing
   strength); wood-on-steel-edge is 0.3 in both `trees/chop.rs:25` and
   `solid/work.rs` (`WEDGE_FRICTION`) by coincidence, not by sharing; the
   world default is 0.5 (`world/body.rs:91`), `static_friction` is set to
   0.6–0.9 ad hoc in scenes, boots are 0.9 (`character.rs:70`), ragdoll
   segments 0.8. Stone-on-stone, steel-on-steel, wet vs dry — none of these
   pairs exist anywhere. A unified contact model (ADR-0046) cannot be
   material-pair-correct until this becomes data.
5. **Soils are dry.** `geology/rocks.ron` computes bulk density with dry
   pores (file comment, line 3): soil 1500 kg/m³, mud 1216 kg/m³. Real
   in-situ moist soil is 1700–2100 kg/m³, wet mud ≈ 1600–1900 kg/m³. The
   file has no moisture/saturation property, so every dug/spaded volume is
   light by 15–40 % and its weight (hence digging effort via γ·d terms) is
   understated by the same. Same class of error as green-vs-dry wood, but
   for ground there is not even a `seasoned` endpoint.
6. **Laterite bauxite is the only solid rock with no fracture data.**
   `rocks.ron:62` — strength 15 MPa but no `grain`/`fracture_energy`, which
   the validator accepts (grain+G_c both-or-neither, `rocks.rs` in
   creeer_terrain). Every other solid rock has both. Whatever the knapping/
   breaking code falls back to for boulders of it is currently undefined by
   data.
7. **Units are strings in some files, bare floats in others** (style, not
   error — but it is exactly where factor-1000 bugs breed). See §15.

Everything else is in good shape: the metals, concrete, glass and ice
entries are accurate transcriptions of their standards (mostly within
1–2 %), the green-wood transcriptions from FPL-GTR-282 Table 5-3a are exact
to the psi, mineral densities are all within ~2 % of Mindat/RRUFF values,
and every kit-item mass comment recomputes correctly from its dimensions
and material density (±1 %). The problems are concentrated in oak, bast,
wood anisotropy, friction, soil moisture, and a handful of estimates the
files already admit to.

---

## 1. `data/materials/engineering.ron` — metals, concrete, glass, ice, granite

Temperature-dependent curves were checked at 20 °C against the standard and
at the tabulated breakpoints against the reduction factors; the full curve
shapes follow their cited Eurocode figures by construction, so only the
20 °C anchors and the curve endpoints are tabled here.

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| **steel_s235** density | 7850 kg/m³ | 7850 | EN 1993-1-1 | OK |
| E (20 °C) | 210 GPa | 210 | EN 1993-1-2 Tab. 3.1 | OK |
| G | 80.8 GPa | 79.6–81 (ν = 0.3) | EN 1993-1-1 §3.2.6 | OK |
| yield | 235 MPa | 235 min (t ≤ 16 mm) | EN 10025-2 | OK (minimum, labelled by grade name) |
| ultimate | 360 MPa | 360–510 | EN 10025-2 | OK (minimum) |
| elongation | 0.26 | ≥ 26 % (3–40 mm) | EN 10025-2 | OK |
| conductivity 20 °C | 53.33 W/m·K | 53.3 | EN 1993-1-2 3.4.1.3 formula | OK |
| specific heat 20 °C | 439.8 J/kg·K | 440 | EN 1993-1-2 3.4.1.2 formula | OK |
| expansion 20 °C | 1.216e-5 /K | 1.22e-5 | EN 1993-1-2 3.4.1.1 derivative | OK |
| resistivity 20 °C | 1.42e-7 Ω·m | ≈1.5e-7 for S235 (≈1.43e-7 pure-ish low-C iron) | ASM Desk Ed. (1008) | OK, −5 % vs typical S235 |
| emissivity | 0.7 | 0.7 carbon steel | EN 1993-1-2 2.2(2) | OK |
| melting solidus/liquidus | 1495 / 1525 °C | ≈1490–1500 / 1520–1540 low-C steel | ASM (1008 range) | OK |
| latent heat | 270 kJ/kg | 247 (pure Fe, 13.8 kJ/mol) to ≈270 steel | CRC | OK–high (+9 % vs pure Fe) |
| **aluminium_6061_t6** density | 2700 | 2700 | ASM Vol. 2 | OK |
| E / G | 68.9 / 26 GPa | 68.9 / 26 (ν = 0.33) | EN 1999-1-2 Fig. 1; ASM | OK |
| yield / ultimate | 276 / 310 MPa | 276 / 310 typical (min spec 240/290) | ASM; EN 1999-1-2 Tab. 1 | OK (typical, not minimum — note the switch vs S235 which uses minima) |
| elongation | 0.12 | 12 % typ. | ASM | OK |
| conductivity | 167 W/m·K | 167 | ASM | OK |
| specific heat | 896 J/kg·K | 896 | ASM | OK |
| expansion | 2.36e-5 /K | 2.36e-5 | ASM | OK |
| resistivity | 3.99e-8 Ω·m | 4.0e-8 | ASM | OK |
| melting | 582–652 °C, 390 kJ/kg | 582–652 exact; Al fusion 397 | ASM | OK |
| **copper_c11000** (annealed) density | 8940 | 8940 | ASM Vol. 2 | OK |
| E / G | 117 / 44 GPa | 110–128 / 44–48 | ASM; CRC (E 110–128, G 48) | OK (G −8 % vs CRC's 48) |
| yield / ultimate (annot.) | 69 / 220 MPa | ≈69 / 220 annealed typical | ASM C11000 | OK |
| elongation | 0.45 | 45–50 % annealed | ASM | OK |
| conductivity | 391 W/m·K | 391 (C11000, 101 % IACS) | ASM | OK |
| specific heat | 385 J/kg·K | 385–390 | CRC 384.6 | OK |
| expansion | 1.65e-5 /K | 1.65e-5 | ASM; CRC 1.664e-5 | OK |
| resistivity | 1.69e-8 Ω·m | 1.678e-8 pure, 1.71e-8 C11000 | CRC | OK (±1 %) |
| melting / latent | 1084.6 °C / 205 kJ/kg | 1084.62 exact; 209 (13.26 kJ/mol) | CRC | OK (−2 % latent) |
| **titanium_6al4v** density | 4430 | 4430 | ASM Ti Handbook | OK |
| E / G | 113.8 / 44 GPa | 113.8 / 44 | ASM | OK |
| yield / ultimate | 880 / 950 MPa | 880 min spec; ≈950 typical UTS | AMS 4920; ASM | OK |
| elongation | 0.14 | 14 % | ASM | OK |
| conductivity | 6.7 W/m·K | 6.7 | ASM | OK |
| specific heat | 526 J/kg·K | 526 | ASM | OK |
| expansion | 8.6e-6 /K | 8.6e-6 | ASM | OK |
| resistivity | 1.78e-6 Ω·m | 1.7–1.8e-6 | ASM | OK |
| melting | 1604–1660 °C, 290 kJ/kg | 1604 welder solidus / 1660 liquidus; Ti fusion 296 | ASM | OK |
| **concrete_c30** density | 2400 kg/m³ | 2400 plain / 2500 reinforced | EN 1992-1-1 Tab. 3.1 | OK — entry is explicitly *plain* (unreinforced); real beams would be 2500 |
| E_cm | 33 GPa | 33 | EN 1992-1-1 Tab. 3.1 | OK |
| G | 13.75 GPa | 13.75 (ν = 0.2) | derived, EN ν | OK |
| tensile (yield=ultimate) | 2.9 MPa at 20 °C | f_ctm 2.9 | EN 1992-1-1 Tab. 3.1 | OK, but see note † |
| compressive | 38 MPa | f_cm 38 (f_ck 30) | EN 1992-1-1 | OK (mean, while tensile is also mean — consistent pair) |
| conductivity | 1.95 W/m·K at 20 °C, upper-limit curve | EN upper limit | EN 1992-1-2 3.3.3 | OK |
| specific heat (dry) | 900 J/kg·K | 900 dry | EN 1992-1-2 3.3.2 | OK |
| expansion | 1.0e-5 /K | 1.0–1.2e-5 | EC2 commentary | OK–low |
| resistivity | 1e7 Ω·m dry | 1e6–1e8 dry concrete | compilations | OK (order only) |
| **glass_soda_lime** density | 2500 | 2500 | EN 572-1 | OK |
| E / G | 70 / 29 GPa | 70 / 29 (ν ≈ 0.21) | EN 16612; ASM | OK |
| bending strength | 45 MPa | 45 characteristic (EN 572-1); real annealed fracture 30–90 flaw-dependent | EN 572-1 | OK as characteristic; a deterministic model will always break at the optimistic end |
| conductivity / cp | 1.0 / 840 | ≈1.05 / ≈840 | ASM | OK |
| expansion | 9e-6 /K | 9–9.5e-6 | ASM | OK |
| decomposes (softening) | 720 °C | Littleton softening ≈726 °C soda-lime | ASM | OK |
| fracture toughness K_IC / G_c | — | K_IC ≈ 0.7–0.9 MPa√m, G_c ≈ 8–12 J/m² | Wiederhorn; ASM | **missing** (see §14) |
| **ice** density | 917 | 917 | CRC | OK |
| E / G | 9.3 / 3.5 GPa | 9.0–9.7 / ≈3.5 (ν ≈ 0.33) | Petrenko & Whitworth 1999 | OK |
| tensile yield=ultimate | 1.0 MPa | 1–3 MPa (temp/strain-rate dependent) | Petrenko & Whitworth | OK–low |
| compressive | 5 MPa | 5–25 MPa (5 at low strain rate/warm; ≫ at −20 °C fast) | Petrenko & Whitworth | OK–low |
| conductivity 0 °C | 2.22 W/m·K | 2.22–2.24 | CRC | OK |
| specific heat 0 °C | 2050 J/kg·K | 2050–2100 | CRC | OK |
| expansion | 5.1e-5 /K | ≈5.1e-5 (avg −50…0 °C) | Petrenko | OK |
| latent heat | 333.55 kJ/kg | 333.55 | CRC/IAPWS | OK (exact) |
| **granite** (engineering entry) density | 2650 | 2650 (see §3 derived 2653) | Robertson OFR 88-441 | OK, consistent with rocks.ron |
| E / G | 50 / 20 GPa | 40–70 / 17–29 typical intact | Robertson; Goodman | OK (mid-range; ν implied 0.25) |
| tensile | 10 MPa | 7–25 Brazilian tensile; UCS/tensile ≈ 10–20 | Goodman 1989 | OK |
| compressive | 200 MPa | 100–300 | Goodman Tab. intact strengths | OK |
| conductivity | 2.9 W/m·K at 20 °C | 2.5–3.5 | Robertson; Clauser & Huenges | OK |

† Concrete note: the beam model uses one symmetric strength (2.9 MPa) while
`compressive_strength` (38 MPa) exists separately. If the structure solver
ever consults the symmetric field for crushing, concrete members fail in
compression at 1/13 of their real strength. Today the comment says it
"rests on tensile" by design — fragile, worth a validator assertion that
the compressive path is the one used under compression-dominant stress.

## 2. `data/materials/engineering.ron` — woods and bast

### 2a. Spruce C24 (seasoned structural timber, EN 338)

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| density (mean) | 420 kg/m³ | ρ_mean 420 (ρ_k 320) | EN 338:2016 Tab. 1 | OK (mean — correct for mass) |
| E_0,mean | 11 GPa | 11 | EN 338 | OK |
| G_mean | 0.69 GPa | 0.69 (E/16) | EN 338 | OK |
| bending strength f_m,k | 24 MPa (yield=ultimate) | 24 characteristic | EN 338 | OK as *characteristic* — mixing a 5th-percentile strength with mean stiffness/density is standard design practice, but it is not a mean-value physics model; buildings will break ≈ 1.7× early relative to mean/MOR reality |
| compressive ∥ f_c,0,k | 21 MPa | 21 | EN 338 | OK |
| tensile ∥ f_t,0,k | — (24 used symmetrically) | 14 | EN 338 | **missing; tension members over-strong by +71 %** |
| shear ∥ f_v,k | — | 2.5 | EN 338 | **missing** (beam shear failure cannot emerge) |
| compression ⊥ f_c,90,k | — (green woods have `across`; C24 does not) | 2.5 | EN 338 | **missing — inconsistent** with the green entries |
| stiffness ⊥ E_90,mean | — | 0.37 GPa | EN 338 | **missing** |
| conductivity | 0.13 W/m·K | 0.12–0.14 ∥ grain, 12 % MC (across ≈ 0.09) | Wood Handbook Ch. 4 | OK (∥ value used for all directions) |
| specific heat | 1600 J/kg·K | ≈1500–1700 at 12 % MC (rises steeply with MC) | Wood Handbook Ch. 4 | OK |
| expansion ∥ | 4e-6 /K | 3.5–5e-6 ∥ (⊥ is 25–35e-6) | Wood Handbook Tab. 4-3 | OK ∥; ⊥ missing |
| resistivity | 1e11 Ω·m at 12 % | 1e10–1e12 at 12 % (falls ~10× per +5 % MC) | Wood Handbook | OK order; MC-dependence missing |
| damping c | 6.4e-5 s | η 0.008 @ 20 Hz → c = 6.4e-5 ✓ arithmetic correct | Wegst 2006 | OK (woods are the correctly calibrated ones) |
| decomposes | 300 °C | pyrolysis onset ≈200–300, ignition ≈300 | EN 1995-1-2 | OK |

### 2b. Green woods (spruce / pine / birch) — FPL-GTR-282 Table 5-3a transcriptions

The three entries stand in North-American species for European ones (red
spruce → Norway spruce, red pine → Scots pine, paper birch → silver birch),
which the file states openly. Transcription accuracy against Table 5-3a
(clear specimens, green condition) is essentially exact:

| property | spruce (red spruce) data / Handbook | pine (red pine) data / Handbook | birch (paper birch) data / Handbook | verdict |
|---|---|---|---|---|
| MOE green (E_L) | 9.2 / ≈9.3 GPa (1350 ksi) | 8.8 / ≈8.8 (1280 ksi) | 8.1 / ≈8.1 (1180 ksi) | OK (≤1 %) |
| MOR green (used as yield=ultimate) | 41 / 40.7 MPa (5900 psi) | 40 / ≈40 (5800 psi) | 44 / 44.1 (6400 psi) | OK for bending; see tensile note below |
| compression ∥ green | 18.8 / 18.8 MPa (2730 psi) | 18.8 / ≈18.8 | 16.3 / 16.3 (2360 psi) | OK |
| compression ⊥ at prop. limit (`across`) | 1.8 / 1.79 MPa (260 psi) | 1.8 / 1.8 | 1.9 / ≈1.9 | OK |
| specific gravity, green basis | 0.37 | 0.41 | 0.48 | OK (used to build fresh density) |
| SG at 12 % MC | 0.40 → seasoned 450 kg/m³ | 0.46 → 515 | 0.55 → 620 | OK (0.40×1120 ≈ 448 ✓; shrinkage to 12 % ≈ 6 % volumetric is inside these numbers) |
| fresh density (whole stem) | 800 = 370×(1+1.15) | 820 = 410×(1+1.00) | 840 = 480×(1+0.75) | OK — whole-stem moisture 115/100/75 % sits inside Swedish Wood ranges (sapwood 120–160 %, heartwood 30–50 % spruce/pine; birch ≈75 %) |
| raw (oven-dry) density implied | 370 kg/m³ green vol. | 410 | 480 | OK vs European data (Norway spruce basic ≈370–400; Scots pine ≈400–430; silver birch ≈480–510) |
| G (shear) | 0.58 = E/16 | 0.55 = E/16 | 0.51 = E/16 | OK ±15 % — E/16 is the EN 338 mean rule; Handbook Tab. 5-2 G_LR green spruce ≈0.57 |
| conductivity | 0.25 W/m·K | 0.25 | 0.25 | OK (green conifer ∥ ≈0.25–0.30) |
| specific heat | 2800 / 2700 / 2600 J/kg·K | — | — | OK estimates: wet-wood cp is dominated by the water fraction; Handbook Ch. 4 gives 1200–2900 depending MC |
| expansion ∥ | 4e-6 /K | same | same | OK ∥ |
| resistivity | 1e5 Ω·m | same | same | OK order for green wood (1e4–1e6) |

Missing for all three green woods (Handbook values exist and a unified
model will need them): tensile strength ∥ green (red spruce ≈61 MPa —
the data's 41 MPa MOR understates tension by −33 %); shear strength ∥
green (red spruce ≈6.9 MPa, 1000 psi); E_R/E_T and the six Poisson ratios
(Tab. 5-2: spruce ν_LT 0.47, ν_RT 0.43, E_R ≈ E_L/10); Janka hardness
(side-grain at 12 %: red spruce 2.4 kN, red pine ≈2.2 kN (480 lbf),
paper birch 4.0 kN (910 lbf) — birch is ≈70 % harder than spruce, a
difference the current model cannot express because `WorkMaterial::wood`
hardcodes hardness 3.5e7 Pa for every species
(`crates/creeer_sim/src/solid/work.rs:28-35`); fracture toughness along
grain (splitting) K_IC(RL) ≈ 0.3–0.6 MPa√m for spruce/pine, across-grain
several times higher; shrinkage coefficients (green→dry ≈ 12 % volumetric
spruce, 0.1/0.3 % longitudinal); any strength-vs-moisture curve between
the green and 12 % endpoints.

### 2c. Spruce bast (`spruce_bast`, engineering.ron:302-326)

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| density (fresh) | 600 kg/m³ | fresh inner bark ≈550–700 (bark is ≈50 % water fresh) | bark tissue compilations | OK |
| E along fibres | 1.5 GPa | bast *strips* (tissue, not fibre): ≈0.5–3 GPa fresh estimate range | file cites bark-fibre/cordage estimates | **estimate** (file admits "to be replaced by tests") |
| tensile strength along fibres | 20 MPa (yield=ultimate) | strip tensile ≈15–40 MPa (file's range) | same | **estimate** — order plausible; note a bast *strip* is not a twisted cord, and wet bast loses further strength |
| G | 0.1 GPa | — | — | estimate (E/15 by construction) |
| damping | 0.03 s | c for η≈0.02–0.03 at 20 Hz would be 1.6–2.4e-4 s | Wegst 2006 (as the woods above) | **wrong convention: off by ≈ ×190** (see headline 2) |
| compressive strength | None | — | — | OK (a lashing strip is never used in compression) |

### 2d. Oak — no entry exists

See headline 1. For the record, the values an `oak_green` entry would need
(from Wood Handbook Tab. 5-3a, white oak as European-oak stand-in, green):
SG green ≈0.60, MOE green ≈9.0 GPa, MOR green ≈62 MPa, compression ∥
green ≈28 MPa, compression ⊥ PL ≈3.4 MPa, SG12 0.68 (seasoned ≈760 kg/m³
at 12 %); European *Q. robur* seasoned density ≈720 kg/m³, E_L,mean
≈11–12 GPa. Fresh whole-stem density ≈ 980–1050 kg/m³ (MC ≈65–75 %).
**Verdict: WRONG MATERIAL (birch_green substituted), strength −55 %.**

## 3. `data/geology/rocks.ron` — modal composition, porosity, strength, fracture

Bulk densities below were recomputed from the file's own rule (volume
fractions × mineral densities from `minerals.ron`, dry pores:
ρ_bulk = (1−porosity)·Σfᵢρᵢ). Every rock's fractions sum to exactly 1.000
(verified). Implied K_IC = √(G_c·E) uses typical intact E from
Goodman/Robertson as a consistency check only (E is not stored per rock —
itself a gap: G_c and E can drift apart silently when someone edits one).

| rock | data: porosity / UCS / G_c | derived dry bulk density (kg/m³) | real ranges | source | verdict |
|---|---|---|---|---|---|
| soil | 0.45 / c 10 kPa, φ 30° | 1500 | dry topsoil 1100–1600; moist in-situ 1700–2100 | Das; Craig | OK dry; **moisture missing** (headline 5) |
| gravel | 0.30 / c 0, φ 38° | 1910 | dry gravel 1500–1900; φ 35–45° dense angular | Das; Bowles | OK |
| mud | 0.55 / c 8 kPa, φ 15° | 1216 | soft clay φ′ 15–25°, c_u 5–25 kPa; wet bulk 1600–1900 | Das | OK drained; φ low-end OK for remoulded mud |
| granite | 0.01 / 200 MPa / 45 J/m² | 2653 | UCS 100–300; K_IC 1–3 (→ G_c 20–180 at E 50 GPa) | Goodman; Hoek & Brown; Atkinson & Meredith 1987 | OK (K_IC implied 1.5) |
| andesite | 0.08 / 140 / 54 | 2757 — porosity 8 % is high for andesite (1–5 % typical) | UCS 80–250; K_IC 1–2.5 | Goodman | OK; porosity OK–high (20–60 % light — deliberate weathered default?) |
| basalt | 0.05 / 180 / 57 | 2952 | UCS 100–300 (vesicular lower); K_IC 1.5–3 | Goodman | OK (K_IC 2.0 at E 70) |
| gabbro | 0.005 / 200 / 78 | 2974 | UCS 150–300; K_IC 2–3 | Goodman | OK (highest G_c in file; implied K_IC 2.3 plausible for coarse gabbro) |
| peridotite | 0.005 / 160 / 17 | 3335 | UCS 100–250 fresh; serpentinised much lower | Goodman | OK; low G_c (K_IC 1.2 at E 90) plausible — olivine cleavage |
| sandstone | 0.15 / 60 / 18 | 2243 | UCS 20–170 (very wide); K_IC 0.5–1.2 | Goodman | OK (K_IC 0.6 at E 20) |
| shale | 0.10 / 35 / 12 | 2483 | UCS 10–100; bedding-parallel K_IC ≈0.3–0.6 | Goodman | OK (anisotropy missing — shale splits along bedding at a fraction of across) |
| limestone | 0.10 / 80 / 16 | 2441 | UCS 30–150; K_IC 0.7–1.4 | Goodman | OK (K_IC ≈0.9) |
| schist | 0.02 / 70 / 25 | 2875 | UCS 50–150 ∥ foliation, less ⊥; strongly anisotropic | Goodman | OK isotropic value; anisotropy missing |
| gneiss | 0.01 / 150 / 45 | 2737 | UCS 100–250 | Goodman | OK |
| marble | 0.005 / 100 / 29 | 2703 | UCS 70–150 | Goodman | OK (K_IC 1.3 at E 60 — calcite cleavage would suggest lower; acceptable) |
| porphyry copper ore | 0.02 / 120 / 40 | 2735 | altered felsic host, UCS 80–180 plausible | Goodman (host-rock) | OK |
| banded iron formation | 0.03 / 200 / 50 | 3894 | BIF UCS 150–300; dense jasper/magnetite bands | Goodman; USGS deposit models | OK |
| gold placer gravel | 0.30 / c 0, φ 38° | 1910 | = gravel ✓; Au 2e-7 vol of solids × 0.7 solids × 19 300 kg/m³ ≈ 1.4 g/t bulk — a realistic low-grade placer | USGS Cox & Singer | OK |
| laterite bauxite | 0.25 / 15 MPa / **no G_c, no grain** | 2195 | laterite/bauxite UCS 5–30 (soil-like to weakly rock) | Goodman (weak rock) | OK strength; **missing fracture data** (headline 6) |
| rock salt | 0.01 / 25 / 4 | 2181 ✓ (halite 2165) | UCS 15–40; K_IC 0.3–0.6 | Goodman | OK (K_IC 0.4 at E 40) |
| coal | 0.05 / 15 / 30 | 1459 ✓ (bituminous 1300–1500) | UCS 5–30; K_IC 0.2–0.6 | Goodman; Whittaker | OK (K_IC 0.3 at E 3 GPa) |
| nickel sulfide ore | 0.005 / 150 / 40 | 3587 | ultramafic host, dense sulfides | Goodman | OK |
| uranium sandstone | 0.15 / 50 / 18 | 2255 | = sandstone ✓ | Goodman | OK |
| regolith (lunar) | 0.45 / c 1 kPa, φ 42° | 1691 | Apollo soil: ρ 1.5–1.8 near surface; c 0.1–1 kPa, φ 30–50° (density-dependent) | Carrier et al. 1991 | OK–high end (dense-soil end of both c and φ; consistent pair) |
| anorthosite | 0.02 / 180 / 45 | 2675 ✓ (plagioclase) | UCS 150–250 (lunar highland samples) | samples; Goodman | OK |
| ilmenite basalt | 0.05 / 180 / 57 | 3174 | TiO₂: ilmenite 18 vol % ≈ 13 wt % TiO₂ ✓ matches Apollo 11/17 high-Ti basalts | Apollo sample compilations | OK |
| chert | 0.01 / 300 MPa / 32 | 2641 ✓ (quartz 2650) | flint/chert UCS ≈200–400 reported, very variable; K_IC ≈0.8–1.5 | lithic studies; Goodman | OK (K_IC 1.5 at E 70 — top of range) |
| obsidian | 0.00 / 250 / 10 | 2428 ✓ (2.35–2.6 measured) | UCS ≈250–400+; K_IC 0.7–1.1 (glass-like conchoidal) | glass/lithic studies | OK (K_IC 0.84 ✓; UCS low-end plausible) |

Grain sizes (0.01 mm microcrystalline chert to 5 mm salt) are all inside
their petrological ranges; obsidian "0.00001 mm" (10 nm) is a stand-in for
"amorphous" — harmless but worth a comment so nobody treats it as a
measurement. Loose-ground cohesion/friction pairs are internally sensible
(mud c 8 kPa/φ 15° is a soft remoulded clay; rolling gravel c 0/φ 38°
correct). What is missing for every rock: tensile strength (digging and
breaking codes use UCS or G_c only — real UCS/tensile ratio varies 8–20×
by rock, so one derived from the other needs the ratio as data), E per
rock (see above), anisotropy for shale/schist/gneiss, and moisture.

## 4. `data/geology/minerals.ron` — density and Vickers hardness (39 minerals)

Density vs Mindat/RRUFF accepted values; hardness vs Broz, Cook & Whitney
(2006, *American Mineralogist* 91:566 — the file's own citation) measured
ranges. 1 GPa ≈ 102 HV.

| mineral | density data → real | hardness data → real | verdict |
|---|---|---|---|
| quartz | 2650 → 2650 | 11.5 → HV 800–1200 (≈8–12 GPa, orientation-dependent) | OK (upper-mid) |
| orthoclase | 2560 → 2550–2570 | 7.5 → HV 550–750 (≈5.5–7.5) | OK–high |
| plagioclase (An50) | 2680 → An50 ≈2680 | 7.5 → ≈6–7.5 | OK |
| biotite | 3000 → 2800–3400 (composition) | 1.0 → basal ≈0.3–1 (perfect cleavage; indentation ⊥ sheets higher) | OK basal; anisotropy noted §14 |
| muscovite | 2820 → 2770–2880 | 1.0 → as biotite | OK basal |
| hornblende | 3200 → 3000–3400 | 6.5 → HV 600–800 | OK |
| augite | 3300 → 3200–3600 | 6.5 → HV 600–800 | OK |
| olivine (Fo90) | 3320 → Fo90 ≈3260 (Fo100 3210, Fa100 4390) | 9.5 → HV 700–1000 (7–10) | OK (+2 % density) |
| garnet (almandine) | 4190 → 4150–4300 | 13 → HV 1100–1400 (11–14) | OK |
| kaolinite | 2600 → 2600 | 0.3 → HV ≈25–50 basal (0.25–0.5) | OK basal |
| illite | 2750 → 2600–2900 | 0.3 → as kaolinite, poorly defined | OK order |
| zircon | 4650 → 4600–4700 | 13 → HV 1200–1500 | OK |
| calcite | 2710 → 2710 | 1.4 → HV 135–180 (1.3–1.8) | OK |
| dolomite | 2840 → 2840–2860 | 3.5 → HV 250–350 (2.5–3.5) | OK–high |
| malachite | 4000 → 3900–4100 | 2.0 → HV 150–250 | OK |
| gypsum | 2310 → 2310–2330 | 0.5 → HV 35–60 (0.35–0.6) | OK |
| anhydrite | 2970 → 2960–2980 | 1.9 → HV 180–250 | OK |
| halite | 2165 → 2165 | 0.2 → HV 18–25 (0.18–0.25) | OK |
| sylvite | 1990 → 1980–1990 | 0.1 → HV ≈10–15 | OK |
| apatite | 3190 → 3160–3200 | 5.0 → HV 400–550 (4–5.5) | OK |
| magnetite | 5175 → 5150–5180 | 5.6 → HV 450–650 | OK |
| hematite | 5260 → 5240–5280 | 10 → HV 800–1100 (8–11) | OK |
| goethite | 4270 → 4210–4300 | 6.0 → HV 500–700 | OK |
| ilmenite | 4720 → 4700–4790 | 6.0 → HV 550–750 | OK |
| gibbsite | 2420 → 2400–2440 | 0.8 → HV 70–100 | OK |
| boehmite | 3030 → 3000–3100 | 3.5 → HV 300–400 | OK |
| cassiterite | 6950 → 6950–7010 | 11 → HV 900–1200 | OK |
| uraninite | 10600 → pure UO₂ 10960; natural pitchblende 6500–10600 (oxidation/Th lowers it) | 7.0 → HV 600–800 natural | OK–high: ore-grade uraninite in sandstone will be at the low-density end; +20–40 % possible on the uranium-sandstone rock density (its uraninite fraction is only 0.05 %, so rock-level impact ≈ nil) |
| pyrite | 5010 → 5000–5030 | 15 → HV 1350–1800 (13–18) | OK |
| pyrrhotite | 4610 → 4580–4650 | 3.3 → HV 300–400 | OK |
| chalcopyrite | 4190 → 4150–4200 | 2.0 → HV 180–260 | OK |
| bornite | 5090 → 5060–5110 | 1.0 → HV 80–120 | OK |
| molybdenite | 4730 → 4690–4730 | 0.2 → basal HV ≈15–30 (0.15–0.3); across sheets much higher | OK basal; strongly anisotropic — single value misleads wear calc |
| pentlandite | 4800 → 4600–5000 | 2.3 → HV 200–260 | OK |
| galena | 7580 → 7570–7590 | 0.75 → HV 65–90 (0.65–0.9) | OK |
| sphalerite | 4050 → 3980–4100 (Fe-dependent) | 2.0 → HV 170–230 | OK |
| gold (native) | 19300 → 19300 pure; natural placer electrum 15 000–19 300 | 0.5 → pure annealed HV 25–35 (0.25–0.35); work-hardened/electrum to ≈0.6 | density OK (pure); hardness **off by +40–100 %** for pure annealed gold — immaterial (0.00002 vol % in placer) but wrong on its face |
| coal matter | 1300 → vitrinite 1250–1350 | 0.35 → HV 30–50 | OK |
| rhyolitic glass | 2400 → obsidian 2350–2600 | 6.0 → HV 550–700 (soda/rhyolite glass) | OK |

Summary: densities all within ±2 % except uraninite (see note); hardnesses
all inside Broz-style measured ranges. The systemic issue is not the
numbers but the *single scalar*: sheet silicates, molybdenite and calcite
have orientation-dependent hardness differing by 3–10×, and the wear model
(`dig.rs`) consumes one number per mineral. Flagged in §14, not as errors
here.

## 5. `data/geology/loose.ron` and `data/flora/trees.ron`

| file / property | value in data | real range | source | verdict |
|---|---|---|---|---|
| loose: cell / smallest kept stone | 8.0 m / 0.02 m | — (game choice; 2 cm is the hand-pickable threshold, consistent with kit pebble 3 cm) | — | OK (design choice, documented) |
| loose: stone density per m² | 0.15–2.0 by ground | open-ground surface clast counts ≈0.1–5 /m² depending on ground (scree/stream beds far higher — file admits estimates) | file: "estimates of open ground" | OK as stated estimates |
| loose: largest stone | 0.1–0.5 m | consistent with per-ground weathering (shale slabs stays small 0.2 ✓) | — | OK |
| loose: fragmentation exponent | N(>d) ∝ d⁻² | Turcotte fragmentation exponent b ≈ 2 for fragmented rock | Turcotte 1986 (cited) | OK |
| loose: pebble axes 1 : 0.7 : 0.5 | — | Zingg classes: disc/blob/blade around these ratios | Zingg (cited) | OK |
| loose: chert nodules in limestone 12 %, obsidian by andesite 8 % | — | flint in chalk/limestone is the classic occurrence; obsidian flow margins by rhyolite/andesite plausible | field geology | OK |
| loose: fallen branches on soil 0.06 /m², spruce_c24, 0.3–1.6 m × r 6–35 mm | — | boreal forest floor woody litter ≈0.05–0.5 pieces/m² small sizes plausible | — | OK; note branches use *seasoned* C24 density (420) — fallen branches on the ground are part-seasoned, acceptable; fresh-felled would be 800 |
| trees: spruce/pine/birch/oak ranges (lat, elev, slope) | spruce 30–70°, ≤2000 m, 35°; pine 20–70°, ≤2200 m; birch 25–72°; oak 20–62°, ≤1300 m | *Picea abies* boreal–montane ✓; *Pinus sylvestris* widest of the four ✓ (20–70 correct ordering); *Betula pendula* ✓; *Q. robur* lowland/montane to ≈1300 ✓ | floras | OK |
| trees: dbh ranges / stand density | max dbh 0.72/0.76/0.56/0.90 m; 0.011–0.03 /m² | max dbh: spruce/pine/birch ✓ typical maxima; oak 0.90 m is *low* for Q. robur (old trees exceed 1.5 m) — fine for a managed-stand generator, worth a comment | forestry | OK (oak low-end) |
| trees: height curves (Näslund-type fits) | spruce 30 cm→25 m class; pine 30 cm→22 m; birch 25 cm→22 m | file's own stated fits match published Nordic curves (Mehtätalo 2005) within stand variation ±20 % | Repola; Mehtätalo | OK (admitted estimates, correctly attributed) |
| trees: biomass equations | Repola 2008/2009 coefficients transcribed | — | Repola Silva Fennica 43(4), 42(4) | OK for spruce/pine/birch; **oak reuses birch's equations (wrong, headline 1)** |
| trees: fresh/dry ratio | 2.0 / 2.0 / 1.9 / 1.85 | = 1+MC with MC 100/100/90/85 % — matches engineering.ron green densities (115/100/75 % whole-stem, close enough given foliage included) | Swedish Wood | OK (internal consistency ±10 %) |
| trees: taper exponents 0.65–0.78 (form factor 1/(2t+1) ≈ 0.39–0.44) | — | stem form factors: spruce ≈0.42, pine ≈0.40, birch ≈0.42, oak ≈0.45–0.50 | forestry tables | OK (oak slightly low — but oak wood is birch anyway, headline 1) |
| trees: pine bark token = `bark_oak` | — | there is no pine bark token in palette.ron | — | cosmetic placeholder, undocumented in trees.ron (noted here only) |

## 6. `data/tools.ron` — catalogue tools

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| pickaxe total mass / head | 3.4 kg / 2.27 kg (5 lb) | 5 lb mattock head ✓; 36 in handle ✓ (length 0.915 = 36.0 in exact); all-in 3.4 kg per Garant/Kent listings (cited) | maker's listings (cited in file) | OK |
| pickaxe grip / carry / gyration / strike | 0.07 / 0.771 / 0.807 / 0.910 m | balance-near-head carry ✓ per Ax Manual quote; model volumes claim ±1 cm (file) | US Forest Service Ax Manual; art/tools.py | OK (model-verified, not independently re-measured here) |
| pickaxe tip radius | 0.003 m | forged pick point curvature radius new ≈1–4 mm, grows with wear | tool practice | OK |
| shovel mass / length / blade | 2.2 kg / 1485 mm / blade 220×300 mm | Asaka Long-R in file ✓; round-point blades are 210–230 mm wide ✓ | maker's listing (cited) | OK |
| shovel head mass | 1.38 kg | blade plate (22×30 cm × ≈2 mm steel ≈1.0 kg) + socket ≈0.3–0.45 kg → 1.3–1.45 | model volumes (file) | OK |
| shovel tip radius | 0.001 m | ground shovel edge ≈0.5–1.5 mm radius new | tool practice | OK |
| axe mass / length / head | 2.1 kg / 0.80 m / 1.6 kg | Gränsfors American felling 81 cm ✓; total 1.9–2.4 kg across listings (file notes disagreement); head 1.6 kg is mid-range | Gränsfors via Highland Woodworking (cited) | OK |
| axe edge length | 0.09 m | felling bit width ≈90–110 mm | Gränsfors | OK–low |
| axe edge angle | 25° (code reads it as *included* angle, `tools.rs:48`, used as tan(θ/2) in `chop.rs`) | felling axe included edge angle ≈25–35° (primary bevel 25–30°/side would be 50–60° included — see note) | file admits no measured source | **estimate** — value plausible *as included angle*; data comment does not say "included", so a future reader can misread it 2×. Say so in the file. |
| axe tip radius | 1e-5 m (10 µm) | freshly ground axe/knife edge radius ≈5–30 µm (10–50 µm in service, grows fast) | cutting-edge metrology | OK new; will blunt — model has wear path (`dig.rs` tip radius) ✓ |
| bow saw mass / blade | 0.743 kg / 0.607 m (24 in) | Bahco 10-24-51 743 g ✓ (cited) | Bahco listing | OK |
| bow saw head (blade) mass | 0.116 kg | bare 607 mm blade, 13 mm wide × 0.65 mm: ≈38 g. 116 g implies ≈25 mm wide × 1.2 mm, or pins/frame junction included | blade geometry × 7850 kg/m³ | **off by ≈ +200 %** if "head" means blade only — needs checking against the model volumes claim; if the model's blade is drawn wider/thicker, say so |
| bow saw teeth: kerf / pitch | 2.2 mm / 8 mm | coarse bow-saw (≈3–4 TPI): pitch 6–8 mm ✓; kerf = thickness+set 1.5–2.2 mm ✓ | saw practice | OK |
| all tools: head hardness | 6.0e9 Pa | HRC 52–58 ↔ 570–650 HV ≈ 5.6–6.4 GPa | steel hardness conversions | OK (file's conversion correct) |
| units style | mass/length/radius as bare floats (kg, m by header comment); hardness bare Pa float | engineering.ron/rocks use parsed unit strings | plan.md §12 data-driven rule | style inconsistency only (see §15) — values' units are documented in the header ✓ |

## 7. `data/fasteners.ron` and `data/hammering.ron`

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| nails 3.1×75, 3.4×90, 4.0×100 mm; heads 7/8/9 mm | — | EN 10230 wire-nail sizes ✓; head ≈2.2–2.5× shank ✓ | EN 10230-1 | OK |
| nail wire strength | 600 MPa | ≥600 MPa drawn wire (EN 10230 min ≈590–600 for these diameters) | EN 10230-1 | OK (minimum) — note the nail then uses S235 *material* (235 MPa yield) for bending with a 600 MPa override for wire tension; the split is documented ✓ |
| nail peak/failure slip | 8/15, 9/18, 10/20 mm | smooth nails in softwood lateral tests peak at several mm slip, ductile failures 10–20 mm | Foschi 1974 curves (cited, "estimates") | **estimate** (admitted) — order right; needs EN 1380 curves to firm up |
| peg 25×200 mm trenail | birch_green, slips 10/20 mm | 25.4 mm pegs tested ductile, failure >10–20 mm slip | Sandberg et al. 2000 (cited — *oak* pegs) | slips OK; **material mismatch**: file cites oak peg tests but specifies green birch. Real trenails: seasoned oak/hickory, driven green-to-dry so they lock by shrinking. Green birch peg in green frame loses nothing… and gains nothing on drying — both dry together. Flagged as wrong-basis (see §15) |
| lashing: spruce bast 12×2 mm, 4 wraps, pretension 0.25, friction 0.4 | break load/wrap = 20 MPa × 24 mm² = 480 N; drawn to ≈120 N/wrap by hand | hand-drawn tension on a bast strip 50–150 N plausible; wood-on-wood μ 0.3–0.5 dry, ≈0.2–0.4 green/wet | Wood Handbook (cited) | OK; μ 0.4 is dry-end for *fresh* bast on green wood — slight high bias; and contradicts making.rs 0.5 (headline 4) |
| lashing/peg seconds | 8 s / 10 s | real square lashing ≈30 s+ (file admits shortening for play) | user decision 2026-10-30 (cited) | gameplay shortening, documented — not a physics value |
| hammering: blow energy | 55 J | ½·1.09 kg·(10 m/s)² = 54.5 J ✓ arithmetic; hammer-head speeds measured ≈5–10 m/s in nailing studies | ADR-0027 sources (cited) | OK–high (10 m/s is the top of the measured range) |
| hammering: share | 0.34 | derived: 47 J nail work ÷ (2.5 blows × 55 J) = 0.34 ✓ arithmetic; swing-count sources (Pro Tool Reviews, Bob Vila) as cited | framing-nail tests (cited) | OK as derived estimate; sensitivity: at share 0.2–0.5 blows-to-drive varies 2× |
| hammering: rate | 2.0 /s | self-paced sawing 2.0±0.4 Hz; hammering studied 1–5 Hz paced | PLOS ONE 2017; EPFL (cited) | OK |
| withdrawal law quoted | f_ax = 20e-6·ρ² | EN 1995-1-1 smooth-nail withdrawal f_ax,k = 20×10⁻⁶ρ_k² N/mm² ✓ exact | EN 1995-1-1 §8.1.2 | OK |

## 8. `data/kit.ron` — computed masses (all verified)

Every mass quoted in the file's comments was recomputed from
dimensions × the density that `engineering.ron`/`rocks.ron` assign to the
material. All agree within ±1 %:

| item | calc | comment in file | verdict |
|---|---|---|---|
| cobble (ball r 0.04, granite 2650) | 0.710 kg | 0.71 kg | OK |
| pebble (r 0.015) | 0.037 kg | 0.04 kg | OK |
| stick (r 0.012 × 0.45, C24 420) | 0.086 kg | — | (no claim) |
| crate (shell, 18 mm, C24) | 7.78 kg, 61.5 l inside | 7.8 kg, 61 l | OK |
| post / rail / pole (green 800) | 10.05 / 3.62 / 27.1 kg | 10 / 3.6 / 27 kg | OK |
| sill (green 800) | 43.2 kg | 43 kg | OK |
| stringer / deck / sleeper / handrail post / handrail / brace (C24 420) | 14.17 / 3.54 / 7.56 / 4.10 / 4.73 / 1.60 kg | 14.2 / 3.5 / 7.6 / 4.1 / 4.7 / 1.6 | OK (all) |
| granite block | 25.44 kg | 25.5 kg | OK |
| gravel sack (gravel dry bulk 1910) | 24.9 kg | 25 kg | OK arithmetic; a *damp* gravel sack would be ≈28–30 kg (moisture again) |
| boulder (ellipsoid, granite) | π/6·0.5·0.35·0.45·2650 = 109.3 kg | 109 kg | OK |
| test weight (1×0.6×0.63 granite) | 1002 kg | "1 t block" | OK |
| load crate (22 mm shell) | 18.0 kg empty, 157 l inside | 18 kg, 157 l, holds 16 granite blocks (16×25.4 kg = 406 kg ✓ "400 kg") | OK |

## 9. `data/ground/layers.ron`, `data/ground/decoratives.ron` (drawn only)

Both files state they are drawn-only; nothing collides. Physical-adjacent
values were still checked for sanity:

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| litter cover 0.75, moss cover 0.4 under spruce | — | feather-moss floor cover 50–90 % in boreal spruce forest; needle litter between | Hart & Chen 2006 (cited) | OK (file: estimates) |
| grass cover 0.75 in open | — | closed grassland cover 60–90 % | vegetation surveys | OK |
| tuft heights 0.07–0.22 m, widths 0.05–0.14 m; grit ≤0.025 m wide, ≤0.014 high | — | grass tuft heights ✓; validator caps decoratives at 0.35 m / grit 3 cm (file) | — | OK (art constraints, honestly labelled) |
| per_m2 counts (8, 5, 3) | — | game-density choices | — | OK |

## 10. `data/planets/*.ron` and `data/systems/default.ron`

These files are mostly *deliberately* non-physical (KSP scale). The audit
distinguishes "wrong" from "stated fiction":

| property | value in data | real range | source | verdict |
|---|---|---|---|---|
| Home radius / gravity / day | 500 km / 9.81 m/s² / 6 h | implied mean density 3g/4πGR = **70 180 kg/m³** (file states ≈70 000 ✓ arithmetic); Earth would be 5514 | Newtonian gravity | **stated fiction** (systems/default.ron:3-5 admits ~10× denser; actually 12.7× Earth). Coriolis at 6 h day is 4× Earth's — emergent consequence accepted by design |
| rocky template | 300 km / 5 m/s² | implied 59 600 kg/m³ at template values — inside systems rocky density range 20 000–75 000 ✓ (generator replaces both anyway) | — | OK (template placeholder, self-consistent enough) |
| moon template | 100 km / 0.5 m/s² | implied 17 900 kg/m³ — inside systems moon range 8000–40 000 ✓ | — | OK |
| asteroid template | 10 km / 0.007 m/s² | implied 2504 kg/m³ ✓ real asteroid (systems belt density 2400 ✓) | — | OK — the one template that is physically real |
| belt / trojan densities | 2400 / 2000 kg/m³ | rubble/rock asteroids 1500–3500 | compilations | OK |
| rocky/moon/giant generated densities | 20 000–75 000 / 8000–40 000 / 3000–9000 kg/m³ | real rocky planets 3000–8000 (compressed); giants 700–6000 | — | stated fiction for rocky/moon (KSP scale, documented); giant range OK–high |
| star ("Sun") | R 261 600 km, g 17.1 m/s² | real Sun 696 000 km, 274 m/s² | — | stated fiction (KSP-scale star) |
| Home atmosphere composition | N₂ 0.78084, O₂ 0.20946, Ar 0.00934, CO₂ 0.00036 | dry air 0.78084/0.20946/0.00934 ✓ exact; CO₂ 360 ppm is 1970s air (now ≈420 ppm, +17 % on a trace gas) | US Std Atmosphere 1976 | OK (dated CO₂, negligible physics impact) |
| atmosphere lapse layers | −6.5 K/km to 11 km; 0 to 20; +1 to 32; +2.8 to 47; 0 to 51; −2.8 to 71; −2 to 84.852 km | US76 geopotential layers — exact match including the 84.852 km mesopause | US Standard Atmosphere 1976 | OK (exact transcription) |
| ocean density / viscosity / sound @15 °C, S35 | 1025.97 kg/m³ / 1.22e-3 Pa·s / 1506.7 m/s | EOS-80 σ: 1025.97 ✓; seawater viscosity ≈1.19–1.22 mPa·s ✓; Mackenzie 1981 at 15 °C S35 = 1506.7 ✓ (recomputed) | UNESCO EOS-80; Mackenzie | OK (all three exact) |
| province columns / deposit geometry (home_geology) | layer thicknesses, deposit sizes/depths/chances | order-of-magnitude geology (oceanic basalt 0.6–2 km over gabbro ✓; BIF lenses 2–8 km × 40–200 m ✓; placer 2–6 m thick at 3–8 m depth ✓) | USGS Cox & Singer descriptive models (cited) | OK as geo-statistical scenery; not measurements |

## 11. `data/sound/*.ron`

| file / property | value in data | real range | source | verdict |
|---|---|---|---|---|
| materials: spruce loss η | 0.008 dry / 0.02 green | spruce ∥ tan δ 0.006–0.01 dry; green ≈2× dry | Wegst 2006; Ouis 2002 (both cited) | OK |
| materials: steel / glass / concrete loss | 3e-4 / 1e-3 / 6e-3 | steel 1e-4–6e-4; glass 6e-4–2e-3; concrete 4e-3–8e-3 | Cremer, Heckl & Petersson (cited) | OK (all mid-range) |
| materials: granite loss | — (falls back to engineering damping 0.005 as η) | granite η ≈0.001–0.003 | compilations | **missing/wrong fallback** — 0.005 overstates by ~2–5×; granite should have its own entry |
| materials: crack durations/grains/exponent | 0.006–0.15 s; exponent 1.3–1.5 | crackling-noise exponents 1.3–1.5 measured in acoustic emission; durations plausible (green wood tearing 0.12–0.15 s vs glass snap 0.008 s) | AE literature; file marks vibration share "estimate everywhere" | OK as estimates (honestly labelled) |
| grounds: surface modulus soil/mud/gravel/regolith/default | 20 / 5 / 150 / 30 MPa / 30 GPa | Bowles Tab. 2-8: loose soil 5–50 MPa, dense gravel 100–200 MPa, rock tens of GPa ✓ file's own comment matches Bowles | Bowles (cited) | OK |
| grounds: grain modulus (the clicking grains) | soil 50e6 Pa, mud 10e6 Pa, gravel/regolith/default **50e9 Pa** | mineral grains are 50–100 GPa (quartz ≈80); 50 MPa is a soil-*aggregate/clod* modulus, not a grain modulus | mineral physics | **inconsistent**: gravel/regolith use grain modulus, soil/mud use clod modulus — click contact times for soil/mud wrong by ≈ (1000)^0.4 ≈ 16×. Pick one convention (grains: GPa) |
| grounds: grain sizes 1–12 mm; counts per step | — | gravel 12 mm ✓; soil 2 mm sand ✓; counts admitted estimates | Cook PhISEM (cited) | OK |
| drivers: hammer head 0.45 kg @ 6–6.5 m/s; mallet 0.6 kg @ 5 m/s | 16 oz claw head ≈0.45 kg ✓ (Estwing E3-16C) | head speeds 4–8 m/s nailing | maker's data + estimates (cited) | OK |
| hearing: heel 6 kg @ 0.45 m/s, sole 10 MPa | — | heel strike vertical velocity 0.3–0.6 m/s walking ✓; rubber/leather sole E 5–20 MPa ✓ | Perry & Burnfield (cited) | OK |
| hearing: wind roughness 0.03 m | — | z₀ open grassland ≈0.03 m | Wieringa 1993 (cited) | OK |
| hearing: range 300 m, voices 32, floor/window | — | game-audio choices (Frostbite HDR pattern cited) | DICE GDC 2009 | OK (design parameters, labelled as such) |

## 12. `data/chemistry/species.ron` (NASA-9 polynomials, 1798 species)

This file is generated (`creeer_tools import-nasa9`, "do not edit by hand")
verbatim from NASA Glenn CEA `thermo.inp` (McBride/Zehe/Gordon,
NASA/TP-2002-211556, 2021 revision), with the conversion and eleven
reversed-interval repairs documented in its header. Per-species polynomial
values were **not** independently re-derived in this audit (1798 species ×
9 coefficients is a provenance check, not a spot-check): the audit verifies
that (a) the header's provenance statement is complete and accurate,
(b) the format matches `creeer_materials::species` (cp/R, H/RT, S/R at
1 bar, H(298.15) = ΔH_f), and (c) the documented repairs are the only
deviations claimed. Within those limits: **OK by construction**.
Minor: undocumented residual risk — the eleven repaired intervals
("start at 200 K again, as before it") are asserted without listing which
species; a one-line `note` flag on those entries would make the repair
auditable. Temperature ranges (300 K floor for most gases) mean cp below
300 K extrapolates — acceptable for the game's range, worth knowing.

## 13. `data/models/models.ron`, `data/wearables.ron`, `data/pack.ron`, `data/art/*`

Physical content is incidental here; checked for internal consistency only.

| item | value in data | real range | verdict |
|---|---|---|---|
| models: tool bounds vs tools.ron lengths | axe span 0.802 m (tools 0.80); pickaxe 0.915 (0.915); shovel 1.485 (1.485); bow saw 0.638 in its axis (0.62 + frame) | — | OK (within the file's claimed 1 cm, bow saw frame excepted and explainable) |
| models: crate bounds 1 m box | 1.0 m | physics box in server (comment) | OK (consistency) |
| wearables: pocket volumes | thigh 0.115×0.18×0.06 = 1.24 l; chest 0.33 l; belt pouch 0.44 l | cargo pocket ≈1–1.5 l ✓; chest patch ≈0.3 l ✓ | OK |
| palette: weathering times | steel→rust 0.5 yr; painted steel 15 yr; copper→patina 10 yr; timber greying 1 yr | bare steel visible rust in months ✓; paint system 10–20 yr ✓ (C3/C4 exposure); verdigris 10–20 yr ✓; silvered timber within ≈1 yr ✓ | OK (orders correct; art tokens, not physics) |
| palette: roughness/metalness | steel 0.45/1.0; aluminium 0.35/1.0; glass 0.10/0.0 | brushed steel albedo rough ≈0.4–0.5 ✓; polished Al ≈0.3 ✓ | OK (rendering parameters) |
| art/people, players, exceptions | measured skin/hair L*a*b* values cited (Xiao 2017, Wang 2015, Mengel-From 2009) | — | OK — not physical material data; colourimetry out of scope, citations present |

## 14. Missing properties a unified contact/fracture model needs

Principle 14 (ADR-0046): one generic interaction system. The table below
is what that system must read from data and currently cannot (or reads
from hardcoded code constants — the worst outcome, since data-driven
extension then silently fails).

| property needed | why the unified model needs it | present in data? | where it is instead / consequence |
|---|---|---|---|
| Friction coefficient per material *pair* (wood∥wood, wood⊥wood, wood–steel blade, steel–steel, stone–stone, stone–wood, rubber–rock wet/dry, …) | Coulomb law in every contact; wedge/chop laws already consume μ | **No** — only single entries: lashing clamp μ=0.4 (fasteners.ron) | hardcoded: chop 0.3, work.rs wedge 0.3, making.rs lashing 0.5, body default 0.5, boots 0.9, ragdoll 0.8, scene statics 0.6–0.9. Wet/dry distinction absent everywhere (boot-on-wet-rock error ≈2×) |
| Restitution per pair / per material | impact bounce | No | hardcoded 0.0–0.3 by caller (avatar 0.0, body default 0.2, scenes 0.3). Steel-on-granite real e≈0.3–0.5 at low speed, velocity-dependent |
| Poisson ratios (isotropic ν; orthotropic ν_LR, ν_LT, ν_RT…) | Hertz contact modulus E* per pair (already implemented in surface.rs) | **No** — engineering has E and G only | derived ν=E/2G−1 capped at 0.5 (correct for isotropic metals/concrete/glass/ice/granite: derived values 0.20–0.33 ✓ all sane); for wood gives 0.5 with E_L along grain → across-grain contact ≈9× too stiff (headline 3). Handbook Tab. 5-2 values exist and should be data |
| E across grain E_R, E_T (wood); E per rock (rocks.ron) | contact across grain; G_c=K²/E consistency | No (wood: only E_L; rocks: no E at all) | contact uses E_L for every direction; rock G_c values freeze in an unstated E |
| Wood fracture toughness / fracture energy, along grain (RL splitting) and across grain (TL) | chopping/splitting/cleaving is crack growth, not crushing to σ⊥ | **No** — woods have no G_c/K_IC field at all (rocks do) | chop law derives splitting work from σ⊥+wedge friction with a calibrated CHIP=0.26 (`chop.rs:25-43`); calibrated ≠ measured. Literature: spruce RL K_IC≈0.3–0.6 MPa√m → G_c∥≈10–40 J/m²; across-grain several× higher. Without it, a stone axe vs steel axe differ only by angle/energy — which the file wants, but the *wood's* directional toughness is currently invisible |
| Wood tensile strength ∥ and shear strength ∥ | tension members, beam shear, nail-lateral embedment modes | No (see §2) | symmetric MOR used for everything → tension +71 % (C24) / −33 % (green spruce) errors in opposite directions |
| Specific cutting energy (sawing/drilling), per direction | saw kerf rates, drilling | No | derived: digging uses e_s=UCS with η≤0.35 (Teale — defensible lower bound, cited); sawing wood has no SCE at all (kerf volume via teeth geometry). Literature sawing across grain 20–60 MJ/m³, along grain 5–15 MJ/m³ |
| Hardness of wood (Janka) and of engineering materials generally | tool wear, denting, which striker can mark which surface | only minerals (rocks) + tools have hardness | `WorkMaterial::wood` hardcodes 3.5e7 Pa and cleave=0.08·across; stone cleave=0.15·UCS hardcoded (`work.rs:28-44`). Species difference birch-vs-spruce (Janka 4.0 vs 2.4 kN) inexpressible |
| Hardness anisotropy (sheet minerals, calcite, molybdenite) | wear calc consumes mean hardness | single scalar per mineral | volume-weighted *mean* hardness then drives efficiency ∝ (H_tool/H_mean)² — for granite H_mean=8.2 GPa > tool steel 6.0 GPa gives factor 0.53 for a steel pick on granite, and chert (11.2 GPa) 0.28. Real picking works by crushing, where the *soft* matrix and grain boundaries matter; a mean is the wrong mixing rule (a harmonic or weakest-link mix would behave very differently). Flagged as model risk, not data error |
| Moisture content + its property curves (strength, E, density, friction, shrinkage vs MC) for wood *and* soil | green↔seasoned is a continuum; pieces dry in play | two-point only (green / 12 % wood; dry-only soil) | a felled green post never seasons in the model; a dug hole never has wet weight. Biggest single physics gap after friction |
| Grain-direction shear/tension cutoffs for rocks (bedding/foliation) | shale/schist split along fabric at ⅓–½ the isotropic value | No | single UCS + single G_c per rock |
| Temperature dependence for woods/rocks/soils | fire, freezing ground | woods/rocks: single 20 °C values (metals/concrete have curves) | acceptable scope call, but frozen soil (φ, cohesion ×5–10) is a likely future play case — note it now |

## 15. Units, and green-vs-dry / condition confusion

**Units.** Three conventions coexist: (a) parsed unit strings —
`engineering.ron`, `rocks.ron`, `minerals.ron`, `tools.ron` edge angle is
degrees-in-a-tuple, planets (best — the parser makes wrong dimensions
unrepresentable); (b) bare floats with units in the header comment —
`tools.ron` (kg, m, Pa), `fasteners.ron` (m, Pa), `hammering.ron` (J, /s),
`sound/grounds.ron` (Pa as `20e6`), `kit.ron` (m); (c) bare floats with
units only inferable from code — `damping` (s, stiffness-proportional; the
woods' comment is the only place this is explained), `elongation`
(dimensionless fraction — a reader could plausibly feed percent), `edge`
in tools.ron (degrees, included — unstated, §6), `trees.ron` height-curve
`d` in **cm** while `dbh` in the same entry is in metres (documented, but
a trap). No *wrong-unit* values were found — every checked quantity is in
its stated/parsed unit — but (b)/(c) are where the next factor-1000 will
come from. The bast damping error (headline 2) is precisely a
convention mix-up of type (c).

**Measured vs characteristic vs minimum.** Metals mix conventions without
flagging per-entry: S235 uses EN minima (235/360), 6061-T6 and Ti-6Al-4V
use typicals (276/310; 880/950), C11000 typicals. For a physics sandbox
typicals are arguably right; the inconsistency means "yield_strength"
means three different statistical things in adjacent entries. EN 338 C24
mixes mean E/ρ with characteristic strengths (standard, but unstated).
Recommend: one comment convention — state mean/typical/characteristic/
minimum per entry (the files mostly do this in prose already; make it
uniform).

**Green vs dry.** Wood is handled *correctly and explicitly* — green
entries carry fresh density + `seasoned` 12 % density, C24 is seasoned by
definition, and the prose warns which is which. Remaining confusions:
oak-as-birch (headline 1); peg_25 green birch standing in for seasoned
oak trenails (§7); loose fallen branches at seasoned density (defensible);
kit "post/rail/pole/sill" at green density 800 while the bridge timbers
right below them are seasoned C24 420 — both correct per their comments,
but a player (or future agent) comparing the two lists within one file
can easily grab the wrong one. Soil moisture is the unhandled case
(headline 5). Metals: "annealed" is stated for copper/titanium ✓;
6061-**T6** temper is in the name ✓; S235 has no temper issue ✓.

## 16. "How to add an entry" — project-rule compliance

Rule (plan.md:289, principle 12): *every data file says in its header how
to add to it.* Audited against the header of every RON file (30 files):

**PASS — explicit add/extend instructions in the header (11):**
`fasteners.ron` (HOW TO ADD ONE, exemplary), `hammering.ron`,
`flora/trees.ron`, `geology/loose.ron`, `geology/minerals.ron`
("To add a mineral: …"), `ground/layers.ron`, `ground/decoratives.ron`,
`sound/materials.ron`, `sound/grounds.ron`, `sound/drivers.ron`,
`kit.ron` (terse but explicit: "New items go at the end… To add one: a
name, a material and a form").

**PARTIAL — fields/units documented, but no add procedure (11):**
`materials/engineering.ron` (worst gap: the largest physical dataset;
a new material's required fields are only discoverable from the Rust
struct/tests — this is the file a data contributor opens first),
`geology/rocks.ron` (fields and refinement note, no "to add a rock"),
`tools.ron` (fields documented; adding a tool also needs a model script,
bounds entry, and materials — none of that chain is stated),
`wearables.ron`, `planets/home_geology.ron` + `airless_geology.ron`
(format described in detail; no add-a-province/deposit procedure),
`planets/home.ron`, `systems/default.ron`, `models/models.ron`
(script + validator described; no add-a-model steps),
`sound/hearing.ron` (single-entry file; fields documented),
`chemistry/species.ron` (says regenerate with `import-nasa9`, never
"add"; the tool name in the header makes it passable — borderline).

**FAIL — no extension guidance at all (8):**
`planets/rocky.ron`, `planets/moon.ron`, `planets/asteroid.ron`
(generator replaces fields — stated, but how to add a template/planet
file is not), `pack.ron` (trivial, but still no pointer to ADR-0018
mod format beyond one clause), `art/palette.ron` (says colours change in
art-style.md first — that *is* an edit procedure of sorts; counted here
because it never says how to add a token),
`art/people.ron`, `art/players.ron`, `art/exceptions.ron` (all three
only say a test fails if they differ from art-style.md — the procedure
"edit art-style.md first, then mirror here" is inferable but unstated).

Priority fix: `engineering.ron` and `rocks.ron` headers (both physics
core, both likely to be extended by cheaper models per principle 12).

## 17. Recommendations (priority order, no values changed by this audit)

1. Add a real oak material (green + seasoned C24-equivalent) and point
   `trees.ron` oak at it; give oak its own biomass coefficients or mark
   birch's as borrowed in the file.
2. Fix `spruce_bast` damping convention (→ ≈2e-4 s) and audit all
   non-wood `damping` values: either convert measured η at a stated
   reference frequency (as the woods do) or rename/relabel as solver
   parameters kept out of the material table.
3. Add the missing wood fields (tensile ∥, shear ∥, E⊥, Poisson set,
   Janka hardness, fracture energy ∥/⊥) for C24 and the three green
   woods; add `across` to C24 for symmetry with the green entries.
4. Move friction (and restitution) into data as a material-pair table;
   delete the scattered code constants (0.3/0.4/0.5/0.8/0.9) in favour of
   lookups with documented wet/dry pairs. Reconcile making.rs 0.5 vs
   fasteners.ron 0.4 today.
5. Add soil moisture (even two states: dry/saturated bulk + strength
   notes) and a laterite fracture entry (grain + G_c).
6. State "included angle" for the axe edge; re-weigh or re-derive the
   bow-saw blade mass (0.116 kg vs ≈0.04 kg bare blade).
7. Give granite its own sound-materials entry; pick one convention for
   `grain_modulus` in sound/grounds.ron (grain = GPa).
8. Add HOW-TO-ADD headers to engineering.ron and rocks.ron first, then
   the remaining PARTIAL/FAIL files in §16.
9. Uniform mean/typical/characteristic/minimum labelling per entry.

## Appendix — audit method and limits

- Every RON file under `data/` was read in full (30 files; chemistry
  species by provenance + format check, §12). Derived quantities (rock
  bulk densities, kit masses, implied planet densities, implied K_IC,
  damping-as-loss-factor) were recomputed numerically from the files'
  own numbers.
- Code constants cited in §14 were located by searching `crates/` for
  friction/restitution/hardness/cleave definitions; line references are
  to the audited revision.
- Real-world ranges are the published ranges of the cited standards and
  handbooks (FPL-GTR-282 Tables 5-2/5-3a; EN 338/1992/1993/1995/1999/
  10025/10230/572; ASM Handbook & CRC; Goodman/Hoek & Brown/
  Atkinson & Meredith; Broz et al. 2006; Das/Bowles/Carrier; Wegst;
  Petrenko & Whitworth; US76/EOS-80/Mackenzie). Where a file's value is a
  standard's tabulated number, the audit verdict "OK" means the
  transcription *and* its statistical basis (mean/characteristic/min)
  were both checked.
- Not verified: per-species NASA-9 coefficients (§12); tool
  balance/gyration model claims (±1 cm in-file, not re-measured);
  Repola coefficient digits beyond attribution (equations are cited
  precisely and the forestry magnitudes cross-check).



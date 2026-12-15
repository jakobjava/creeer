# ADR-0056: One material law per material id (W3-1 `matter-law`)

- **Status:** Accepted (wave-3 row W3-1, ARCHITECTURE §1.2/§5; amends ADR-0048's
  fitted-ratio placement and ADR-0051's two law-2 debts, both now lifted).
- **Context:** Five friction constants in code disagreed (0.3–0.9), oak trees used
  birch data, woods had no tension/shear strength, fracture energy or hardness in
  data, and `WorkMaterial::wood()/stone()` hard-coded 35 MPa hardness and
  0.08/0.15 cleavage ratios (`docs/audits/material-data-audit.md` headlines 1, 3, 4).
- **Builds on:** ARCHITECTURE §1.2 (field list), ADR-0046 (one interaction
  pipeline), ADR-0048 (calibrated `plan_cut` sizing — preserved, see Decision 3),
  ADR-0051 (law-2 made-up-material test), LAWS law 2.
- **Evidence:** `docs/audits/material-data-audit.md`,
  `docs/research/unified-matter-prior-work.md` §3, `docs/research/tool-work-calibration.md`;
  tests in `crates/creeer_sim/src/law2_tests.rs{,2}`,
  `crates/creeer_sim/src/solid/work_tests{,2,3}.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| EN 338 / Eurocode 5 (C24 row of research §3.1) | Orthotropic strength set per class: tension/compression along and across, shear, E₀/E₉₀ | **Taken.** C24's law is EN 338's row verbatim; green woods take Handbook green values in the same shape. |
| Wood Handbook FPL-GTR-282 §5 (Hankinson) | Strength at grain angle `P·Q/(P·sinⁿθ+Q·cosⁿθ)`, n≈1.5–2.5 by mode | **Taken.** `MatterLaw::hankinson` (deterministic `det` trig/pow); exponents are data per mode. |
| Gordon & Jeronimidis (1974); Smith et al. (2003); Lee et al. (2026) via research §3.2 | Splitting fracture 100–300 J/m² initiation, from the same source as ADR-0048; across-grain work ≈9.2 kJ/m² (pine measured); larch Mode-II ≈1.4 kJ/m² | **Taken.** Stored `g_split/g_cross/g_shear` per crack system, never K-derived. |
| Atkins (2009) via research §3.3 | Cutting = shear-plane flow stress τ plus separation work R over chip thickness | **Taken as data fields** (`tau_*`, `r_*`); `plan_cut`'s calibrated gross specific energies stay as `u_saw/u_bore` (ADR addendum Limits). |
| Orlowski et al. (2022); Hlásková et al. (2015) via research §3.3 | Pine microtome R and τ; beech/pine sawing specific energies | **Taken** for pine/C24 rows; other woods flagged estimates in their bands. |
| Koubek & Dedičová (2014) via ADR-0048 | Wood on polished steel μ = 0.1–0.3 | **Taken.** Explicit steel–wood pairs at 0.30 keep the calibrated wedge results bit-identical. |
| PhysX/Bullet-style per-body friction with kernel combination (research §2 surveys) | Bodies carry a surface coefficient; contacts combine by mean/geometric mean | **Adapted.** The kernel already combines by geometric mean (`world/pass.rs`); bodies now carry their self pair from data and explicit pairs override in `Densities::friction`. |
| ADR-0048 calibration (fitted `SEVER_PRESSURE_RATIO`×`BLOW_TRANSFER`, bite, fracture share) | Process fits with no direct measurement, targets stated | **Kept in code, labelled.** Only material ratios moved to data (Decision 3). |

## Decision

1. **One `MatterLaw` per material id in pack data** (`creeer_materials::law`,
   each engineering row's `law` block): density; orthotropic moduli
   (`e_par/e_perp/g_par`, isotropic kinds take `e_perp = e_par`); strengths
   `f_t_par, f_t_perp, f_c_par, f_c_perp, f_m_par, f_v` with `hankinson_n[4]`;
   stored fracture energies `g_split, g_cross, g_shear`; Atkins `r_*, tau_*`;
   `hardness`; gross process energies `u_saw, u_bore, saw_rip_factor`;
   `restitution`; the ductile set from the row's curves at 20 °C. Every value
   cites its source in the row; estimates are flagged where they stand.
   `Densities::law(id)` is the one lookup facade (engineering row, with a
   same-named rock's `Breaks` overlaid; rock-only solids synthesise from
   geology — moduli `None`, a recorded data gap, not invented numbers).
2. **Friction is a symmetric pair table** (`data/friction.ron`): explicit pairs
   where measured (polished steel–wood 0.30, ground stone–wood), else the
   geometric mean of self values — the kernel's own combination, so a body
   tagged with its self pair at build meets the same law at contact.
   `Densities::friction(a, b)` is the one lookup. Every game body is tagged at
   build (`spawn_surface`); the physics kernel keeps only named untagged
   fallbacks for material-free test bodies.
3. **`plan_cut` reads the law**; `WorkMaterial` is deleted. ADR-0048's numbers
   survive exactly for spruce/steel: `f_c_perp` 1.8 MPa, pair friction 0.30,
   `g_split` 250 J/m², `u_saw` 60 MJ/m³, `u_bore` 15 MJ/m³ are the calibrated
   values, now as data with their sources. The chip keeps the pre-0048 crushing
   depth law, additionally limited by the knapping crack-area law
   (`making::knap`'s share at the law's `g_split`), so fracture energy reaches
   the plan. The chip's *span* is now half the flake length that crack-area law
   allows (`0.5·flake`, patch half-side of making's two-face flake
   `L × 0.8L`), replacing `1.4·depth`: a deliberate physics change, justified by
   the shipped knapping calibration it mirrors — a 20 J hard-hammer blow on
   chert takes off a ~4 cm flake in experimental knapping (`making.rs`
   `INTO_CRACKS`, calibrated to that; flake geometry/energy gating per Dibble &
   Pelcin via research §3.4). A crack-separated flake's volume is far larger
   than the crushed volume the old span implied (at 40 J on the invented stone:
   57 mm flake against the old 5.1 mm half-side), because flaking pays new
   surface, not bulk crushing. No ADR-0048 pin ever covered span or removed
   volume for chips; the depth pin is unchanged where crushing governs.
   Fitted *process* constants (severing ratio × transfer, bite, fracture share)
   stay in `work/calibration.rs`, unchanged and labelled: they describe the
   wedge process, not a material.
4. **Oak gets oak data**: new `oak_green` row (white-oak green values; across
   3.4 MPa at the proportional limit — the same definition as spruce's 1.8,
   retiring the example pack's 4.6 MPa ultimate-flavoured value) and
   `flora/trees.ron`'s oak points at it. Spruce bast's damping moves to the
   woods' loss-factor convention (audit headline 2). Laterite bauxite gains its
   missing grain/fracture energy (flagged estimate).
5. **Validator**: law ranges, ordering and the splitting process zone
   (`E·G_c/t²` ∈ [1e-6, 10] m) ride with `MaterialTable`; `content::validate`
   adds pair-id and self-pair completeness. `creeer_tools validate` is clean
   (0 errors, 46 pairs).

## Measured and rejected

| What | Measured | Why not |
|---|---|---|
| `mu_edge` per-material field (ARCH §1.2 sketch) beside the pair table | Two sources for one couple's friction | The pair table's self values are that field. One source of friction truth (LAWS 2); deviation from the sketch recorded here. |
| Rock moduli synthesised from UCS (E ≈ 200·UCS etc.) in `rock_law` | Ratios vary 100–250× by rock; any divisor is wrong somewhere | Absent data is a gap, not a formula (LAWS 2). Moduli are `None` until geology carries E (future-improvements). |
| Chip depth scaled by `(G_ref/G_c)^(1/3)` with a code reference energy | Preserves spans, but the reference is a material constant in code | Mirrored `making::knap`'s crack-area law instead (one law, Principle 14); depth keeps ADR-0048's form as the crushing limit. |
| Stone-axe ratio band left at 7.0 | Ratio is 7.13 once the ground stone's pair friction (0.35) replaces the shared 0.30 | Band top raised to 7.5 with the reason in the test: Saraydar's "over 6×" is open-ended. |
| Wood self-friction 0.4 (dressed-lashing value) for all wood bodies | Carried-branch spin test: 10.01 rad/s at μ=0.4 (budget 10), 8.7 on base at the old shared 0.6 | 0.5, the top of the measured 0.4–0.5 band, right for rough barked wood; spin 9.5. Dressed surfaces keep fasteners.ron's own 0.4 for their consumer. |

## Validation

- `cargo xtask fast`: file length, banned words, dependency direction, fmt and
  clippy pass. Release tests: `creeer_sim` 232 passed (incl. both formerly
  ignored law-2 tests now passing: invented hardness 90 MPa reaches the auger
  gate; invented fracture energies 38 vs 80 J/m² plan smaller chips; a lawless
  solid's strike refuses without panicking), `creeer_materials` 14,
  `creeer_physics` 235, `creeer_building` green. `creeer_server` 175 passed,
  12 failed — the 12 are a strict subset of the pre-merge base's 16 known
  failures (build-by-hand cluster, tree joints, parked-stack bit-for-bit; LAWS
  known breaches, proven by running both bases). Merged onto current `g3`
  (dead-delete + strike-timing) for the review round; the one failure g3
  exhibits that this branch does not is the stringer roll.
- ADR-0048 pins hold: steel axe 241 J → spruce 15.3 mm, oak 9.9–11.5 mm bands,
  30 cm spruce in 10–40 played blows, bow-saw reach/strokes in band, chip depth
  equals the pre-0048 law where crushing governs (chert σ from data, 300 MPa).
- Benches: `fell` — on the pre-merge base the 6 s window reached "notch: 63%
  through"; on current `g3` the same window ends before the first landed blow
  (strike-timing cadence), and on this branch a tree is felled by 16 s
  ("it goes over"). `knap`: 1 flake in 6 s on both bases; this branch 0 in the
  6 s window but 5 by 16 s with the identical flake ("3 × 2 × 1 cm, 30°,
  sharp") — stone surface values shifted the first strike's dynamics inside the
  scripted window; knapping itself unchanged.
- `cargo xtask loc --since d139e42`: production lines per crate in the report.

## Cost

Runtime: no per-tick cost change — laws resolve at spawn/strike time (small
map lookups), `plan_cut` gains one sqrt for the chip flake limit.

Lines (`cargo xtask loc`, author diff to pre-review tip): +742 net production
(.rs, tests included in the crate totals; ARCHITECTURE estimated −120 — the
§1.2 type cost is real and is recorded here explicitly for the lead to accept).
What each added type replaces:

| Added | Lines (approx.) | Replaces / removes |
|---|---|---|
| `MatterLaw` + `LawDef` parse/checks (`law.rs`) | +230 | `WorkMaterial` struct+constructors (−35), material ratios deleted from `calibration.rs` (−35), per-site across/hardness reads |
| `FrictionTable` (`friction.rs`) | +140 | Five disagreeing friction literals (0.3–0.9) across physics/server/sim plus their call-site values |
| `RockLaw` + `rocklaw.ron` ratios | +60 | Code formulas in rock synthesis (UCS/12, /8, /10, 8.3×, 0.3) |
| `Densities::law/tag/ground_*` facade (`kit_law.rs`) | +120 | Duplicated spawn-tagging blocks at 5 sites, contact-work fallback (`unwrap_or(4.0e6)`), world/predicted/bubble 0.7 literals |
| Validator friction/materials checks | +80 | — (new gate; previously unchecked) |
| Physics kernel default removal | −10 | `UNTAGGED_*` constants; tests now state scenario values explicitly |

Review shrink applied on top: `LawFields` merged into `MatterLaw` (one type,
not two; −80), five tagging blocks collapsed into `Densities::tag` (−25),
unused `process_zone()` deleted. Remaining growth is the facade itself and the
data-carrying types every later wave row (W3-2 bonds, W3-4 tools) reads.

## Limits

- Atkins `r_*/tau_*` and Hankinson strengths are carried as data for the bond
  model (W3-2); `plan_cut` still spends the calibrated gross energies
  (`u_saw/u_bore`) and `f_c_perp`, whose ADR-0048 integrals are the validated
  path until the bond/contact model supersedes them.
- Rock moduli absent (above); loose ground has no law by design.
- Remaining code friction literals are inventoried in
  `docs/future-improvements.md` with their owning branches (legacy chop path,
  making's bind, character/avatar/ragdoll surfaces). The physics kernel carries
  no friction defaults (untagged bodies/worlds are frictionless zeros; every
  game body and world is tagged at build), and the predicted/bubble mirror
  worlds take their ground values from the same pack data as the server.
- Catalogue tool heads resolve friction as `steel_s235` (tools carry no head
  material in data; `Tool::to_item` assumes steel likewise) — W3-4's
  tools-as-items row removes the assumption.

## Addendum (2026-12-12): G3.2 S0 — species, materials and ores for metal

- **Status:** Accepted as data (branch `agent/g3-metal-data`, step S0 of
  `docs/research/g3-metal-casting.md` §4). No simulation code changed; no
  save/protocol change (new rocks append at the end of `rocks.ron` so
  existing terrain ids stand; new materials append by name).
- **Prior work:** the research document's §2 survey (Vintage Story/TFC chain
  shape taken, GUI/timers/nuggets rejected; Chvorinov, Flemings, Campbell,
  Gaskell, Levenspiel shrinking-core as already implemented) and §1's
  measured bands. User decisions of 2026-12-12 (`docs/milestones/g3-plan.md`)
  bind the later steps named below; they change no number here.
- **Decision:** add exactly the S0 rows, each citing its source in the data
  file and pinned by a named test (`the_g32_metal_rows`, `the_g32_species`,
  `the_g32_metal_fractions`, `the_g32_ore_rocks_carry_workable_grades`)
  written before the data:
  - *Species* (`data/chemistry/species.ron`, hand-added estimate tail):
    `Cu2CO3(OH)2(cr)` fitted to ΔHf° = −1186.6 kJ/mol, S° = 176 J/(mol·K),
    c_p(298) ≈ 198 J/(mol·K); `Fe2SiO4(cr)` fitted to ΔHf° = −1500 kJ/mol,
    S° = 142 J/(mol·K), c_p(298) ≈ 175 J/(mol·K); `Fe2SiO4(L)` joined at
    1478.15 K (fayalite's 1205 °C melting point) with ΔH_fus = 85 kJ/mol
    and c_p/R = 29. Simple-form NASA-9 polynomials (b1/b2 solved from the
    fitted targets); calcination ΔG > 0 at 298 K and < 0 at 1200 K, and
    fayalite formation from wüstite + quartz ΔG < 0 at 1473 K, are tested.
  - *Materials* (`data/materials/engineering.ron`): `tin_white` (7310 kg/m³,
    E 50 GPa, 15/30 MPa, 0.1 GPa, melts 231.93 °C — CRC pure tin, ASM-band
    strengths), `bronze_sn10_cast` (8750 kg/m³ by inverse mixing, E 110 GPa,
    140/300 MPa, 1.0 GPa, solidus 830 °C/liquidus 1000 °C/latent 170 kJ/kg —
    ASM C90700-class cast bands via research §1.3/§1.10), `iron_bloom`
    (7850 kg/m³, E 200 GPa, 210/310 MPa, 0.95 GPa — mid-band of the measured
    wrought-iron ranges, research §1.4.4; melting range an Fe–C estimate),
    `charcoal` (350 kg/m³ lump, 2 MPa tensile/5 MPa compressive, ignites
    ~350 °C — flagged class estimates; `agent/g3-heat` had no charcoal row
    at its tip when checked, so S0 owns it for now), `fired_clay` (1900 kg/m³,
    E 20 GPa, 10 MPa tensile/40 MPa compressive, softens ~1150 °C under flux
    attack — flagged earthenware bands), `slag_fayalite` (3600 kg/m³ solid
    slag band, melts 1150–1205 °C, latent 400 kJ/kg from the species row).
    Isotropic metal laws follow this file's convention (von Mises shear,
    u = 6·tau, ductile fracture energies flagged).
  - *Geology*: `cuprite` mineral (Cu₂O, 6100 kg/m³, 88.8 % Cu);
    `oxide copper ore` graded malachite/cuprite averaging 2.3 % Cu;
    `tin vein ore` graded cassiterite averaging 0.80 % Sn. Sulphide ores
    stay deferred (research §1.2.3); deposit placement is the lead's
    worldgen decision (future-improvements, Terrain).
  - *Friction*: self pairs for all eight new ids in `data/friction.ron`
    (band estimates, flagged); the validator's completeness check covers
    them like every other row.

### Measured and rejected

| What | Measured | Why not |
|---|---|---|
| Malachite ΔHf° = −1517 kJ/mol (quoted in research §3.1) | With NASA's CuO/CO₂/H₂O heats (products −946.6 kJ/mol) that gives a calcination enthalpy of 571 kJ/mol; at 600 K in flowing air (pCO₂·pH₂O ~ 10⁻⁵ bar) ΔG stays ≈ +300 kJ/mol for any physical S° — malachite could never decompose near its observed ~300 °C loss of CO₂/H₂O. The fitted −1186.6 kJ/mol (calcination 240 kJ/mol ≈ 1.1 kJ/g, TG-DSC order) puts the flowing-air crossover at ~600 K, as observed | Internally inconsistent with the observed decomposition; replaced by the fitted estimate above, flagged in the data |
| Temperature tables on the new metal rows | No band in research §1 gives yield-vs-T points for bronze/tin/bloom iron; inventing a curve shape would be a code constant in data's clothing | Room-temperature scalars (the `steel_hardened` precedent); hot-strength tables belong to the hot-working step and are recorded in future-improvements |
| Placer tin rock instead of vein rock | Research §3.3 allows either; a vein at 0.80 % Sn is workable by digging today, a placer at ~1 kg/m³ SnO₂ needs a panning/concentration step that does not exist yet | Vein now; placer variant deferred (future-improvements) |

### Validation

- Tests fail-first (commit 1), then per-row data commits. Focused suites:
  `creeer_materials` (incl. the generic Wiedemann–Franz and Poisson gates
  over every metal row) and the `creeer_sim` ore-grade test pass; the pack
  validator (`content_tests`, counts 1801 species / 22 materials) passes.
  `creeer_tools validate`: 0 errors, the 2 known NASA enthalpy-step warnings
  (SnS(cr), ALN(L)); counts 22 materials, 1801 species, 40 minerals, 29 rocks,
  61 friction pairs. `cargo xtask fast`: all steps passed on the final run
  (one earlier run flaked on the server profiler-span test under parallel
  load — passes alone and on rerun; no server code in this branch).

### Limits

- The three species are flagged ESTIMATE polynomials (simple form, fitted
  targets), not measured NASA/JANAF fits; a measured malachite/fayalite fit
  retires the flags (future-improvements, Chemistry).
- Charcoal and fired-clay strengths/thermal constants, and every fracture
  energy on the new rows, are class-band estimates flagged where they stand;
  the linear `u_saw = 6·tau` metal convention is nominal (no grain: the chip
  branch, not the saw branch, meets these laws — same note as `steel_s235`).
- Alloy synthesis (composition → law), hot-strength tables, the liquid pool
  and every furnace behaviour are later S-steps of the research plan; S0
  ships data and the reference bronze row they must reproduce, nothing else.
- `charcoal` is owned here only until the heat work states its own grade:
  `agent/g3-heat` carried no charcoal row at the checked tip (2026-12-12).

## Addendum (2026-12-12): G3.2 metal S1 — the liquid pool as a `Bulk`

- **Status:** Accepted as encoding + facade (branch `agent/g3-metal-pool`,
  step S1 of `docs/research/g3-metal-casting.md` §4). Save 27, protocol 52
  (next free on the g3 base at this branch's tip; the lead renumbers at
  merge). No hot site is wired: nothing melts or pours in play yet.
- **Prior work:** research §2/§3.1 (the enthalpy method already conserves
  energy through phase change; Vintage Story's temperature gating taken,
  its GUI/nugget/timer forms rejected) and §3.2 (element-mole pool over a
  solution model). User decisions: no prebuilt metal parts — a pool is
  ordinary matter recognised from what it is; real-time physics only.
- **Decision:** a pool is a `Bulk`, never a new item kind.
  - `Bulk.phase_fraction_solid: f64` (1 = all solid) trails the item codec
    at save 27 / protocol 52. Decoders of older saves (and the versioned
    `ITEM` reader) take 1.0: nothing before the pool was molten. The field
    is version-gated, not end-of-stream detected: a bulk nested inside a
    piece has no stream end of its own, so only the save version tells a
    reader whether the trailing eight bytes are there.
  - `Bulk::merge` mass-weights the phase like mass, species and heat;
    `Bulk::split` carries it unchanged (same matter, same share).
    `Bulk::of` (already present from the fire steps) now sets the phase
    from the material's own melting curve at the given temperature.
  - `LiquidPool` (`crates/creeer_sim/src/items/pool.rs`) is a facade over
    a bulk wherever the bulk already lives (a container piece's contents):
    element kilograms from the composition, and enthalpy ↔ temperature
    through an alloy `creeer_thermal::Enthalpy` built from the
    composition-weighted rows — specific heats mass-weighted over the union
    of breakpoints; solidus/liquidus mass-weighted over the rows that
    melt, latent mass-weighted over *all* rows (never renormalised: a
    never-melting fraction carries no latent share). One named material
    therefore carries exactly its row's
    interval (copper sharp over the thermal model's 1 K pure spread, the
    reference bronze wide over 830–1000 °C); a mixture of pure rows gets
    the weighted interval. `Enthalpy::fraction_solid(specific enthalpy)`
    is the readback: 1 below the interval, 0 above, linear in enthalpy
    through it (the latent heat is spread evenly, as `at` spreads it).
  - Pool merge is enthalpy-exact: elements and phase merge as bulks do,
    then the temperature lands on the merged alloy curve at the summed
    joules. A pool with an unresolvable constituent still merges
    (heat-capacity weighted, the ordinary bulk rule) and reports no curve.
- **Measured and rejected**

| What | Measured | Why not |
|---|---|---|
| A new `Item` variant / `MechKind` for the pool; a container reference type | Research S1 struck both: LAWS 1 — a pool *is* a bulk, and its host is wherever the bulk already lives | A second representation of the same matter |
| End-of-stream detection of the trailing field (`remaining() == 0`) | Bulks nest inside pieces inside stores; the next bytes after a bulk are the next item's tag, indistinguishable from a phase float | Version-gated trailing field, the codec's existing mechanism |
| Weighted solidus/liquidus as *the* alloy interval for mixed pure rows (e.g. 90 % copper row + 10 % tin row → a sharp melt near 999 °C, where real bronze freezes 830–1000 °C) | The weighted interval loses the mushy range entirely; it is booked as the v1 simplification it is | Kept only as the mixed-rows fallback; a bronze pool starts from the bronze row, and composition→interval curves are S6 data. The wide-range physics S6 needs is not claimed here |
| Cu–Zn as the made-up alloy | Zinc exists as species (`Zn(cr)`/`Zn(L)`, melting 692.73 K) but has no engineering row: no specific-heat curve or `Melting` in the materials table to weight | Made-up alloy tested as 90/10 copper-row/tin-row (no shipped row is that mixture); an invented-material pool tested on the law-2 pack's `invented_stone` row (melting 1250–1300 °C). A zinc row is a data addition for whoever wants brass |

- **Validation:** pool merge conserves elements and enthalpy (residuals
  printed in `AGENT_REPORT.md`); a pure copper pool cooled by enthalpy
  through its 1 K spread reads fraction-solid monotonically 0→1, half
  solid at the melting point, and reheated by the same joules returns to
  its temperature within 1e-3 K (the curve solver's own tolerance is far
  tighter; the test states the looser bound); codec: phase < 1 round-trips
  exactly bare and nested in a piece, pre-27 bytes read 1.0 and are refused
  at version 27. `cargo xtask fast` result in `AGENT_REPORT.md`.
- **What S2/S3/S6 inherit:** S2 hot sites read/write this bulk state
  (temperature, phase, composition) and nothing else — a site is derived,
  never saved. S3 reduction products accumulate as element-mass pools
  (`from_element_masses`, names being material rows; mapping reaction
  species to those names is S3's, with its data). S6 refines
  `fraction_solid`'s linear shape and the mixed-rows interval with alloy
  curve data, and turns a fully solid pool into a born solid; the
  slag-retention rule, solution thermodynamics and zonal composition stay
  deferred as the research records. Pool operations are O(#constituents);
  this slice adds no tick-path work.

### Fix round 1 (2026-12-13, review blockers)

Review FIX FIRST (gate PASS, semantics wrong). Each item below was written
as a test first and confirmed red on the S1 tip before its fix, except
item 1 (see its note):

1. **Literal version gate.** The codec gated the trailing phase on
   `r.version() >= crate::save::VERSION`: at a future VERSION = 28, v27
   saves would skip 8 bytes per bulk and desync. Now the literal `>= 27`
   (the `spec_codec >= 26` precedent). *Honesty note:* at VERSION = 27 the
   const equals the literal, so no red state was observable for this
   item — the new test pins explicit reader versions 27 (field kept) and
   26 (field unread, phase 1.0) independent of the const; the pin bites at
   the next bump.
2. **Merge merges before giving up.** `LiquidPool::merge` early-returned
   `None` on an unbuildable curve *before* `bulk.merge`, contradicting its
   own doc. Red measured: merging a pool with a species-named constituent
   (`Cu2O(cr)`, no row) left mass at 1.0 kg. Now both enthalpies are
   captured as an Option pair, the bulks always merge, and `None` is
   returned after merging when either curve is unbuildable (cp-weighted
   landing, the ordinary bulk rule). Resolvable merges keep the
   element/enthalpy conservation below.
3. **Latent heat does not renormalise.** The alloy latent heat was divided
   by the melting rows' share: red measured 205,000 J/kg for a 50 % copper
   + 50 % never-melting alloy (exactly 2× the true 102,500 — invented
   fusion energy, LAWS 3). Now latent mass-weights over *all* rows
   (never-melting contributes 0); solidus/liquidus temperatures keep
   renormalising over melting rows only. Pure-copper pool unchanged at
   205 kJ/kg (tested).
4. **`Bulk.specific_heat` is sensible-only, everywhere.** `set_on` stored
   `alloy.capacity(T)` (sensible + latent slope): red measured 205,460
   J/(kg·K) on mushy copper where `Bulk::of` stores 460 — ordinary
   `Bulk::merge` heat-weighting then pinned merged temperatures to the
   mushy pool's T. Added `Enthalpy::sensible_specific_heat(T)` (the
   private sensible-cp search, exposed next to `capacity`); `set_on`
   stores it, so the field has the one meaning `Bulk::of` gives it. A
   mushy pool merged with an equal-mass sensible bulk now lands on the
   sensible-capacity-weighted temperature (tested).
5. **Bronze Sn% curve: deferral to S6 accepted by the lead.** No curve
   implemented this round. The sharp share-weighted mixed-row melt
   (1272 K test, assertions unchanged) is annotated in `pool.rs`, its
   test and here as a deliberate S6 inheritance, with a
   future-improvements row.
6. **Corrupt-input edges.** An out-of-range phase fraction (< 0 or > 1)
   is now a decode *error* (`r.error`), not the previous silent clamp;
   `from_element_masses` rejects any negative (or non-finite) constituent
   kg with `None` even at positive total. Both red-first.
7. **Measured residuals (actuals, from the test runs).** Pool merge
   (Cu 1 kg @1500 K + Sn 0.5 kg @600 K): enthalpy relative residual
   2.9e-16, elements exact to the same order. Freeze/thaw (pure Cu,
   40 enthalpy steps 1500→1200 K and back): ΔT achieved 8.0e-10 K. These
   replace the earlier bounds-only wording; the tests still assert the
   looser 1e-9 / 1e-3 K bounds so a platform's rounding drift fails
   visibly rather than silently.
8. **future-improvements:** rows added for the mixed-row alloy interval /
   bronze Sn% curve (S6), `Enthalpy::temperature`'s Newton overshoot
   across the melting interval (pool-side bisection workaround), and the
   species→row mapping for unresolvable constituents.

Save-fixture shape is unchanged (v27 phase bytes identical; only the
reader's gate literal moved), so no fixture renewed this round.


## Addendum (2026-12-13): G3.2 metal S5 — mould cavities and the lumped drain

- **Status:** Accepted as sim-level machinery (branch
  `agent/g3-metal-moulds`, step S5 of `docs/research/g3-metal-casting.md`
  §4). No save change (save 27 and protocol 52 stand), no new entity,
  item kind or `MechKind`, and nothing pours in play yet: tests drive
  the whole pot→mould path. Solidification to a born casting is S6 and
  hot-site tick wiring is S2; neither is touched here.
- **Prior work:** research §1.7 (mould families — the piece/clay mould
  is pattern subtraction, the Boolean the engine already makes),
  §1.8 (pouring: Torricelli exit velocity with `C_d` ≈ 0.6–0.9 by lip
  shape, mass flow `ṁ = ρ·v·A_lip`, the stream itself not simulated),
  §2 (lumped mass/enthalpy transfer in place of a free-surface stream;
  Vintage Story's GUI/nugget/timer forms rejected as before), §3.4
  (generality checklist: no branch on a material id; the invented
  alloy pours and fills with zero code change) and §4 S5 verbatim.
  The equal-area polygon convention is this engine's own
  (`solid/shapes.rs` `cell_frustum`, H8).
- **Decision:**
  - **Prism pattern geometry is a builder, not a persisted variant.**
    `shapes::cell_prism(center, radius, length, sides, surface)` builds a
    regular n-gon prism along local Z on `cell_frustum`'s equal-area
    scale (circumradius scaled so the polygon area is exactly
    `π·radius²`): the cell volume is `π·radius²·length` at every side
    count (measured relative error ≤ 4e-16 at n = 6, 36, 3). A solid
    born from it (`SolidBody::from_cells`) persists as tagged cells in
    the existing spec codec (SOLI current shapes since save v18; the
    round-trip is tested), and cavity subtraction reads cells whatever
    their origin — so no `SolidBase::Prism` recipe tag, no save 28 and
    no fixture renewal are spent. If a later step needs a *born*
    disc/rod recipe identity (a pattern recognised untouched), that is
    the moment to add the variant (save 28, literal-gated decode).
  - **Cavity operation.** `SolidBody::subtract_cells(pattern_cells,
    cut_surface) -> (host, removed_mass_kg)`: each pattern cell is the
    intersection of its face half-spaces, subtracted from every host
    cell by the existing `subtract_k` (dust-culled pieces booked as
    removed, slivers settled into the same volume delta — the one
    accounting `apply` uses). Removed mass is the host density ×
    `(volume_before − volume_after)`, so `host_before == host_after +
    removed` closes to rounding (asserted < 1e-12 relative) and the
    caller books the removed clay as loose bulk of that mass. Measured
    against the pattern volumes: an enclosed hex prism's removed volume
    matches the prism volume to 5.8e-15 relative; a prism centred on
    the host face removes half its volume to 1.7e-14. A pattern missing
    the host returns the host bit-identical at zero removed. Cost is
    O(host × pattern cells) once per cavity, never per tick.
    `cavity_is_open(host, pattern)` states the vented geometry: any
    pattern vertex not strictly inside the host solid (outside every
    host cell, or on a cell face within 1e-9 m of its plane,
    pre-subtraction) means the cavity reaches the surface
    (sprue/vent hole cut by hand, flush caps included — fix round 1);
    wholly inside is sealed. Vertex-based proxy, limits below.
  - **Lumped drain.** `items::pour::drain(source, receptacle, table,
    params) -> kg moved` (`items/pour.rs`): per step
    `ṁ = ρ·C_d·A_lip·√(2·g·h)` with `ρ` the source pool's bulk density
    (a one-material pool's row density), capped by source mass and by
    the receptacle's free capacity (cavity volume at the source
    density). `C_d`, `A_lip`, `g`, `h`, `dt`, capacity and both v1 rule
    parameters are caller data (LAWS 2; S2/S3 read them from container
    and site geometry). Zero head/tilt and any invalid parameter move
    nothing, pools bit-unchanged. Measured: a fixed-head step equals
    the Torricelli value at ρ = 8750 kg/m³ (bronze row) to 0 relative
    error; 0.5 kg of bronze standing 0.3 m over an 8 mm lip
    (`C_d` 0.8, constant-section pot) empties in 1.164 s measured
    against 1.172 s from integrating the shrinking head
    (`t = 2√h₀ / ((C_d·A_lip/A_pot)·√(2g))`), 0.65 % apart — the
    derived band, not a fitted number (see Measured and rejected).
    Enthalpy travels with mass by skewed `Bulk` split +
    `LiquidPool::merge`: partial-drain mass and enthalpy residuals
    measured 0 relative; full retained-tail drain 3.0e-15; asserted
    bounds stay 1e-9.
  - **Retained tail (slag, v1 accepted).** Constituents whose row has
    no `Melting` entry transfer only once the source pool's *melting
    content* is at or below the retained fraction (caller parameter;
    tests 0.10) of the pool mass: above the tail the step draws
    pro-rata from melting constituents alone, at/below it the whole
    pool drains pro-rata, slag last as dregs (a pool with no melting
    constituent is always at its tail). Tested on a 50/50
    melting/never-melting pool: the never-melting half is bit-held
    while the metal is above a tenth of the pool, first moves in the
    step whose pre-step melting content is at the tail, and mass +
    enthalpy close over the full drain (above). **Resolved by the
    track lead (fix round 1, 2026-12-13):** this stateless reading is
    accepted as implemented — the open question raised in the S5
    report is closed with no behaviour change, the initial-mass
    reading deadlocking and needing the stored bookkeeping the brief
    forbade.
  - **Gas lock (v1).** Vented-ness is the caller's geometry
    (`cavity_is_open`), not a saved flag: a vented cavity fills to its
    full volume; a sealed one fills only to `sealed_fill_fraction` of
    it (caller parameter, tests 0.9 → 0.7875 kg into a 100 cm³ bronze
    cavity, rel. residual 4.2e-16), then refuses with zero transfer.
    No gas-pressure simulation exists yet; the fraction is a parameter
    until one does (Limits).

### Measured and rejected

| What | Measured | Why not |
|---|---|---|
| Persisted `SolidBase::Prism` (recipe tag 3, save 28, literal-gated decode, fixture renewal) | A builder-born prism solid already persists exactly as cells (round-trip tested) and subtraction reads cells regardless of origin; the variant would buy bytes and a recipe identity nothing consumes yet, at a save-number collision risk with parallel branches | Builder-only (`cell_prism`); revisit only if a born-pattern recipe identity is actually needed |
| Research §1.8's "~2–5 s" fill band read as the Torricelli prediction for the brief's numbers (0.5 kg, 0.3 m head, 8 mm lip, `C_d` 0.8) | Integrating the shrinking head at those numbers gives 1.17 s (measured 1.164 s); even at a constant 0.5 m head Torricelli gives ≈0.45 s/kg-half. The 2–5 s practice figure is a hand-held, intermittently-tipped pour | Test asserts the integrated 1.17 s (±3 %); the practice band is recorded as pour-handling, not exit physics |
| Slag tail measured on the pot's initial mass ("last 10 %") | Stateless steps cannot know the pour's starting mass, and the reading deadlocks its own brief test: a 50/50 pool's metal drains to 0.5 kg of pure retained matter at 50 % of the start mass, which could then never move | Tail measured on the pool's melting content (the stateless reading); slag pours with the dregs once the metal is into its last tenth — stated plainly here and in `pour.rs`; **accepted as implemented by the track lead, fix round 1 (2026-12-13)** |
| A new mould-pool entity/item kind, or slag/gas state on the cavity solid | The mould pool is a `LiquidPool` value the caller holds (S6's home, S2's wiring); vented-ness derives from cells | One representation per kind of matter (LAWS 1); no new persisted state |

### Validation

- New suites `solid/cavity_tests.rs` and `items/pour_tests.rs` (prism
  volumes, enclosed/surface/missing subtraction with mass closure,
  vented geometry, below-spill bit-for-bit, fixed-head Torricelli,
  integrated shrinking-head drain, mass/enthalpy closure, retained
  tail, sealed/vented gas lock, and the invented law-2 stone filling a
  subtracted cavity at its row density to 9.4e-16 relative — zero code
  change, no constituent named in `pour.rs`).
- Measured residuals worth keeping: prism ≤ 4e-16 rel.; cavity volumes
  5.8e-15 / 1.7e-14 rel.; drain mass/enthalpy 0 (partial) and 3.0e-15
  (skewed full drain); shrinking-head time 0.65 % off the integral.
- `cargo xtask fast` result in `AGENT_REPORT.md`.

### Limits

- **Pattern placement, not hand-pressing (v1):** the pattern solid is
  placed intersecting the clay host and its cells subtracted; pressing
  wet clay around a pattern by carry contacts — and withdrawing the
  pattern, sprue/vent cutting by hand — is S2's wiring over this same
  subtraction (future-improvements, Heat).
- **Mould-pool home and tick wiring deferred:** the mould pool is a
  caller-held `LiquidPool`; no hot site calls `drain` in play (S2),
  and freezing it into a born casting is S6. The pour step is
  O(#constituents) and subtraction one-off, so the 5 ms worst-tick
  budget is untouched (no tick work in this slice).
- **Sealed-fill fraction is a parameter until a gas law exists:** no
  gas pressure/compression is simulated; `cavity_is_open` is a
  vertex-containment proxy (an edge exiting and re-entering between
  vertices is unseen; a vertex on an internal shared face reads open —
  the false-open errs vented; on-surface vertices count open since fix
  round 1, flush caps included), and `cell_prism`'s axis is local Z —
  arbitrary pattern poses arrive with S2's placement.
- **Fix round 1 (2026-12-13, REVIEW.md):** a source that is not partly
  molten (stored phase 1) refuses to drain, and the skewed-split
  remainder re-reads its sensible heat/phase from its new alloy curve
  like the moved part (red-measured staleness before the fix: cp 1030
  vs curve 1600 J/(kg·K), phase 0 vs 1, on a pure-spruce remainder);
  an end-to-end geometry→gas-lock test (enclosed pattern stops at the
  sealed fraction, flush pattern fills full, invented stone) joins the
  suite. No behaviour change to the retained tail (above).
- **Enthalpy inside a melting interval:** the skewed split conserves
  enthalpy exactly above every constituent's liquidus (the tested
  regime — you pour liquid); inside the weighted interval the alloy
  interval itself moves with composition, which is the S1 v1
  simplification inherited, not new bookkeeping.
- **Density for capacity/Torricelli** is the source pool's bulk
  density; a skewed tail changes the transferred density (recomputed
  per part for the pools' own books), but the capacity cap converts
  volume at the source density — centimetre-scale moulds will not
  notice; a stratified pool model would.

## Addendum (2026-12-13): G3.2 metal S2 — hot sites in the player loop

- **Status:** Accepted as built (branch `agent/g3-metal-sites`, step S2 of
  `docs/research/g3-metal-casting.md` §4, adapted per the binding brief).
  Save 27 / protocol 52 unchanged: a site is derived (like bonds) — saves
  hold the pieces, bulks and solids with their temperatures, and sites
  rebuild on load. No new save section, no protocol change.
- **Parcel adaptation (binding):** research S2 specified a
  `creeer_chem::Reactor` island. The fire step-3 spike (ADR-0065) measured
  parcel equilibrium against Reactor on the identical rig: curves within
  15 K at every flow, parcel ~15 vs ~25 µs/step — parcel shipped, Reactor
  deleted. S2 therefore builds on the sim `Hearth` parcel API
  (`Hearth`/`HearthConfig`/`HearthOutput` consumed, not forked); wherever
  S2 said "Reactor", read "sim hearth step". The `airflow_m3_s` interface
  stands as the one field a future air mover will drive.
- **Prior work:** research §4/S2 + §4 perf budget (10 Hz islands,
  ≤0.3 ms/site, ≤1.2 ms for four, sleep below 200 °C); ADR-0016 multi-rate
  schedule (slow domain steps beside the tick, fixed ticks, deterministic);
  ADR-0065 step-3 rig and ledgers; S1's pool facade. Radiation exchange
  uses Incropera's small-object-in-a-large-enclosure rule
  (q = εσA(T_sur⁴ − T_obj⁴)) — the textbook form, no fitted view factor.
- **Decision:**
  - **Site composition** (`world/hot_site.rs`): one `Hearth` parcel (bed
    lumps + gas) heating one charge `LiquidPool` through a stated exchange
    area (crucible outer surface from the piece geometry: all but one
    horizontal face) at the crucible material row's emissivity. Airflow is
    one stated `f64` per site (rig-stated in tests; discovered sites start
    at 0 — no air mover is discovered in v1, and no bellows-shaped hole
    exists beyond the field).
  - **Discovery rule** (`hot_site_discover.rs` + `hot_site_seat.rs`,
    precise form in their module docs): containment (a hollow piece —
    `Piece::inside`, a geometric property — holding a positive-mass bulk),
    support (body centre over the solid's tangent-frame footprint, bottom
    within a stated 0.03 m resting-contact band of its top; shapes are
    v1 AABBs — the piece's box, the heap's repose cone), and bed (a seated
    bulk whose dominant constituent names a row with reaction data). One
    crucible and one bed per solid (first in entity order). No kind flag
    is read anywhere (LAWS 7).
  - **Hearth config from geometry** (`hot_site_build.rs`): gas volume =
    the solid's projected bounding volume; bed cross-section and exposed
    radiation = its tangent-plane top area (exposed less the crucible
    footprint); wall conductance k·A/L with the solid row's conductivity
    at the bed temperature over its measured surface and smallest
    thickness; bed lumps = equal masses from the bulk at its grain sphere
    mass (512-lump modelling cap; 50 g step-3 discretisation when the
    bulk carries no grain). Universal air (293.15 K, 101325 Pa, 0.21 O₂)
    is the step-3 rig's stated constants.
  - **Charge↔bed book:** per 0.1 s step and operator-split (hearth first,
    exchange at post-step bed / step-start charge), net radiation over the
    exchange area. Positive exchange is intercepted booked radiation —
    that share of `HearthOutput.radiation_j` heats the charge instead of
    escaping, capped at the booked joules, bed lumps not charged twice.
    Negative exchange (hot charge into a cooler bed) is refunded into the
    lumps' sensible enthalpy (`FuelLump::add_sensible_j`, the one new sim
    accessor; `Densities::materials()` is the other, for pool curves).
    Ledger identity (tested to 1e-6; measured rel. residual 1.2e-11 over
    10 min): ΔH_solid + ΔH_gas + ΔH_charge = air − exhaust − radiation −
    wall + correction + Σexchange⁺, all HearthOutput terms summed.
  - **Sleep:** both bed mean and charge below 200 °C (473.15 K) — the site
    steps nothing, state bit-identical (tested over 100 steps).
  - **Tick hook:** one call in `ServerWorld::step` — every sixth 60 Hz
    tick, `hot_sites_step(0.1)` under its own profile scope (ADR-0016's
    schedule pattern; the tick is otherwise untouched). Write-back per
    awake step: charge temperature/phase/sensible cp into its bulk, bed
    mass/temperature into its bulk — so saves hold heated matter and a
    reload rebuilds hot. Matter moving under a cached site (a pour, a
    feeding: mass/temperature exact-compare) rebuilds it; the parcel
    history reset on rebuild is the stated v1 loss.
  - **Laying:** hot-site member bodies are excepted from `lay_resting`
    (the held/aimed precedent): a laid crucible would leave the bodies
    the site steps, and laying clamps to the terrain in any case.
- **Measured** (release, this branch; rig = step-3 bed + stated 6 cm
  fired-clay cube crucible, ε = 0.9 row, A = 0.018 m², 0.3 kg bronze):

  | Arm | Peak bed | Final charge | Note |
  |---|---|---|---|
  | 300 L/min blown | 1135 °C (band 1050–1350) | 1005 °C | 1000 K crossing lag 54 s (τ ≈ 18 s analytic at 1200 K); max charge-over-bed excess 5.4 K on the cooling limb |
  | 0 / 10 L/min char | 677 / 691 °C (< 700) | — | smoulder band |
  | Virgin wood 10 vs 300 L/min | — | exhaust CO frac 0.145 vs 0.042; gas CO 0.126 vs ~0 | CO clause below |
  | Ledger 10 min | rel. residual 1.2e-11 (bound 1e-6) | ΔH_charge +164.8 kJ | |
  | 4 sites × 0.1 s step | 0.080 ms total (budget 1.2 ms) | | parcel ~15 µs/site as ADR-0065 |
  | World integration | charge 323 K → 390 K in 6 s from a 950 K bed at zero discovered airflow | | seated-by-dropping matter |

- **Measured and rejected**

  | What | Measured | Why not |
  |---|---|---|
  | Deducting the full radiation exchange from bed lumps on top of the hearth's radiation book | At a 0.018 m² exchange area the cold-charge sink is ~3.6 kW against ~8.8 kW chemical at 300 L/min; the bed peak sags ~100 K+ and the step-3 band is missed early in the climb | The intercepted-radiation book (shipped): the crucible intercepts a share of radiation the bed already booked leaving — same first law, no double count, bed path identical to the measured rig. The immersed-contact channel beyond the booked top radiation is deferred (future-improvements), not capped away silently: the cap is stated in code and here |
  | Asserting "starved ⇒ CO rises" on the born-char bed (the brief's literal single-arm test) | Exhaust CO fraction ~1e-16 at 10 L/min rising to ~5e-10 at 300 L/min — CO rises with temperature (Boudouard), not starvation; at smoulder the parcel is cold, at blast it is oxidising. A well-mixed parcel cannot be hot and reducing at once when oxidation is its only heat source (ADR-0065's one-parcel limit) | Physically false in this model at this scale. Shipped split (both asserted): char bed carries the <700 °C smoulder bound; virgin wood — whose pyrolysis volatiles are the real smoulder CO source — carries the CO clause (0.145 vs 0.042, gas CO 0.126 vs ~0). A stratified parcel/Boudouard kinetics for char-bed CO is future work, recorded below |
  | Exactly-zero-flow exhaust CO fraction | Exhaust parcel is identically zero at zero inflow (open-volume displacement, ADR-0065) — the fraction is 0/0 | CO comparisons run at 10 L/min vs 300; zero flow asserts the bed bound only. Stated in the test |
  | Discovering laid items as site matter | Small resting bodies are laid out of `bodies` (and bulk bodies never lay — `extents` is None), and `lay()` clamps the centre to the terrain surface, so a crucible laid on a 0.1 m slab would sit 0.1 m into it — outside any honest contact band | v1 keeps hot matter a body while its site lives (held/aimed precedent in `lay_resting`); laid-matter discovery waits for laying to respect support solids (future-improvements) |

- **Validation:** 8 new tests (`hot_site_tests.rs`,
  `hot_site_discover_tests.rs`), fail-first discipline per repo rules
  (bands pinned from the analytic estimates in the test header, then
  measured: peak bed 1135 °C in band, lag 54 s, ledger 1.2e-11, sleep
  bit-identical over 100 steps, 4-site step 0.080 ms). `cargo xtask fast`
  result and any base-commit failures are in `AGENT_REPORT.md` (not
  committed). Two sim accessors added, smallest possible:
  `FuelLump::add_sensible_j` (fuel/step.rs) and `Densities::materials()`
  (kit_law.rs). Sim hearth/fuel internals otherwise untouched; no
  `creeer_chem` Reactor code.
- **What S3 inherits / needs:** the site steps charge pools through
  enthalpy only — S3's reduction needs (a) species-named charge bulks
  (ore) to form/heat as sites: today discovery requires a buildable pool
  curve (material-row constituents), so ore charges form no site until
  S3 maps reaction species to rows or extends the curve (S1's deferred
  species→row mapping); (b) a charge-side reaction heat/element book
  beside `SiteOutput.exchange_j` (the ledger identity gains S3's terms
  the same way); (c) bed feed during a burn (mass changes rebuild the
  site and reset the parcel — acceptable for S3's batch crucible, named
  here so S4's continuous feed designs against it); (d) the canonical
  charcoal grade: only `charcoal_wood` carries a reaction row today, so
  plain `charcoal`-row bulks form no bed (lead's grade call, ADR-0065).
- **Limits (also in docs/future-improvements.md, Heat):** radiation-only
  exchange (gas convection to the crucible and contact conduction through
  the bed deferred; the positive cap at booked top radiation is the
  lump model's budget, stated above); one crucible + one bed per solid;
  bodies only (laid matter not discovered); hearth solid's own heat state
  untouched (wall nodes are fire step 7); discovered airflow 0 until the
  bellows branch; exchange area excludes immersion depth (all-but-one-face
  rule); bed write-back carries mass/temperature only — moisture/char
  fractions rebuild born from the row.

### Fix round 1 (2026-12-13, REVIEW items 1-3; item 4 lead decision, no code)

Review verdict FIX FIRST (gate PASS, semantics wrong on three items).
Each item was written as a test first and confirmed red on `7282a809`
before its fix; the S2 numbers above are unchanged by this round.

1. **Membership is cache-only.** `hot_site_member` re-ran full discovery
   per resting candidate per tick (60×/s for an unbuildable site — e.g. a
   species-named ore charge with no alloy curve never enters `entries`).
   Now `HotSites.members` (crucible/bed ids of the last 10 Hz discovery
   pass, buildable and unbuildable alike) is the only membership source;
   the exemption begins at the first pass after seating (≤0.1 s — a
   stated bound; no body sleeps that fast in practice). Measured with a
   test-only discovery counter (`#[cfg(test)]` Cell in `HotSites`, no
   production reader): in 12 ticks over a resting unbuildable crucible,
   discoveries fell from 6 (2 passes + 4 per-tick rescans) to exactly 2
   (the 10 Hz passes alone) — zero outside the pass. Live-site exemption
   identical (integration test unchanged).
2. **One charge pick.** Discovery took the first positive-mass bulk;
   write-back took the first bulk of any mass — a zero-mass bulk ahead
   of the charge stole the heat and `stale()` rebuilt the site every
   step (red measured: charge stuck at 293.1 K, zero bulk at 293.7 K).
   Both sides now use `charge_bulk`/`charge_bulk_mut` — the same
   positive-mass predicate in one place. Post-fix: charge 389.5 K
   (identical to the no-zero-bulk integration path), zero bulk untouched
   at 293.15 K, no rebuild loop.
3. **Bed solver mass follows the burn.** Bed write-back set the bulk
   mass only; the physics body kept colliding at its unburnt mass.
   Write-back now applies the `change_container` invariant's own lines
   (`body.solver.set_mass` with the item's mass — the bulk-body instance
   of that one path, no second mechanism). Measured over a 600 s
   rig-scale burn through the production build path: bulk 1.0000 →
   0.7428 kg (25.7% burnt), solver mass 0.7428 kg (rel. diff 0, bound
   1e-9), asserted immediately after write-back.

Item 4 (charcoal-rig CO) is untouched this round by lead decision: the
split test and measured numbers above stand; accept-the-split vs
stratified-parcel is escalated, not decided here. Perf re-run after the
fixes: 4-site 0.1 s step 0.054 ms (budget 1.2 ms; pre-fix run 0.072–
0.080 ms — same order, machine load). No save/protocol change.

## Addendum (2026-12-15): G3.2 metal S3 — crucible reduction

- **Status:** Accepted as built (branch `agent/g3-metal-crucible`, step
  S3 of `docs/research/g3-metal-casting.md` §4, on a base containing
  the S2 merge `e4deb3f0` and the strata merge `af6fb7e0`, both
  verified in `git log`). Save 31 / protocol 54 unchanged (no new
  persisted field: the charge composition, grain and phase are
  already-persisted `Bulk` state, the site is derived, and the
  cumulative conversion books are runtime state like the parcel
  history — a rebuild re-derives conversion from the composition).
  No sim change at all: the reducing layer's gas is reachable through
  the shipped public `Hearth` API (`gas_at`, pub `layers`/`sys`), so
  the brief's additive-getter allowance was not needed. The server
  crate gains direct `creeer_chem` (the shrinking core) and `serde`
  (the pack-table parser) dependencies.
- **Prior work:** Levenspiel's shrinking-core series as already
  shipped in `creeer_chem::shrinking` and spent by char oxidation
  (`fuel::oxidation_particle`'s Arrhenius-surface adapter form taken);
  the reversible driving concentration documented there
  (`C_A - C_A,eq`); species Gibbs/enthalpy polynomials (S0 rows,
  equilibrium from `Species::g/h`, never a fitted curve); the
  stratified parcel's top-cell CO (ADR-0065 step 3b — reduction
  consumes that layer, the binding strata requirement); S1's element
  pool (`LiquidPool`, metal products name material rows); S2's
  intercepted-radiation exchange book and discovery/write-back path.
  Literature bands for the row constants are stated in `data/hearth.ron`
  (film: stagnant-sphere limit at charge conditions; product-layer
  diffusivity: molecular diffusivity x porosity/tortuosity; surface:
  apparent-activation bands for CuO-CO and SnO2-CO reduction). All
  three are flagged estimates there.
- **Decision:**
  - **Reactions are pack data** (`data/hearth.ron`, table `hearth`,
    parsed/validated by `hot_site_data::ReductionTable` like the
    friction table): one row per charge species keyed by its name in
    the charge composition — malachite calcination
    (`Cu2CO3(OH)2(cr) -> 2 CuO(cr) + CO2 + H2O`), CuO reduction to the
    `copper_c11000` pool, SnO2 reduction to the `tin_white` pool. A
    row carries particle density (restating the mineral row where one
    exists — pinned equal by test), film, diffusivity, Arrhenius
    surface term and the stoichiometry the step books by; validation
    refuses unknown species, a missing metal row, metal atoms that
    disagree with the reactant formula, or calcination products that
    do not balance atoms. No ore is named in code (LAWS 7): the step
    loops rows against composition entries. A made-up table test
    (diffusivity /100) converts strictly less with zero code change.
  - **Kinetics:** one `Particle::convert` per distinct (species,
    grain-class) per site-step (the bulk's one grain class; measured
    counter ≤ 2 on the two-species rig). Radius from `Bulk.grain`,
    molar density from the row density. Driving concentrations at the
    charge temperature: reduction `C_CO - C_CO2/K^(1/co)` with
    `K = exp(-dG/RT)` from species Gibbs energies (metal species
    selected by phase at temperature — the liquid variant above
    melting, never the solid polynomial extrapolated); calcination
    `sqrt(Kp)*p_deg - (C_CO2+C_H2O)/2` the same way. Conversion `x`
    is derived from the composition each step (metal made over metal
    + oxide left; malachite left over malachite-equivalents), so caps
    and site rebuilds re-derive identical state from persisted bulk —
    no stored conversion state to save or desync.
  - **Gas/carbon book (the crucible cycle, stated):** CO is consumed
    at the particle from the top layer's gas; the charge's own carbon
    (`C(gr)` constituent) regenerates it by the Boudouard change the
    bed layers already book. Net external flux per mole of oxide is
    charge carbon `-carbon_per_mol` and top-layer CO2
    `+carbon_per_mol`; gross CO use caps the step at the top layer's
    CO inventory (mouth-exchange budget). No second direct-carbon
    path was invented (brief). No charge carbon, no reduction (the
    degenerate arm pins exactly zero). Calcination CO2/H2O book
    mole-for-mole into the top layer. Reaction heat is the species
    enthalpy change at the charge temperature into the charge
    sensible enthalpy.
  - **Products:** reduced metal accumulates in the same bulk under
    its material-row name (the S1 pool constituent); unreduced oxide
    and gangue/flux stay as species constituents in the charge bulk.
    The Cu ledger is `Cu in = Cu pool + Cu in charge species + skull`
    with the skull defined operationally as the residual term (no
    fitted sink): measured worst residual 1.65e-14 kg over the hour.
    Bronze is pool mixing only (elements conserved to 1e-9 through
    the S1 facade); alloy curves stay S6.
  - **Build/write-back:** species-named charges carrying a row now
    form sites where S2 refused them (no alloy curve exists for
    species constituents): stratified 4-layer hearth (the evidenced
    working point, ADR-0065 step 3b), sensible-enthalpy exchange on
    the bulk's re-priced specific heat under the same S2 radiation
    cap/refund book. Metal-row charges keep the exact S2 1-layer
    path and numbers. Write-back copies the whole charge bulk (mass
    and composition now move) and the crucible body's solver mass
    follows its item mass (the bed invariant's other instance).
- **Measured** (release rig: S2 bed geometry, 50 g born-char
  lumps lit at 950 K, wall 1.0 W/K, gas 0.02 m3; 12 cm cube crucible
  exchange 0.072 m2 at the fired-clay row emissivity; charge
  2 kg malachite + 0.44 kg C + 0.1 kg quartz flux):

  | Arm | Result |
  |---|---|
  | Yield, 200 L/min, 80 lumps, 10 mm grain, 1 h | Pool 0.7860 kg of 1.1496 kg Cu in = **68.4 %**; peak bed 1085 °C |
  | Same at 5 mm grain | ~100 % reduced in the hour (fine powder completes; the plan band's losses are slag/skull, not modelled here) |
  | Knee, 60 -> 120 L/min (doubling, 1 h each) | Pool 0.1813 -> 0.6707 kg; peak bed 825 -> 982 °C (monotonic past the knee) |
  | Cu ledger, sampled hourly | worst residual 1.65e-14 kg (bound 1e-9), skull residual by construction |
  | Calcination (300 L/min, 900 s) | Malachite gone at 595 °C (10 mm; 528 °C at 5 mm — bed-gas CO2/H2O pressures + egress lag, vs ~300-400 °C TG in swept air); CO2/H2O books mole-exact vs consumed (9.0451 mol); Cu under 450 °C ≤ 0.5 % of Cu in (first trace 393 °C) |
  | Tin, 1 kg SnO2 + C, 200 L/min, 80 lumps, 30 min | Sn pool 0.3314 kg (42.1 %); Sn residual 6.0e-15 kg |
  | Perf | 4 ore sites clean-window max 0.50 ms per 0.1 s step (budget 1.2 ms, mean 0.34 ms; converts/step ≤ 2) |

- **Measured and rejected**

  | What | Measured | Why not |
  |---|---|---|
  | The S3 plan band 55–65 % in 1 h as the shipped assertion | Honest mid-band physics (10 mm grain, 200 L/min) measures 68.4 %; 5 mm measures ~100 %. No pack constant was adjusted to move the number | **Escalated, not tuned** (brief instruction): the band assumed slag/skull losses this slice deliberately does not model (replica recovery 75–92 % in research §1.2.2 includes them). The test asserts the measured reduction-limited band (60–75 %) with this table as its reason; the lead owns the band decision |
  | 300 L/min hour-long rig arms | The pure stratified hearth (no site, no conversion) diverges non-finite at 2381 s on 80 lumps (peak readings to 3594 °C first) and at ~1158 s on 40 lumps; 20 lumps at 642 s. ≤200 L/min on 80 lumps runs the full hour finite (peak 1073 °C) | Pre-existing sim-hearth long-burn instability outside every shipped test window (all hearth sweeps run 600 s). Rig arms state 200 L/min; the instability is escalated as a sim bug (future-improvements), not worked around in server code |
  | Fayalite slag formation `SiO2 + 2FeO -> Fe2SiO4(L)` in this slice | v1 crucible charges carry no FeO feed; unreduced metal books completely without it (ledger above) | Omitted per the brief's "only insofar as slag species are needed"; fayalite belongs to the bloomery (S4) where FeO exists. The species rows stay for that step |
  | A cuprite (`Cu2O(cr)`) reduction row | Would make the S2 fix-round charge (`Cu2O(cr)`, expected unbuildable) build a site, changing that suite's pinned behaviour | Malachite->CuO covers the oxide-copper route first; cuprite is a one-row data addition when its charge form is played (future-improvements) |
  | Stored per-species conversion state on the site | Composition-derived `x` re-derives identically after rebuilds and under caps | A stored `x` would need saving (new persisted state the brief forbids spending) and a second truth beside the composition |

- **Validation:** 10 new tests (`hot_site_reduce_tests{,2}.rs`),
  fail-first on the base (commit 1: no table, no `with_reduction`).
  Existing hot-site suite (11 tests) green unchanged in behaviour —
  metal-row charges step the bit-identical S2 path (the one fix-test
  call site gained the table argument). `cargo xtask fast` result in
  `AGENT_REPORT.md`.
- **What S4/S5/S6 inherit:** S4's bloomery reuses the same row form
  (a hematite row is data) and the same top-layer driving; S5 pouring
  reads the pool constituent this step accumulates (slag tail makeup
  is the unreduced oxide + flux booked here); S6 solidification
  turns the pool constituent's phase (already re-read from the metal
  rows' melting intervals each rebuild) into a born solid.
- **Limits (also in docs/future-improvements.md):** reduction-limited
  yield only — no slag-entrainment/prill-loss sink, so recovered Cu
  overstates a real pour by that loss until S5/S6 book it; population
  conversion at one grain class (a mixed-size charge needs per-class
  bulks); charge carbon books as `C(gr)` (the charcoal pieces' own
  devolatilisation inside the charge is not modelled beyond its
  carbon); charge bulk density is not re-derived as mass leaves;
  the ore-site global energy ledger does not close (reaction heat
  books charge-side from species enthalpies while mole edits land in
  the hearth's next-step feed — the S2 bronze ledger is unaffected
  and still closes); cumulative books reset on site rebuild (like
  the parcel history, stated in S2).

### Fix round 1 (2026-12-15, REVIEW blockers B1/B2, minors M4–M9)

Review verdict FIX FIRST (gate PASS; yield/ledgers/knee reproduced
by the reviewer). Lead rulings, binding, closing this branch's
report escalations: **R1** the shipped bands are accepted — yield
60–75 % of ore Cu in 1 h (68.4 % measured) supersedes the brief's
55–65 % plan band because the plan band assumed slag/skull losses
this slice does not model (replica band 75–92 % includes those
losses; here unreduced Cu stays in the charge species and is the
visible lost yield), and the calcination band stands as shipped
(gone by 620 °C at 10 mm; ≤0.5 % Cu in pool below 450 °C; onset
thermodynamic at bed-gas CO2/H2O pressures ~450 °C, completion
grain/ramp dependent: 595 °C at 10 mm, 528 °C at 5 mm). No pack
constant was or may be tuned to move these numbers. **R2** grain
10 mm confirmed as the reference charge (geometric mid of the
research 5–20 mm band; ~100 % at 5 mm stays documented). **R3**
the sim hearth long-burn divergence is not fixed here (outside the
branch touch list; heat track owns it before S4 long burns; S3
rigs stay ≤200 L/min, ≤3600 s). **R4** cuprite-row and fayalite
deferrals accepted. **R5** the round-0 `world.rs` doc compression
accepted retroactively (400-line gate, prose only). **R6** no
production path forms a species-named charge bulk is an accepted
tracked deferral (charge preparation is a later slice;
future-improvements row added).

Fixes (each test-first, red on `16157801`, commits `3636fb33` red /
`c6944504` fix):

1. **B1 — no tick-path pack parse.** `hot_sites_step` built the
   reduction table (a 719 KB species re-parse) inside the first
   10 Hz step and retried every step on failure. The table is now
   attempted once at world construction (`boot.rs`, reusing the
   startup species table via `from_data_with_species`) and the
   outcome — success or cached failure — stored for the registry's
   life (`hot_site_registry.rs`); the step path only reads it, and a
   never-attempted Default registry caches a refusal without
   parsing. Measured by counter seam (not wall-clock): good-pack
   world builds exactly once at construction, first steps parse
   zero times; bad-pack attempt caches `Some(None)` and 10 further
   steps leave the build count at 1. No physics number moves.
2. **B2 — stale covers the whole writeback.** `Entry::stale` now
   compares the whole charge bulk bit-exact (the round-0 writeback
   copies it whole, but stale compared only mass+temperature, so a
   composition-only external change was silently reverted) plus the
   bed row. A stale rebuild that cannot build its replacement now
   drops the entry instead of letting the old site write its bulk
   over the new matter. New `ServerWorld` tick tests (none existed
   for ore charges): composition-only swap at equal mass/temperature
   rebuilds onto the new species and survives writeback; an
   unbuildable `Cu2O(cr)` replacement drops the site and survives
   untouched.
3. **M4 — row-owned cycle names.** Reduction rows now carry
   `reductant`, `oxidised` and `donor` names; the step books donor
   and gas fluxes by those names, and calcination product pressures
   average over the row's own gas products. Remaining literals are
   the hearth `System` lookup names passed in from the rows (the
   shipped subset is fixed — API-forced) and the two reporting-book
   labels. Proven by a made-up table converting a cuprite
   (`Cu2O(cr)`) charge with an invented donor constituent (`ZzC`)
   from row data alone (Cu pool 0.0502 kg in the hot arm).
4. **M8 — perf at budget.** The 10×-loose assert is replaced by the
   strata clean-window estimator at the stated 1.2 ms budget
   (60-round windows, ≤40 reps, first window with max ≤1.2 ms
   passes; no mean, no raised bound, no ignore). Reproduced:
   rep 0 mean 0.34 ms, max 0.50 ms; suite run twice green.
5. **M5 — layer count cited.** `with_layer_count(4)` keeps
   ADR-0065 step 3b's evidenced working point, now commented as
   such with a future-improvements row for site-configurable
   layering. No invented config.
6. **M7 — numbers refreshed** to the reproduced gate-run values:
   peak bed 1085 °C, Cu residual 1.65e-14 kg, perf clean-window
   max 0.50 ms (table above updated).

No save/protocol change (31/54 stand); no sim, chem, mould/pour or
solidification files touched; no pack constant or rig number moved.

## Addendum (2026-12-15): G3.2 metal S6 — solidification and the born casting

- **Status:** Accepted as built (branch `agent/g3-metal-solidify`, step S6
  of `docs/research/g3-metal-casting.md` §4). Save 33, protocol 56 (next
  free on the g3 base at this branch's tip; the lead renumbers at merge).
  This is the branch that proves LAWS 7 for metals: no bronze kind
  anywhere, only composition + data.
- **Prior work:** research §2.2 (Chvorinov 1940; Flemings mushy-zone and
  Niyama feeding criterion; Campbell defect catalogue; the enthalpy lump
  as the Stefan problem's lumped form) and §1.9/§1.10 (effusivities,
  DAS-Hall-Petch, porosity knockdowns, the sand-cast bronze bands the
  curves must reproduce). S1's pool facade, S5's cavity/drain and S2's
  10 Hz hot-site tick are consumed, not forked; `pour.rs`/`cavity.rs`
  internals are untouched.
- **Decision:**
  - **Freeze node** (`items/casting.rs`): one lumped pool on its alloy
    enthalpy curve (S1 sensible-cp weighting over the family melting
    interval where a family matches — the wide Cu-Sn range, retiring the
    S1 mixed-row sharp melt for family compositions) against a
    semi-infinite mould face at perfect contact: flux
    `q'' = e_m (T - T_mould)/sqrt(pi t)`, `e_m = sqrt(k rho c)` of the
    mould row. Cumulative heat grows with `sqrt(t)`, so freezing time
    scales with (V/A)^2 (Chvorinov measured: cube/plate ratio 2.75
    against the squared prediction 2.78, equal volumes, same mould).
    Cooling rate through the freezing range is recorded at the solidus
    crossing (mushy-interval duration; the face-imposed sensible rate
    for a sharp melt).
  - **Born casting:** at f_s = 1 the cavity cells shrunk by the alloy's
    linear shrinkage (data), `density = (poured + riser feed) / born
    volume` (porosity implicit, research 1.9.2's book), temperature at
    the solidus in `SolidHeat`, composition + cooling rate stored on the
    solid (`SolidBody.alloy`, `cooling_rate_k_s`). Riser feed is booked
    mass-for-mass out of the riser pool only while the riser's modulus
    exceeds the casting's, it is still liquid, and the pack's
    Niyama-style gate (`gradient/sqrt(cooling)` vs the critical curve,
    flagged estimate) passes; the deficit it fills is
    `sound_density x born_volume - poured`, floored at zero.
  - **Alloy synthesis** (`creeer_materials::alloy`, data
    `data/materials/alloy_curves.ron`): per family (base + solute
    material ids) curves vs solute percent — density, E, shear, yield,
    UTS, elongation, hardness, fracture, solidus, liquidus, latent,
    shrinkage — plus global porosity knockdown curves (E about
    -2 %/1 % porosity; yield/UTS/elongation fall far faster), DAS from
    cooling rate, grain from DAS, Hall-Petch bump from grain; every
    estimated number flagged in the data. `Densities::alloy_law`
    (family, else mass-weighted constituent laws) behind
    `Densities::law_for_solid`, now the one solid-law lookup (contact
    work, powered contact, making, severance and bond commits read it;
    body tagging and drawn colour read the dominant constituent).
    The material string of a born casting is the synthesised family id
    with its solute percent (`Cu-Sn-10`) — identity only; the law always
    recomputes from composition + density + cooling rate.
  - **Save/protocol:** the SOLI spec trails `alloy` + `cooling_rate_k_s`
    at save 33 (literal `>= 33` gate; older specs decode empty/zero =
    single-material behaviour, the one migration site in `spec_codec`),
    protocol 56 on the marks precedent (55): the spec is the replicated
    solid payload, so its trailing shape changes the wire. Only what
    cannot be recomputed is stored: composition, cooling rate; porosity
    re-derives from density against the sound-density curve. Fixtures:
    v33 written, every decoded reference renewed at the new format.
  - **Server live path** (`world/hot_site_cast.rs`, one call beside
    `hot_sites_step` in `step.rs`): a mould pool is a hollow piece
    holding a partly molten bulk outside the hot-site membership cache;
    the cavity is the piece's inside box, the mould face its material
    row. The 10 Hz step advances the node, writes the pool back, and at
    f_s = 1 births the casting through `body_for_solid` into
    `solids.bodies`, removing the pool bulk from the piece. No riser is
    discovered in play yet (the sim node feeds a stated one).
- **Measured and rejected**

  | What | Measured | Why not |
  |---|---|---|
  | Pouring into a freezing pool through `LiquidPool::merge` (the S1 weighted curve) | A 60 K-superheat bronze fill never refused: every drain merge re-landed the pool on the weighted sharp interval (~1272 K), re-liquefying the alloy mush each step (end state 1272 K, f_s 0.01 at full fill, both pours) | `merge_pour` on the alloy curves (shipped): the same rig then refuses the cold pour at 0.091 kg of 0.262 kg capacity (f_s 0.30) while the 250 K pour fills (f_s 0.16) |
  | Resolving a born casting's law from its material string alone | The string cannot carry porosity or cooling rate without lossy encoding | `law_for_solid` recomputes from the stored fields; the string is identity for replication/display only |
  | A Newtonian (constant-h) face model | Freezing time would scale with V/A, not (V/A)^2, and chill-vs-sand contrast would ride on a fitted h per mould | Semi-infinite contact: the squared scaling and the effusivity contrast both fall out of one stated model with row data only |
  | Storing porosity/DAS on the solid | Both re-derive from density + recorded cooling rate | Storing them would be a second source of truth able to drift from the composition at load |

- **Validation:** T1 sand-cast 90/10 law inside the 1.10 bands (E
  105-115 GPa, yield 100-180 MPa, UTS 250-350 MPa, elongation 10-20 %);
  T2 deficit closes to 1e-12 kg both unfed and riser-fed, fully fed
  porosity 0; T3 chill (steel effusivity 13569 from the row) records
  >4x the sand cooling rate, finer grain, yield higher by >8 MPa at
  equal porosity; T4 misrun rig above (60 K refuses at 35 % fill,
  250 K fills); T5 the invented Cu-Zn test pack (`tests/packs/alloytest`)
  casts and resolves its invented 30 % rows with no code change;
  T6 alloy enthalpy round trip to 0.01 K; T7 server e2e pour -> freeze
  -> born bronze (composition on the solid, born 1069 K) cooling
  1069 -> 894 K in 60 s under the ordinary lump; T8 ratio 2.75 vs 2.78
  predicted. Perf: freeze step clean-window worst 0.006 ms per pool
  step (6-window min-of-batch-maxima, 4 pools), against the 5 ms tick
  budget. Conversion is O(cells) once.
- **Limits (also in docs/future-improvements.md, Heat):** the mould
  face is perfect-contact semi-infinite (no mould warming, contact
  resistance, open-top losses, or in-pool gradients/skin — hot tears
  and cold shuts stay catalogue causes, not yet modelled defects);
  the server mould is a hollow piece, not the S5 subtracted cavity
  solid, and its born casting interpenetrates the piece's solid-box
  hull until mould breaking/extraction exists; no riser or pour action
  is discovered in play (the e2e drives the S5 drain by hand); cooling
  rates at 10 Hz are crude for chill moulds that freeze inside two
  steps; DAS/grain/Hall-Petch/porosity/Niyama/misrun numbers are
  flagged estimates pending a measured casting rig; a pool started
  from a single alloy row (`bronze_sn10_cast`) matches no family and
  freezes on the weighted fallback with a constituent-mix law.

### Fix round 1 (2026-12-15, REVIEW.md 14:02 FIX FIRST, items 1-11)

Review verdict FIX FIRST (gate PASS, design PASS, three alloy-law
seams). Every item was written as a failing test first and confirmed
red on `2f2a3db5` before its fix; round-0 numbers (T1 bands, T2 mass
closure, T3 chill, T5 invented, riser book) are unchanged and still
asserted. No save/protocol change.

1. **Fragments keep the alloy law inputs.** `components_with_law`
   (bonds), both building-cut fragment births and the contact flake
   now copy `alloy` + `cooling_rate_k_s` from the parent, like
   pith/heat/marks. Severed halves resolve `law_for_solid` (sim test)
   and `workpiece_law_solid` (server test); before, halves fell back
   to `law("Cu-Sn-10") = None` and refused strikes.
2. **Tool friction through the dominant constituent.**
   `Densities::friction_for_solid` + `tool_friction_solid` /
   `locked_contact_solid` (the `tag_solid` facade pattern): a steel
   head on a Cu-Sn-10 casting resolves the packed steel-on-copper
   pair (~0.54), not 0. Sizing pin: wedge depth shrinks by
   `sqrt(tan/(tan+mu))` (sim rig at the ADR-0048 spruce wedge).
3. **Chips/swarf carry the alloy composition.** `composition_of`
   (alloy where present, else the single material) feeds
   `lay_bulk_composition` / `lay_chips_composition` / the sawdust
   heap (matched by full composition) at the hand, powered-saw and
   compound-commit lay sites. Server test: chips off a casting carry
   Cu/Sn shares, resolve in the pack, parent + chips close to
   relative 1e-9.
4. **Born density book.** Liquid density is now family data
   (`liquid_density` curve, flagged estimates; Cu liquid ~8020
   kg/m³ order). Fill volume = poured/liquid clamped to the cavity;
   dimensional volume = fill x (1-s)^3; born volume = max of that
   and mass-at-sound-density. Born density therefore never exceeds
   sound (was 9234 vs 8750 in the e2e), the deficit books as
   porosity or riser feed (never a silent floor), and T2's mass
   identities are unchanged under the new book.
5. **Fill-reflecting born shape + porosity tail.** A half-full mould
   births a half-volume casting (sim pin: born volume <60 % of
   cavity at half sound-mass pour, mass conserved). Porosity curves
   now extend to 0.95 porosity continuing each shape (flagged
   estimates) instead of clamping flat past 0.20 — p30 is materially
   weaker than p20 on every knocked property.
6. **Curve-domain refusal (the domain rule).** A family's domain is
   its density curve's solute-percent range. A pair-dominated
   composition outside it resolves no family, no melting, no law —
   and `finish` refuses the birth and `Densities::alloy_law` refuses
   before any weighted fallback (`family_domain_refused` decides).
   25 % Sn refuses; 12 % (the last point) and the invented Cu-Zn
   30 % (in-domain) still resolve.
7. **`finish()` is one-shot.** A `finished` flag: a second call
   returns `None` and books nothing (pool/riser masses pinned by
   test); the riser split now happens only after the born cells
   build, so a failed birth books no feed.
8. **Floor clamp creates no heat.** The enthalpy floor is clamped
   at the step-start enthalpy too: a mould hotter than the pool
   books zero (was 1350 → 1500 K in one step; unreachable in play,
   wrong for sim callers).
9. **`merge_pour` contract.** Returns true iff merged: zero total
   mass refuses before any division (was NaN), and the merged
   composition's curve is probed before the bulks move, so false
   never follows a merge (docstring and behaviour now agree).
10. **`fill_refused`/`merge_pour` have no production caller** —
    recorded in the casting module docs; misrun refusal lives in
    the T4 rig until the deferred tilt-pour action calls them. No
    new caller added.
11. **Hinge/winkler on the one lookup.** All four remaining
    `workpiece_law(&solid.material)` reads (hinge strength/overload,
    winkler root/branch) now read `workpiece_law_solid`; a casting's
    hinge section resolves in test (was `None`).
## Addendum (2026-12-15): G3.2 metal S4 — bloomery shaft

- **Status:** Accepted as built (branch `agent/g3-metal-bloomery`,
  step S4 of `docs/research/g3-metal-casting.md` §4, on a base
  containing the S3 merge and fix round 1, both verified in
  `git log`). Save 32 / protocol 55 unchanged (brief's
  expectation held: shaft inventories are `Bulk`s inside the
  shaft piece plus the bed bulk, all saved by the S1 encoding;
  the site and its books are derived runtime state). No
  `creeer_chem` change. Sim hearth/fuel changed only for the T1
  long-burn finiteness fix below (this track owns those files by
  lead ruling R3 of the S3 fix brief).
- **Prior work:** research §1.4 (shaft zones as emergent outcome,
  reduction ladder 1.4.2, fayalite slag 1.4.3, failure modes
  1.4.4), §1.5 decision table (same machinery, two vessel
  shapes) and §4 S4 verbatim; §2 survey (Vintage Story/TFC chain
  shape taken, GUI/timer forms rejected as before); Tylecote/
  Crew replica bands (recovery 50-75 %, charcoal 2-5 kg/kg
  bloom, runs 6-12 h for 10-30 kg blooms) as the test bands;
  Levenspiel shrinking core as shipped; Ellingham/Baur-Glassner
  equilibria computed from the pack's own species Gibbs energies
  (the bench in Decision 1 — no external constant introduced);
  S2 hot sites (discovery seat rule, intercepted-radiation book,
  10 Hz step, sleep), S3 reduction (row form, crucible gas cycle,
  composition-derived conversion, `with_layer_count(4)` working
  point), S1 pool encoding (`phase_fraction_solid`, bulk-density
  porosity carriage), ADR-0065 strata (layer gas per node).
- **Decision:**
  - **T1 long-burn finiteness first (lead ruling R3).** Probe at
    the rig envelope (stratified 4-layer hearth, 80 x 50 g lumps,
    300 L/min) reproduced the S3-recorded divergence at exactly
    2381 s: one layer-1 lump at 12,148 K with 0.01 g of char
    left, bed mean 3,867 K, then NaN. Root cause, two compounding
    defects measured in the probe: (a) a lump burning its last
    char divides its residual sensible heat by a vanishing mass
    (specific enthalpy → ∞), then radiates at that temperature
    into a hugely negative enthalpy and the curve inversion
    diverges; (b) Boudouard-generated gas accumulates in the
    parcels without bound (layer inventories 0.2 → 39 mol), so
    layer temperatures drift to ~2,000 K on multi-hour burns.
    Minimal fix shipped (bit-identical in every shipped 600 s
    window; S3 yield re-measured 68.4 % unchanged): fuel-lump
    temperature retargeting saturates at the stated solver guard
    bounds (50-4,000 K; not curve-validity limits — the curve
    extrapolates linearly past its breakpoints, round-1 R8
    correction; the heat book itself is never clamped), and the hearth retires spent lumps (virgin/char/
    water all spent) at step start, transferring their sensible
    heat into their layer's gas feed — no zero-mass lump keeps a
    temperature in the bed mean. The hour-long test closes its
    energy ledger to 5.6e-8 relative. Defect (b) is **not** fixed
    (see Measured and rejected): it remains a recorded limit and
    the shaft rig states its envelope inside it.
  - **Overall-via-CO hematite row, not the staged ladder**
    (Decision in `data/hearth.ron`): `Fe2O3(cr) + 3CO -> 2Fe +
    3CO2` as one S3-form reduction row (net donor carbon 1.5
    mol/mol through the same cycle book). Bench from the pack's
    species Gibbs energies: staged FeO->Fe equilibrium needs
    46 % CO at 800 K rising to 79 % at 1600 K, while the
    stratified parcel's layers carry at most ~28 % CO — the
    staged last step's driving is negative above ~1150 K in
    parcel gas (it runs in reality on direct carbon contact at
    undiluted local CO, which the layer book cannot see). The
    overall equilibrium needs 26-39 % CO and its driving stays
    positive at every shaft temperature; the rig then lands in
    the research band (below). Staged rows remain a one-row data
    addition each when a direct-contact book exists.
  - **Fayalite formation as a generic Formation row**:
    `SiO2(a-qz) + Fe2O3(cr) + 0.888CO -> Fe2SiO4(cr) + 0.888CO2
    + 0.056O2` per mole of silica (partner + reductant cycle book
    as in Reduction; atom balance validated gross). Its Gibbs
    balance is strongly favourable at shaft temperatures
    (equilibrium CO ~0 %), so the row carries `min_temp` at the
    `slag_fayalite` row's solidus (1150 °C): below it no melt
    exists for the reaction to run in. Formation is applied per
    node like reduction (no slag-zone code): in practice only
    the hot lower nodes cross the gate with CO present.
  - **Shaft site** (`hot_site_shaft*.rs`): node inventories are
    the bulks inside a tall hollow piece (top first as charged),
    seated on a support solid with a seated fuel bed at the base
    — the S2 seat/containment rules, the tall-piece geometry
    excluding crucibles by shape (one piece, one site kind). The
    hearth parcel stratifies to the node count; node `i` (0 =
    top) converts against layer `n-1-i` gas. Exchange per node:
    radiation over the bore cross-section against the layer's
    mean lump temperature under the S2 intercepted-radiation cap
    (negative refunded to the lumps), plus node-to-node face
    radiation between adjacent inventories (round-1 replacement
    for the round-0 gas-stream convection; measured reasons in
    the round-1 section). Burnt bed carbon is replaced lump-by-
    lump from the bottom node's donor constituent (whole lumps
    only; the remainder stays booked in the node). Solids
    descend by plug flow at the pack descent rate
    (`data/shaft.ron`, 4.5 kg/h): simultaneous pro-rata splits
    from the before-state, merged downwards; the bottom outflow
    routes by constituent — reduction metals to the bloom bulk
    (slag entrained by the stated v1 rule: the slag share of the
    node's slag+metal applied to the slag outflow), formation
    solids to the slag pool under the `slag_fayalite` row name,
    everything else to the furnace-bottom residue. Bloom
    porosity rides as a bulk-density deficit at the pack value
    (0.30, research 1.4.4 mid-band) against the constituents'
    row densities; bloom `phase_fraction_solid` is 1 by
    definition (drawn solid). The slag pool's phase reads its
    row's melting interval at its own temperature each step.
    Airflow is the S2 seam (discovered 0; `set_airflow_m3_s`
    stated by rigs until an air mover is discovered). Inside-
    bulk convention: nodes top-first, then bloom, slag, residue
    (see Limits). No zone is named anywhere in code.
  - **Sleep:** bed, every node and the slag pool below 200 °C —
    bit-identical asleep, as S2.
- **Measured** (release; rig = S3 hearth geometry/bed, Ø0.15 m
  bore stated bench scale, 4 nodes of 2.5 kg ore at 60 % Fe2O3 +
  0.75 kg charge carbon, 5 mm grain, descent 4.5 kg/h):

  | Arm | Result |
  |---|---|
  | Hot rig, 200 L/min, 3 h (T2) | Bloom Fe 2.126 kg of 4.197 kg ore Fe = **50.7 %** (research band 50-75 %); charcoal 2.83 kg/kg bloom (real band 2-5); reduced 19.0 mol of 37.6 mol Fe2O3 (round-1 exchange book; round-0 convection measured 57.8 %) |
  | Cold rig, 100 L/min (halved), 3 h (T4) | Bloom 38.5 % (out of band); 61.5 % of Fe still Fe2O3 — the 1.4.4 cold failure; slag formation ~0 (gate) |
  | Fe ledger, sampled through both rigs (T5) | Worst residual 5.5e-12 / 7.2e-12 kg (bound 1e-9); C/O ledgers round-1 below |
  | Slag window, stated inventories (T3) | Hot node (1550 K): formed 0.669 mol, pool liquid (phase 0 at 1287 °C); cold node (900 K): formed exactly 0 (gate), liquid exactly 0 |
  | Bench arm at 300 L/min, 3 h (round-0 convection book, superseded) | Bloom 51.7 %, slag pool 0.541 kg, formed 3.64 mol (recorded history; the shipped rig states 200 L/min on the round-1 book) |
  | Perf (T8) | 4 rig-scale shafts, clean-window max 1.04 ms per 0.1 s round (budget 1.2 ms), mean 0.59 ms |
  | Discovery + rig-swap (T6, R2 naming) | Placed stack forms one shaft site (no crucible site on the piece); with the rig-scale swap + stated blast seam the written-back bloom bulk holds 7.6 g iron_bloom after 600 s (reduced 16.9 mol). Production end-to-end owned by `g3-heat-live-hook` |

  Rig duration/extrapolation (stated): 3 h at Ø0.15 m bench
  scale against real 6-12 h runs at Ø0.3-0.6 m. The rig states
  the full charge upfront (batch) where real furnaces charge
  gradually; descent residence (inventory/rate ≈ 2.9 h) is the
  rig's plug-flow clock, chosen inside the replica throughput
  band. Layer temperatures in the rig run inflated by the
  parcel accumulation limit (peak bed mean 1886 °C at
  200 L/min over 3 h — above the adiabatic ceiling in the
  mean, an artefact recorded below, not a reading to trust;
  the 50.7 % bloom is measured inside that envelope, R1).
- **Measured and rejected**

  | What | Measured | Why not |
  |---|---|---|
  | Staged ladder Fe2O3->Fe3O4->FeO->Fe on layer CO | Pack-Gibbs bench: FeO->Fe equilibrium 46-79 % CO vs parcel layers at most ~28 % CO; driving negative above ~1150 K on layer gas | Cannot produce a bloom in this gas book at slag-zone temperatures; overall-via-CO ships instead (donor cycle already books the direct-contact net). Staged rows return when a direct-contact/local-CO book exists |
  | Generation-aware displacement in the hearth cascade (sequential layers, generated gas displaced same-step) | S3 copper yield 68.4 % -> 58.7 % (below the lead-ruled 60-75 % band); strata top-CO 0.214 -> 0.066 (bands pinned on the shipped semantics break); the long-burn test still failed, hotter and earlier (2194 K at 374 s) | Not minimal in effect: it re-prices every shipped hearth measurement. Burnout-only fix shipped; accumulation remains a recorded heat-track limit |
  | Ash mass floor at lump birth (partition born char by the row's ash share) | Would change every shipped hearth number through the 3 % carbon repartition (the degenerate-sweep pin is ±2 K) | Retirement + retarget saturation fix the singularity without touching in-window arithmetic |
  | Uncapped debit exchange for nodes (lateral area, lumps debited) | Bed quenched to its 950 K start and conversion fell to exactly 0 (initial debit ~15 kW/node at cold nodes exceeds early oxidation power) | Capped radiation + stream-capacity convection ships: heating is slower but the bed stays lit |
  | First-calibration hematite kinetics (film 0.05, diffusivity 2e-5, surface a=1e3) | Rig bloom 0.6 % of ore Fe in 1 h at 200 L/min | Outside the packed-bed literature for hematite (film by the hearth's own Wakao correlation ~0.15 m/s at shaft velocity; cracked-pellet diffusivities to ~1e-4; surface above film velocity at 900-1200 °C). Row recalibrated inside those stated bands (recorded in `data/hearth.ron`), rig then lands in the research band with no band moved |
  | Carbon pickup curve v1 | No measured curve in the research gives mean C % vs a temperature/CO exposure integral (only the 0.02-0.5 % range and its position dependence) | Deferred, not invented: bloom carbon is 0 in v1 (below range) — future-improvements row; the exposure integral is not booked unused |

- **Validation:** T1 red-first at the rig envelope (fails 2381 s
  on the base; green after the fix, energy ledger 5.6e-8 over
  the hour; full `creeer_sim` suite green, degenerate sweep and
  S3 yield bit-identical). Shaft: 7 new tests
  (`hot_site_shaft_tests{,2,3}.rs`) — bloom band, cold failure,
  slag window both sides, Fe ledger ≤1e-9, invented-row shaft
  conversion (cuprite + invented donor, rows alone), perf
  clean-window at budget, discovery + rig-swap through the
  world tick (production end-to-end: `g3-heat-live-hook`, R2). Existing hot-site suite (33 tests incl. S2/S3)
  green unchanged in behaviour. `cargo xtask fast` result in
  `AGENT_REPORT.md`.
- **What S5/S6/S7 inherit:** bloom and slag arrive as bulks with
  composition (metal row + `slag_fayalite` entry, porosity as
  density deficit) ready for the S6 born-solid path and S7 hot
  work (slag shed on consolidation reads the same entry);
  formation rows exist for crucible slags when FeO inventories
  appear there; the shaft's product routing (metals/formation
  solids/rest) is the generic shape any future reactor stack
  reuses.
- **Limits (also in docs/future-improvements.md):** plug-flow
  homogenises each node (alternating ore/charcoal piles become
  one mixed inventory per node; no per-layer charging);
  accumulation-inflated layer temperatures on multi-hour burns
  (rig peak bed mean 1768 °C is an artefact bound, recorded);
  emptied nodes freeze at their last temperature (no thermal
  mass — cosmetic, mass book exact); bloom carbon 0 (deferred
  curve); slag tap and cold runnel solid not built (the pool
  stays a bulk in the piece; the clay plug is an ordinary solid
  and breaking it via existing contact work is the recorded
  path — no tap mode exists or was added); re-oxidation of the
  bloom passing the combustion layer unmodelled (research
  failure mode, deferred); production geometry limits: bed
  seated beside the piece on the support solid (not inside the
  cavity at the shaft base), exposed-top radiation computed
  from the support solid's top (a wide slab radiates a small
  bed cold in seconds — the T6 swap precedent), airflow 0
  until an air mover is discovered, inside-bulk convention
  (last three bulks read as accumulators on rebuild after
  external change); node count is the discovered bulk count
  (layer count follows it, capped by the strata working-point
  caution at high counts).

### Fix round (2026-12-15, T1 scope note)

The T1 fix is deliberately the smaller half of the long-burn
root cause: burnout singularity fixed, parcel accumulation
recorded as the heat track's remaining long-burn item
(future-improvements, Heat). A rig needing credible layer
temperatures past ~1 h at high blast needs the accumulation
fix landed with its S2/S3 re-measurement owned by the heat
track, not smuggled into a server slice.

### Fix round 1 (2026-12-15, REVIEW fixes: blocker B1 + rulings R1-R9)

Review verdict FIX FIRST (gate PASS; one parallel-load worst-tick
flake in `server/tests.rs:306` reproduced only under full-suite
load and passing standalone — untouched, unrelated). Each item
test-first, red on `973c6619` recorded in `AGENT_REPORT.md`.

- **B1 (blocker) — ash sink.** `retire_dead_lumps` dropped retired
  ash mass silently (virgin beds lose ~0.8% of lump mass; the
  born-char T1 rig at ash=0 could not see it). Fix: the hearth
  carries an `ash_kg` sink; retirement adds each spent lump's ash
  to it in the same step (sensible-heat transfer unchanged), the
  step output books `ash_retired_kg` and `volatile_elements_kg`,
  and server bed write-back mass includes the sink. Virgin-bed
  burnout test (stratified, T1-rig shape): 20 of 80 virgin lumps
  retire, sink holds exactly their ash (0.028000000 kg = 20 ×
  50 g × row ash 0.028), mass ledger residual 5.2e-14 kg, ash
  identity (sink + in-lump ash = pyrolysed × row fraction) exact.
  Staging note measured: spruce-row virgin lumps cannot burn out
  in-model (ash-layer diffusivity 2e-6 m²/s freezes their char —
  2 g chips stall identically), so the test's virgin lumps use the
  charcoal row (pyrolyses in-hearth, ash produced in-lump, burns
  out like the T1 rig); the ash path under test is row-generic.
- **R1 — accumulation deferral accepted** (heat track owns it;
  future-improvements row updated). The round-0 artefact sentence
  stands strengthened: rig layer temperatures are
  artefact-inflated (peak bed mean 1886 °C, above the adiabatic
  ceiling in the mean) and the 50.7 % bloom is measured inside
  that envelope. No band retuned for it.
- **R2 — T6 naming.** The test is a discovery + rig-swap test
  (discovery asserted on placed matter; rig-scale swap per the
  S2 item-3 precedent), not production end-to-end: discovered
  airflow is 0 until a mover exists. True production
  stack->site->bloom is owned by `g3-heat-live-hook` (mover/
  nozzle routing sequenced after scene+bloomery+solidify).
  Nozzle routing was not built here (R2).
- **R3 — C/O ledgers asserted, with a stated boundary.** Shaft
  C/O books close by construction (donor/oxidised cycle, feed
  transfers, formation, exhaust/layer inventories counted in the
  runner). Residuals over the 3 h hot rig: Fe 5.5e-12 kg (≤1e-9),
  C 5.7e-9 kg, O 6.2e-8 kg. C/O do not meet 1e-9 kg: the residual
  is the parcel equilibrium solver's element-polish tolerance
  (1e-12 relative per solve, `finish.rs`) accumulated over
  432k solves — worst-case systematic ~5e-7 kg, random-walk
  ~1e-9 kg. Asserted envelope 1e-7 kg (derived in the test),
  with this boundary stated here per R3's escape clause: the
  shaft books exact; the residual is sim-solver tolerance, and
  tightening it (finish.rs polish threshold) is sim work outside
  this branch's touch list. Fe meets 1e-9 because iron never
  enters the parcel solver.
- **Exchange book replaced (measured).** Round-0 gas-stream
  convection debited the layer parcel's temperature; measured
  in round 1 it drove the parcel solver off its element books
  (C −0.22 kg / O +0.30 kg over 3 h; reproduced in the pure
  hearth by temperature edits alone, resid 0.35 mol within
  600 steps). Debiting the lumps instead quenched CO generation
  (bloom 57.8 % -> 6.6 % mass-share, 2.8 % hot-weighted). Shipped:
  node-to-node face radiation (linearised radiative coefficient,
  exact two-body exponential, energy conserved between nodes,
  parcel and bed books untouched). Hot rig re-measures 50.7 %
  bloom, charcoal 2.83 kg/kg (R7 band 2-5 restored, inside);
  cold arm 38.5 % bloom / 61.5 % unreduced (failure signature
  intact). No band moved for the artefact.
- **R4 — donor honesty.** Feeding derives donor carbon from the
  donor species' pack row (element shared with the row's
  oxidised gas; fraction + kg/mol stored at attach; unnamed
  donors book pure carbon, the S3 convention). A pack with more
  than one distinct donor refuses loud at attach (panic before
  mutation) instead of silently feeding the first. Tests:
  multi-donor panic (red: silent first-donor), CH4-donor
  stoichiometry (fed/burnt ratio distinguishes derived 1.335
  from literal 1.000 — measured fed 0.2500 kg on 0.2189 kg
  burnt, inside one feed lump of the derived expectation).
- **R5 — slag validation.** `ShaftParams::validate` refuses a
  slag row that is missing or carries no melting interval (load-
  time, cached like the reduction table); the build re-checks
  loud. Test: charcoal_wood named as slag_row refuses with the
  interval message; slag_fayalite validates.
- **R6 — discovery-loop perf.** Clean-window measurement of the
  whole `hot_sites_step` (discovery + build + step) at rig
  scale: first window max 0.384 ms, mean 0.189 ms — inside the
  5 ms worst-tick budget with the ≤1.2 ms step budget (T8,
  unchanged) reported separately.
- **R7 — charcoal band restored** to the research 2-5 kg/kg
  (measured 2.83 kg/kg on the round-1 book).
- **R8 — retarget terminology.** Bounds renamed
  `RETARGET_T_MIN/MAX_K` and documented as a solver saturation
  guard (the curve extrapolates linearly past breakpoints —
  `Enthalpy::state`); behaviour pinned by unit test (readback
  saturates, heat book unclamped both signs). No behaviour
  change; T1 rig numbers unchanged.
- **R9 — diff hygiene.** `fuel.rs` doc lines truncated in
  round 0 restored to full text from the base (docs only).

No save/protocol change (32/55 stand). No shipped band moved:
hearth sweeps, strata, S2/S3 rigs (Cu 68.4 % bit-identical) and
the T1 long-burn test re-measure unchanged after B1/R8.

## Addendum (2026-12-15): G3.2 metal S7 — hot working the bloom

- **Status:** Accepted as built (branch `agent/g3-metal-hotwork`,
  step S7 of `docs/research/g3-metal-casting.md` §4, on the S4/S6
  base @5b01517b). No save/protocol change: porosity rides the
  existing density field against the composition's sound density,
  slag rides the alloy composition entry (save >= 34 spec, carried
  since S6) — a spec round-trip of a consolidated bloom is pinned
  in the consolidation test.
- **Prior work:** research 1.4.4 (bloom porosity 20-40 %, reheat to
  welding heat 1100-1250 C, hammer consolidation, wrought bands
  E 190-210 GPa / yield 180-250 MPa / UTS 270-350 MPa) and section 4
  S7 verbatim; section 2 survey (the Cam trip hammer already emits
  blunt contacts through `apply_cam_strikes` -> `powered_contact`,
  so hand and Cam share the path by construction); EN 1993-1-2
  strength-vs-temperature reduction (the shape the `steel_s235`
  row carries) scaled to bloom iron's row yield, cross-checked
  against ASM Handbook vol. 14 forging flow-stress orders (tens of
  MPa for mild steel at 1100-1200 C, copper forging 700-900 C);
  powder-forging densification kinetics (pore closure per unit
  strain several times the volume-average strain: pore stress
  concentration plus die-zone localisation) for the compaction
  exponents. S2's thermal lump (cooling between blows), S4's bloom
  bulk shape (composition incl. the slag entry, bulk-density
  deficit at the pack porosity 0.30) and S6's alloy synthesis and
  porosity curves are consumed, not forked.
- **Decision:**
  - **Hot-flow pack data** (`data/materials/alloy_curves.ron`,
    `hot_flow` block beside the S6 families): per material or family
    id a flow-stress curve vs temperature (Pa, K), a knee share of
    the sound yield, a compaction exponent, and an optional shed
    phase id. Entries: `iron_bloom` (shed `slag_fayalite`),
    `copper_c11000`, `Cu-Sn`. Flow points and exponents are flagged
    estimates in the data with their sources, per S6 precedent.
    `Densities::hot_for_solid` resolves a solid's entry (family,
    else dominant constituent, else material) with its sound
    density and sound yield — beside `law_for_solid`, the one
    lookup pattern; the Copy `MatterLaw` gains no id field (the
    bark precedent in `law.rs`). No entry: the solid never
    consolidates (documented, tested — no default knee).
  - **Hot dent in sizing** (`solid/work/sizing.rs`, dispatched
    before the grain block for hot blunt contacts — round-1 B2): a blunt contact whose surface temperature is at or
    below the knee flow (`flow(T) <= knee_fraction x sound yield`,
    off the curve — iron's knee resolves to 1178 K / 905 C) plans a
    plastic dent through the existing plane-slab removal: patch
    half-side from the hammer tip radius, depth from the
    transferred work over the flow stress in the plastic zone
    (removed volume = `BLOW_TRANSFER x E / sigma_flow`), surface
    `Natural` (a forged face, laid as bulk by both server paths).
    Below the knee the same blow chips exactly as before. Keyed
    only on temperature + resolved hot data: no material id, no
    profile beyond blunt, no hammer-specific code (LAWS 7).
  - **Compaction** (`solid/work/hot.rs`, from `apply_contact_hot`):
    after the dent, pore volume closes by
    `exp(-k x dent_volume / volume_before)` (pack exponent k);
    closed pore volume leaves first as the shed phase (slag-filled
    pockets squeeze out, capped by the slag present), books as
    `WorkOutcome.shed` [(name, kg)]; cells shrink to the closed
    volume about their centroid (O(cells) per blow), density and
    alloy shares re-derive from the remaining masses. The sim-side
    mass book closes by construction (before = dent + shed + after,
    <= 1e-9 kg in the sim test); server-side it closes only because
    both laying paths capture density + composition BEFORE the blow
    and lay the dent chips from those captured values (round-1
    blocker 1: post-blow values created +0.000391 kg per blow,
    measured server-side; pre-blow capture closes to +0.000000 kg).
  - **Strength follows consolidation:** the weighted-constituent
    law fallback now applies the same pack porosity knockdowns as
    the family path (porosity from measured density against the
    constituents' sound mix), so a bloom's resolved yield/UTS rise
    as it densifies and its slag share falls — no parallel hardness
    state. Single-material (alloy-empty) laws are unchanged: every
    born bloom/casting in the engine carries its alloy.
  - **Server:** hand (`contact_work`), Cam/saw (`mech_saw`) and
    unbuilding paths resolve the same hot data and call
    `apply_contact_hot`; shed slag lays through the existing bulk
    path as hot droplets (`lay_shed_droplets`: surface temperature,
    phase from the slag row's interval); a reshaped solid is told
    as the whole shape (`told = None`), since no cut message carries
    compaction. The standing path passes no hot data by
    construction (round-1 minor 5): a stem persists as a Cut summary
    of notch depths, which cannot carry compaction density/alloy,
    so hot-working it would shed mass in-session and recreate it on
    reload — pinned by test, tracked in future-improvements. The
    live bloom birth (S4 bulk -> solid) remains
    `g3-heat-live-hook`'s; this slice consumes only the contact
    entry points, as briefed.
- **Measured** (release; rig stated in `work_tests8.rs`: box bloom
  0.20 x 0.14 x 0.14 m, 18.30 kg, iron/slag 0.85/0.15 by mass,
  porosity 0.30, 1150 C, 50 kg hammer dropping 0.5 m = 245 J,
  strikes cycling a 3x3 top-face grid):

  | Arm | Result |
  |---|---|
  | Consolidation (T1) | **111 blows** to porosity 0.0297; yield 66 -> **191 MPa**, UTS 110 -> **288 MPa** (wrought bands 180-250 / 270-350, via the S6-resolved law); slag droplets 2.665 kg + 0.080 kg slag in dent chips = all 2.745 kg initial slag; dent chips 2.873 kg; mass 18.300 -> 12.762 kg; per-blow and cumulative ledgers <= 1e-9 kg |
  | Cold arm, 200 C (T2) | Same blows: zero shed, zero compaction, density/composition/porosity unchanged; first blow chips `Flaked` as today |
  | One path (T3) | Hand-built and Cam-built blunt contacts at equal energy: identical density, alloy, volume, shed over 30 blows (bit-equal) |
  | Reheat rhythm (T4) | Lump-cooled bloom (S2 node, 2 s probes): consolidating -> chipping flip at surface **1177.8 K** vs the curve's knee **1178.0 K** (905 C, inside the research ~900 C band) |
  | Genericity (T5) | Invented Cu-Zn test-pack family with its own hot-flow entry: porosity 0.250 -> 0.015 in 60 blows, no code change; `steel_s235` (no entry) at 1150 C chips only, density unchanged |
  | Perf (T6) | Clean-window worst hot blow **0.0207 ms** (24 windows x 40 blows, min of batch maxima) vs the 5 ms worst-tick budget; compaction is O(cells) with a 1-cell bloom, bounded by the solid's cell count |

- **Measured and rejected**

  | What | Measured | Why not |
  |---|---|---|
  | Compaction after any changed cut under hot data (first cut) | The cold arm shed slag and densified under 200 C chip blows (T2 red) | Compaction now gates on the hot branch's own dent cut at/above the knee; cold chips compact nothing (T2 green) |
  | Slag ledger counting shed droplets only | Cumulative shed 2.665 kg vs 2.745 kg slag lost: the 0.080 kg balance left in dent chips (their slag share) | The ledger books both exits (droplets + slag share of dent chips) and closes <= 1e-9 kg; the per-blow identity (shed = closed pore volume x slag density, capped by slag present) is asserted from state snapshots |
  | Hot-flow numbers in the Copy `MatterLaw` (curve + shed id) | `law.rs`'s own rule: a law stays Copy and an id is identity, not a number (the bark bast id lives on the row) | `HotWork` resolved beside the law by `hot_for_solid` (same facade, same per-solid resolution); sizing reads numbers only |

- **Validation:** six new tests (`solid/work_tests8.rs`, red-first
  on ef7f4b30): T1 consolidation ledger + wrought band + spec
  round-trip, T2 cold arm, T3 one-path equality, T4 lump-cooled
  knee flip, T5 invented-alloy genericity + curveless refusal,
  T6 clean-window perf. Existing casting/work/law2 suites green
  unchanged (weighted-law knockdown is exact at sound density).
  `cargo xtask fast` result in `AGENT_REPORT.md`.
- **Limits (also in docs/future-improvements.md):** flow points,
  knee shares and compaction exponents are flagged estimates
  pending a measured forging rig (the 111-blow count and the
  2.87 kg dent-chip loss are this model's rig numbers, printed,
  not tuned: dent loss fraction is governed by the compaction
  exponent, and displaced-metal spreading is not modelled — the
  dent removes its slab through the existing path per the S7
  brief, future work is anisotropic spreading); compaction is
  lumped (one porosity for the solid — no die-zone gradient, no
  weld-line healing state beyond density); the knee keys on the
  surface temperature the contact meets; family hot curves are
  composition-independent in v1; bloom birth as a solid (S4 bulk
  -> solid with its 0.30 porosity and slag share) is the live
  hook's, so no play scene hammers a drawn bloom yet.

### Fix round 1 (2026-12-15, REVIEW.md 19:06 FIX FIRST)

- **B1 (blocker) — chips booked at post-compaction density created
  mass.** Both laying paths computed `removed_mass` and the chips'
  composition AFTER `apply_contact_hot` had raised density and shed
  slag: created mass = `removed_volume x (rho_post - rho_pre)`.
  Server ledger test (hand `work_body` and Cam
  `apply_cam_strikes` entries, red on `6566271c`): created
  **+0.000391 kg** per 245 J blow on both entries (parent
  18.141317 + shed 0.122576 + chips 0.036306 vs 18.299809 kg
  before). Fix: capture density + composition + alloy BEFORE the
  blow in both paths (the `unbuilding.rs` pattern) and lay from
  those; the S7 compaction sentence above is corrected to state
  the pre-blow capture. Green: created **+0.000000 kg**, chips
  carry pre-blow shares (0.85/0.15) on both entries.
- **B2 (blocker) — hot dent trapped behind grain/hardness gates.**
  The hot branch sat inside the grainless block after the chip
  hardness gate. It now dispatches on resolved HotWork + Blunt +
  `is_hot` BEFORE the grain block (Auger-style); hardness when hot
  is judged against flow stress (indentation ~3x flow, Tabor) with
  the same chip ratio. Red first: grained hot bloom refused with
  the wedge-gate message, soft-headed (35 MPa mallet) hot blow
  refused "too soft to chip this stone". Below the knee the
  grainless chip gate is bit-identical (cold soft-head refusal
  pinned in the same test).
- **Minor 3 — invented shed fallback.** `lay_shed_droplets` fell
  back to (3600 kg/m^3, 900 J/kgK, solid) for a rowless shed phase.
  It now refuses loudly (panic naming the row), the resolver
  requires an engineering row for a shed phase, and a
  `should_panic` test pins the refusal (red first: no panic).
- **Minor 4 — one sliver cell stalled all compaction.** A cell the
  shrink took under `MIN_CELL_VOL` aborted the whole compaction
  forever. Generic fix: rejected cells leave as removed matter —
  their scaled mass returns as a removed-volume equivalent at the
  pre-compaction density (`WorkOutcome.removed_m3`), kept density
  re-derives from kept mass/volume, marks prune. Red first: an
  85%-porous two-cell bloom under one 200 kJ blow aborted
  (reshaped=false); green: density 1000 -> 7221 kg/m^3, ledger
  closes <= 1e-9 kg.
- **Minor 5 — standing path.** Judged unreachable-by-construction
  and pinned rather than completed: a standing stem persists as a
  Cut summary (notch depths) which cannot carry compaction
  density/alloy, so hot-working it would shed in-session and
  recreate mass on reload. The standing path now passes no hot
  data explicitly (comment + ADR + future-improvements row);
  a standing-strike test pins species density/no alloy/no shed.
- **Minor 6 — one-path test strengthened.** The sim test only
  proved impulse-independence (renamed honestly
  `equal_blunt_contacts_ignore_the_carried_impulse`). A server
  test now drives the actual hand and Cam entries at equal
  delivered energy (245.25 J): density/mass/shed/chips identical
  within 1e-9 kg (density 4719.1292522 both entries).
- **Minor 7 — perf evidence.** New estimator over the FULL server
  hand path on a 32-cell porous bloom (resolution + raycast +
  sizing + compaction rebuild + commit + laying), clean-window
  (16 batches x 25 blows): clean-window worst **0.57-0.70 ms**,
  first-batch worst 1.03-1.43 ms, density 4668 -> 5333 kg/m^3
  (compaction really ran), against the unchanged 5 ms budget.
  The sim 1-cell estimator (0.0207 ms) stands as the per-blow
  sizing/compaction floor.

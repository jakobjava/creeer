# ADR-00XX: G3.2 steps 0-1 — reaction data, and heat state on solids

- **Status:** Accepted on `agent/g3-heat` (2026-12-12; the lead numbers it at merge).
  Implements steps 0 and 1 of `docs/research/g3-fire-and-heat.md` §8 only. No
  behaviour change in play: nothing heats, burns or cools a solid yet (steps 2+).
- **Context:** G3.2 (physical heat, smelting, casting). The research document
  (`docs/research/g3-fire-and-heat.md`, §4.2) found the central gap: `SolidBody`
  truth is `{shape, material, density, grain, revision}` — no temperature, no
  moisture, no char fraction — so a log in the player world cannot be hot.
  User decisions binding this branch (`docs/milestones/g3-plan.md`, 2026-12-12):
  no prebuilt parts ever, long burns always in real time, a dedicated bench view
  later (camera/input only). None of those is touched here; this step is data
  and state, on matter, with no activity-named code (LAWS 1, 2, 7).
- **Builds on:** ADR-0010 (lumped thermal networks, enthalpy as state),
  ADR-0013 (chem kinetics form, `C(gr)` carbon), ADR-0018 (packs + validator),
  ADR-0046 (one compound-convex solid; a cut is a message), ADR-0056 (one
  material law per id from pack data), ADR-0057/0059 (spec is truth, fragments
  own their cells, cut messages follow revision).
- **Evidence:** `crates/creeer_materials/src/reaction_tests.rs`,
  `crates/creeer_sim/src/heat_state_tests.rs`, save v25 fixture
  (`save/v25_tests.rs`), `creeer_tools validate` clean (20 materials).

## Prior work

The survey is `docs/research/g3-fire-and-heat.md` §3 (games) and §4 (this
engine), written for this milestone; the load-bearing rows for steps 0-1:

| Source | What it does | For Creëer |
|---|---|---|
| SINDA/TRNSYS lumped thermal networks (ADR-0010) | Nodes + links, enthalpy state, backward Euler, ledger closes to rounding | **Taken verbatim.** Step 1 builds one small island per solid with the existing `creeer_thermal::Network` (`add_mass`, `Link::{Conduction,Convection,Radiation,Conductance}`, `receive`); no new solver. |
| `creeer_sim::heat::MemberHeat` (in-tree) | A structure's members as mass nodes, fixed fire node, `follow_splits` keeps every joule | **Pattern taken, code not reused.** MemberHeat serves client-sandbox structures only; solids get their own lump builder over the same network API (the research's recommendation). |
| FAO Forestry Paper 41, ch. 4 Table 4 + ch. 10 | Char yield vs final temperature (42/33/30 % at 300/500/700 °C), charcoal HHV 29.9-35.6 MJ/kg, stored-moisture reabsorption 5-15 % | **Taken as the step-0 fits** for every wood row and `charcoal_wood`; sources in-row. |
| Levenspiel shrinking-core / `creeer_chem::kinetics` | Arrhenius rate `A T^beta exp(-Ea/RT)`, product-layer diffusivity | **Form taken for row data** (`oxidation: (a, beta, activation)`); the rate law itself is step 2's fit. Char is `C(gr)` (research Q4). |
| Vintage Story / Minecraft fuel tiers | A fuel has a fixed burn temperature or smelt count | **Rejected** (research §2.6): temperature is never prescribed; rows carry energy and kinetics, temperature emerges in step 3. |

## Decision

**Step 0 — data rows + validator (no behaviour).** Two optional pack blocks on
any engineering material (`crates/creeer_materials/src/reaction.rs`):

- `reaction`: dry elemental composition (C/H/O/N/ash mass fractions), HHV/LHV
  (J/kg dry), signed heat of pyrolysis, pyrolysis onset and ignition-surface
  temperatures, char-yield table vs temperature (FAO Table 4 for woods), char
  oxidation Arrhenius `(a [m/s], beta, activation [J/mol])`, ash-layer
  diffusivity (m²/s), volatile proxy composition (CO/CO2/H2O/H2/CH4/N2 mass
  fractions — a stand-in for the whole volatile stream, tars included), born
  moisture (kg/kg dry) and born char fraction.
- `refractory`: service-limit temperature, thermal-shock gradient (K across a
  two-node split), optional quartz inversion `(573 °C, ΔV/V 0.01)`.

Validator (at build, so `creeer_tools validate` and every load share it):
fractions in [0, 1] and summing to 1 (composition and proxy); yield points
rising in temperature, fractions in [0, 1], non-increasing in temperature;
heating values, oxidation `a` and diffusivity positive, activation
non-negative; born moisture non-negative, born char in [0, 1]; onset below the
service limit when both exist; ignition surface at or above onset; and the
element closure at 500 °C — in = char yield (pure C) + volatiles × proxy + ash
to 0.01 kg/kg per element, species fractions derived from the standard atomic
weights in `creeer_materials::elements`, nothing fitted in code. Shipped rows
close to ≤1e-4 kg/kg. Rows: `reaction` on `spruce_c24`, `spruce_green`,
`pine_green`, `birch_green`, `oak_green` (one softwood fit, born moisture per
row: 0.12 seasoned, 1.15/1.0/0.75/0.70 green); new `charcoal_wood` (84 % fixed
C, HHV 32 MJ/kg), `clay_unfired`, `clay_fired`, `fireclay`; `refractory` on
granite (service 1215 °C = solidus, quartz inversion) and the clays/charcoal.
Friction self-pairs added for the four new materials (the validator requires
one per material). A made-up fuel in the law-2 pack loads and interpolates
with no code naming it.

**Step 1 — heat state on solids.** `SolidBody` gains `heat: SolidHeat`
(`crates/creeer_sim/src/heat_state.rs`): surface-shell and core temperatures
(K), moisture (kg/kg dry), charred fraction. It rides the spec (trailing field,
save v25 / protocol 47; older payloads decode cold — the one migration site in
`solid/spec_codec.rs`), so a hot solid stays hot across save/load bit for bit
and replicates at ~32 bytes per spec. Intensive by design: cuts keep the state
on what remains (the removed mass carries its enthalpy out, booked in tests to
1e-9), severed fragments inherit it unchanged in
`components_with_law` (`solid/bonds.rs`), so `commit_solid` needs no hook.
Born state comes from the row (`SolidHeat::born`): promotion in
`world/solids.rs` sets it from the material row when the server has one
(granite-quarry pieces and standing stems keep cold/dry until a row is
resolved there — Limits).

`heat_state::Lump` builds the research step-1 island on demand: one enthalpy
node, or two (surface shell = outer 25 % of the mass, core = rest, conduction
between) when the smallest extent exceeds 0.08 m (a labelled modelling
threshold, not material data); exterior area from the cells (all faces less
twice each shared face); still-air convection correlation + radiation at the
row's emissivity, or a stated conductance. `sync_into` writes temperatures
back; moisture/char are untouched (chemistry is step 2). Per-hearth caching
and beside-tick stepping land with step 2 when a heat source exists to step
against — until then ambient state is exact, and the server tick gains no
work. `Bulk` gains the owed `Bulk::of(material, mass, temperature_k)`
constructor (specific heat read from the row at that temperature); its
fractions ride composition until step 2 (below).

Save **25** and protocol **47** (this branch's base already held save 24 /
protocol 46 from `g3`; W3-7 takes its own next number in parallel and the lead
renumbers). Fixture references regenerated by the established tool
(`write_decoded_references`); new v25 fixture (hot part solid) plus a v24-reads-cold test.

## Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Volatile proxy solved exactly for 4 unknowns | The mass row is the element-sum identity: the system is singular (2 DOF free). Fitted with two chosen fractions (CH₄, H₂) per row; closures ≤1e-4 kg/kg | Chosen fractions stand as the fitted proxy; the validator's 0.01 kg/kg band absorbs the fit freedom and still refuses gross breaks (test swaps CO↔H₂O) |
| Shell/core conduction path `thickness/6` | 0.47×thickness is the concentric centroid distance (shell centroid ~0.94 half-thickness). `/6` gave 144 °C, corrected geometry 145 °C — conduction was never the bottleneck (wood k = 0.13) | Geometry corrected anyway (it is the honest number); the test failure was elsewhere (next row) |
| Appendix B.8 band (surface 250-350 °C at 60 s) applied to the lump node | Measured shell average 145 °C. B.8 is the analytic *skin* temperature (semi-infinite): diffusion depth √(αt) ≈ 3.5 mm in 60 s, so the skin (~300 °C analytic) and the 25 %-shell average (~20 mm deep) are different quantities; an energy integral (εσA radiative in ≈26 kW falling, shell capacity ≈14 kJ/K) independently gives ~140 °C | Band corrected to the shell-average quantity with the derivation in the test comment; model kept as the research specifies (25 % shell). Recorded here so step 3+ does not "fix" the lump to match skin temperatures |
| Moisture/char fields on `Bulk` | `felling.rs` (owned by W3-7 in parallel, off-limits here) builds `Bulk` by full literal; new fields would break its compilation | **Rejected for this step.** `Bulk::of` lands; bulk fractions ride composition (charcoal fines are a composition entry) until the felling owner migrates the literal |
| Per-entity lump registry stepped in the server tick now | No heat source reaches a solid before step 2, so stepping ambient lumps changes nothing and spends tick budget | Deferred to step 2 (registry = cached `Lump`s by entity, stepped beside ticks); state + builder land now, tested headless |

## Validation

- `reaction_tests`: shipped rows load (20 materials, charcoal/clay/fireclay
  present, granite inversion); yield interpolates linearly, constant beyond;
  broken rows refused (composition sum, rising yield, proxy sum, element
  balance, negative oxidation rate, born fraction, onset ≥ service) both
  struct-level and through `MaterialTable::parse`.
- `heat_state_tests`: born state from rows (charcoal 0.10 moisture / 0.84
  charred, green spruce 1.15); cooling vs analytic exponential (τ = 100 s,
  200 s: within 2 K, ledger imbalance < 1e-9); hot-surroundings log heats
  surface-first per the corrected band above; sever keeps mass and enthalpy
  to 1e-9 with fragments inheriting the state; a plane cut books removed mass
  and its enthalpy to rounding; spec round-trips the state; `Bulk::of` reads
  cp from the row and merging conserves the weighted temperature.
- `creeer_tools validate`: 0 errors (2 pre-existing NASA species warnings).
  `--play-bench fell/knap` complete (0 trees felled in-window as base, 1 flake);
  server-tick deltas at p50 scale were not separable from parallel-agent load
  on this machine (see Cost).
- `cargo xtask fast` green at the final commit (see AGENT_REPORT).

## Cost

No per-tick work added: the state is a 32-byte `Copy` struct on the spec,
fragments inherit it in O(1), and born-state lookup is one table get at
promotion. `--play-bench fell` (6 s) baseline on this machine before the
change: server p50 0.46 ms, worst 32.09 ms (361 ticks). After: p50
1.01-1.25 ms, worst 55-90 ms across three runs — but the machine was saturated
by parallel agents throughout the after-runs (a `creeer_server` test at
1301 CPU-s and a live `rustc` concurrent), so sub-millisecond p50 deltas are
load noise, not signal; the worst ticks are setup/snapshot spikes present at
base too. The structural argument is the diff: no tick-path code changed
except promotion-time lookup and +32 bytes per encoded spec.

## Limits

Each also in `docs/future-improvements.md` (Heat, electricity, drivetrains):

- Nothing heats or cools a solid in play yet: `Lump` stepping, per-entity
  caching beside the tick, and all reaction rates are steps 2+; a solid's
  temperature today only changes by being born, severed or cut.
- Born moisture/char are set at promotion where a material row resolves
  (world `solids.rs`); standing stems and rock pieces without a row stay
  cold/dry until their paths resolve one.
- `Bulk` carries no moisture/char fields (see Measured and rejected); packed
  density in `Bulk::of` is the solid density (no void fraction in data yet).
- Two-node geometry (0.08 m split, 25 % shell, concentric path) is a labelled
  approximation; thick-wall gradients and thermal-shock damage are step 7.
- Oxidation kinetics, heat of pyrolysis and ash diffusivity are fitted
  placeholders (flagged in-row) to be fitted against Levenspiel/FAO in step 2;
  species-level wood compositions are one shared softwood fit until then.

# ADR-0065: G3.2 steps 0-1 — reaction data, and heat state on solids

- **Status:** Accepted (merged to g3 2026-12-12; save v26, protocol 51 —
  renumbered from the branch's 25/47 at merge, fix-mech and bench-view having
  taken g3's 25/50 meanwhile).
  Implements steps 0 and 1 of `docs/research/g3-fire-and-heat.md` §8 only. No
  behaviour change in play: nothing heats, burns or cools a solid yet (steps 2+).
- **Merge note:** the S0 rows `charcoal`/`fired_clay` (already on g3) and this
  branch's `charcoal_wood`/`clay_fired` are kept distinct, values verbatim;
  canonical charcoal/clay grades are fitted in fire step 2 / metal S1.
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

## Addendum — FIX FIRST round 1 (2026-12-12)

`REVIEW.md` verdict FIX FIRST on the two commits above; this addendum records
the dispositions. Items 2, 3 and 7 are lead dispositions with no code this
round; items 1, 4, 5 and 6 are fixed. Save 25 / protocol 47 stand (item 7:
the lead renumbers at merge if a parallel branch took the same numbers).

**Item 1 (blocker) — one-node enthalpy is now exact.** A solid at or below
the 0.08 m two-node thickness whose surface and core temperatures differ was
booked at its surface temperature alone: the branch's own save-v25 fixture
(0.05 m charcoal, 900 K/500 K) booked 1,747,728 J instead of the
mass-weighted 883,728 J — 864 kJ invented (LAWS law 3). `enthalpy_joules`
now always books `m·(0.25·H(surface) + 0.75·H(core))`; the `two_node` flag
that selected the surface-only branch is deleted (thickness decides lump
node count, never bookkeeping — law 12, one path), and
`SolidHeat::mean_k(two_node)` is replaced by
`SolidHeat::enthalpy_mean_k(material)`. A one-node `Lump` is born at that
enthalpy-mean temperature, obtained by inverting the row's enthalpy curve
with the in-tree `creeer_thermal::Enthalpy::temperature` (ADR-0010's Newton
inverse; prior work taken verbatim, no new solver). The arithmetic mean
temperature was measured and rejected: granite's cp rises 790→1000 J/(kg·K)
between 20 and 500 °C, so its enthalpy mean for the 900/500 K state is
≈606 K, not 600 K, and only the inversion books the weighted enthalpy to
1e-9 over a varying cp as well as a constant one. `sync_into` documents the
intentional collapse: a one-node lump writes its single temperature to both
fields — the gradient is lost as information, its enthalpy is not. Thin
sever and cut closure (900 K/500 K, 0.05 m) now close against the
independent weighted expectation, not merely against themselves.

**Item 5 — the validator finite-sweeps every numeric field.**
`Reaction::check` now refuses any non-finite value before a single range or
ordering comparison: element fractions, volatile proxy fractions, heating
values, heat of pyrolysis, pyrolysis onset, oxidation coefficients,
activation, ash diffusivity, born moisture/char, the ignition surface, the
service limit argument and every yield point (temperature and fraction) are
each `is_finite`-checked; the volatile proxy additionally uses the range
`contains` pattern (which rejects NaN) instead of `< 0`. Because the sweep
runs first, the ignition/onset, onset/service and element-closure
comparisons that follow run in plain form on values that cannot be NaN
(negated forms were tried first and the gate's clippy refused them:
`neg_cmp_op_on_partial_ord`). `Refractory::check` likewise
rejects non-finite (+inf used to pass `> 0`) service limits, shock gradients
and inversion values. A RON `NaN` volatile fraction — which the RON reader
accepts as a float — is now refused through the real load path
(`MaterialTable::parse` → build → check), proven by test.

**Item 4 — one decomposition truth per row.** The shipped woods carried both
`decomposes: 300 °C` and a reaction onset of 280 °C, and nothing consumed
either (no production caller of `decomposes` or of the fallback accessor
existed — grep-verified). Choice recorded here: **where a reaction row
exists, its pyrolysis onset is the truth and `decomposes` must be absent**;
the validator refuses a row carrying both, whatever the values. The five
shipped wood rows and the law-2 invented wood drop their duplicate
`decomposes` (rows without a reaction — spruce bast, glass, hand, unfired
clay, the example oak — keep theirs as their sole truth), and the
caller-less `Material::pyrolysis_onset()` accessor is deleted rather than
kept as a second statement of the choice. No code or test expectation of
300 °C for a reaction wood existed to update (grep-verified; the 300 °C
figure was the old rounded shorthand beside FAO's 270–280 °C exothermic
onset, research §2.1); the research document's historical mention stands.

**Item 6 — data honesty.** (a) `charcoal_wood`'s refractory block (600 °C
service limit) is removed: charcoal is fuel, not an enclosure wall, and no
consumer of `refractory` exists outside the validator and tests
(grep-verified); a test asserts the row now carries none and still loads.
(b) No new fits were invented this round: `birch_green` and `oak_green`
carry in-row comments and `sources` text flagging that their reaction is
the softwood fit re-used verbatim (only born moisture is species-specific),
an estimate pending the step-2 species fit; granite's 300 K shock gradient
is flagged in-row and in `sources` as unsourced, pending a source or fit at
step 7. Both are carried in `docs/future-improvements.md` (Heat).

**Item 2 — confirmed accepted deferral.** `heat_state::Lump` and `Bulk::of`
have zero production callers: no heat source reaches a solid before step 2,
so there is nothing to step or build in the tick yet, and wiring belongs to
the step-2 owner (`g3-heat-fuel`). This round adds no tick stepping.

**Item 3 — accepted, no code.** Born moisture/char are set only where a
material row resolves at promotion; standing stems and terrain-rock pieces
stay cold/dry. That is other tracks' creation paths; the
`docs/future-improvements.md` entry stands.

**Round 2 (REVIEW-2 items 1 and 4).** Item 1: the built-part sever in the
server (`building_cut::split_solid_at`) built both fragments with
`SolidBody::from_cells` and copied `pith` but not `heat`, resetting a hot
part solid to cold/dry in play and bypassing the `solid/bonds.rs`
inheritance the item-1 fix relies on. Both fragments now copy
`solid.heat` exactly as `pith` is copied (one path, law 12): heat is
intensive, so mass and enthalpy close by mass (test: 900 K/500 K,
moisture 0.30, char 0.20 parent; fragment states equal, summed
`enthalpy_joules` closes to 1e-9). Audit of every other `from_cells`
fragment birth: `components_with_law` already copies heat; cuts keep heat
on what remains; `PartSolid::from_saved` restores it via the spec;
`split_for_piece` clones the part (heat included); the
`refresh_hull_halves` sub-solid is throwaway hull geometry rebuilt per
blow and never persisted, so heat is irrelevant there; remaining
`from_cells` sites are test constructions. Item 4: built part solids are
now born from their material row like promoted pieces — `PartSolid::born`
takes the born heat state, set at both production births
(`born_part_solid` from the resolved wood row, `rebuild_part_solids` from
the row it already resolves), mirroring the promotion hook in
`world/solids.rs`. `from_saved` is unaffected (saved heat restores via
spec). The `docs/future-improvements.md` born-state entry now records
built parts as born-from-row, with the standing-stem/terrain remainder
standing.

## Addendum — Step 2: single-lump fuel chemistry (2026-12-13, agent/g3-heat-fuel)

Research §8 step 2 / §5.2 rates 1-3 and 5, on branch `agent/g3-heat-fuel`
(base g3 `a3f5332e`, save v26 / protocol 51 — **no save or protocol change
in this slice**: the state already rides the spec from step 1). Nothing is
wired to the server tick, and there is no gas lump, enclosure, draft or
bellows here (step 3 owns those): one lump steps against an explicit
environment, headless, with every ledger closing per step.

### Decision and API

New `crates/creeer_sim/src/fuel.rs` (+ `fuel/step.rs` for the step method,
the 400-line limit; `fuel_tests.rs`). `heat_state.rs` is unchanged.

- `FuelLump::new(mass_kg, &SolidHeat, &Material, radius_m)` /
  `from_solid(&SolidBody, &Material, radius_m)`: partitions dry matter as
  virgin + char (the `charred` fraction) + water, separated ash starting
  at zero (ash inside virgin leaves only as pyrolysis separates it);
  temperature is the state's enthalpy mean (the step-1 one-node collapse),
  peak temperature starts there (the yield severity).
- `FuelLump::step(&mut self, &Reaction, &FuelEnvironment, dt) ->
  StepOutput`, the row passed in (no table scan, no per-step allocation:
  the row's enthalpy curve is built once at construction). Operator
  split, stated in code: external heat + drying, then pyrolysis, then
  char oxidation.
  - Drying (§5.2.1): paid from the step's external heat,
    `dm = min(water, Q_ext / L_eff)`, `L_eff = 2.44 MJ/kg + cp_water *
    max(0, 373.15 - T)` (water constants, universal). No kinetic cap:
    no row field carries one (see Limits).
  - Pyrolysis (§5.2.2): first-order Arrhenius on virgin dry mass,
    `δ = m(1-exp(-k dt))`, gated at the row onset, `k = A exp(-Ea/RT)`
    with labelled fitted process constants `A = 2.9e10 /s`,
    `Ea = 180 kJ/mol` (rows carry onset and yield, no Arrhenius pair):
    the pair anchors `k(773 K) = 0.02 /s` (~50 s at 500 °C) inside the
    global-decomposition Ea band (research §3.2, Di Blasi 2008), which
    puts k at the 553 K onset near 3e-7 /s — the cliff is the Arrhenius
    law, the gate only forbids sub-onset rates. Yield `y(T_peak)` from
    the row table, telescoped: char from pyrolysis tracks
    `converted * y(peak)`, so a rising peak reclassifies made char to
    volatiles as carbon elements (secondary loss, no second heat book).
    Reaction heat is the row's signed heat of pyrolysis, never coded.
  - Char oxidation (§5.2.3/5): sim-side adapter over
    `creeer_chem::shrinking::Particle` (`FuelLump::oxidation_particle`:
    radius stated, molar density from the char inventory, surface
    velocity `a T^beta exp(-Ea/RT)` from the row, ash diffusivity the
    row's, b = 1). The adapter advances conversion by the analytic
    derivative of the particle's own `time_to` series (film + layer +
    reaction resistances differentiated), not by calling
    `Particle::convert` per step (measured-and-rejected below). Carbon
    leaves as CO2 (+O2 consumed, both reported); the charged heat is
    the universal C + O2 -> CO2 enthalpy (393.5 kJ/mol).
- `FuelEnvironment { bath_k, conductance_w_per_k, imposed_heat_w,
  oxygen_conc_mol_m3, film_m_s }`: everything environmental is explicit
  input (a bath link power `G*(T_bath-T)`, an imposed flux-times-area,
  surface oxygen concentration — 0 is inert — and the film coefficient,
  `INFINITY` for no film resistance). Step 3 states these from ports.
- `StepOutput`: `water_kg`, `latent_heat_j`, `dry_pyrolysed_kg`,
  `volatile_elements` (C/H/O/N kg, ash 0 — exact by difference:
  consumed virgin elements less char-as-pure-C less ash), 
  `volatile_species` (the row proxy split of the primary volatile mass,
  for step 3's gas lump), `char_delta_kg`, `ash_delta_kg`,
  `carbon_oxidised_kg`, `co2_kg`, `oxygen_consumed_kg`,
  `pyrolysis_heat_j` (into the lump, signed by the row),
  `oxidation_heat_j`, `external_heat_j`, `departing_sensible_j`
  (sensible carried out by solid-origin departing mass at the enthalpy
  it held when leaving) and temperatures. The sensible ledger is
  `dH = external + pyrolysis + oxidation - latent - departing`, closed
  by construction and re-derived independently in tests.
- Sync: `heat_state()` / `sync_into(&mut SolidBody)` write the single
  node temperature to both fields and the fractions on the current dry
  basis. Accessors for every mass part, `char_conversion()`,
  `sensible_joules()`, `equiv_radius(mass, density)`,
  `oxidation_surface(&Reaction, T)` complete the surface step 3 needs.

### Fitted row: `charcoal_wood` char oxidation

Was the step-0 placeholder `(3.5e6, 0, 180 kJ/mol)`, ash `2e-6 m2/s`
(shared with all woods). Now, `charcoal_wood` only (woods untouched):

| Field | Value | Basis |
|---|---|---|
| `oxidation_a` | `2.3e6` (m/s at beta 0) | Fitted: with the Ea below, the surface velocity crosses a forced-draft film coefficient (~0.02 m/s) near 950 K — reaction-controlled smoulder at an idle bed (600-800 °C, research §2.6), film/layer-controlled under blast (1100-1300 °C), where §2.6's oxygen ceiling, not kinetics, caps the burn |
| `oxidation_beta` | `0.0` | No temperature exponent in the fit (the crossover is set by Ea and A alone) |
| `oxidation_activation` | `150 kJ/mol` | Mid-band of global char-combustion activation energies (~120-180 kJ/mol in the char literature surveyed at research §3.2) |
| `ash_diffusivity` | `1e-4 m2/s` | Effective O2 diffusivity through cracked porous ash/char near 1200 K: molecular O2 diffusivity there is ~2.2e-4 m2/s (2e-5 at 298 K scaled by T^1.75), times a porosity/tortuosity factor ~0.45. First-principles estimate, flagged effective |

In-row comment and `sources` updated. The step-0 placeholder's layer
time for a centimetre lump was tens of hours at bed temperature (the
2e-6 value is a dense-solid diffusivity, not a cracked ash shell's);
the fitted pair puts a 50 g lump at 1000 °C in pure oxygen at roughly
40 % conversion in 10 min (test below), the right order against §2.6
bed burn rates aggregated over many lumps.

### Measured (fuel_tests, release)

- 1 kg oven-dry spruce_c24 proxy, inert 500 °C bath (G = 30 W/K,
  dt 0.1 s, 600 s): **char yield 32.0 %** of dry mass (band 30-36 %,
  FAO 33 % at 500 °C; the lump's peak overshoots the bath slightly on
  pyrolysis's own exothermic row heat), virgin left <0.01 %, element
  ledger (C/H/O/N/ash) and mass ledger ≤1e-9 relative, energy ledger
  imbalance 3e-15 relative.
- Wet vs dry at the same imposed 1000 W, onset = time to 5 % of dry
  mass pyrolysed: dry **655 s**, wet (100 % mdb) **3430 s, ratio 5.24**
  (band ≥2×).
- Char oxidation: fully charred 50 g `charcoal_wood` lump, 1000 °C,
  pure-O2 stream at 1 atm (9.57 mol/m3), film 0.02 m/s, 600 s:
  stepped conversion **0.3735** vs Levenspiel closed form
  (`Particle::convert` on the adapter's particle) **0.3726 — 0.24 %
  relative** (band ±30 %); CO2/O2 stoichiometry and energy ledger
  ≤1e-9 relative; lump temperature peak ~1308 K under the stated
  20 W/K bath link (no runaway).
- Sign flip: identical lumps one 10 s step at 500 °C adiabatic, row
  heat of pyrolysis negated in a test copy: booked pyrolysis heats are
  exact opposites and the sensible gap equals their spread to ≤1e-9 —
  the heat is data, not code.
- Sync: a wet lump dried/pyrolysed in the bath reads back a valid
  `SolidHeat` (moisture <1 % mdb, charred >0.2).

### Flake heat inheritance (step-0/1 review minor, landed here)

The chip flake in `crates/creeer_server/src/world/contact_work.rs`
(was born cold from `SolidBody::from_base`) now inherits
`flake.heat = solid.heat` before insertion. Heat state is intensive:
copying it scales the carried enthalpy (`heat_state::enthalpy_joules`)
by the flake's mass share exactly, and the parent keeps its state (the
cut already removed the flake's mass — sever bookkeeping of step 1).
Test beside the contact-work tests in
`contact_work_flake_tests.rs` (own file: `contact_work_tests.rs` sits
at the 400-line limit): a hot (900/600 K, moisture 0.2, charred 0.1)
chert lump struck by a hammerstone head loses a flake solid; flake and
parent both read the hot state, and mass + enthalpy (booked on
granite's varying-cp row) close at **relative 0** in the measured run
(10.890855 kg -> 10.871900 + 0.018955). No future-improvements Heat row
existed for this minor, so none is struck; the ADR record is this note.

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Advance char conversion by calling `Particle::convert` each step | Its fixed 60-iteration bisection of `time_to` (pow + cbrt per iteration) is ~2 orders over this slice's ~200 flop/lump/step analytic budget (research §8 step 2), for the same series-resistance model | **Rejected for the per-step path.** The adapter differentiates the same three closed-form times (`dX/dt = 1/(dt/dX)`, a few operations); the test then proves the stepped path against `Particle::convert` itself (0.24 % at the reference). `creeer_chem` untouched |
| Book volatile elements from the row proxy species fractions | The shipped proxy is a rounded 3-decimal fit: its element closure at 500 °C is ~9e-5 kg/kg (validator band 0.01), so a proxy-booked ledger cannot close at 1e-9 | **Rejected for the ledger.** `volatile_elements` books by difference (exact); the proxy survives as `volatile_species` for step 3's gas split, where its rounding is inside that lump's stated bands |
| Instantaneous yield `y(T_now)` per increment instead of `y(T_peak)` telescoped | In a ramped heat-up the blended yield then depends on the path's step sizes near onset, not on the severity the lump reached (research §5.2.2 defines yield by peak) | **Rejected.** Char tracks `converted * y(peak)`; a rising peak moves made char to volatiles as carbon, keeping the 500 °C bath at its table yield regardless of heat-up path |
| Drying kinetic cap `k_dry(T) * m_water` (§5.2.1 second term) | No row field carries a drying coefficient, and inventing one in code would be an unlabelled material constant (LAWS 2) | **Deferred, stated:** heat-flux cap only. Carried in future-improvements (Heat) as a row-field fit when a drying datum is sourced |

### Limits (also in docs/future-improvements.md, Heat)

- One-node chemistry: pyrolysis and oxidation run at the enthalpy-mean
  temperature. Surface-first fronts on two-node lumps (research §5.2.2)
  belong to step 3's registry, which owns the `heat_state::Lump`
  links; this slice's sync collapses the gradient by enthalpy, losing
  the distribution as step 1 documents.
- Born char is booked as pure carbon at the `charred` fraction (Q4):
  a `charcoal_wood` lump's char inventory therefore reads its fixed-
  carbon share as carbon mass, its residual volatiles as virgin fuel
  of row composition. Stated approximation, same as the row's closure.
- Wood rows keep the step-0 placeholder oxidation/ash values (only
  `charcoal_wood` was fitted here): a wood lump's own char oxidises at
  placeholder rates until its row is fitted; clamp charcoal (the
  `charcoal_wood` material from step 3's creation path) reads the
  fitted row. Heat of pyrolysis (-0.3 MJ/kg woods) remains the step-0
  estimate; per-species pyrolysis Arrhenius pairs remain the labelled
  process constants above until rows carry them.
- Char particle geometry is a stated equivalent sphere (radius input);
  the molar density freezes at construction (or first char formation).
  Product-layer growth past the ash the lump started with is the
  Levenspiel term as coded in chem, unchanged.
- Oxygen is not depleted by the lump (a stated stream concentration);
  depletion is the gas lump's book (step 3). Product sensible enthalpy
  leaves at the lump's row-curve enthalpy (step 3 recomputes gas cp).

### Cost

No tick work added (no production caller yet, by design). Per step:
one Arrhenius exp pair for pyrolysis, one for the surface velocity,
two powers for the shrinking derivative, the yield partition over the
row's four points (passed in, no scan of anything larger), and the
enthalpy-curve evaluations (stored `Arc<Enthalpy>`, no allocation).
That is the research's analytic budget (~200 flops/lump/step at
10 Hz) in kind; the fuel tests step 6000-step runs in milliseconds.
The 5 ms tick budget is untouched because nothing calls this yet.

### What step 3 inherits

`FuelLump` + `FuelEnvironment` + `StepOutput` as the lump interface:
the hearth registry states bath/conductance from its thermal links,
imposed flux from port/radiation geometry, oxygen concentration and
film coefficient from the gas lump and jet correlation, and books
`volatile_elements`/`co2_kg` into the parcel and reaction heats into
its island. The lump's own mass/element books are already exact, so
step 3's carbon balance (§8 step 3 test) starts from a closed input.
Canonical charcoal grade (S0 `charcoal` vs `charcoal_wood`) stays the
lead's call at the step-2/S1 merge — recommendation recorded in the
branch report, rows untouched here.

## Addendum — Fix round 1 (2026-12-13, REVIEW.md verdict FIX FIRST)

Items 1, 2, 4 (blocker + minors) fixed; item 3 (flake tolerance) tightened;
minors 3, 4, 6 dispositioned below without expanding the slice. No
save/protocol change, no tick wiring. Tests for items 1 and 4 were written
first and run red on the pre-fix HEAD (`c65334c3`); the red numbers are in
the measured-and-rejected row and the branch report.

**Item 1 (blocker) — char molar density is now computed from the current
char state every step, never frozen.** `FuelLump::molar_density_now` =
`char_ref_kg / M_C / V_sphere(radius)`, evaluated inside
`oxidation_particle` on each oxidation step (arithmetic only; the stored
field and `ensure_molar_density` are deleted). Why this definition: in the
shrinking-core derivation `density` is moles of solid reactant per particle
volume, and the particle's carbon inventory is exactly `char_ref_kg` (born
char + pyrolysis production − secondary loss) — so a fully pyrolysed lump and
a born-char lump at the same char mass and radius carry the same density by
construction, at any step size. The born-char path is unchanged where it
matters: a pure born-char lump's `char_ref_kg` is constant under oxidation
(oxidation draws down present char, not the reference), so its density and
its measured result are identical to the pre-fix code (existing test:
stepped 0.3735 vs closed form 0.3726, rel 0.25 %, before and after).
New `fuel_tests2` sequence tests (500 °C phase with air-strength oxygen
present while char forms — at the correct density its layer time is ~1e6 s,
so pyrolysis is inert for ledger purposes, but it is the step-3 hearth path
where char and oxygen coexist): phase-1 yield 32.0 % (band 30-36 %);
pyrolysed-char conversion at 600 s **0.0496** vs born-char twin at the same
char mass/radius **0.0475 (4.4 % relative**, band ±30 %, absolute band
0.02-0.09); dt pair (pyrolysis dt 0.1 s vs 1.0 s, oxidation dt fixed) yields
0.3199/0.3213 kg, conversions **0.0496/0.0493 (0.6 % relative**, band 5 %);
mass/element/energy ledgers ≤1e-9 throughout. Twin construction note: the
twin is a fully charred lump of mass equal to the achieved char mass at the
same radius (the same-char-mass invariant above). A 1 kg twin with
`charred = yield` was measured first at 31.2 % apart — its 0.68 kg of virgin
fuel pyrolyses during the oxidation phase and it ends with ~1.9x the carbon
inventory (plus the pyrolysed lump's peak-severity secondary loss on heat-up
to 1000 °C), i.e. a genuinely different particle, not a density difference.

**Item 2 — reaction-controlled regime added; no refit needed.** At 650 °C
with a 0.2 m/s film (pure O2, 1 atm), the fitted row's surface velocity is
0.0075 m/s against resistance times film/layer/reaction =
71/2980/5672 s: the cumulative reaction-time share at the check conversion
is **0.86**. Stepped conversion at 600 s **0.2558** vs Levenspiel closed
form **0.2478 (3.2 % relative**, band ±30 %; absolute band 0.12-0.45 on the
closed form), energy ledger ≤1e-9. A/Ea errors now move this number order-
for-order (a 10x A error puts the closed form outside its band), where at
the 1000 °C reference the reaction share is 0.9 %. The shipped
`charcoal_wood` row passes both regimes, so no refit was made.

**Item 4 — adapter contract:** `oxidation_particle` panics with
"no char to oxidise" when the lump has no char inventory, instead of
handing chem a zero-density particle that converts to 1.0 from nothing.
All callers grepped: the internal step (guarded by its char check) and the
tests; the virgin-lump test is `#[should_panic]` and was red on HEAD
("test did not panic as expected").

**Item 3 — flake tolerance tightened** from 1e-6 to the 1e-9 house pattern
(measured relative mass and enthalpy both 0). No behaviour change in
`contact_work.rs`.

### Measured and rejected (fix round 1)

| Experiment | Measurement | Verdict |
|---|---|---|
| Frozen molar density (pre-fix HEAD): set once from `char_ref` at the first oxygen-bearing step | Pyrolyse-then-oxidise test red: phase-1 char yield **0.0000 kg** (all char burnt as formed), conversion **1.0000** at 600 s in both dt arms (saturation masked the relative dt diff; the absolute 0.02-0.09 band fails both arms). First char in an ambient-start heat-up forms at ~3e-8 kg, so the frozen density was orders below the born-char value | **Rejected and deleted** (field + `ensure_molar_density` gone); density is recomputed from current char state per step |
| Literal 1 kg twin with `charred = achieved yield` for the born-char comparison | **31.2 %** apart at 600 s under the correct density: twin's virgin fraction pyrolyses in-phase (inventory 0.49 kg vs pyrolysed lump's ~0.28 kg after peak-severity secondary loss) | **Rejected as the twin construction**; twin built at the same char mass/radius per the invariant (4.4 % apart) |
| Density from present char (`char_kg`) instead of the reference inventory | Born twin's density would still ramp as its virgin pyrolyses, and a partly oxidised lump's density would fall as it burns — but the shrinking core's outer particle does not shrink with conversion (that is the ash shell's volume) | **Rejected**: `char_ref_kg` (inventory ever present, less secondary) is the particle's carbon density; present char falling is the conversion, not the density |

### Deferred minors (tracked, not fixed here)

- **Minor 3** (pyrolysis A/Ea as labelled code constants vs LAWS 2): accepted
  tracked debt. The future-improvements fuel-kinetics row states it
  accurately ("per-species pyrolysis Arrhenius (labelled code process
  constants until rows carry them)" + "source … per-species pyrolysis pairs
  as row fields"); verified this round, no edit needed. Row fields are later
  schema work, not this slice.
- **Minor 4** (crumbled grit/`Bulk` laid cold at 288.15 K by `lay_bulk` in
  `contact_work.rs`, regardless of parent heat): out of this slice (the flake
  solid was item 3's scope). Step 3 inherits it: when the hearth path lays
  grit from a hot solid, that enthalpy must be booked or the ledger opens.
- **Minor 6** (drying disclosed limits): the latent constant 2.44 MJ/kg is
  the room-temperature value used also above boiling (~8 % over the
  2.26 MJ/kg at 100 °C), and drying is paid only from the step's external
  heat, so reaction-heat drying lags a step and an adiabatic wet lump never
  dries. Deferred to step-3/drying-row work; existing drying bands unchanged.

Tests live in `fuel_tests2.rs` (split from `fuel_tests.rs` for the 400-line
limit; shared helpers now `pub(crate)`). `creeer_chem` remains untouched —
the adapter stays sim-side.

## Addendum — Step 3 spike: gas lump + airflow sweep (2026-12-13, agent/g3-heat-hearth)

Step 2 gave one fuel lump stepping against a stated environment; step 3
closes the loop headless: `hearth::Hearth` steps fuel lumps against one
well-mixed gas parcel (§5.3) — air in through stated ports, oxygen depleted
by the bed, steam/volatiles/oxidation booked into the gas without double
counting (oxidation heat stays in the solid), parcel reaction, then
radiation/wall losses out. No tick caller, registry, bellows or save number
(this slice); the rig is the sim tests, like step 2. Prior work is the
research survey (`docs/research/g3-fire-and-heat.md` §3/§5.3, NASA CEA
parcel method after Gordon & McBride RP-1311); the packed-bed film law is
Wakao–Kaguei via Incropera (below). Superseded note (item 8): the step-2
Limits line "the molar density freezes at construction" is superseded by
the fix-round addendum above (density recomputed from current char state).

**Rig (all stated in `hearth_tests.rs`, sources pinned there):** 20 born-char
`charcoal_wood` lumps × 50 g by the step-2 construction (`charred = 1`,
moisture 0, equivalent-sphere radius 0.0421 m at the row density 160 kg/m3),
1.0 kg bed lit at a stated 950 K start (kindling phase not modelled; below
the zero-flow 700 °C bound so that arm must earn its smoulder by cooling);
Ø0.15 m forge hearth (research §2.2 scale) — bed cross-section for the
superficial velocity and exposed radiating surface both that Ø0.15 m top,
ε = 0.95 from the row; wall conductance 1.0 W/K (clay k·A/L, §2.4/B.3); gas
volume 0.02 m3 (cavity + hood/flue base) at 101325 Pa, ambient 293.15 K,
air O2 mole fraction 0.21 (rest N2, Ar lumped). Airflow is stated
volumetrically at ambient conditions in the rig (the `Port`/orifice law of
§5.5 is implemented and tested against B.4; step 4 drives it from geometry).
Film and bed↔gas convection come from one stated correlation set, not fitted
constants: Wakao–Kaguei packed-bed `Sh = 2 + 1.1 Re^0.6 Sc^(1/3)` on
superficial velocity and particle diameter (air ν(T), D_O2(T) from their
293 K Incropera values scaled T^1.7/T^1.75), heat/mass analogy (Le ≈ 1,
stated) for the bed link. Losses are booked joules per step: bed radiation
`εσA_exp(T^4 − T_amb^4)` (carried into the lump step as imposed heat), the
bed↔gas link, and gas wall loss `U(T_gas − T_amb)`.

**Measured sweep (shipped parcel path, 600 s at dt 0.1 s, release):**

| Airflow | Peak bed | Peak gas | Final bed | Char left | Cost |
|---|---|---|---|---|---|
| 0 L/min | 677 °C | 217 °C | 434 °C | 0.998 kg | 14.7 µs/step |
| 100 L/min | 938 °C | 742 °C | 935 °C | 0.923 kg | 16.1 µs/step |
| 300 L/min | 1135 °C | 865 °C | 997 °C | 0.838 kg | 15.9 µs/step |
| 600 L/min | 677 °C | 453 °C | 35 °C | 0.993 kg | 11.2 µs/step |
| 900 L/min | 677 °C | 427 °C | 23 °C | 0.997 kg | 10.8 µs/step |

Binding shape (§2.6/§8 step 3) holds: <700 °C at zero flow, peak 1135 °C in
the 1050–1350 °C band at 300 L/min (the sampled flow in the 200–400 window),
≥80 K fall by 900 L/min. Honest qualification for the lead: the 600/900 arms
**quench without igniting** (peak = the 950 K start) rather than cooling
gradually from a lit peak as the §2.6 table sketches — at high flow the
well-mixed parcel's cold inflow makes the bed↔gas link a stronger sink than
oxidation heat at the stated start, before thermal feedback engages. The
binding asserts pass (the fall is real, emergent, and larger than 80 K), but
the cliff between 300 and 600 is a threshold property of the one-parcel
mixing (§5.6's stated lumping), not a measured gradual over-blown curve; a
lit-bed start above the zero-flow bound is rigged out by the <700 °C arm.
Recorded here rather than tuned away: no constant was fitted to any band.

Ledgers on the 300 L/min arm (600 s): carbon closes every checked step
(initial 83.257 mol = solid 69.750 + gas 0.074 + exhaust 13.433 mol, rel
≤1e-9); energy closes at rel 9e-13 (≤1e-6) over named terms only — air in,
exhaust out, bed radiation, wall loss, and the transfer correction. The
correction is defined, not a residual: per lump it is
`(pyrolysis+oxidation heat − latent − departing sensible)` from the solid's
own book plus the chem-enthalpy parcel net (CO2/steam/volatiles in at lump
temperature, O2 debited at gas temperature) — the enthalpy-basis difference
between the row curve (sensible only) and the chem species enthalpies
(formation included), computed from both sides independently. dt check:
peak beds 1407.2 K (dt 0.05) vs 1410.7 K (dt 0.2) at 300 L/min, 0.25 % (band
5 %). Depletion: per-lump burn over 600 s at 300 L/min falls from 0.00979 kg
(12 lumps) to 0.00745 kg (24 lumps on the same parcel, −24 %); minimum gas
O2 mole fraction 0.072 at 300 L/min, 0.050 at 100, 0.185 at 900 (inflow
0.21) — the lump no longer sees an infinite stream.

**Spike decision (research §5.3 rule: curve first, cost second).** Both
methods ran the identical rig (300 s arms; Reactor: constant-pressure BDF2,
restarted each step, CO/H2/CH4 oxidation + water-gas-shift global rates
sub-second above ~900 °C per §5.2 item 4/§5.3):

| Flow | Parcel peak bed | Reactor peak bed | Parcel µs/step | Reactor µs/step |
|---|---|---|---|---|
| 0 | 677 °C | 677 °C | 15.8 | 24.5 |
| 100 | 916 °C | 906 °C | 17.6 | 28.3 |
| 300 | 1135 °C | 1120 °C | 17.9 | 22.0 |
| 600 | 677 °C | 677 °C | 17.5 | 21.9 |
| 900 | 677 °C | 677 °C | 17.0 | 21.9 |

Curves match within 15 K at the peak and identically elsewhere; parcel is
~1.4× cheaper and its Hp enthalpy is pinned exactly by the post-reaction
temperature solve (the Reactor path had to inject parcels by hand around its
ledger). **Winner: parcel equilibrium** (`equilibrate(Fixed::Hp)` warm-started
per hearth). The Reactor path, the spike switch and the bench test were
deleted in the same branch (LAWS 12); the `Hearth::step` interface never
leaked the method. Shipped cost: mean ~15 µs/step for the 20-lump rig
(max 17.9 µs measured across arms); four hearths step in ~0.07 ms of a 10 Hz
budget, far inside the 5 ms tick — the §5.6 perf claim holds with two orders
of magnitude to spare at this rig size.

**Item 6 (secondary-loss telescoping) — decided (a): charge on reaction-heat
rises.** Failing test first (`fuel_tests2::reaction_heat_peak_rises_charge_the_secondary_loss`,
red on pre-fix code): adiabatic self-heated arm (row heat ×10, yield/onset
unchanged; shipped-row external arm as control) left char **0.2805 kg vs
converted·y(peak) 0.2500** at peak 5186 K, and the external arm 0.2939 vs
0.2500 at 1282 K — every reaction-heat rise was recorded in `peak_k` but
never charged, exactly the review's ~1028 K arithmetic (0.3201 vs 0.2909).
Fix (`fuel/step.rs` sub-step 4): at end of step, if temperature rose past
the pyrolysis-charged peak, book `converted·(y(peak)−y(now))` as volatile
carbon departing at the peak enthalpy (no second reaction heat), peak
recorded before the departure retarget. Post-fix both arms read **0.2500 vs
0.2500** (rel ≤1e-6), ledgers ≤1e-9. Physics consequence, recorded per
LAWS 12: the 500 °C oven rig's lump self-heats on the row's exotherm to a
~1036 K peak, so its yield legitimately moves **0.3201 → 0.2895 kg**
(= y(peak), not the isothermal FAO 0.33 at a held 500 °C) — the oven and
pyrolyse-then-oxidise tests now assert the peak-relative invariant plus a
0.27–0.32 band with this reason stated in-code, and the flipped-row test
asserts the ledger-consistent gap (its shipped arm now also departs
secondary sensible). No band was widened silently; each changed expectation
derives from y(peak) at the measured peak.

### Measured and rejected (step 3)

| Experiment | Measurement | Verdict |
|---|---|---|
| `Reactor` gas chemistry (spike) | Same §2.6 shape as parcel (peak 1120 vs 1135 °C at 300 L/min, quench at 600/900 both), 21.9–28.3 vs 15.8–17.9 µs/step; manual parcel injection bypasses its internal ledger | **Rejected and deleted** (path + bench test gone; numbers above) |
| Ø0.20 m rig, 950 K start | Quenches at dt 0.1/0.2 s (peak = start at every flow); ignites only at dt 0.05 s (1202 K) — rig sits on the ignition separatrix, dt check meaningless | **Rejected rig**; Ø0.15 m geometry (both arms then agree to 0.25 %) |
| 900 K lit start, Ø0.20 m | No flow ignites (peak 627 °C everywhere, char 0.599/0.600 kg) | **Rejected**; 950 K start adopted (still <700 °C, zero-flow arm cools from it) |
| Uncharged reaction-heat peak rises (pre-fix telescoping) | Self-heated char 0.2805 vs 0.2500 expected; oven rig 0.3201 vs y(peak) 0.2909 | **Rejected**; charged at end of step (above) |

### Limits (also in docs/future-improvements.md, Heat)

- One well-mixed parcel per volume (§5.6 lumping): inflow thermalises
  instantly, so the high-flow cold sink is overstated vs a bed with depth —
  the 600/900 quench cliff above is this limit made visible. Step 4's
  registry may want the bed's own gas pass-through split; not fitted here.
- Rig lumps are pure born char: the volatile-proxy booking (row fractions,
  validator-rounded) is implemented for virgin-bearing lumps, but exact
  1e-9 carbon closure is only claimed where the proxy is exact (pure char +
  steam + oxidation CO2); a virgin lump's carbon ledger closes to the
  proxy's rounding, as step 2 already documented for `volatile_species`.
- Operator split stated in `hearth/step.rs`: ports → lumps (one shared
  start-of-step environment, Jacobi) → booking → reaction → wall loss. The
  O2 debit clamps at what the parcel holds (seen only as it empties); the
  lump saw the start-of-step concentration. Exhaust displaces an equal
  number of moles (open volume, constant pressure); graphite never exhausts.
- Film/convection share one Wakao correlation with Le ≈ 1 analogy and
  T-scaled air properties; natural convection at zero flow is the Sh = 2
  stagnant limit only. Bed radiation uses the stated exposed top area
  (cavity approximation, §5.4) via imposed heat per lump.
- No registry, tick caller, bellows, wall nodes or save state (steps 4–9);
  drying stays heat-flux-capped with the labelled 2.44 MJ/kg (lead decision,
  tracked in future-improvements); crumbled-grit cold-born stays deferred
  to step 4. `creeer_chem`/`creeer_thermal` untouched.

### Cost

Parcel step at the rig: ~11–18 µs/step measured (20 fuel lumps + one
equilibrium + two enthalpy temperature solves), dominated by the equilibrium
Newton solve. Four hearths ≈ 0.07 ms per 10 Hz step ≪ 5 ms tick (§5.6
target met without threads/async). No tick work added (no caller yet).

### What step 4 inherits

`Hearth` + `HearthConfig` + `GasLump` + `Port`/orifice law: the registry
forms hearths from contact, measures port areas and exposed/bed areas from
geometry (replacing the rig's stated Ø0.15 m top), steps hearths beside the
tick, and books grit enthalpy from parent solids when it lays them. Wall
nodes (§5.4 links, step 7) replace the single stated wall conductance and
the cavity radiation shortcut; the transfer-correction bookkeeping carries
over unchanged, since it is defined against any solid-side row curve.

## Addendum — Step 5: hand chamber (generic variable-volume chamber) (2026-12-13, agent/g3-heat-bellows)

Research §8 step 5 / §6.1–6.4, on branch `agent/g3-heat-bellows` (base g3
with the step-3 hearth merge, save v28 / protocol 52 — **no save or
protocol change**: chamber state derives from part poses and forces each
tick, and the parts are ordinary saved solids). A player-built wedge —
two boards, a leather bag, a clay nozzle — gripped at its handles pumps
air through a tuyere port into matter; there is no chamber kind, no
`MechKind`, no menu (research §6.4, recorded below).

### Decision and API

New `crates/creeer_sim/src/chamber.rs` (+ `chamber/step.rs`, the
hearth/step split pattern; `chamber_tests.rs`/`chamber_tests2.rs`):

- `ChamberGeom::wedge(stations, board_length, grip_lever, dead_volume,
  nozzle, inlet, seam_conductance_per_m, temperature)`: stations are the
  board outline widths (≤5, measured from the built solid at rig/build
  time), nozzle/inlet are step-3 `Port`s (a hollow piece's bore = port
  area), the seam conductance is the bag skin row's per-metre value
  times the outline seam length. `volume_from_gaps` integrates measured
  station gaps for a pose read off two board solids.
  `ChamberGeom::piston(area, ...)` is the same law with bore area as the
  volume coefficient — one chamber law, two volume functions (LAWS 1).
- **A_eff derivation** (no fitted factor): uniform chamber pressure on
  the free board gives resultant `p·∫w ds` at the board centroid, moment
  about the hinge `p·∫s·w ds`; a hand force at grip lever `s_g` balances
  it at `F = p·(∫s·w ds)/s_g`, so `A_eff = (∫s·w ds)/s_g` and
  `p = F_grip/A_eff`. Wedge volume from the same moment:
  `V = h_tip·(∫s·w ds)/L`. Virtual work agrees exactly
  (`F·dh_grip = p·dV`); the research's "~0.6 of board area" is this ratio
  for a grip at 0.83·L on a pointed board.
- `Chamber::step(dt, &ChamberDrive)`: the drive (hand target + grip
  spring `k=mω²`, `c=2mω`, cap from ADR-0036's strength law; or any
  measured force) and the mole book solve together for the actual drive
  coordinate by bounded bisection — a blocked nozzle stalls the drive at
  its cap instead of minting pressure. Flows: nozzle orifice (signed,
  research §5.5), inlet flap (one-way inward under suction by pressure
  sign — contact/gravity fiction, no valve code, §6.1), seam leak
  `Q = G·p` signed. Books (finite-difference, ADR-0009): moles out/in/
  leak and work by hand, bias, nozzle and leak close by construction.
- `Chamber::step_at_volume(dt, volume, &MeasuredDrive)`: the server
  coupling form — physics owns the pose, the chamber owns the air:
  pressure solves the mole book at the measured volume (substepped by
  relative volume change, below). The grip force enters only the work
  books.
- **`shaft_load_torque_nm(dv_dtheta)`** is step 6's τ_load entry point,
  named here so the shaft slice does not redesign the interface:
  `τ = Δp·dV/dθ` by virtual work (research §6.2/6.3), to enter the axle
  load map beside Cam's. No `mech_world` type or `StepOutput` changed.
- Server touchpoint (`world/chamber.rs`, one module + two calls in
  `world/step.rs`): assemblies register with measured geometry (the
  step-3 stated-inputs pattern; automatic formation from adjacency is
  step 4's registry, see Limits). Before the step the reaction pressure
  (midpoint-clone prediction + implicit-Euler air damping, clamped at
  the driver-cap stall bound) loads the free board at its pressure
  centre — resultant `p·A` with torque about the node — as the grip
  loads the avatar back. After the step the swept volume is measured from the two board poses
  (station gaps through the sim's station integral), the grip force is
  `Carry.pull` projected on the opening normal, the bias is the free
  board's weight through the hinge derivative, and
  `step_at_volume` books the air. Hands act only through the existing
  grab/hold actions (LAWS 6); no new player action.

### Leak source (new data, step-0 row was absent)

No leather material row existed to carry a leak field (checked:
`data/materials/engineering.ron` + the step-0 rows), so this slice adds
one: **`leather`** (new `Kind::Hide`, palette token `leather`, friction
self/wood pairs) with a `membrane` block on the row
(`crates/creeer_materials/src/membrane.rs`, validator band (0, 1e-4]
m³/(s·Pa·m), finite-swept like `Reaction::check`): seam conductance
**1.25e-7 m³/(s·Pa·m)**, a first-principles estimate — at 1 kPa a 1.6 m
stitched seam leaks ~0.2 L/s, the flow of a sharp orifice of ~8 mm²
(stitch gaps) at Cd 0.62 — flagged in-row pending measurement, like the
row's moduli/tear estimates. Material count 30 → 31, pinned by test;
a 1000× mis-scaled conductance is refused through the real load path.
The chamber multiplies the row value by the measured seam length, so a
worn bag in the tests is the same row at ×10 conductance.

### Measured (release)

Sim rig (`chamber_tests`, hand driver = ADR-0036 grip numbers, one-hand
cap ½·575 N, 8 Hz spring; reference build L 0.75 m × W 0.35 m pointed
boards, Ø20 mm nozzle, Ø50 mm inlet):

| Case | Result |
|---|---|
| Wedge volume at 20 cm tip gap | 17.5 L (B.4's (1/3)·W·L·h to 1%) |
| Delivered per stroke (5 strokes) | **12.2 L each** (band 5–18 L); peak gauge 1540 Pa; hand work 83.9 J vs nozzle+leak work 74.2 J + leak (no creation) |
| Pressure vs nozzle curve | tracks inverted orifice law to 6.8e-14 relative (booked-average form, fix round 1); peak 1540 Pa ≤ grip-cap/A_eff bound, inside the researched 0.5–2.5 kPa |
| Sustained pumping into step-3 `Hearth` | mean **293 L/min**, peak bed **1116 °C** (band 1050–1350, binding ≥1100); bed sags 968 → 710 °C in 180 s unpumped |
| Closed nozzle (sim) | delivered 0.000 L; board travel 0.02 m of 0.18 m commanded; grip reached its 287 N cap |
| Worn bag (leak ×10) | 10.7 vs 12.2 L/stroke sound — monotonic under-delivery |
| Piston build, same hand script | in the 5–18 L band (one law) |
| Step cost (1000 steps ×5, best) | **0.69 µs** (median 0.70 µs) vs §5.6 budget <0.01 ms |

Server rig (`world/chamber_tests`: two box boards on a physics hinge,
Ada's steered grip pumping at a 12 s cycle; fix round 1 asserts per
cycle): the gripped board pumps air through the nozzle every cycle
(booking through the real grip path), but the explicit reaction
coupling limit-cycles at tick rate even at this slow rhythm — cycles
delivered **98 / 176 / 176 L** (board max swept ≈12.7 L), board angle
to 0.25 rad vs 0.13 plan, 396–720 ω sign-crossings/cycle, and the
server-path energy books do not close (hand+bias −12.0 kJ vs
delivered+leak +9.4 kJ: the predictor/reaction injects energy under
flapping). Sealed: the isothermal stall bound itself held in one
configuration (booked drive reached exactly u_min = 0.095 m) but the
board then flapped to 0.26 rad while closing (guard ≤0.15 rad) and
the books went negative (−7.8 kJ vs +1.4 kJ leak). Per the fix-round
brief these asserts stay red and blocker 1 is escalated (round 2):
eight measured coupling variants are in the rejected table below; the
quantitative per-stroke band remains the sim rig's, where the
driver-coupled step solves board+air together. The wake/stale-load
test passes (resting board never woken, loads zero).

Hearth note, honestly: the step-3 rig quenches under steady flow
between 450 and 500 L/min (measured this slice: 450 → 1162 °C peak,
500 → quench) — step 3's stated one-parcel lumping cliff. A single
hand chamber pulses; at 26 strokes/min with a steady squeeze the
plateau stays under that cliff and the bed lights (1116 °C). The
margin over 1100 °C is 16 K on this rig — recorded, not tuned away:
no constant was fitted to any band; the rhythm/amplitude are the
driver's stated hand motion.

### §6.4 compliance

`MechKind::Bellows` is rejected as specified: no new mech kind, no
chamber branch in code — the law asks what touches what (two board
solids and their hinge, a membrane skin's seam conductance, a bore
port, a grip's force) and the same code sweeps a piston build in test.
The shaft fallback of §6.4 (spawn-recipe kit) is not taken.

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Lagged explicit pressure reaction (server) | Board slammed and rebounded through megapascal books (peak booked 6.5 MPa): the bag's spring at near-dead volume is ~10³× the grip stiffness, explicit at 60 Hz | **Rejected.** Shipped reaction (round 1): midpoint-clone spring pressure (half-tick board-velocity extrapolation) + implicit-Euler-scaled air damping, clamped at the driver-cap stall pressure; committed book stays measured-only. Still limit-cycles at tick rate under vigorous pumping (see server rig above) — blocker escalated, asserts stay red |
| Force-balance predicted reaction (clone `step` at grip target) | Deadlock: predicted suction at the cap exactly cancels the grip; board pinned shut all cycle (pull at cap, u=0) | **Rejected** |
| Plan-velocity predicted reaction (clone at grip-plan velocity, clamped to stall pressure) | Phantom compression when the board lagged its plan limit-cycled (strokes 22–50 L, board flapping past target) | **Rejected** |
| Air-spring solver `Dashpot` (slope `A²·p_amb·DT/V` at the pressure centre, sea/aero pattern) | Present on the structure (1 dashpot, tick prints) but the board still accelerated through the tick-1 grip-plan yank (velocity 0.11 → 0.87 m/s in 3 ticks): in this rigid-group path the dashpot blocks do not engage as the structure-solver path assumes | **Rejected for this slice** (removed; revisit with step 4's formation path) |
| One-tick mole residual at measured volume | Non-monotone in p near dead volume (explicit port book outweighs held-air slope); solver brackets read 100 kPa–MPa roots on a slammed board | **Rejected as the solver form.** `step_at_volume` substeps by relative volume change (≤64 equal booked substeps); totals exact, roots physical |
| Node-load accumulation (`load[0] += force` per tick) | Node loads persist across physics steps (owners reset their own — the avatar pull-back is the precedent); `+=` accumulated −20 N/tick into a pin | **Rejected.** Server chamber applies load *deltas* against last tick's applied force/torque, wakes the board only on a nonzero delta (above a 1e-4 N noise floor), and clears the delta if the board frame goes missing (round 1) |
| Board-velocity extrapolation (θ=1) and midpoint clone (θ=½) predictors | θ=1: flap 54 L/cycle; midpoint clone: tick-rate buzz (720 ω-crossings/cycle, θ to 0.26 rad, 98–176 L/cycle) though the sealed stall bound itself held exactly (u_min 0.095 m) | **Rejected as sufficient.** Shipped pair is midpoint clone + implicit-Euler air damping; buzz persists — blocker 1 escalated (round 2) |
| Mole-frozen midpoint spring + flow-slope damping; implicit-Euler `v_new` with spring force in the solve | Mole-frozen: buzz unchanged (720 crossings, 170 L). `v_new` including spring force: damping cancels the spring (reaction ≈ grip force; sealed board closed fully at ≤83 N pull) | **Rejected** |
| Plan-velocity midpoint predictor (half-tick plan extrapolation) | Flap worse: 227–344 L/cycle, θ to 0.37 rad (plan-velocity prediction does not break the self-excitation) | **Rejected** |
| `MechKind::Bellows` primitive | Research §6.4: hand pumping fits no shaft-kind mould; volume must track built geometry; reservoir coupling needs chambers anyway | **Rejected** (compliance above) |

### Limits (also in docs/future-improvements.md, Heat)

- No automatic chamber formation and no tuyere→hearth join in play:
  **a chamber is not reachable in play until the step-4 registry** —
  assemblies register with measured geometry (step-3 pattern); step 4's
  registry detects hinge+membrane+bore matter, measures stations from
  the built solids, and routes `nozzle_out_mol` into the hearth. The
  sim hearth test drives the join at rig level only. Downstream
  pressure in the server rig is stated 0 Pa gauge (hearths breathe at
  ambient in the step-3 model), to be measured by the registry.
- The server reaction is semi-implicit (one-tick motion extrapolation,
  clamped at the driver stall pressure) rather than a fully implicit
  board+air term in the physics objective; the committed pressure
  always comes from the measured mole book. The solver-dashpot form
  was measured and rejected above; a fully implicit term is the
  registry revisit.
- Chamber air is isothermal at ambient temperature (a bag at ambient);
  hot-air recirculation into the chamber is not modelled.
- Leather seam conductance and hide moduli are flagged estimates
  pending a measured bag (row comment).
- Board-weight bias in the server rig is the hinge virtual-work term
  at the current pose (exact for the rigid rig boards); multi-node
  structure boards resolve their pressure-centre node in step 4.

### Cost

Sim chamber step ~0.7 µs measured (budget <0.01 ms, §5.6 met with
14× to spare); per chamber per tick the server adds one predictor
clone step (~0.7 µs, same order) plus the measured-volume book — and
no tick work when no assembly is registered (the loop is over an
empty vec in every current scene).

### What step 6 inherits

`Chamber` + `ChamberGeom` + `shaft_load_torque_nm(dv_dtheta)` (Δp·dV/dθ)
as the τ_load entry point beside Cam's in the axle load map; the
crank/rod matter drives the same `ChamberDrive` force balance with a
shaft cap in place of the grip cap, and `StepOutput` gains its
chamber-flow record there. The reservoir is a second `Chamber`
weighted by its top board's weight through the same bias term.

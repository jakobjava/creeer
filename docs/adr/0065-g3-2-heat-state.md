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

## Addendum — Step 4: enclosure registry, draft, port-driven hearth (2026-12-13, agent/g3-heat-clamp)

Research §8 step 4 / §5.1/5.4/5.5/5.6/7.1/7.2, on branch
`agent/g3-heat-clamp` (base g3 `b6c6a211`, the step-3 merge). No save or
protocol change (registry and port areas are derived state, rebuilt
from solids; nothing persists), no server/client crate touched, no play
scene (track plan puts it in step 8). Prior work is the research survey
(§3/§5); this addendum records the step-4 choices, the inherited
step-3 review minors 1–7 dispositions, and every rig measured and
rejected on the way to the pinned bands.

### Decision and API

New `crates/creeer_sim/src/enclosure.rs` (+ `enclosure/registry.rs`,
`enclosure_tests.rs`, `enclosure_tests2.rs`). `EnclosureRegistry::
rebuild(EnclosureSpec)` forms enclosures by the §5.1 rule only — fuel
lumps in mutual contact (centre distance within the sum of radii) with
at least one lump on a non-fuel support share one `Hearth`; no code
branches on pile kind (LAWS 7). Rebuild recomputes, once: coverage
(§7.2 sample method — the cheap-query branch: deterministic fibonacci
surface samples per lump, a sample covered when a cover sphere's
surface lies within 0.10 m outside it; cover pieces are rig spheres,
the server hook will substitute cell geometry), port areas (leak =
uncovered fraction × stack surface (hemispheres), split at pile
mid-height into inlet/outlet leaks; stated vents added per side,
combined as one orifice per side with area-weighted Cd, leak Cd 0.6),
draft Δp = g·H·Δρ with Δρ at the bed mean temperature of rebuild time
(port height from vent centres, else pile height), thermal links
(wall conductance k·A_covered/L from the stated cover data — rig reads
the clay_unfired row k = 0.6 W/(m·K) over 0.15 m; per-lump radiation
area = uncovered share × hemisphere; per-lump velocity scale =
bed cross-section / 4πd² to the nearest inlet vent, the §5.4 local
velocity of a spreading inlet), and gas volume (bounding-box pore
volume). `step(dt)` advances each active enclosure through
`Hearth::step_ports` at the caller's dt (10 Hz intended); cold+sealed
enclosures sleep with bit-identical state. Smoke/steam rates ride in
`EnclosureOutput` (scene-local; replication is step 9).

**Port path unified (LAWS 12).** `Hearth::step(dt, air_flow_m3_s)`
remains the one step path (the step-3 rig primitive, tests unchanged);
`Hearth::step_ports(dt, inlet, outlet, draft)` derives the inflow from
the series orifice law (`series_port_flow_m3_s`: draft spent across
both restrictions at their upstream densities) and calls it. Nothing
was deleted: the stated-flow primitive is the port path's interior,
not a superseded caller.

**Hearth API changes:** `HearthLump` gains `radiation_area_m2`
(per-lump exposed area; the config's single exposed area is deleted —
one path) and `velocity_scale` (local through-flow multiple, 1.0 in
the uniform rig). `HearthOutput` gains `volatile_burn_mol_s` (minor 6:
volatile moles fed per second, consumed by the parcel equilibrium —
the §5.3 burn model; residual CO/H2/CH4 stays in the smoke unburned
fraction) and `exhaust_oxygen_mol` (the O-ledger book). Step-3
spike-table gas-T rows stand as recorded above (peak gas column);
no new fit was made to them.

### Inherited step-3 review minors — dispositions

1. **Virgin-lump carbon leak — fixed, exact element booking.**
   `hearth/step.rs` booked only the row proxy split (`volatile_species`,
   primary mass only), so secondary-loss carbon in `volatile_elements`
   never entered the gas. Booking now splits the lump's exact element
   totals (C/H/O/N kg, secondary carbon included) over
   CO/CO2/H2O/H2/CH4/N2/C(gr)/O2 guided by the proxy (`hearth/booking.rs`):
   N2 carries all nitrogen, proxy CH4/H2O amounts (clamped to the
   totals) lead, H2 takes the remaining hydrogen, CO/CO2 take the
   remaining C/O, carbon the oxygen cannot carry falls out as graphite
   (secondary carbon is pure C in the element book), surplus oxygen
   stays O2. Red first: the virgin rig failed at step 1 (rel 1.5e-7,
   proxy rounding) and leaked secondary carbon thereafter. Post-fix
   worst carbon rel **2.8e-11**, worst oxygen rel **2.5e-11**, energy
   rel 6.8e-9 over 3000 steps (`hearth_tests2::virgin_lump_carbon_ledger_closes_every_step`).
2. **Item-6 invariant after conversion — fixed.** The pyrolysis
   sub-step recorded `peak_k = max(peak, t1)` unconditionally and
   charged the rise only when pyrolysis ran, so a bath ramp after
   conversion completed raised the peak silently (red: char 0.2769 vs
   converted·y(peak) 0.2666, rel 3.9e-2). The external rise is now
   charged at sub-step-2 entry whether or not pyrolysis runs
   (`fuel/step.rs`), and the sub-step-4 comment states the precise
   guarantee (pyrolysis-born char tracks converted·y(peak) less
   oxidation, clamped at char present). Post-fix rel ≤1e-6 with
   phase-2 secondary loss 0.0227 kg (`fuel_tests3`).
3. **Oxygen debit vs CO2 — fixed, conservation over rate.** Oxidised
   carbon is booked sequentially against the O2 the parcel actually
   holds (volatile parcel added first): CO2 up to inventory, then CO
   (½ O2 per C), then graphite (none); the debit is exactly the O2 the
   booked products carry. Normal rigs (parcel never empties) book
   identically to before. New O-ledger test (24 lumps, dt 2 s, trickle
   air): worst rel **9.1e-10** (`hearth_tests2::oxygen_ledger_closes_when_the_parcel_empties`),
   plus the virgin-rig O ledger of minor 1.
4. **Carbon test sampling — fixed:** every step, no 97th-step sample;
   the test name now tells the truth.
5. **Duplicated constant + stale volume — fixed:** sim's
   `STEFAN_BOLTZMANN` deleted, `creeer_thermal::STEFAN_BOLTZMANN` used;
   `GasLump.volume_m3` recomputed as nRT/p after every step (worst rel
   0 in the virgin rig's tracking assert).
6. **Volatile burn rate — added** (above). Smoke proxy unchanged in
   formula (exhaust + unburned); the burn rate is the flame-side book.
7. **Sweep 0/600/900 peaks** — accepted as recorded in the step-3
   addendum; untouched.

### Measured (enclosure tests, release)

Coverage sweep (18×1 kg oven-dry spruce lumps, lit 425 °C, shell
cover calibrated to the measured uncovered share, inlet vents
r 0.015 m ×2, top outlet r 0.045 m, 6 h at dt 1 s):

| Uncovered (measured) | Char yield | Brands (virgin left) | Burned to ash (oxidised C) | Peak bed |
|---|---|---|---|---|
| 0.000 (sealed) | 5.223 kg (29.0 %) | 0.000 kg | 0.000 kg | 759 °C |
| 0.099 | 4.729 kg (26.3 %) | 0.000 kg | 0.121 kg | 848 °C |
| 0.401 | 2.724 kg (15.1 %) | 7.186 kg (39.9 %) | 0.185 kg | 724 °C |

Char yield and brand fraction are monotone in leak area; the 40 %
case burns ≥25 % more to ash than sealed (0.185 kg vs ~0.000 kg, and
>0.5 % of charge). Sealed-arm ledgers: carbon worst rel ≤1e-9,
energy ≤1e-6 (asserted in the sweep test). Leaky arms run to
700–850 °C spikes where the parcel solver's per-solve element
tolerance accumulates to ~1e-7 relative over 21600 steps — recorded,
not hidden: the 1e-9 enclosure ledger is claimed on the sealed arm
and the virgin hearth rig, where temperatures stay in the solver's
tight regime.

Sealed hold (sealing-time charge: charred 0.65, moisture 0.15 mdb,
480 °C start, full cover, no vents, dt 5 s, 12 h): reacting window
120 s, window-mean core **521 °C** (max 544), global max **544 °C**,
no reheat after the window (later max = temp at done), final 250 °C;
char 13.737 kg retained of 18 kg dry; carbon worst rel **8.2e-11**,
energy rel 4.2e-12.

Draft (same hot charge, outlet at 0.42 m vs 1.42 m): Δp 2.85 → 10.15 Pa
(H 0.39 → 1.39 m), first-step air in ratio 1.89 ≈ √(Δp ratio) 1.890.

Sleep: cold+sealed enclosure bit-identical over 100 steps (exact
equality assert). Formation: two supported piles form two enclosures,
a fuel-supported component forms none.

Perf: 16 active enclosures × 4 lumps at dt 0.1 s: **0.118 ms/step**
measured (generous assert bound 10 ms; step-3 parcel was ~15 µs/step
on 20 lumps, so 16 enclosures stay ≪1 ms per 0.1 s step and far
inside the 5 ms worst-tick budget; no tick caller exists yet).

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Virgin sealed pile, uniform lit starts 350–450 °C, dry and wet (0.15–0.50 mdb) | Peak mean bed 617–793 °C at every start/moisture (one-node exotherm integral ≈ +300 K adiabatic tail as the last virgin burns in seconds; winMean in band only for starts ≥440 °C) | **Rejected rig for the sealed-band test.** The 450–550 °C hold is a front-spreading property in a real clamp; one-node lumps cannot hold it virgin. Sealed test therefore states the sealing-time charge (§7.1: smoke cleared, front passed) — charred 0.65 — where the remaining virgin's integral is ~60 K and the band holds with margin. Recorded as a limit below, not fitted away |
| Lit-core sealed pile (centre lumps 450 °C, rest cold) ± lump↔lump cavity radiation links (projected-solid-angle areas, pairwise-conserving) | Front does not spread: 16.0/18.0 kg virgin left after 12 h (gas link stagnant-sealed ~0.03 W/K/lump; cavity ~73 W/pair too weak vs the neighbour's 250 kJ ignition debt). Cavity links also homogenised the sweep (40 % brands 7.19 → 0.00 kg, char monotonicity broke) | **Rejected and deleted** (links removed from hearth+registry same branch, LAWS 12). Front spread needs internal gas circulation / lump contact conduction at log-face areas — future work (below) |
| Dome cover (centre over pile) for the sweep | 40 % uncovered quenches the whole pile (leak inlet area huge → draft inflow ~10⁴ L/min cold sink in the one-parcel model): brands 97 %, burned 0.000 kg | **Rejected geometry.** Shell-below cover (banked sides, top opens first) keeps inlet series-limited by the stated vents: the §5.5 leak split by mid-height is what makes the sweep physical in this lumping |
| Wet sweep charge (moisture 0.20–0.30) | Burned-to-ash at 40 % falls to 0.05–0.08 kg (drying buffer eats the oxidising window) | **Rejected for the sweep rig** (oven-dry stated there; air-dry moisture is stated in the sealed rig, where it belongs to the §2.8.3 charge) |
| Carbon ledger at dt 1 s over the 12 h sealed cooling | Drift 4.1e-8 rel at dt 1 s, 8.2e-11 at dt 5 s, 1.0e-9 at dt 20 s (per-solve element tolerance ~1e-12 accumulating over near-static warm-started solves) | **Rejected dt for long rigs;** dt 5 s stated in the sealed test. A solver-tolerance row goes to future-improvements |

### Limits (also in docs/future-improvements.md, Heat)

- No server hook: rebuild consumes stated lumps; the tick caller,
  state-preserving rebuild (lumps back out of hearths into the next
  spec), and grit enthalpy booking belong to the sites/scene step.
  Vents are stated per rebuild (shared by all components if several
  form — one enclosure per rig in this slice); one bed material per
  enclosure; draft is rebuild-time stale until the next rebuild.
- One-node lumps, one parcel: no front-spreading sealed virgin hold
  (measured above), no bed-throughflow heat staging — the step-3
  over-blown cold-sink limit stands and here bites as the 40 %
  dome-cover quench.
- Coverage at rig scale: sphere cover pieces and hemisphere stack
  surface; the server hook substitutes cell/Bulk geometry (§7.2).
- `creeer_chem`/`creeer_thermal` untouched (thermal constant reused,
  not edited).

### Cost

No tick work added (no caller). Registry step measured above:
0.118 ms per 0.1 s step for 16 four-lump enclosures — two orders
inside the 5 ms tick budget with the step-3 parcel cost structure.
Rebuild is O(samples × cover); ports/draft fixed between rebuilds.

## Addendum — Step 3b: stratified parcel (2026-12-13, agent/g3-heat-strata)

Fire step 3 shipped one well-mixed parcel per volume (above);
ADR-0056's S2 addendum measured its limit: on a born-char bed the
exhaust CO fraction rises with temperature (∼1e-16 at 10 L/min →
∼5e-10 at 300 L/min), never with starvation, because a well-mixed
parcel whose only heat source is oxidation cannot be hot and
reducing at once. This addendum stratifies the parcel along the gas
path. It supersedes nothing in steps 0–4: the same parcel
equilibrium, the same lump chemistry, the same booking and the
same ledgers run per layer; the one-parcel model above is the
1-layer case of it. No save/protocol change (layer state is derived
runtime state, like today's `GasLump`; hearth persistence is
step 9) and no server call-site change (the layer count defaults
to the shipped 1).

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research `g3-fire-and-heat.md` §5.2.3, §5.3, §5.6 | Char oxidation at the surface; `C + CO₂ ⇌ 2CO` "handled by gas equilibrium (§5.3) at bed T — the solid loses carbon at the equilibrium-dictated rate when CO₂ is plentiful and hot"; parcel equilibrium `equilibrate(Fixed::Hp)`; §5.6 states the one-parcel lumping this addendum lifts for beds | **Taken.** Per layer, the shipped equilibrium and booking run unchanged; the Boudouard exchange below is §5.2.3's equilibrium-dictated gasification, discretised so its rate is residence-consistent (decision 4) |
| Research `g3-metal-casting.md` §1.4.1–1.4.2, §4 S4 | Shaft-furnace zones (combustion at the tuyère, reduction above it, slag zone) are "emergent, not coded zones"; S4 stacks node groups sharing one gas flow | **Taken as the outcome proof.** One generic cell law along the path; zones must fall out of profile measurements, never be named in code (LAWS 7) |
| Tanks-in-series / plug-flow reactor theory (Levenspiel, *Chemical Reaction Engineering*) | N well-mixed cells in series discretise plug flow; conversion factor `(1 + Da/N)^-N` tends to `exp(-Da)` as N grows, beating one CSTR's `1/(1+Da)` at the same total rate | **Taken as the discretisation.** The inventory split and the equal-moles cascade are that construction; the layer count is its N (decision 2) |
| ADR-0013 / step-3 spike (above) | Parcel equilibrium beat the `Reactor` path on curve and cost; no Reactor revival | **Stands.** No kinetics solver is added; the Boudouard extent is read from an equilibrium solve (decision 4) |

### Decision

**1. State.** `Hearth` holds an ordered list of layer gas lumps
(`layers`, each a `GasLump` with its own moles/temperature/volume
share) along the gas path, plus the existing aggregate `gas`
(sum of the layers; bit-identical to layer 0 when there is one
layer, so every shipped caller and test sees today's parcel).
`Hearth::new/step/step_ports`, `HearthConfig`, `HearthLump` and
`HearthOutput` keep their signatures; `HearthOutput` gains layer
gas temperatures and layer CO/O₂ mole fractions additively.

**2. How many layers (a data/config value, never kind names).**
The count is caller-stated config (`with_layer_count`, default 1 =
the shipped parcel), because the hearth carries no bed geometry to
derive it from (measured: `HearthLump` states lump, radius,
radiation area and velocity scale only; `HearthConfig` states
volume, ambient, pressure, inflow composition, bed cross-section
and wall conductance). The derivation the caller is offered, and
the one the rig uses: the film Damköhler number of the reference
rig is Da ≈ 2–3 (from the shipped sweep itself: at 300 L/min the
single parcel's O₂ fraction falls 0.21 → 0.072 minimum, i.e.
`1/(1+Da) ≈ 0.34`), so `(1+Da/N)^-N` reaches 85 % of the plug-flow
conversion at N = 4 and 92 % at N = 8 (Da = 2.6), at linear cost in
equilibria. A future registry derives N from bed path length over
about two lump diameters, clamped to 1–8 (a labelled resolution
choice, like step 1's 0.08 m two-node split); the reference rig
states N = 4 (5 lumps/layer) and the tests measure N = 2/4/8
profiles so the top-CO plateau claim is evidenced, not asserted
(peak temperature does not converge comparably — Measured).

**3. Which layer a lump belongs to (its fraction along the path).**
Each lump carries a stored fraction along the gas path (default:
index bands `(i+0.5)/n`, so today's rigs need no positions);
`set_lump_path_fraction(index, f)` states the projection a caller
computed from geometry — `(centre − inlet)·axis / |outlet −
inlet|²` between inlet and outlet port centroids (the brief's v1
candidate). The projection itself stays at the caller:
`Enclosure` already holds lump centres (and vent centres), the
server hot site holds none, and neither `Port` nor `HearthLump`
carries a centroid — plumbing centroids into `Hearth` would change
`HearthLump` and break the merged callers this brief forbids
touching. The strata store only the resulting scalar and map
`layer = min(floor(f · N), N−1)`. A charge/workpiece exchanges
with its layer through the per-position query
`gas_at(fraction_along_path) -> LayerGas { index, temperature_k,
pressure_pa, moles }` (the additive API metal S3 consumes; sites
does not have to).

**4. The step (one path, generalised — the old step is deleted,
not kept beside it).** Operator split, stated in code, the
step-3 order per layer: (1) ports cascade — air enters layer 0,
an equal number of moles is displaced layer to layer at each
layer's start-of-step composition/enthalpy, the last layer
exhausts (the step-4 port/orifice law above sets the through-flow;
unchanged); (2) each fuel lump steps against its own layer's
post-port gas only (same `FuelLump` step, same Wakao film law,
same minor-3 sequential booking, inside its layer); (3)
Boudouard exchange (below); (4) parcel equilibrium per layer
(`equilibrate(Fixed::Hp)`, warm-started per layer) and wall loss
(the stated conductance split equally over the equal volume
shares). **Round-1 contract (FIX FIRST):** the Boudouard exchange
is opt-in to stratified configs (`with_layer_count(n)`, n > 1, by
layer-count config only) — at N = 1 the finish runs the shipped
parcel step and books zero gasified carbon (asserted over the
300 L/min run). The element-residual polish was measured ungated
first: with only the channel gated, 1-layer peaks read
676.9 / 1135.2 / 676.9 °C against the shipped 677 / 1135 / 677 °C
(within the 2 K band) and the step-4 enclosure sweep reproduced
its shipped table exactly, so the polish stays on the success
path at every N (it only ever replaces a solve with a tighter
warm restart of the same feed). The failure-only fallback ladder
(Tp rung) also stays at every N: it runs only when the shipped
Hp path has already failed, so it cannot move a successful
shipped step. Stratified profiles below are scoped to opt-in
configs (n > 1).

*Boudouard exchange.* Per layer, the CO-forming extent is read
from a subset equilibrium `{CO, CO₂, N₂, C(gr)}` at fixed Tp
(layer post-port temperature, pressure scaled by the subset's
share of the layer gas so partial pressures match the layer),
fed the layer's full char carbon as the condensed phase and the
*through-flow sub-parcel* (the moles that traversed the layer this
step, at layer composition). The booked extent is that extent net
of the layer's own remaining oxygen (post-booking O₂ at sub-parcel
scale, clamped at 0 and at the sub-parcel's CO₂): the modes share
oxygen in the stated priority order (research §2.6) — direct char
oxidation booked first by the lump step, and the oxygen the layer
still holds would burn this CO back in the layer parcel. Booked
exactly like an oxidation parcel (products at lump temperature,
CO₂ debited at gas temperature, solid carbon leaving at its row
sensible enthalpy — one new `FuelLump::gasify` removal, the
lump-side half of the exchange), with the endothermic reaction
heat `2h_CO − h_CO₂ − h_C(gr)` (chem species enthalpies,
lump-weighted) charged to the layer *gas* parcel: solution loss in
a static bed is paid by the sensible stream carrying the CO₂ in,
and the lumps lose only the departing carbon's sensible enthalpy.
Two stated limits of this form: the through-flow scaling (an
inventory-wide equilibrium extent every 0.1 s step would gasify at
a rate ∝ 1/dt — the physics would depend on the step size, refuted
by the dt test; the sub-parcel extent relaxes the traversing gas
toward equilibrium over its residence, rate finite as dt → 0), and
deposition clamping at 0 (CO disproportionation onto solids is
future work — below). Zero airflow displaces no sub-parcel, so
ξ = 0 and no stratification chemistry appears. The exchange runs
only in stratified configs (decision 4's round-1 contract): at
N = 1 it is gated off entirely, so the shipped default parcel
(server hot sites, the enclosure registry, the bellows rig)
keeps its shipped numbers — measured peaks and the enclosure
sweep below. (Round 0 ran the channel by default: 300 L/min
peak +43 K and the enclosure leaky arms gasified at equilibrium
rate — both rejected by the review and restored by the gate.)

**5. Bands revised from first principles (brief test 1).** The
brief's literal "inlet layer O₂ < 0.02" is unattainable at this
rig by the tanks-in-series arithmetic above: layer 0's outlet is
`0.21/(1+Da/N)` ≈ 0.13–0.17 for any N ≥ 2 (Da ≈ 2–3 total, five
lumps in the first cell at N = 4) — the inlet cell cannot consume
90 % of the oxygen on a fifth of the bed's surface. What the
physics does promise, and what the tests assert from measurement:
O₂ strictly decreasing along the path with the top layer below
0.02 (cumulative `(1+Da/N)^-N` plus the gasification-coupled burn
in mid layers), CO non-decreasing along the path and ≥ 0.10 in
the top layer at 200–400 L/min sustained. The inlet-layer clause
is recorded here as measured-and-rejected below, with the Da
derivation, per the brief's own widening rule.

### Measured (step 3b, this branch's bench)

Reference rig (step-3 charcoal rig, 20×50 g born-char lumps lit at
950 K), N = 4 cells, profile at the peak-bed instant (by 600 s the
bed is spent and fresh air passes again — measured inlet O₂ back
at the 0.21 inflow):

| Flow | Peak bed | Layer O₂ fractions (inlet→top) | Layer CO fractions |
|---|---|---|---|
| 300 L/min | 1175 °C | 0.166 / 0.130 / 0.000 / 0.000 | 0.000 / 0.000 / 0.069 / 0.214 |

Layer gas temperatures at that instant: 506 / 798 / 1640 / 1124 °C
(combustion completing in layer 2, the raceway structure of metal
research §1.4.1 falling out of the split). The inlet cell's 0.166
matches the decision-5 Da estimate (0.13–0.17) — the brief's
literal inlet-<0.02 band is rejected on that arithmetic, recorded
in decision 5. Convergence in N is claimed for top-cell CO only
(round-1 honesty fix): at peak bed N = 2 / 4 / 8 read top CO
0.064 / 0.214 / 0.326 — monotone with diminishing increments
(0.151, then 0.112), the plateau the N = 4 choice rests on;
top-cell O₂ < 0.02 at every N. Peak bed temperature does *not*
converge comparably (1203 / 1175 / 1389 °C; the N = 8 figure sits
on fallback-ladder feeds) — recorded as a known limit below, not
tuned this round. Cost: 33–55 µs/step mean at N = 4, 138 µs mean
at N = 8 — two equilibria per layer (subset + parcel) plus the
polish below. Perf estimator (round-2, exact): the in-test assert
is that some window of 60 consecutive steps (fresh hearth, up to
40 windows, stopping at the first clean one) has every step
≤ 0.5 ms — min-of-window-maxima ≤ 0.5 ms at the same budget, never
a mean. Standalone window maxima read 140–206 µs; under the
parallel suite single 600-step maxima measure scheduler
preemption (818–2415 µs minima in reviewer runs), which the
60-step windows ride out while a genuine per-step cost fails
every window (sabotage-proven in the branch report).

Ledgers (N = 4, 600 steps at 10 Hz, every step sampled): carbon
worst relative 1.1e-12 (300 L/min) / 1.8e-12 (0); energy 7e-13 /
2e-13. Oxygen against its bare gas inventory (0.17 mol, born char
carries no solid oxygen) read 6.6e-9 unpolished — 2400 equilibrium
solves' per-solve element residuals bias-accumulating, the step-4
record's phenomenon at 4× the solves. The finish now polishes:
when a solve's element imbalance is measurable (>1e-12 scaled), one
warm restart from the solution is attempted and kept only if it
tightens the imbalance. Polished worst oxygen: 2.4e-10 (300) /
3.4e-10 (0) against the inventory — under the brief's 1e-9 on both
arms, bought with the restart computes above. dt check: per-layer
peak gas temperatures dt 0.05 vs 0.1 s within 3.5 % (band 5 %).

Degenerate 1-layer sweep vs the shipped table (round-1 gate):
0 / 300 / 900 L/min read 676.9 / 1135.2 / 676.9 °C against shipped
677 / 1135 / 677 °C — every arm inside the 2 K band, and the
summed `gasified_carbon_mol` over the 1-layer 300 L/min run is
exactly 0 (asserted). (Round 0, channel ungated: 1178 °C at 300
under a self-stated 50 K tolerance — rejected by the review; the
2 K band is the contract now.) The polish was measured first
with only the channel gated and moves no 1-layer peak past the
band, so it stays ungated (decision 4); the shipped sweep bands
(step-3 test: <700 °C at zero, 1050–1350 °C peak, ≥80 K fall)
pass unchanged.

Position probe (the S3 usability proof): the same 50 g char probe
at path fraction 0.95 vs 0.05, 300 L/min, snapshots at peak bed —
inlet-cell O₂ 0.162, top-cell O₂ 0.000, top-cell CO 0.214. The
inlet probe loses 0.0123 kg of char and peaks at 1538 K (its own
oxidation heat, +588 K over its start); the top probe loses
0.0234 kg (Boudouard, gas-paid) and peaks at 1348 K. Same carbon
exchange, opposite heat sign — a charge seated in the upper bed
sits in genuinely reducing gas while the bed burns beneath it.

Enclosure sweep (round-1 gate restored): the default registry
runs N = 1 hearths, so the shipped step-4 numbers are back
exactly (oxidised-only burned book, as shipped):

| Uncovered | Char yield | Brands | Burned (oxidised) | Peak bed |
|---|---|---|---|---|
| 0.000 | 5.223 kg (29.0 %) | 0.000 kg | 0.000 kg | 759 °C |
| 0.099 | 4.729 kg (26.3 %) | 0.000 kg | 0.121 kg | 848 °C |
| 0.401 | 2.724 kg (15.1 %) | 7.186 kg (39.9 %) | 0.185 kg | 724 °C |

(Round 0, channel ungated by default, read char 2.703 / 0.252 kg
on the leaky arms with burned (ox+gasif) 2.147 / 2.707 kg — the
equilibrium-rate extent at 700–850 °C that the review rejected
for the default path. Equilibrium-rate gasification statements
in this addendum are scoped to stratified configs (n > 1); a
kinetic cap for char–CO₂ gasification remains future work
(`docs/future-improvements.md`, Heat).)

### Measured and rejected (step 3b)

| Experiment | Measurement | Verdict |
|---|---|---|
| Brief's inlet-layer O₂ < 0.02 band | Da ≈ 2–3 total (shipped min-O₂ 0.072 ⇒ `1/(1+Da)`); first cell outlet `0.21/(1+Da/N)` ≈ 0.13–0.17 for any N ≥ 2; measured 0.166 at N = 4 | **Rejected on the arithmetic** (decision 5); asserted instead: O₂ strictly decreasing, top < 0.02, CO top ≥ 0.10 |
| Boudouard subset *with* O₂ fed all layer char | Excess solid carbon burns the subset's oxygen directly, so its CO survives spuriously: degenerate 300 L/min peak 1244 °C (+109 K), enclosure leaky char nearly annihilated by the same bypass | **Rejected**; subset is {CO, CO₂, N₂, C(gr)} and the layer's remaining oxygen nets the extent (decision 4) |
| Netting the *inlet parcel's* oxygen | Degenerate exact (1178→1135 °C restored) but stratification strangled: top CO 0.0045 at peak (band 0.10), top O₂ only 0.12 final — upstream O₂ is spent by the layer's own lump booking before gasification's turn | **Rejected for stratified configs** (post-booking residual netting keeps top CO 0.214); round 1 instead gates the whole channel off at N = 1 by layer-count config, which restores the degenerate peaks without touching the stratified extent |
| Endothermic heat charged to the lumps | At N = 8 the lump-charged variant drove lump enthalpies negative (retarget garbage, `gasify` finite-assert panic): gasification cooling ∝ equilibrium extent outruns the weak bath link | **Rejected**; heat charged to the gas parcel (decision 4), lumps lose departing sensible only |
| Inventory-wide Boudouard extent (no through-flow scaling) | Rate ∝ 1/dt by construction — contradicts the dt-invariance requirement before any run | **Rejected on paper** (decision 4); only the traversing sub-parcel equilibrates, so the rate is residence-bound and dt-finite |
| Unpolished equilibria for the O ledger | 6.6e-9 vs inventory over 2400 solves (300 L/min), 5.8e-8 at zero flow — per-solve residuals bias-accumulating (step-4 record) | **Rejected as shipped**; warm-restart polish in `finish` (kept only when it tightens) brings both arms ≤3.4e-10 |
| Parcel equilibrium failure at N = 8 (no convergence in 80 iterations, thin-layer feeds) | Warm and cold Hp both refuse on the extreme feed | **Fallback ladder** (shipped warm path untouched): Tp at mix temperature, Hp warm from it, else the Tp composition with the enthalpy pinned by the temperature solve below it — the step-5 pattern |

### Limits (also in docs/future-improvements.md, Heat)

- Axial dispersion within a layer (recirculation, channelling)
  and 2-D flow are not modelled: cells are well-mixed slabs, the
  stated tanks-in-series approximation; a measured profile that
  channelled gas would need the dispersion term.
- Boudouard deposition (ξ < 0: CO → CO₂ + C on solids) is clamped
  out; soot/carbon laydown in cold reducing zones waits for a
  booking with a stated fate for the deposited carbon.
- A charge exchanging with its layer's gas (consuming the CO it
  sits in, heating from the layer parcel) is metal S3's step, not
  this one's: `gas_at` is read-only here and the probe test proves
  only that the two layers present genuinely different gases to a
  lump placed in them.
- Layer state is derived runtime state (no save number taken):
  a hearth rebuilt mid-burn restarts its layers as still air,
  exactly as today's parcel restarts (persistence is step 9).
- The wall conductance splits equally over layers (equal volume
  shares); a hood whose wall area travelled with the gas path
  would state per-layer shares — future registry work.
- Peak bed temperature is strongly resolution-sensitive at
  N = 8 (1389 °C vs 1175 °C at N = 4 on the reference rig; the
  N = 8 feeds reach the fallback-ladder rung): top-cell CO
  converges with diminishing increments, peak temperature does
  not. Recorded as a known limit (future-improvements, Heat);
  not tuned in round 1.
- `layers`/`lumps` are pub by shipped API: pushing/popping either
  between steps is reconciled at step start (new lumps take
  index-band fractions, warm starts resize) — the invariant is
  stated on the fields (round-1 minor 2, tested).

**Round-1 correction (FIX FIRST, 2026-12-13).** Review verdict
FIX FIRST on round 0 (blocker: the Boudouard channel ran in the
production-default 1-layer path, moving shipped peaks +43 K and
the step-4 enclosure sweep; minors: parallel-vec panic invariant,
this ADR's "exact by construction" wording, mean-only perf
assert, probe top-O₂ read at run end, CO-only convergence claim).
Dispositions: channel gated to layer count > 1 (polish measured
ungated-safe, fallback ladder failure-only — decision 4);
parallel vecs reconciled at step start; perf asserts the round-2
60-step-window estimator above (min-of-window-maxima ≤ 0.5 ms);
probe reads top O₂ at the peak-bed step; convergence
scoped to top CO with the N = 8 peak-temperature limit above.
The inlet-O₂ band revision (decision 5) was accepted by the
review and is unchanged. No save/protocol change.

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
  step 4's registry, see Limits). Before the step a solver `Drive` on
  the hinge joint targets, each tick, the angle whose wedge volume
  equals the booked moles' equilibrium volume at ambient pressure —
  torsional stiffness from the air-spring derivative, strength capped
  at the grip's torque about the hinge, joint damping from the ports'
  flow slope — so the air spring enters the step implicit. After the
  step the swept volume is measured from the two board poses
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
cycle): with the shipped joint-drive coupling the cycles deliver
**11.3 / 12.5 / 12.5 L** (band [5, 13.5] L, max swept 12.7 L + 0.8
tolerance), board angle tracks the plan (max 0.131 vs 0.130 rad) with
**zero** ω sign-crossings, and the cycle energy books close
(hand+bias +22.4 J vs delivered+leak 7.9 J on the open run, measured at merge). Sealed: the
board stalls at the derived isothermal bound (reached 0.096 m vs
u_min 0.095 m), angle while closing ≤0.130 rad (guard 0.150), peak
grip at the 287 N cap, and the second-cycle energy delta closes
(+0.5 J vs +0.1 J delivered+leak). The wake/stale-load test passes
(resting board never woken, loads zero). Eight explicit coupling
variants were measured and rejected before this one (table below);
the solver-term drive is the stable form because the air spring
enters the step's minimisation implicitly.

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
| Lagged explicit pressure reaction (server) | Board slammed and rebounded through megapascal books (peak booked 6.5 MPa): the bag's spring at near-dead volume is ~10³× the grip stiffness, explicit at 60 Hz | **Rejected.** Shipped reaction (round 1, final): a solver Drive on the hinge joint to the mole-equilibrium angle (air torsional stiffness, stall-capped strength, flow-slope joint damping) — implicit in the step, stable at any stiffness; committed book stays measured-only |
| Force-balance predicted reaction (clone `step` at grip target) | Deadlock: predicted suction at the cap exactly cancels the grip; board pinned shut all cycle (pull at cap, u=0) | **Rejected** |
| Plan-velocity predicted reaction (clone at grip-plan velocity, clamped to stall pressure) | Phantom compression when the board lagged its plan limit-cycled (strokes 22–50 L, board flapping past target) | **Rejected** |
| Air-spring solver `Dashpot` (slope `A²·p_amb·DT/V` at the pressure centre, sea/aero pattern) | Present on the structure (1 dashpot, tick prints) but the board still accelerated through the tick-1 grip-plan yank (velocity 0.11 → 0.87 m/s in 3 ticks): in this rigid-group path the dashpot blocks do not engage as the structure-solver path assumes | **Rejected for this slice** (removed; revisit with step 4's formation path) |
| One-tick mole residual at measured volume | Non-monotone in p near dead volume (explicit port book outweighs held-air slope); solver brackets read 100 kPa–MPa roots on a slammed board | **Rejected as the solver form.** `step_at_volume` substeps by relative volume change (≤64 equal booked substeps); totals exact, roots physical |
| Node-load accumulation (`load[0] += force` per tick) | Node loads persist across physics steps (owners reset their own — the avatar pull-back is the precedent); `+=` accumulated −20 N/tick into a pin | **Rejected.** Server chamber applies load *deltas* against last tick's applied force/torque, wakes the board only on a nonzero delta (above a 1e-4 N noise floor), and clears the delta if the board frame goes missing (round 1) |
| Board-velocity extrapolation (θ=1) and midpoint clone (θ=½) predictors | θ=1: flap 54 L/cycle; midpoint clone: tick-rate buzz (720 ω-crossings/cycle, θ to 0.26 rad, 98–176 L/cycle) though the sealed stall bound itself held exactly (u_min 0.095 m) | **Rejected.** Superseded by the joint-drive coupling above (implicit solver spring), which holds the band with zero crossings |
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
- The server reaction rides the hinge joint's solver Drive (implicit
  spring to the mole-equilibrium angle, strength capped at the grip's
  hinge torque) rather than a pressure load: explicit load forms
  limit-cycle at the bag's stiff near-dead-volume spring (measured,
  rejected table). The drive's equilibrium uses booked moles only;
  the committed pressure always comes from the measured mole book.
- Chamber air is isothermal at ambient temperature (a bag at ambient);
  hot-air recirculation into the chamber is not modelled.
- Leather seam conductance and hide moduli are flagged estimates
  pending a measured bag (row comment).
- Board-weight bias in the server rig is the hinge virtual-work term
  at the current pose (exact for the rigid rig boards); multi-node
  structure boards resolve their pressure-centre node in step 4.

### Cost

Sim chamber step ~0.7 µs measured (budget <0.01 ms, §5.6 met with
14× to spare); per chamber per tick the server adds one equilibrium
bisection plus the measured-volume book — and
no tick work when no assembly is registered (the loop is over an
empty vec in every current scene).

### What step 6 inherits

`Chamber` + `ChamberGeom` + `shaft_load_torque_nm(dv_dtheta)` (Δp·dV/dθ)
as the τ_load entry point beside Cam's in the axle load map; the
crank/rod matter drives the same `ChamberDrive` force balance with a
shaft cap in place of the grip cap, and `StepOutput` gains its
chamber-flow record there. The reservoir is a second `Chamber`
weighted by its top board's weight through the same bias term.

## Addendum — Step 6: shaft-driven chamber (2026-12-15, agent/g3-heat-shaft)

Research §8 step 6 / §6.2–6.4, on branch `agent/g3-heat-shaft` (base g3
`654f379b`, bellows merged; save v31 / protocol 54 at brief time — **no
save or protocol change**: assemblies are runtime registrations like
step 5's, rebuilt by the provider, and `ChamberFlow` is per-step
runtime output). A waterwheel turns a geared crank; pin and rod work
the step-5 wedge's free board; the chamber lays `τ = Δp·dV/dθ` on the
crank shaft and blows the step-3 hearth with no hands on it; a weighted
second chamber between pump and tuyere smooths the blast. No bellows
kind, no menu (§6.4 binding, compliance below). No server hook and no
play scene: step 8 owns those.

### Decision and API

- **Registration** (`mech_world/work_chamber.rs`, beside Cam's
  `work_cam.rs`): `MechWorld::mount_shaft_chamber(axle, geom, crank,
  bias_n, downstream_gauge_pa, ambient_pressure_pa) -> Option<u32>`
  registers a stated build (step-5 `ChamberGeom`, crank-rocker layout,
  board-weight bias referred to the drive coordinate as the step-5
  hand rig states it). Refused when the axle is absent or the rod
  cannot assemble over a full turn (360-station sweep). Runtime only.
- **Crank geometry — the stated gap.** `creeer_mech::crank_slider_x`
  drives a slider on the shaft-axis line; a hinged board's grip point
  rides its hinge arc, which that path cannot express. Smallest
  additive adapter (no new mech kind, `creeer_mech` untouched):
  `CrankBoardGeom::board_angle` solves pin-circle ∩ grip-circle
  (crank radius, rod length, hinge centre in the crank plane; branch
  = intersection nearer the closed angle, continuous over a turn for
  any assembling layout) and `tip_gap` maps it to the drive
  coordinate (board length × sin opening for wedges, grip lever ×
  sin opening for piston travel). The rig's layout (70 mm crank,
  0.80 m rod, hinge 0.65 m from the shaft at 40°) sweeps the
  reference stroke 0.020–0.215 m (geometry test).
- **Load torque beside Cam, interval-exact.** Each tick the assembly's
  trial torque is `−W_shaft/Δθ` over the anticipated travel (Cam's
  interval form; `W_shaft` = boundary pressure work − bias work from
  a cloned chamber stepped at the anticipated volume — the shipped
  `step_at_volume` law, not forked). Because the jam ledger must
  close to ≤1e-6 relative, anticipation alone is not exact (the
  solved travel differs from the anticipated by `α·dt²/2`, and jam
  stiffness makes that a ~1e-3 relative work error — sized during
  design, see Measured and rejected). The island therefore re-solves
  from its tick-start drivetrain snapshot (a `Clone`) until applied
  torque and solved travel agree to 1e-9 relative (≤8 rounds,
  measured 2–3), after which booked shaft work `τ·Δθ` **is** the
  chamber's boundary book at the real travel. Frozen islands skip
  chambers exactly as they skip external work.
- **Books.** `ChamberOutput` gains three per-step books over the
  booked substeps: `boundary_work_j` (`−Σ p·ΔV`, J +in),
  `intake_work_j` (`Σ p·V_in`), `stored_work_j`
  (`Σ (p/p_amb)·Δ(p·V)`) — with the mole residual they satisfy
  `boundary = stored + nozzle work + leak work − intake work`
  per substep by algebra (verified to 3e-10 relative on the jam run
  below). `Chamber::book_transfer_mol` books moles transferred in
  from another chamber (the series composition's only new book).
- **Record** (`types/chamber_flow.rs`, split for the 400-line gate):
  `StepOutput.chamber_flows: Vec<ChamberFlow>` — per chamber per
  step: nozzle/intake/leak/transfer moles, pressure, volume, drive,
  shaft/bias/nozzle/leak/intake/stored/boundary works. Named for
  the record, not the build (no `BellowsHit`); runtime only.
- **Reservoir**: a second `Chamber` on the same assembly, stepped
  with the shipped force-balance `step` under its weight bias
  (`grip` stiffness/damping zero — the weight term alone sets
  `p = F_weight/A_eff`-referred pressure, state which: the
  `bias_n` generalized force of `ChamberDrive`). Each tick the pump
  chamber's signed nozzle book transfers in (`book_transfer_mol`)
  before the reservoir steps; the pump blows against the reservoir
  pressure (operator split, one tick lag, stated). Its nozzle
  record is the hearth feed. No reservoir code path: composition
  of the one chamber law.
- **Hearth join is rig-level** (brief): records' nozzle moles are
  window-averaged (0.1 s) into the step-3 `Hearth::step` exactly as
  the step-5 test joins them. No server hook.

### Measured (release, `mech_world/tests_chamber{,2}`)

Rig: `tests_rotor` float wheel (12 floats, R 1.0 m × 0.5 m, stream
2.2 m/s, immersion 0.35 m), gears 0.13 m/0.12 m (13:12, crank turns
negative through the mesh), step-5 reference wedge (L 0.75 m,
W 0.35 m pointed, dead 0.5 L), tuyere Ø10.7 mm (Cd 0.62).

| Case | Result |
|---|---|
| Waterwheel blast, 600 s | mean nozzle **238 L/min** (≥200), peak 0.1 s window 580 L/min, mean shaft power into chamber **76.0 W** (20–80), peak bed **1054 °C** (1050–1350), wheel ω settles with **0 sign crossings** in the final 180 s (bound stated in test: ≤4; flyweight inertia + stall torque above reflected peak load) |
| Bed margin honesty | 1054 °C is 4 K inside the band. The rig family sits on the hearth's pulsed-ignition cliff: window-mean peaks ≥641 L/min quench the bed outright (678 °C = start, never lit), 564–600 L/min light to a 1048–1060 °C plateau. No constant was fitted to the band; nozzle Ø was chosen in development from the orifice law so chamber capacitance flattens delivery under the cliff. Recorded, not tuned away (step 5's 16 K precedent) |
| Jammed nozzle (piston build, below) | settled max \|ω_wheel\| **0.0004 rad/s**, crank 0.0005 rad/s (true stick at 222 kPa held pressure, volume parked mid-stroke); nozzle book exactly 0; ledger shaft 639.91 J vs flow+leak−intake+stored−bias 639.91 J, **relative 4e-7** (≤1e-6 stated tolerance; shaft = boundary−bias to the same tolerance) |
| Reservoir ripple, settled 60 s | single chamber: mean 236 L/min, stddev **261 L/min**; with reservoir (piston bore 0.09 m², Ø15 mm tuyere at 900 Pa weighted pressure): mean 254 L/min (**+7.6 %**, within ±10 %), stddev **≈0 L/min** (weight pressure is volume-independent while the board is off its stops; piston travel used 0.243 m of the 0.40 m rig stroke) — ripple more than halved |
| Perf | worst batch (5×200 steps): mech+chamber **0.019 ms/step** vs plain mech step 0.003 ms on the same rig — 0.4 % of LAWS 11's 5 ms worst-tick budget; no threads/async |
| No regression | step-5 sim chamber suites unchanged and green; mech_world suite 54/54 (incl. Cam/blade tests untouched) |

### §6.4 compliance

No `MechKind::Bellows`, no chamber branch on any part kind: the load
asks what turns the crank and what volume its rod sweeps (`dV/dθ`
from the build's geometry), and the same code steps wedge and piston
builds (jam rig is a piston; blast rig a wedge). The §6.4 spawn-recipe
fallback is not taken.

## Addendum — Step 7: kiln walls, hollow-piece link, refractory failure (2026-12-13, agent/g3-heat-kiln; corrected in fix round 1, REVIEW.md 03:19)

Research §8 step 7 / §2.4/§2.7/§2.8.2/§5.4, on branch
`agent/g3-heat-kiln` (base g3 with the step-5 bellows merge
`27398173`, save v31 / protocol 54 — **no save or protocol change**:
wall islands, hollow links and refractory counters are derived
runtime state like the step-4 registry; persistence is step 9's,
deferred below). No named object kind anywhere (LAWS 1/7):
walls are bounding solids recognised from matter at rebuild,
damage is the ADR-0059 bond hook plus a leak area, and the
clay-vs-stone fuel bill emerges from row `k` alone (no row tuned).

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research §5.4 (this milestone's survey) | Per-wall-solid cavity nodes, hollow-piece outer/inner nodes joined by `k·A/L`, wall→ambient conduction in series, ordinary `creeer_thermal::Network` — no new solver | **Taken verbatim.** One network per island (wall island / hollow link), existing `Link::{Conduction,Convection,Radiation}` and `Network::receive` only; `creeer_thermal` untouched |
| Research §2.4 worked table (B.3) | `Q = k(T̄)·A·ΔT/L`: clay brick 0.8/0.20 m/2 m²/900 K = 7.2 kW; granite 2.5/0.30 = 15.0 kW | **Taken as the test rig** (§ Measured); the granite row's own `k(T)` curve (2.9→1.9 by 600 °C) is data and is reported against the table's nominal 2.5 separately |
| Lumped-cavity radiation (Incropera enclosure theory, via research §5.4) | Contents of a closed cavity exchange with walls at `ε_eff·A`, `F≈1`; stated error ~10–20 % fast vs a view-factor network | **Taken with its error stated.** `grey_exchange(A_contents, ε_c, A_wall, ε_w, F_share)` per wall unit (ADR-0010 already accepts pairwise-only radiation) |
| `heat_state::Lump` (step 1) + `MemberHeat` outer pattern | Two-node split for thick solids; outer convection+radiation to surroundings | **Taken.** Wall units are the same two-node construction (planar halves here: hot-face/cold-face, the §2.4 pair the shock gradient reads); the hollow link's outer/inner is the same split with the inner boundary at the charge |

### Decision and API

New `enclosure/wall.rs` + `enclosure/hollow.rs`;
`heat_state/refractory.rs`; additive fields on `Lump` and on
`EnclosureSpec` (`walls`, empty = step-4 path bit-identical).

- **Wall nodes from solids.** Each stated `WallSolid { solid,
  material, damage }` becomes two half-mass nodes (inner hot face
  ← `heat.surface_k`, outer ← `heat.core_k`) joined by
  `Conduction{k(T̄)·A/L}`: `A` is the summed hot-face area —
  exterior faces (shared cell faces excluded) grouped by plane
  (normal + offset), the largest group's total, measured from
  the cells (fix round minor 5; single-cell values unchanged),
  `L` its `min_thickness`. The outer node trades with the
  surroundings by the still-air convection correlation plus
  radiation at the row emissivity over half its exterior surface
  (outer face + half the edge sides; the inner face belongs to
  the cavity). Where a rebuild states walls, the hearth's stated
  conductance and bed-to-ambient radiation area are zeroed and
  the island books the loss instead: per step the enclosure
  computes cavity radiation `σ·grey_i·(T_bed⁴ − T_inner,i⁴)·dt`
  at start-of-step temperatures (Jacobi, the hearth's own split
  discipline), deducts exactly those joules from the bed lumps
  (`FuelLump::add_sensible_j`, pro-rata lump surface) and credits
  them to the wall inner nodes (`Network::receive`) — one path,
  never both books. Gas→wall direct convection is not separately
  booked in this coupling (the cavity book is contents radiation;
  the gas still trades with the bed through the hearth's bath
  link) — stated limit below. This is lump↔*wall* radiation; the
  step-4 addendum's rejection was lump↔*lump* cavity links for
  clamp front-spreading, a different link, untouched and not
  re-litigated here.
- **Generic hollow-piece link.** `HollowLink::new(&HollowLinkSpec)`
  (fix round blocker 1, LAWS 1/7): built only from measured
  numbers — outer area, inner area, wall thickness, wall mass,
  material row, charge mass/material, cavity area/emissivity,
  jet speed, pressure, gravity, initial K. The constructor
  matches no `Form` and names no object kind, so a block, rod or
  lump wall measured the same way links the same way (the
  pre-fix block-only, kind-named link is deleted). Conduction
  area is the geometric mean of the measured outer/inner areas
  (stated, form-independent); the outer node (wall mass) gets
  lumped-cavity radiation `F≈1` + jet convection at a stated
  nozzle speed, the inner node is the charge, joined by
  `Conduction k·A/L` across the measured wall thickness.
  Standalone rigs drive it with fixed cavity/gas nodes; the test
  rig deducts its stored gain from the bed lumps exactly, as
  the enclosure coupling does.
- **Refractory hooks (all from pack rows; no row, no damage).**
  `RefractoryState` lives on `Lump` and on each wall unit (runtime
  only). Stated mappings, monotone and bounded in [0, 1]:
  *gradient* — episode-based (fix round blocker 3): while the
  node-pair gradient exceeds the row `shock_gradient`, the
  episode's peak excess is tracked at damage
  `0.02·(peak_excess/shock)²` (0.02 a stated universal modelling
  constant, not per-material; every material enters through its
  row shock value and its measured node gradient), banked when
  the gradient falls back under the shock level. A wall held at
  a steady operating gradient therefore holds constant damage
  once its episode peak is set — measured 0.03788 at day 1 and
  day 7 under a 732 K steady gradient — while a fast ramp's
  overshoot peak damages more than a slow ramp's quasi-steady
  peak (planar rig below). The pre-fix linear rate
  `(excess/shock)·dt/τ` is deleted (it consumed a steady-gradient
  wall in ~1 day: measured saturating to 1.0); *inversion* — a completed cycle (crossing of the
  row inversion temperature by the mass-weighted mean node
  temperature, then a crossing back; stated in the test) adds the
  row's volume jump (granite 0.01); *service* — running maximum
  strength loss at the hottest node, row strength-curve ratio ×
  a linear fall from the service limit to zero at twice the
  limit (granite's limit is its solidus, clay's its slump onset —
  the row anchors where softening ends). Damage feeds the
  existing bond machinery through `heat_state::apply_bond_damage`
  (a bond severs when damage reaches its ADR-0059 scatter
  tolerance), wired into `WallIsland` stepping on damage
  increases only (fix round minor 7a — retained solid per unit,
  never O(bonds) unconditionally) and books leak area
  `Σ face_i × damage_i` at rebuild, split half inlet / half
  outlet in the draft loop. `EnclosureOutput` gains
  `cavity_to_wall_j` / `wall_to_ambient_j` so the combined
  solid+gas+wall ledger closes in tests.
- **Inheritance kept:** rigs stating no walls take the step-4
  path unchanged (same `wall_g`, same radiation areas, new
  output fields zero) — proven by the unchanged step-4 sweep and
  golden-value asserts (fix round minor 9: draft 2.661876338200
  Pa, bed 1002.42303576068 K and char 5.213306367913 kg after
  600 s on the step-4 rig, wall output fields zero; a
  rebuild-vs-rebuild equality remains only as an additional
  determinism assert). `creeer_thermal`, hearth internals, bond
  machinery (beyond the hook call and the scatter constant's
  visibility), save/codec/protocol: untouched.

### Measured (release tests)

| Rig | Result |
|---|---|
| §2.4 conduction rig (face ΔT = 900 K across the wall; boundary cavity temps calibrated by bisection on cavity temp only so the measured inner−outer ΔT is 900 K ±5% — stated in the test, Q read afterwards, never fitted) | Clay brick `k` 0.8, L 0.20, face 2 m²: cavity 1380.9 K, faces **1099.9 °C / 199.9 °C**, ΔT_wall **900.0 K**, `k(T̄)` 0.800 at T̄ 923.0 K, **Q 7200 W** — inside the nominal band 5400–9000 W and at the row formula. Granite L 0.30: cavity 1421.5 K, faces **1137.6 °C / 237.6 °C**, ΔT_wall **900.0 K**, `k(T̄)` **1.900** at T̄ 960.7 K, **Q 11400 W** — inside the nominal band **11250–18750 W** (150 W over the lower edge: the row curve at the wall mean, honestly) and at the row formula `k(T̄)·A·ΔT_wall/L`. No row edited (fix round blocker 2, lead ruling: the table's ΔT is across the wall) |
| Cavity→ambient system rig (characterised, NOT the §2.4 comparison: 900 K cavity→ambient with surface resistances in series) | Clay: **5857 W** conduction = 5859 W outer loss (inner 910 °C, outer 178 °C, ΔT_wall 732 K). Granite: **9011 W** = 9015 W outer (inner 905 °C, outer 210 °C, ΔT_wall 696 K). Decomposition of the pre-fix −40% vs the 15.0 kW nominal stands as the system characterisation (row `k` at mean −22% × surface-resistance ΔT share −23%); it no longer stands in for the §2.4 test. Ledgers close <1e-9 |
| Hollow link window (step-3 rig variant: 100×50 g char, Ø0.10 m bed, 300 L/min, lit 1273 K; Rod-measured inputs R 0.08 m / L 0.24 m / wall 0.015 m; bed peaks 1156 °C with the sink booked) | Inner crosses **1050 °C at 575 s** with the outer then at 1095 °C (charge lags its wall); outer crosses **1150 °C at 669 s** with the inner then at 1084 °C (≥1050 °C by then); both inside the stated 300–2700 s windows; network ledger ≤1e-6 (measured <1e-9 in the pre-fix geometry); bed deductions = link stored gain to 1e-6. (Block-geometry rig measured inner 690 s / outer 753 s pre-fix; 20-lump beds and 950 K starts quench — rejected rigs below) |
| Inversion: 20↔700 °C ×3 on a 0.2 m block lump | Granite **3 cycles, damage 0.0300** (= 3 × row jump 0.01); clay_fired control **0 cycles, 0.0000** (no inversion row) |
| Gradient episode rigs (fix round blocker 3, three rigs) | **Steady hold** (planar clay L 0.20 m at a 732 K steady gradient > shock 350 K, held 7 days at dt 60 s): damage **0.03788 at day 1 and 0.03788 at day 7** (growth 0 ≤ 0.01, total < 0.5). **Planar fast vs slow** (one-face WallIsland, L 0.10 m stated rig — the §2.4 thin-brick row; cavity step to 1473 K vs 72 h ramp, same 1400 K hot-face peak): fast **0.08293**, slow **0.03860** (ratio 0.465 ≤ ½). **Lump block** (uniform heating to the same 900 K core peak, retained additional rig): fast **0.01121** (max gradient 612 K) vs slow 72 h ramp **0.00000** (max 17 K) |
| Crack → leak → sag (step-4 pile + clay wall; wall driven past its 1050 °C service limit standalone to damage 0.0912) | Rebuild books leak **0.182 m²** (control 0.0000); final bed **125 °C vs control 213 °C (−88 K**, band ≥50 K stated in the test) and final gas 31 °C vs 269 °C; combined solid+gas+wall energy ledger rel **3.4e-13** |
| No regression | Step-4 enclosure sweep, hearth sweep/strata, fuel and heat suites green unchanged (74 tests in the targeted run); step-4 golden values pinned (above) plus a bit-identical-rebuild determinism assert |
| Perf (minor 9) | 60-node wall island (30 solids): **≤0.5 ms/step asserted** (was `<` the whole 5 ms tick pre-fix; reviewer measured 139 µs/step worst-of-5 under load). Estimator corrected to the step-3b window form after the plain rep-mean worst-of-5 proved preemption-dominated on this machine (CPU 100% from parallel agents; rep means swung 227 µs–1.47 ms at identical code): each of 5 reps searches up to 40 windows of 50 steps for a clean window (every step ≤0.5 ms), genuine cost fails every window. Measured worst clean-window max 55–495 µs/step across runs (0.4–9.9 % of the tick; unloaded rep means ~33 µs) — node count asserted == 60, the §5.4 bound |

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Wedge build jammed (reference seam, leather row 1.25e-7 m³/(s·Pa·m)) | Does not stall at any gearing: settled leak-pumping at wheel 2.32 / crank 2.90 rad/s (13:12), crank 1.27 rad/s (2:1 step-down). At jam pressures (~20 kPa) the seam passes ~330 L/min — the swept volume — so the balance point is pumping speed, not stick | **Rejected as the stall rig.** The stall the research intends needs a seal; recorded here because step 5's row value is an unmeasured estimate and this is its first jam-pressure consequence |
| Ring-sealed piston, 50 µm clearance (G ≈ 1e-8) | Crawls through dead centre every rev: settled p −104 Pa…255 kPa, mean \|ω_wheel\| 1.156 rad/s (min 0.28) — leak during the slow crawl feeds the cresting | **Rejected.** G ∝ h³: a lapped 5 µm bore (G ≈ 1e-11) sticks truly (table above) and is the shipped jam rig |
| Anticipated-interval torque without re-solve (Cam's form alone) | Sized in design at ~1e-3 relative ledger error: solved travel differs from anticipated by `½α·dt²` per tick and jam stiffness (`dp/dV ≈ −p_abs/V`) converts that directly into work error — over the ≤1e-6 tolerance | **Rejected as the booking.** Shipped form re-solves to a fixed point (above); the jam ledger then closes at 4e-7 |
| Quick-return crank layouts (720-station sweep, 161 candidates) | Best delivery peak per unit stroke 0.470 vs the shipped layout's 0.493 — 5 % flatter delivery peaks | **Not taken for its own sake**; the shipped layout is that sweep's best family (0.65 m hinge distance, 70 mm crank, 0.80 m rod) at the reference stroke — recorded so step 8 does not re-search it |
| `MechKind::Bellows` primitive | Research §6.4: hand pumping fits no shaft-kind mould; volume must track built geometry | **Rejected** (compliance above) |
| Granite steady loss vs the §2.4 table value under the cavity→ambient rig | Measured 9011 W (−40 %): row `k(T̄)` 1.94 (−22 % vs nominal 2.5) × surface-resistance ΔT share 695/900 (−23 %) | **Rig definition rejected, superseded (fix round blocker 2).** The lead ruling: §2.4's ΔT is across the wall; on the calibrated ΔT_wall = 900 K rig granite reads 11400 W (inside 11250–18750, no row tuned, no surface link dropped — the conduction comparison needs none). The cavity→ambient numbers stay as the labelled system rig above |
| Linear gradient rate `(excess/shock)·dt/τ` (pre-fix) | Steady hold at 732 K gradient saturates to damage 1.0 within a day; planar slow arm clamps at 1.0 (fast 0.0176) | **Rejected and deleted** (fix round blocker 3). Replaced by the episode mapping: steady hold 0.03788 day1 = day7; planar fast/slow 0.08293/0.03860 at L 0.10 m (at L 0.20 m the same mapping measured ratio 0.61 — thickness is the stated rig variable, recorded here); Lump rig retained as an additional rig (fast 0.01121, slow 0) |
| Ledger-window steady-loss measurement | Island sleeps at steady state (1e-6 K/step threshold): a dissipated-joules window reads 0 | **Rejected measurement.** Steady loss is measured as the conduction-link flux from node temperatures, cross-checked against the outer face's own convection+radiation loss (agreement ≤0.1 % measured) |
| Hollow-link rigs: 20-lump step-3 bed; 950 K lit starts (any bed); Rod wall 25 mm | Bed quenches monotonically under the booked link sink (peak = start); outer reaches only ~150–340 °C; the 25 mm Rod wall (5.74 kg shell) likewise quenches the 100-lump bed (peak 1002 °C) | **Rejected rigs.** Adopted: 100-lump (5 kg) bed on Ø0.10 m lit at 1273 K (research 2.2 glowing pockets) — bed peaks 1156 °C with the sink booked; Rod wall 15 mm (low end of the §2.7 15–25 mm range): crossings inner 575 s / outer 669 s. The kind-named Block-only link that panicked on other forms is deleted (blocker 1) |
| Small forge-enclosure sag rigs (1–4 char lumps, draft vents, cold wall) | Bed never ignites (peak = 950 K start falling); wall sink ~10 kW at ΔT⁴ overwhelms draft-limited chemical power | **Rejected rigs.** Adopted: step-4 pile + driven damage 0.0912 (leak 0.182 m²): the leak first feeds the burn, then the through-flow overwhelms it and the bed/gas sag (−88 K final). At small damage (0.0117, leak 0.023 m²) the same rig runs *hotter* final (+78 K) — the sag is the high-flow regime, stated in the test |
| Bond hook on single-cell wall solids | A one-cell box carries no internal bonds to sever | **Stated limit, not a workaround:** damage still books leak area; severing applies where multi-cell solids carry bonds. The hook is wired into `WallIsland` stepping (minor 7a: applied on damage increase only — a stepping test severs all bonds at full seeded damage, none at zero; direct hook test on a ringed stem unchanged) |

### Limits (also in docs/future-improvements.md, Heat)

- No server-side assembly formation: shaft chamber assemblies
  register with stated geometry (step-5 pattern); detecting a
  crank-rod-board build from matter in play, and joining its
  reservoir outflow to a hearth, is step 8 / the step-4 registry's
  work. Assemblies are runtime-only (not persisted); a saved world
  rebuilds them by registration like step 5's.
- Reservoir board end-stops are unmodelled in the law (the piston
  travel is unbounded in `ChamberGeom`); the rig asserts its travel
  stays inside the stated stroke. A board driven onto its stops in
  play needs the stop booked as a volume bound at formation (step 8).
- Pump→reservoir coupling is an operator split (reservoir pressure
  lagged one tick into the pump's downstream); the transfer itself
  is signed through the connecting orifice — backflow drains the
  reservoir into the pump on its intake stroke, as a tubed build
  would. A flap at the reservoir inlet is build matter (step 8
  formation), not code here.
- Board-weight bias is the step-5 constant referred force (small
  opening angles); a wide-swing build would state `bias(θ)`.
- Crank branch selection is by proximity to the closed angle at
  registration; layouts whose two assembly branches pass within
  that proximity over a turn are refused implicitly by the
  assembled() sweep only when they fail to assemble — a layout
  assembled on the wrong branch would need its closed angle
  restated by the registrant.

### Cost

Per tick with chambers: 2–3 drivetrain re-solves of the chamber's
island (snapshot `Clone`) + one trial chamber step per round + the
actual step(s) — measured 0.019 ms/step worst batch on the rig
island (plain step 0.003 ms). Islands without chambers pay one
snapshot-free pass exactly as before (the round loop runs once).
No chamber, no cost: the take-out is an empty vec in every current
play scene.

### What step 7/8 inherits

The registration + record API above: step 8's play scene forms
assemblies from built matter (crank pin + rod solid + hinged boards
→ `mount_shaft_chamber` with measured stations), routes the
reservoir stage's nozzle book into the hearth port, and persists
nothing new (formation re-derives assemblies on load, step-5
pattern). Kiln-wall work (step 7) consumes the same records.

### Limits (also in docs/future-improvements.md, Heat)

- **Counter/damage persistence is step 9's:** inversion cycles and
  damage components are runtime state on `Lump`/wall units; a
  save/load restarts them (a rebuild may seed the damaged fraction
  from the previous runtime, as the sag rig does). Deferred row
  added there per the brief.
- No server hook feeds live wall solids into rebuilds yet (the
  registry consumes stated `WallSolid`s, rig-driven like step 4).
  Several components in one rebuild each build an island from
  the same stated walls, so booked wall leak/sink duplicates
  per component — non-conserving system-wide (fix round minor 6,
  option (b) deferral: pinned by a 2-component test recording
  0.286229 m² booked per component; the step-8/server hook must
  own a single island — future-improvements row added).
- Approximations stated in code: conduction area = summed
  hot-face (coplanar) area; outer area = half the exterior;
  planar halo masses 50/50; cavity `F≈1` (~10–20 % fast);
  gas→wall convection not separately booked in the enclosure
  coupling; service fall-to-zero at twice the limit is a stated
  mapping pending row-curve fits per material (no per-material
  code constants). One shared `retained_fraction` helper backs
  `strength_fraction`/`service_loss_from` (minor 8; numbers
  unchanged: inversion 0.0300, sag −88 K).
- Gradient damage is episode-based (above): a steady operating
  gradient holds its episode damage without growing (measured
  0.03788 flat over 7 days); the shock-gradient row values
  remain estimates (granite's unsourced in-row) to fit when
  thermal-shock data is sourced.

### Cost

No tick work added (no production caller yet, by design — the
registry remains rig-driven). Wall island step measured above:
≤0.5 ms/step asserted (window estimator, minor 9 correction),
clean-window maxima 55–495 µs/step for the full 60-node bound
at dt 0.1 s under 100 % machine load; the enclosure step's
cavity book is O(lumps + wall units) arithmetic on top of the
unchanged hearth step, and bond severing runs only on damage
increases (never O(bonds) per step unconditionally). Rebuild
adds one face-area pass per stated wall solid.

### Fix round 1 dispositions (2026-12-13, REVIEW.md 03:19 FIX FIRST @ `5c9675a2`)

Red tests first (`b25e3436`: steady-hold saturating, planar slow
clamping, granite nominal failing at 9011 W on the old rig,
hot-face area 0.5 not 1.0 m², hollow link and bond-stepping
accessors absent; goldens/pins green by design), then the fix
(`4ae56835`), then this correction. Blocker 1: generic
`HollowLink` from measured inputs, kind-named link deleted
everywhere in code/ADR/future-improvements (research survey
wording untouched). Blocker 2: §2.4 measured at its own
definitions (table above); the pre-fix hybrid assert withdrawn
by the lead ruling, nominal bands restored and passing, no row
edited. Blocker 3: episode gradient mapping with all three
rigs measured above (no escalation needed). Minor 4: ordering
asserts restored (outer hotter at inner crossing; inner ≥1050 °C
by the outer crossing; no first-crossing claim). Minor 5:
summed coplanar hot-face area. Minor 6: option (b) deferral —
pin test + Limits above + future-improvements row; silent keep
rejected. Minor 7: option (a) wired into stepping. Minor 8:
shared service helper + bonds-owned scatter constant (damage
asserts unchanged). Minor 9: perf ≤0.5 ms/step; no-walls
goldens. No save/protocol change.

## Addendum — Step 8: play scene, perf gate, glow ramp (2026-12-15, agent/g3-heat-scene)

### Prior work

No new survey was needed: step 8's design is the research plan's
own (`docs/research/g3-fire-and-heat.md` sections 5.6/5.7/8 step 8,
the FAO clamp band 2.8.3, the step-3/5/6 rig bands), executed on
the landed machinery of steps 3-7 and metal S2/S3. The one piece
of outside data is the CIE 1931 2-degree colour matching table
(380-780 nm, 5 nm steps; colour-vision laboratory values as
carried by the colour-science project, BSD-3-Clause, source
stated in `creeer_art/src/blackbody.rs`) — standard observer data,
not a game approximation — and Charity's blackbody sRGB table
(already cited in the sandbox ramp this step replaces), used as
anchor checks, not as the ramp (see Measured and rejected).

### Decision: one scripted scene composing the landed rigs

`crates/creeer_server/src/world/heat_scene.rs` (+ `heat_scene_forge`
/ `heat_scene_clamp` siblings) runs, in tick-counted bench time at
the game's own rates (no time-skip mechanic added), the sequence
the player will play:

- **Forge (600 s bench).** Four S2 hot sites live (step-3 bed:
  20 x 50 g born-char lumps at the 950 K lit start, O0.15 m top,
  wall 1.0 W/K; 0.3 kg bronze charge in a stated 6 cm fired-clay
  cube). Site 0 is driven by the step-5 reference chamber pumped
  by the scripted hand (trapezoidal target, ADR-0036 grip numbers,
  26 strokes/min): each 0.1 s window's booked nozzle moles become
  the site's mean airflow through `HotSite::set_airflow_m3_s`, the
  seam step 5 landed for this caller. Sites 1-3 run at the stated
  steady 300 L/min (step-3 sweep peak arm) as rig input data.
- **Clamp (9 h bench).** The step-4 pile (18 x 1 kg spruce lumps,
  air-dry 0.15 mdb, lit at 425 degC): banked earth shell at the
  calibrated 10 % uncovered share with the step-4 vent set open
  for 6 h at 1 s steps, then sealed (vents shut, full shell; the
  rebuild carries the reacting lump states — `FuelLump` gained a
  `Clone` derive for exactly this state-preserving rebuild, API
  only, no physics change) for 3 h, then opened and read out.

The scene is rig-composed, not a `Play` Acts scene: stated plainly,
the bench bypasses the hosted world entirely and no player build,
charge, stack or pump in play is exercised. The live server hooks
these rigs will eventually hang on do not exist yet (chamber
formation from matter and nozzle-to-site routing, enclosure live
feed — `docs/future-improvements.md` rows; owner pending the lead
engineer's decision, ESCALATE.md 2026-12-15 — research step 9
assigns save/protocol/parked, not formation). Fix round 1 measured
the existing server grip path at the scene's player cadence
(26 strokes/min, `chamber_tests2::pump_at_player_cadence`):
**60 L/min mean** (about 2.5 L/cycle steady, peak grip 265 N near
the 287 N cap, energy books closing; sealed twin delivers 0 at the
cap) — below the sustained 260-340 L/min forge band, so the scene
core stays on the scripted hand at the chamber's drive coordinate
(step 5's player-action model). Shaft-driven blast (step 6)
remains the recorded variant, per the brief's preference.
`--play-bench heat` in the client runs the same runner headless
(hour-scale burns cannot be paced at 60 fps in a frame bench) and
prints the table; `--gate` fails outside the bands. Save 32 /
protocol 55 unchanged: no temperature replicates yet (step 9 owns
save/protocol/parked and replication; planet glow from replicated
T is deferred there, recorded below).

### Measured outcomes (bands vs sources)

Forge segment (`heat_scene_tests::scene_outcome_bands`, T1):
peak bed **1113 degC** at mean blast **285 L/min** (step-3 band
1050-1350 degC at 200-400 L/min; step-5 sustained band 260-340
L/min), final bed 975 degC, charge 1263 K, pool solid fraction
reached **0.000** (fully molten at the peak; 0.062 at segment end
as bed and charge cool together — melt-ready per S1's partly-
molten band, fraction < 1). The three steady sites peaked at
1135 degC (the step-3 steady arm). Clamp: char **4.868 kg** from
18.0 kg dry (20.7 kg as stacked air-dry), i.e. **47.0 kg per
200 kg air-dry** scaled — inside research 2.8.3's 33-50 kg band;
virgin (brands) 0.000 kg, ash 0.144 kg, peak bed 755 degC. The
scale statement is the ratio above, printed wherever the band is
quoted. Brands at zero against the research's realistic 5-15 kg
per 174 kg dry: the rig seals after the front has worked six
hours vented, so the remaining virgin cooks out sealed; a player
sealing earlier leaves brands this rig does not model as a
separate outcome failure — recorded as a limit, not tuned.

### Perf gate (T2) and determinism (T3)

Scene ticks (72,600 master ticks: 36,000 forge at 60 Hz with four
sites stepping at 10 Hz amortized, 36,600 clamp island steps
including the fix-round cool/open segments):
p50 0.018 ms, **p99 0.122 ms, raw worst 1.24 ms** in the
unloaded bench run quoted at the gate (a later loaded-suite run
of the same code recorded raw worst 26.54 ms with p99 unchanged
at 0.122 ms class — scheduler preemption on the shared machine,
not tick work). Assert form, following the step-3b strata
precedent (ADR step 3b, perf estimator): raw worst/p99 always
printed; the worst gate asserts a clean window exists (600
consecutive ticks all <= 5 ms; a genuine sustained per-tick cost
over budget fails every window, sabotage-proven there). The
forest half stages four discovered sites in a live `ServerWorld`
on the home terrain (49 generator trees within 30 m of the
spawn; beds still awake at 478-532 K after 600 ticks) and times
`step()`: p50 0.032-0.054 ms/tick across runs, raw p99 2.1-4.0 ms
and raw worst 5.1-6.2 ms on this loaded machine (parallel agents
compiling throughout; spikes cluster on the 10 Hz island ticks),
clean 60-tick windows passing both gates in every run. The
unloaded structural cost is the scene-run numbers plus step 3b's
4-site measurement (0.102 ms per 0.1 s step); discovery churn is
inside the forest tick times. No scene-owned cost needed fixing
(sites sleep cold; membership is cache-only since S2 fix round 1).
Replay (T3): two full runs, outcome hash (FNV-1a over the
asserted temperatures/phase/masses) identical,
`f345535cffaae174` both runs in the recorded run.

### Glow ramp (T4) and style goldens

`creeer_art::blackbody`: Planck spectrum integrated (Simpson,
5 nm CIE table) to sRGB chromaticity, cached in a 2048-entry LUT
(798-2400 K, linear interpolation in linear light; `None` below
the Draper point). `physics_view`'s sandbox `incandescent` now
reads it (research 5.7's replacement of the ad-hoc ramp; strength
presentation unchanged). Test (T4): LUT vs an independent 1 nm
Simpson integration, worst **DeltaE00 0.33** at 1948 K over
798-2000 K (gate < 2). Charity anchors: 1500 K DeltaE00 1.88,
2000 K 0.52 (pass); 1000 K measures 3.33 — Charity's green there
sits off the Planck locus, so that anchor is rejected as an
oracle (table below), not fitted to. Style-board entry: a
`glow-ramp` image (13 cubes, 800-2000 K) generated by
`--style-board --all`; **goldens pending user approval**
(art-style 11.5) — `cargo xtask ci`'s style-board step will list
`glow-ramp` as a missing golden until the user saves it; this
branch does not self-approve. Generated values (800 K #ff0000,
900 K #ff0000, 1000 K #ff1700, 1100 K #ff3300, 1200 K #ff4400,
1300 K #ff5100, 1400 K #ff5c00, 1500 K #ff6600, 1600 K #ff6f00,
1700 K #ff7700, 1800 K #ff7e00, 1900 K #ff8400, 2000 K #ff8b16 —
printed by `--play-bench heat`, table in the validation report).

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Clamp vent 1 h then seal 3 h | Char scaled 53.0 kg/200 kg air-dry (band 33-50) | Rejected as the scene's tending: sealing before the front's burn-loss is paid overstates yield; vent extended (input choice, physics untouched) |
| Clamp vent 3 h then seal 3 h | 50.6 kg/200 kg | Still over; vent extended to 6 h (step-4 sweep length): 47.0 kg, in band |
| Charity 1000 K anchor (#ff3800) as ramp oracle | CIE Planck integration gives #ff1700, DeltaE00 3.33; 1500/2000 K anchors agree (1.88/0.52) | Rejected at 1000 K only; ramp follows the integration, discrepancy recorded here and in the test |
| Analytic Gaussian CMF approximation (Wyman et al. coefficients as remembered) | DeltaE00 2.5-4.5 against the Charity anchors at 1000-2000 K | Rejected: memory-typed coefficients; shipped CIE table instead (source stated in code) |
| Forge driven through the server grip path at player cadence (fix round 1 measured; originally an unproved rig-constant claim, corrected) | At 26 strokes/min the gripped board delivers about 2.5 L/cycle, **60 L/min mean**, peak grip 265 N, books closing (hand+bias 7.9 J vs delivered+leak 5.5 J); sealed twin delivers 0 at the 287 N cap. The 12 s rig's 12.5 L/cycle does not transfer to cadence | Measured bound replaces the claim: below the 260-340 L/min band, so rejected for the scene core this round; formation/routing owner pending the lead engineer's decision, scripted hand used per step 5's model |

### Limits (formation owner pending the lead engineer's decision; save/protocol/parked/replication to step 9)

- No live server hook: chamber formation from matter, nozzle-to-
  hearth routing in play, enclosure live feed and wall feed all
  remain rig-stated (future-improvements rows carried forward;
  this scene feeds the site through step 5's stated seam). The
  bench bypasses the hosted world; no player build/charge/stack/
  pump in play is exercised by this scene.
- Planet glow is not drawn from replicated temperature in play
  (step 9 owns save/protocol replication); the LUT proves the
  ramp and the sandbox reads it, the planet path still shows no
  temperature.
- Clamp brands read 0.000 kg (see above); the one-node lump's
  sealed-virgin exotherm (peak 755 degC here) is the step-4
  recorded limit, unchanged.
- Kindling/ignition is not modelled: forge bed and clamp start
  from the rigs' stated lit states (950 K / 425 degC), as steps
  3-4 state theirs.
- `cargo xtask ci` style-board will report `glow-ramp` missing
  its golden until the user approves and saves it (11.5).

### Fix round 1 dispositions (2026-12-15, REVIEW.md 13:44 FIX FIRST @ `81c26502`)

Red tests first (`8570d93c` cadence parametrisation + measurement;
`bef3c9ee` estimator/hash/clamp-ticks reds — 8 compile errors on
`81c26502`), then the fix (`6efd9bff`), then this note.
R1 (escalated, fenced): no hook built this round; the grip-path
claim is now measured (Decision above; table row corrected).
R2: one estimator `heat_scene::tick_gates_pass` (clean window,
both gates inside it; windows 600 scene / 60 forest as named
constants) now backs the scene test, the forest test and
`--play-bench heat --gate` — the bench's former raw-worst/p99
gate is removed in favour of it (recorded here, not silent);
synthetic-vector tests pin sustained-6 ms false, one-spike true,
sustained-3 ms false, short-input false. Bench rerun after the
fix (loaded machine): exit 0, raw worst 4.08 ms, raw p99
0.110 ms, estimator true. R3: clamp gains stepped COOL (3600 x
1 s sealed; measured decay seal-end 254 degC -> 209 degC) and
OPEN (600 x 1 s vented read-out; final bed 175 degC, char
unchanged at 4.868 kg = 47.0 kg/200 kg — yield re-measured
inside the band, no retune). R4: `ForgeOutcome` records pool
mass at the minimum-fraction point and at segment end from the
pool bulk (0.3 kg both, bronze charge mass conserved); the hash
mixes both pool masses and both tick counts — new recorded hash
**`3ecfdaf9a8ebd430`** (supersedes `f345535cffaae174`).
R5: hand/chamber rig extracted to `heat_scene_rig.rs` (sources
per constant; sim test helpers untouched — cross-crate promotion
deferred in future-improvements). R6: dead oxidised-carbon book
removed from `run_clamp` (totals unchanged). R7: blackbody docs
corrected (LUT is chromaticity only; sandbox keeps its own
strength; planet glow waits for step 9). R8: T4 labelled as
quantisation/interpolation proof sharing CMF/matrix/formula
with external agreement only at the Charity anchors; first LUT
build measured **11.9 ms** single-threaded on the bench path
(loaded machine), warmed by the bench's first lookup; no client
startup restructure. `cargo xtask fast` passes after the round.

## Addendum — Step 9: save, protocol, parked hearths (2026-12-15, agent/g3-heat-save, save v36)

Research §8 step 9 (binding) on branch `agent/g3-heat-save` (base
g3 `3959c96b`, save v34 / protocol 58 — **save 35 taken here** for
the `HOTS` section, renumbered to 36 at merge above g3's GS-3 35.
**Protocol stays 58 in-branch** (g3's 59 stands): no wire change, evidence
below). A lit clamp/forge bed now (a) resumes bit for bit after
save/load, (b) keeps burning at a coarse parked rate while nobody
is near, in real time, and (c) glows on clients from the spec heat
that already replicated. No away-time catch-up anywhere (sleep is
the player's time-skip, hosted elsewhere); no timer anywhere (the
parked step is the same step at dt = 1 s).

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research §8 step 9 + §5.6 (this milestone's survey) | Save: per-hot-solid enthalpies + fuel fractions, per-gas-lump moles/T/ports, migration missing→ambient/cold in one place. Protocol: quantised temperature, change-gated >5 K, 2–5 Hz. Parked: 1 Hz abstract rate, same law coarser (LAWS 4), tolerance stated | **Taken as the design.** The inventory below narrowed it: enthalpies/fractions already persist for solids; the gaps are the hearth parcel's history books |
| ADR-0016 multi-rate + ADR-0020 measured-rate pattern | Slow islands step beside the tick at their own rate; parked rates are probed from the full step, never scripted | **Taken.** Parked hot sites accumulate the 10 Hz calls' dt and step the same `HotSite::step` at dt = 1 s |
| ADR-0013/0065 step-3 spike (parcel equilibrium, warm-started) | The hearth step's Newton solve starts from the previous equilibrium | **Taken with its consequence:** warm starts are continuation state (a cold restart lands on a neighbour root's last bits), so they persist with the snapshot |
| Previous steps' persistence (v26 SolidHeat, v27 bulk phase, v34 alloy) | Spec-trailing fields with `>=` gates and cold defaults — the save.rs header pattern | **Pattern taken.** `HOTS` is a new optional section instead of spec trailing fields because the bed is a `Bulk`, not a solid spec; missing section → no hearth state (rebuild from bulks), the one migration site in `save.rs`/`hots.rs` |

### Persistence inventory (measured before any codec code)

| State | Verdict | Evidence |
|---|---|---|
| `SolidHeat` (surface/core K, moisture, charred) on specs | **Already persisted** (save v26) **and replicated** (protocol 51, spec bytes) | `solid/spec_codec.rs` gate `>= 26`; `Drawn::Solid` spec bytes in `replicate.rs`. Client paint ignored it (`SURROUNDINGS`/`None`) — fixed here, no wire change |
| `Bulk.phase_fraction_solid` | Already persisted (v27) | item codec gate `>= 27` |
| SOLI alloy + cooling rate | Already persisted (v34) | `spec_codec.rs` gate `>= 34` |
| Per-lump fuel books (virgin/water/char/ash, held enthalpy, peak severity, converted/pyro books, char reference) | **Gap — persisted here** (`FuelState`, 12 f64/lump in `HOTS` / enclosure snapshot) | Rebuild from `Bulk` (mass+temperature) + born fractions loses ash, peak and every telescoping book; `hot_site_build.rs` born-state construction |
| Gas layers (moles/T/p/V per layer, path fractions, equilibrium warm starts) | **Gap — persisted here** (`HearthState`) | A rebuilt hearth starts as still ambient air; O2 depletion and gas temperature history are continuation-driving |
| Hearth config, reaction row, emissivity | Derived (geometry measured at build; rows from packs) — config stored in the snapshot anyway so restore is exact even if discovery measures afresh | `hot_site_build.rs` (top area, wall k·A/L), registry rebuild |
| Enclosure ports | **Stored, not re-derived**: draft pressure was fixed at rebuild from the bed mean *then*; re-deriving at restore from the reacted pile would change it | `enclosure/registry.rs` draft from `bed_mean` at rebuild |
| Enclosure registry / hot-site cache (`entries`, `members`) | Derived, confirmed | Rebuilt from matter every 10 Hz call (`discover_hot_sites`); nothing to persist |
| Wall island links/node masses | Derived from stated solids+rows (rebuilt at restore); node temperatures arrive exact via the solids' heat; refractory books + applied damage + retained (severed) solids persist (`WallState`) | `enclosure/wall.rs` build; step-7 deferred counter persistence discharged here |
| Chamber (bellows) assemblies | **Not persisted (gap recorded, not built)**: assemblies are runtime-only (`world.chambers`, empty after load); formation from matter is the pending step-8 owner decision, and a chamber's mole state without its formation owner would restore into nothing | `persist.rs` (no chamber section); `register_chamber` manual/rig. Row in future-improvements |
| S3 reduction cumulative books | Reset on load — reporting totals only; rates read charge+gas state, which persists | `hot_site_reduce.rs` book accumulation |
| Temperature on the wire for glow | **Already replicated for solids** (exact f64 in spec, protocol 51 — finer than §5.6's u16 sketch); **not** replicated for bulk beds/charges (`Kind::Item` carries colour only); **no re-tell on heat-only change** and no live producer mutates `SolidBody.heat` in the server today (born/cut/casting only, grep-verified) | `solid_view.rs` paint (fixed here); `hot_site_cast` births solids at pool temperature → they glow at spawn now |

### Decision

- **Save v36, `HOTS` section** (`save/hots.rs`): per live site,
  bed entity id + airflow/exchange/emissivity + `HearthState`
  (config, gas layers, per-lump `FuelState` + stated geometry,
  path fractions, warm starts). Written only when a site is live.
  Restore is guarded: the pending snapshot applies only if the
  persisted bed bulk still matches the snapshot's lump mass and
  mean temperature bit for bit (`hot_site_parked.rs::apply_pending`);
  matter moved since the save → the snapshot is stale and
  rebuild-from-matter stands, as before. The sim-side twin is
  `EnclosureState` (hearth + ports + centres + walls) with
  `snapshot`/`from_snapshot` — the clamp rig's save path until the
  live enclosure feed (formation owner's) consumes the same types.
  Migration is missing-section-only; fixtures v1–v34 decode
  unchanged (references renewed for the v35 stamp only, same byte
  sizes), new v35 fixture pins a mid-burn snapshot.
- **Protocol unchanged (58).** Temperature already replicates
  exactly inside `SolidSpec` bytes; adding §5.6's u16 field would
  duplicate it and cost a bump for nothing (Measured and
  rejected). The client paint now glows from `spec.heat.surface_k`
  through the step-8 Planck ramp (`incandescent`, strength
  continuous from 0 at the Draper point — no pop, LAWS 4). The
  change-gated re-tell (§5.6's >5 K band) has no live producer to
  gate yet and is recorded as a deferral, not built speculatively.
- **Parked stepping** (`hot_site_parked.rs`, one hook in the
  existing hot-site step): a site whose solid pose is beyond
  `lod::ACTIVE` (2500 m) from every live avatar accumulates the
  10 Hz calls' dt in the entry and steps once per completed
  second at that credit (1 s by construction) — the same
  `HotSite::step`, no catch-up, cold sites still sleep inside it.
  Observed (or no-parked-credit) sites step at 10 Hz as before.
  Discovery/write-back cadence is unchanged.

### Measured (release tests)

| Rig | Result |
|---|---|
| Clamp continuation (sim, vented 18-lump pile): 300 s, snapshot→bytes→restore, +300 s vs uninterrupted 600 s | **Bit-identical**: full `EnclosureState` equality (fuel books, gas moles, ports) and codec round-trip equality (char total printed equal both arms by the assert) |
| Forge continuation (server): staged site, 600 hot calls, save→load, resume equal; +600 calls both arms | **Bit-identical** `HearthState` at load and after continuation |
| Migration | v34 fixture reads with empty `hearths` (and every older fixture decode equals its renewed reference); v35 fixture round-trips bytes |
| Parked vs active 12 h (sim clamp rig: 9 lumps, 6 h vented + seal + 6 h sealed; active dt 0.1 vs parked dt 1.0, same total time) | Active char **2.3791 kg**, parked char **2.3780 kg** (dry charge 9 kg → final char fraction ≈26 % both arms; virgin 0.0000 kg both), **yield divergence 0.04 %** (band <5 %, asserted). Tolerance stated: parked-vs-active 12 h yield divergence <5 %; measured 0.04 % at plain dt = 1 s, so no substeps were needed |
| Parked perf (clean-window estimator, strata/kiln/scene precedent) | Parked step (18-lump pile, dt 1 s): **mean 0.0500 ms/step**, raw worst 8.66 ms on the loaded machine, clean 50-step windows ≤5 ms exist every run; active second (10×0.1 s) mean **0.2716 ms** — parked costs less per second of burn. Worst-tick budget (≤5 ms) unchanged |
| Parked cadence (server) | Unobserved site: 9 calls bit-identical, 10th steps; observed (avatar at spawn): steps every call |

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Parked substeps (dt 0.25 ×4 per second) | Plain dt = 1 s already diverges 0.04 % over 12 h on the clamp rig | **Rejected as unneeded.** The same step at dt = 1 s ships; substepping would spend tick budget against a measured non-problem |
| §5.6 u16 temperature field on `SolidEntity` + protocol 59 | `SolidSpec` already carries exact f64 heat (protocol 51); a u16 would duplicate it coarser | **Rejected.** Paint reads the spec; no bump. Bulk-bed presentation temp remains a recorded gap (needs its own wire decision with the formation owner) |
| Resetting parked credit on site rebuild | Deadlock measured: an unsynced bed bulk rebuilds the site every call (exact stale compare), resetting credit each time → charge stuck at 293.15 K forever in two standing tests | **Rejected and deleted.** Credit is the entry's observation clock; rebuilds keep it. (The two tests then pass: charge 293.1→365.7 K class gains restored) |
| Re-deriving enclosure ports at restore | Draft was fixed from the bed mean at rebuild time; the reacted pile's mean differs → different draft air | **Rejected.** Ports persist in `EnclosureState` |
| Persisting the hot-site registry/members | Rebuilt from matter every call by construction | **Rejected as derived.** Only the parcel history bulks cannot re-derive persists |

### Limits (also in docs/future-improvements.md)

- **Parked-island freeze:** sites whose bodies the LOD pass parks
  (>3 km) drop out of discovery; their burn freezes with the
  island until a player wakes them. On wake the parcel resumes
  snapshot-exact **only if** a stash exists: at load the pending
  `HOTS` entry applies (bulk-match guard), and since fix round 1 a
  mid-game drop also stashes its parcel (persisting through saves).
  Without a matching bulk the wake rebuilds from bulk — parcel
  re-derived, lump burn state from the persisted bulk. A clamp
  finishing unattended past 3 km still needs the parked-island
  keep-stepping rule — recorded.
- **Chamber assemblies are not persisted** (above): a forge blown
  by a registered chamber in play loses the assembly on load
  until formation exists to re-register it. The airflow a chamber
  delivered is an input, not hot state, so no hearth book opens.
- **Bulk presentation temperature:** a forge bed heap does not
  glow in planet view (colour-only `Kind::Item`); solids do.
- **Heat-change re-tell:** deferred until a live producer mutates
  solid heat (the enclosure live feed); §5.6's >5 K change-gated
  re-tell is the stated shape when it lands.
- **Live clamp feed still rig-only:** no server hook forms
  enclosures from matter yet (step-8 escalation stands); the
  snapshot types are the seam it will persist through. The clamp
  continuation test therefore runs at sim level; the forge bed
  (the live path) is proven through real save bytes.

### Cost

Snapshot bytes ≈ 96 B/lump + gas layers (8 species × 8 B/layer):
a 20-lump forge site ≈ 2 KB, a 512-lump capped bed ≈ 50 KB worst
case, written only on save. Tick: parked flags are one pose lookup
per entry per hot call (entries are few; discovery already scans
more), and parked stepping strictly reduces unobserved step work
(0.050 vs 0.272 ms per burn-second measured). No tick-path work
added for observed sites.

### Fix round 1 (2026-12-15, REVIEW.md 17:59 FIX FIRST @ `e1400bcc`)

Red tests first (one commit, all six items), then the fixes. No
save/protocol change (v35/58 stand in-branch; renumbered to save 36 at merge).

**Blocker 1 — refractory raw books.** The step-9 decoder capped raw
books at 1.0 while the producer accumulates inversion (`+=` row
jump per cycle) and banked episodes unbounded, so a wall past ~101
cycles encoded a snapshot its own decoder rejected. Fixed as the
reviewer directed: the producer saturates its additions at finite
(`book_add`; episode damage saturates finite), the decoder bounds
raw books at finite and ≥0 exactly as emitted, and only the
`damage()` reads clamp to [0, 1]. Red→green test drives 109 cycles
(inversion 1.09) and 60 banked episodes (banked 3.3333), round-trips,
restores and continues: raw books survive exactly, `damage()` reads
1.0 saturated in both arms, continuation snapshots equal. (Also
found by the test: the decoder read `armed`/`above` before `cycles`
— field order fixed to the encoder's; untested until now.)

**Minor 2 — parked-island claim.** The step-9 text above claimed
snapshot-exact resume on wake; that was only true at load (`pending`
populated in `persist.rs`, entries dropped at retain with no stash).
Judged cheap and obviously correct, so fixed in code test-first
rather than docs-only: discovery now stashes a dropped entry's
parcel into `pending` (pruned when its bed matter is gone; persisted
through saves beside live entries), and wake applies it under the
same bulk-match guard. Test: unseat the bed (entry drops, stash
asserted), reseat → snapshot exact; drop again, save while stashed,
load, reseat → snapshot exact. The Limits text above is corrected
to state the mechanism precisely; the >3 km freeze is unchanged.

**Minor 3 — walled continuation.** Retained-solid heat was never
synced during stepping, so restored-wall snapshots differed in the
retained spec. Fixed: `WallIsland::step` writes node temperatures
into the retained solid, and `snapshot()` stamps the spec from the
current nodes (covers a bare `receive` window). New walled test
(clay wall, 600 s + snapshot + 600 s): restore reproduces the
snapshot **bit for bit**; continuation after 600 s matches on every
named exact field (cfg, ports, centres, lump fractions, wall build,
refractory books, applied damage, damage() read) and drifts only
where the thermal island's kept Cholesky factorisation cannot be
restored (restored islands refactorise fresh; `creeer_thermal::
island` keeps a factorisation while close). Measured drift over
600 s: gas 3.163e-11 mol, lump T 1.493e-9 K, lump char 0 kg, wall
nodes 1.023e-6 K; stated bounds asserted at ≥100× measured (1e-8 mol,
1e-6 K, 1e-6 kg, 1e-4 K). No silent tolerance: the bounds and their
cause are the claim.

**Minor 4 — hearth decode validation.** `HearthState` decode now
checks every layer's and warm start's mole-vector length against
the species systems (8 hearth, 4 Boudouard) before returning, so a
crafted v36 save refuses at decode through the existing error path
instead of panicking in `from_snapshot`. Test: truncated, overlong,
ragged-layer, warm-mismatch and Boudouard-mismatch snapshots all
refuse; the valid state still round-trips.

**Minor 5 — parked→observed credit.** The observed branch discarded
banked parked credit (<1 s of burn) on approach. It now steps the
credit first (same partition-testable step: forked site stepped
0.5 s + 0.1 s by hand matches bit for bit), so repeated ACTIVE
crossings lose no real time.

**Minor 6 — charge bulk.** The server continuation test now also
asserts `charge_bulk()` bit-equality at load and after continuation.

## Addendum — Live hook: chamber formation, nozzle routing, enclosure feed (2026-12-16, agent/g3-heat-live-hook, save 36 / protocol 60 stand)

Research §8 steps 5, 8, 9 + metal §4 S2/S3, closing the step-8
scene's recorded bypass (ANSWERS 2026-12-15 14:35 condition). In the
hosted `ServerWorld` a bellows built from matter (oak boards,
leather bag, hollow nozzle piece) forms live, pumps through
grab/hold only, and the booked flow drives a live hot site through
a weighted reservoir until the crucible charge melts; a clamp pile
built in the world feeds the live enclosure registry. The step-8
scene stays the rig-composed bench. **No save/protocol change**:
formation and routing are derived per tick from matter; the
persisted airflow (`HOTS`, step 9) remains the unjoined default.

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Research §6.1/6.2 (this milestone's survey) | Bellows matter: two board solids hinged at the nozzle end, leather bag (seam conductance from the skin row), hollow clay/metal nozzle (bore = port area), inlet flap; volume from board poses at ≤5 stations | **Taken as the formation rule** (below). Bag geometry is staged sewn under the fixed board (a rigid clamped block between the boards blocks the sweep and launches the free board — measured, rejected table) |
| Step 5 server rig (`world/chamber.rs`) | Gripped board + hinge Drive (implicit air spring) + measured-volume book; assemblies rig-registered with stated geometry | **Taken verbatim as the formed path's machinery**; formation now supplies the registration from matter on the relink cadence |
| Step 6 shaft chamber (`mech_world/work_chamber.rs`) | Crank-rocker assembly lays `Δp·dV/dθ`, emits `ChamberFlow`, reservoir stage steps under weight bias with the pump's nozzle book transferred in (operator split) | **Taken for the hand reservoir + shaft consumption**: the same transfer/weight-step form, server-side; `ChamberFlow` records consumed per tick in `mech_before` |
| Measured gears (`measure_gear` + `relink_measured_gears`) | Numbers derived from a solid's own cells in its bore frame; server re-links from persisted matter by proximity + fit bands, refuses on mismatch | **Pattern taken, code not reused**: `chamber::form::measure_board` derives stations/spans/axes from solid cells; the scan binds by hinge+touch+mouth position, refuses (no chamber) on insufficient matter |
| Step 9 parked sites + clean-window estimator (step 8 fix round 1) | Same step at dt = 1 s (measured 0.04 % over 12 h); tick gate = some window with max ≤5 ms and p99 ≤2 ms | **Taken for the enclosure cadence** (1 Hz credit steps) and the perf gate form (`heat_scene::tick_gates_pass`, unchanged) |

### Decision

**Formation** (`creeer_sim::chamber::form` + `world/heat_live_form.rs`,
re-run every hands tick, the measured-gear cadence): a hinge joint
between two board solids (slab-measured: thin against width, span
≥0.20 m, width ≥0.10 m; spans matched ±10%; along-axes aligned)
whose free/fixed boards are bridged by a membrane-row hollow bag
piece (touch = actual solver shape contact, `World::touching` sets;
round-1 R-B2 replaced the round-0 bounding-radii band) and a hollow nozzle piece touching the
fixed board *at the hinge end* (centre along-board position from
the hinge ≤ its radius + band inside the span) and the bag.
Geometry measured from the matter: stations from cell vertices,
nozzle bore = hollow piece inner cross-section (Cd 0.62, research
2.5), inlet = bag mouth section, dead volume = bag skin volume,
seam = leather row × outline seam length, grip lever = 0.9·span
(the handle convention; the actual grip station is measured for
drive strength in `chambers_before`). Solids resting on the free
board's outer face are weighed as its load (a reservoir stone is
the same physics). A formed assembly whose matter stops measuring
is dropped (hinge drive cleared); rig-registered assemblies are
never displaced. Formed nozzle/bag/load/flap pieces are protected
from `lay_resting` while formed (the hot-site matter precedent).

**Routing** (`world/heat_live.rs`): hand assemblies book through
the hands path; shaft assemblies' `ChamberFlow` records are
consumed in `mech_before` (reservoir stage's nozzle book when a
reservoir record is present, else the pump's) into pending moles.
At each 10 Hz hot call, each source's delta since its last
consumption converts at ambient (101325 Pa / 293.15 K, the world's
stated air) over the entry's actual stepped duration (parked
credit mirrored) and *replaces* that site's airflow for that step
only; the persisted default is restored after (save round-trips
the default, never a routed value — step 9 bit-exactness intact).
**Join rule**: the nozzle piece body is in actual shape contact
with the site's bed bulk body (proximity alone is not a join;
R-B2). One chamber reaches at most one site per step; unjoined
flow vents (booked, signed). Negative window flows (intake
backflow) deliver nothing to the site and book the sucked-back
moles to `backflow_mol`, so the signed nozzle book telescopes as
delivered - backflow exactly (R-M5; ledger test <=1e-9).

**Reservoir**: a formed pump whose nozzle touches another formed
assembly's bag transfers its per-tick nozzle delta into that
chamber (`book_transfer_mol`, step 6's composition); the reservoir
steps the force-balance law under board+load weight bias (no
hinge drive, no measured-volume step — its board pose is not
air-driven in v1, Limits). An inlet flap (membrane piece touching
pump nozzle and reservoir bag, detected at link time) gates the
transfer one-way: backflow deltas are taken back out of the pump
book (the flap seals; the pump draws its intake through its own
mouth instead). The pump books against the reservoir's booked
pressure (one-tick operator split, as step 6).

**Enclosure feed** (`world/heat_live_enclosure.rs`): fuel lumps are
reaction-row solids (centre/radius from the solid, lump born from
its heat state, support by ground/solid contact band); cover
pieces are non-fuel solids near the pile (bounding spheres);
ports come from coverage alone (vents are uncovered patches,
research 7.2 — no vent entities stated). Rebuilt only when the
matter key moves (entities, revisions, 2 cm-quantised centres;
key computed before any lump construction); stepped at 1 Hz
(dt = 1 s credit, step 9's measured rate); lump heat syncs back
into the solids each step. One fuel material per rebuild *per contact cluster* (round-1
R-B3: fuel+cover candidates partitioned by the contact graph;
dominant material, key, rebuilds and heat sync are per cluster,
so a distant timber house neither excludes nor rebuilds a
charcoal clamp).

**Shaft formation** (round-1 R-M7): `form_shaft_chambers` runs on
the formation path — production `MechCommand`s mount axle/crank
pin/crank, a kit rail hand-laid as the connecting rod (touching
the free board, its axis within the data `rod_place_tolerance_m`
of the pin) mounts via `mount_shaft_chamber` and binds its nozzle
(`bind_shaft_nozzle`) with no test-only caller.

### Measured (hosted tests, release)

| Rig | Result |
|---|---|
| Formation (brief 1) | Geom exact from parts: L 0.750, stations 0.35x5, nozzle 0.001000 m2 (40x25 mm bore), inlet 0.002016 m2, dead 0.000562 m3 (skin), V(0.20 m tip) 0.0268 m3, shut 0.0018 m3; bag away -> unformed, back -> re-formed; solid nozzle (wall 0) -> refuses |
| Direct hand routing (brief 2 first attempt) | Ledger exact (routed+vented == consumed, ≤1e-9 rel; vented 0.00e0) at 296 L/min mean — but peak-window flow 1370 L/min slam pulses **quench the bed** (661 °C, never lights; see rejected) |
| Reservoir forge (brief 2+4) | Pump net -20.588 mol + flap-held 75.770 = transfer 55.182 mol (ledger exact <=1e-9); routed 46.184 mol = 278 L/min mean, **peak window 273 L/min** (smooth); bed peak **1113 C @240 s** (band 1050-1350); charge **melt at 118 s** (min solid fraction 0.000); reservoir pressure 563 Pa, drive 1.447 m, inventory 7.96 mol at load 8.6 kg (stone) + board |
| Live enclosure (brief 3, 300 s arms) | Sealed: char **5.24 kg**, virgin **0.00 kg**, leak **0.000 m2**; vented: char 0.00 kg, virgin **17.06 kg**, leak **0.735 m2** — step-4 sweep bands held (sealed 5.22/0.00 at 300 s in the sim experiment; vented brands dominate) |
| Save (brief 5, R-M10 restated) | Mid-burn save->load: BOTH pump and reservoir geometry **identical** after re-formation; hosted continuation with the joined override active is bit-exact between two restores driven identically (snapshot, charge bulk and routed moles equal; routed 4.844 mol in 23 s). Uninterrupted-vs-loaded hosted pumping is not claimed bit-exact (grips are not save state; see fix-round addendum) |
| Shaft (interface 2, R-M7 production formation) | Production mounts (MechCommands) + kit rail rod form and bind the shaft chamber: routed **13.871 mol in 60 s** (~334 L/min), vented 0, pending drained; crank-off coast +0.899 mol in the first 10 s, +0.001 mol in the next 10 s (decayed) |
| Perf (brief 6, R-B4 restated) | FULL hosted path: avatar alive and gripping, real Law-6 pumping ticks with formation scan + routing + enclosure live in every timed tick; unified estimator (worst <=5 ms, p99 <=2 ms, clean 60-tick windows, the hosted-world gate form) over 7200 pumping samples passes (unloaded isolated run: p50 0.694 ms / p99 1.237 ms / max 2.100 ms; routed 23.962 mol in the window). Formation-scan cost gated separately in the larger reservoir rig: p99 0.945 ms, worst 0.992 ms over 240 scans (budget unchanged) |

### Measured and rejected

| Experiment | Measurement | Verdict |
|---|---|---|
| Direct hand routing to the bed (any plan shape) | Peak 0.1 s-window flow 1370 L/min (θ0.28) / 830–1157 L/min (θ0.16–0.22, open fractions 0.2–0.5, bores 25–40 mm) — the board slams the last degrees shut (gravity + air-spring escape past the hand's restraining torque); bed peaks 659–679 °C (never lights) at every shape | **Rejected as the shipped path.** The reservoir (weighted, flap-gated) smooths the same pump to peak window 273 L/min and lights the bed. Direct routing remains for shaft/reservoir stages whose delivery is smooth |
| Square-wave pulse theory (direct HotSite rig) | Stepped site at mean 300 L/min: square 50 %-duty pulses (600 on / 0 off) quench even the scene geometry (677 °C); cosine-shaped delivery over 80 % of cycle lights it (1134 °C scene, 1112 °C slab.15) | **Pulse shape, not gas volume, is the binding constraint** (slab vol 0.00225 lights identically when shaped). Recorded so direct-routing retries shape the squeeze, not the hearth |
| Spruce one-hand board (2.76 kg) | Grab is one-handed (wrist torque m·g·lever 8.1 ≤ wrist): grip at the 287 N cap, board creeps to 0.057 rad against the air spring at cadence (opener stalemate: hand torque = spring cap) | **Rejected build.** Oak boards (6.6 kg, wrist torque 19 N·m) are two-handed (575 N) and track the plan to ~75 % at cadence — the shipped staging. A player light board behaves as measured, not as wished |
| Low hinge (reach ratchet) | Hinge 1.58 m from the avatar: board tracks plan for one cycle, then ratchets open to 0.84 rad and stays (grip point dragged toward the hands' reach sphere) | **Rejected staging geometry.** Shipped hinge sits at hand height ~0.5 m, plan centre ~0.85 m from the avatar (the step-5 rig's reach) |
| Bag clamped between the boards | Rigid bag block in the sweep launches the free board (max actual θ 0.84 rad at every plan) | **Rejected staging.** Bag skin sewn under the fixed board in staging; the flexing-skin-between-boards representation is future work (Limits) |
| Reservoir bore oversize (first sizing) | Outflow at weight pressure 433 L/min > inflow 205: reservoir drains to shut, then books outflow beyond inventory (routed 129 mol vs transferred 51 mol — minting caught by the ledger assert) | **Rejected sizing.** Bore sized to balance at weight pressure (outflow ≈ inflow, slowly accumulating instead — drive growth is the recorded v1 limit below) |
| Two piles in one world (enclosure arms) | Registry v1 shares global coverage leaks across components: both piles booked identical leak 0.238 m² and identical outcomes (char 0.49/0.26 kg) | **Rejected rig form.** Arms run in separate worlds (each pile's rebuild is then its own); per-component ports are the recorded remainder |
| Grain-lumped small bed under pulses (0.2 kg, grain 0.03) | Quenches without lighting even at steady 300 L/min in the direct rig (peak = 950 K start); 0.35 kg lights (1200 °C) | Recorded sizing bound for hosted beds; shipped bed is 1 kg at graded 50 g lumps (the step-3 construction) |

### Limits (also in docs/future-improvements.md, Heat)

- **Shaft formation from crank matter shipped** (R-M7, production
  mounts + hand-laid rod on the scan path). Shaft snapshot torque
  still excludes chamber load (carried minor 2, new row).
- **Reservoir abstraction**: no board end-stops (drive coordinate
  grew to 1.447 m over 240 s at the shipped sizing — inflow slightly
  exceeds outflow at weight pressure; bore sized to accumulate,
  never to mint); board pose is not air-driven (boards rest shut
  under the stone; the reservoir volume is internal book state,
  as in step 6's rig). Pump downstream pressure is the reservoir's
  previous-tick booked pressure (operator split).
- **Formation tolerances**: span match ±10%, board axes aligned,
  grip lever = 0.9·span convention, dead volume = bag skin volume,
  bag staged under the fixed board (no flexing skin model),
  load referral assumes the load at the board's centre station.
- **Enclosure feed**: one fuel material per rebuild *per contact
  cluster* (R-B3); rebuild resets ash/peak books (heat-only
  sync-back); cover thickness/conductivity from the first cover
  solid's row; wall solids not fed (step-7 path stays rig-stated);
  formed-chamber boards are excluded from candidacy (machine
  matter in motion; R-B4 measured rebuild churn).
- **Perf gate form** (R-B4): timed ticks are real pumping ticks
  with the avatar alive and gripping; the unified clean-window
  estimator and budgets are unchanged. The gate is load-sensitive
  like the scene forest gate (isolated PASS; under heavy parallel
  load any timing gate can fail on scheduler noise).

### Cost

Formation scan per tick: hinge joints (2 in staging) × board
measures (1-cell solids) + piece touches — µs-scale, bounded by
joint count. Routing: O(assemblies × entries) per hot call.
Enclosure: key gather per 1 s step (solids' poses/revisions),
lump construction only on rebuilds. Site step unchanged.
Measured in the perf test above (clean 60-tick windows over
7200 pumping samples under shared-machine load). No tick-path work
when nothing is formed beyond the scan's joint loop.

## Addendum — Fix round 1 (R-B1..R-B4, R-M5..R-M10; REVIEW.md FIX FIRST at d4ce3d13)

Round-0 numbers above are restated from final HEAD (R-M9); where
round-0 prose still describes the bounding-radius touch rule or a
world-wide enclosure, this addendum supersedes it.

**R-B1 — player-buildable formation: STOP-report (not shipped).**
Formation still keys on a physics `Hinge` joint between two board
solids (`heat_live_form.rs` scan), and no production command creates
one between boards — measured, not asserted:

- Fasteners are `Nail`/`Peg`/`Lashing` only (`creeer_building`
  `fasteners::Kind`, `data/fasteners.ron`); `Command::Fasten`
  *merges* the two parts into one structure body with an internal
  joint law (`building_parts.rs::fasten`) — a hinged pair of bodies
  is the opposite shape, so a hinge fastener needs a new `Kind`, a
  `Fasten` special case that keeps both bodies, a physics-joint
  creation with a derived axis, and cross-entity hinge persistence
  in save. That is fastener + law + server fasten path + save, not
  fastener+data+scan.
- Production board *solids* (`solids.bodies`, what the scan
  measures) come only from felling (stems/branches): a round stem
  refuses `measure_board` (thickness ~ width, gate in
  `chamber/form.rs`). Kit boards ("deck board" etc.) are item
  pieces; made built they leave `solids.bodies` for
  `building.part_solids` (`building_parts.rs::make_built` removes
  the solid record), which the scan does not read. The contact-edge
  alternative (form from touching boards, no joint) has the same
  missing input: there is no production source of board solids to
  touch. Rejected alternative recorded: contact-edge formation
  alone changes nothing reachable in play.
- No kindling path exists to stop-report either: there is no
  kindle/ignite `Command` (`crates/creeer_net/src/message/command.rs`
  searched; friction/casting work books energy but no tested
  player ignition deposits it into a bed), and `data/kit.ron` has
  no leather bag, clay nozzle tube or charcoal bed rows (materials
  exist in `data/materials/engineering.ron`).

So the headline formation/forge tests remain *unit staging* (the
staging helpers place solids/joints directly); they demonstrate
formation/routing/enclosure mechanics from matter, not a
player-actions build. The round-0 "a player now builds" claim is
withdrawn above. What *is* production-reached this round: shaft
formation (R-M7, `MechCommand`s + kit rail) and all pumping
(grab/hold steering only). Unblocking R-B1 needs, in order: kit
rows for bag/nozzle/bed matter, a production board-solid source
(sawn boards or hinge-fastened built parts the scan can measure),
and a hinge fastener command path with save support.

*Dated note, 2026-12-16:* the kit matter now exists. `data/kit.ron` carries three raw-matter
rows and no made part: "charcoal lump" (`charcoal`, a 0.05 kg ellipsoid for a fire bed), "clay
lump" (`clay_unfired`, about 1.0 kg, to be worked by hand) and "leather hide" (`leather`, a 3 mm
sheet of about 2.2 kg, to be cut and sewn into a bag). Their densities come from the pack's
engineering rows, and `kit_matter_tests.rs` proves they load, take those densities and pass the
kit law. This closes the first of the three named gaps only: the board-solid source and the
hinge fastener path are still open, so R-B1 stays unshipped.

**R-B2 — contact joins.** Bounding-radius proximity deleted from
bag persistence, nozzle join, transfer/flap links and load
detection. Touch is actual solver shape contact
(`World::touching` at the data `contact_margin_m`, cached per
scan). Tests: a hovering nozzle routes nothing, a hovering bag
never binds, removing nozzle contact stops routing the next tick.

**R-B3 — per-cluster enclosures.** Candidates partition by the
contact graph into clusters; dominant material, cover, key,
rebuild count and heat sync are per cluster. Test: an oak house
(25 posts) beside the charcoal clamp — the clamp keeps its key,
rebuilds and heat untouched when house timber moves (asserted by
rebuild counters).

**R-B4 — perf gate on the full hosted path.** The timed window is
7200 real pumping ticks (avatar alive, board gripped, cadence
plan steered through grab/hold) with scan+routing+enclosure live;
unified estimator and budgets unchanged (worst <=5 ms, p99 <=2 ms,
clean 600-tick window). Formation-scan cost is gated per scan in
the larger reservoir rig (p99 <=5 ms over 240 scans; measured
0.945 ms). Fix found by the gate: the 1 Hz enclosure step spiked
26-84 ms whenever a cluster rebuilt (`EnclosureRegistry::rebuild`
measured 26-41 ms for a 1-enclosure spec), and the moving pump
board — an oak fuel candidate — churned its cluster key every
second. Formed-chamber boards are now excluded from enclosure
candidacy (machine matter in motion; they re-enter when unformed).

**R-M5 — backflow books.** Negative windows deliver 0 to the site
and book the sucked-back moles to `backflow_mol` (hand and shaft);
delivered - backflow telescopes the signed book (ledger test
<=1e-9). No delivered/booked clamp mismatch remains.

**R-M6 — reservoir dedup + snapshot.** Transferred moles aggregate
per reservoir per tick (`reservoir_steps` counts one step per tick
with two pumps linked; test asserts 120 steps / 120 ticks). Links
snapshot at tick start (`linked_this_tick`): unlinking mid-tick
routes nothing extra that tick.

**R-M7 — shaft formation production path.** `form_shaft_chambers`
on the refresh path mounts crank matter (production
`MechCommand::MountAxle`/`Attach` + kit rail rod laid by
grab/hold) and binds the nozzle; the test reaches routing only
through formation. Measured: routed 13.871 mol/60 s, vented 0.

**R-M8 — modelling bounds in data.** `data/heat.ron` carries
cover thickness/conductivity (0.15 m / 0.6 W/mK), support slack
(0.09 m), cover reach (2.0 m), contact margin, bag-nozzle contact
band and rod placement tolerance (0.35 m, measured hand-placement
precision of a held 1.6 m rail), each sourced in the file header;
`HeatDefaults` refuses loudly on a missing/broken row. The load
referral x0.5 is gone: `load_bias` derives the generalized force
from the load solid's own centre by virtual work.

**R-M10 — save test (both assemblies, hosted continuation).**
Both pump and reservoir geometry are asserted identical after
load. Continuation pumps through hosted ticks with the joined
override active and is bit-exact between two restores of the same
bytes driven identically. Measured gap, recorded rather than
hidden: uninterrupted-vs-loaded hosted pumping is *not*
bit-exact (nominally identical 23 s pumps routed 6.7 vs 19.1 mol
in the probe) because avatar grips and steer inputs are not save
state (`persist.rs` saves no carrying/grips; mech grips are a
separate saved system). Bit-exactness is therefore claimed
restore-vs-restore, where it is exact.

## Addendum — Fix round 2: landing-tick perf regression at the merge gate (2026-12-16)

Merged onto current g3 (`70f629b5`, merge `3926d76b`, conflict-free).
`pricking_through_a_sheet_stays_in_the_tick_budget_with_marks_toward_the_cap`
failed isolated on the merged tree: clean-window worst **23,653 us**
(budget 5,000 us), press worsts ~67 ms on 14 of 16 presses, medians
normal (~324 us). The same test passes on g3 alone, so the branch added
the cost on its new base.

**Measured culprit** (per-phase scratch profiling of `ServerWorld::step`,
removed after): the `enclosure` phase — `enclosure_live_step` on every
6th tick — cost 22-275 ms on affected ticks, entirely inside
`EnclosureRegistry::rebuild` calls at **21-79 ms each**. Two stacked
causes, both generic:

1. `Hearth::new` (sim) calls `SpeciesTable::reference()` twice, and
   `reference()` re-parsed the shipped RON species tables on every call
   (~10 ms per parse) — a fixed ~22 ms tax on every registry rebuild,
   in any world, regardless of lump count (1-lump rebuilds measured
   21-26 ms).
2. The live feed keyed rebuilds on bare solid `revision`: every
   prick-through/spec commit bumps the slab's revision, so the next
   1 Hz enclosure step rebuilt every affected cluster (and, in the
   staged scene, several clusters per step: 275 ms ticks measured).

Other suspects measured and eliminated: `chambers_reservoir_after`,
`consume_chamber_flows`, `chambers_before` scan and the `laid.rs`
`chamber_matter` filter contribute no >5 ms ticks in this scene;
post-fix landing-tick spikes are `world_step` physics (4-14 ms on the
swing landing tick itself, pre-existing on g3, absorbed by the
clean-window estimator's per-press windows).

**Fix** (generic; no budget/estimator/test changes):

- `creeer_materials::species::SpeciesTable::reference` parses once
  (`OnceLock`) and clones thereafter. Rebuild cost after: **1.5-2.2 ms**
  per 1-lump cluster (species parse now paid once per process; the
  first-ever rebuild in a fresh world still pays it — during staging
  waits, absorbed by the prick test's unmeasured warmup).
- The enclosure matter key drops bare `revision` for a quantised
  radius (cm): mark/spec commits that move neither centre nor radius
  no longer rebuild; geometry-affecting mass changes still do.
  Per-cluster isolation (R-B3) unchanged — the isolation test's house
  mutation now moves the post's centre instead of poking a revision
  (assertions unchanged).

**After**: prick test green isolated x3 consecutive (clean-window
worst 3,715 us / 3,987 us on recorded runs; press medians ~390 us
unchanged). `heat_live` 15/15, `chamber_form` 5/5, enclosure
isolation green; `--play-bench heat --gate` PASS (1113 C, hash
`3ecfdaf9a8ebd430` unchanged — the bench rig does not construct
enclosures through this path per tick). Save/protocol: none
(37/62 stand).

Perf claim corrected: round 1 measured registry rebuilds at
26-41 ms and attributed the spike solely to key churn from the
moving pump board; the fixed ~22 ms species-parse cost inside every
rebuild — the larger term, paid by any rebuild in any world — is
now measured and removed. The round-1 perf gate numbers stand.

## Addendum 2026-12-16: friction-heat accounting and a divergent trial step

**Finding.** In `a_saved_forge_resumes_bit_exact_and_reforms_its_chamber` the hand-pumped pump board
(6.6 kg, hinged, gripped) sits 5 mm and 10.7 mm into two static neighbours (lower board, nozzle
tube), a wedge. The accumulated contact impulses ratchet up (jn 0.1 N s at tick 60 to 1e4 N s per
substep; grip cap is only 575 N). The warm start then hands the board 1e3 to 2.5e4 rad/s at substep 0.
That is harmless while the sweeps cancel it, but past omega*h = 1 the joint velocity block's
centripetal term (`tgs/joints.rs`, `0.5*h*omega x (omega x arm)`) has gain above one: each sweep
multiplied the velocities (1e6, 1e8, 1e22, 1e38, 1e71, 1e139, NaN in eight sweeps). `World::step_turned`
then saw the turn and redid the step from the saved state, so physics was never wrong on g3 and the
test passed. But `friction_heat` kept the thrown-away trial's work (q = 1e279, inf), which reached
SolidHeat and the save ("not a finite number at byte 958").

**Fix.** (1) `tgs/joints.rs`: the centripetal term uses omega capped at 1/h (one radian per substep);
inert below that. Whole-run peak sweep velocity 3.3e2 (was inf). (2) `turn.rs`: friction work booked by
a redone group's trial is dropped on redo. (3) `debug_assert!(q.is_finite())` at both friction-work
accumulations (`tgs/contact.rs` warm start, `tgs/contact/friction.rs`).
**Numbers.** Reservoir forge test: routed 46.184 mol, 278 L/min mean, bed 1113 C, identical before and
after (bit for bit in the printed figures). Forge save test passes with debug assertions on.
**Open.** The wedge preload (fixture overlap of 1.5 cm between static parts and the pump board) still
ratchets; the redo no longer fires from divergence but preloads of 1e4 remain a doubt.

## Addendum 2026-12-20: step 3 live — dissipated sliding-contact heat traced inward (heat_inward)

The brief's trace: friction work booked into surface shells (`friction_heat.rs`, step 2's
split unchanged) migrates inward in live stepping once the pair that slid separates, loose
bodies outside hot sites included. One cached two-node `Lump` per hot solid
(`world/heat_inward.rs`), built beside the tick in `conduct_inward(DT)` after
`book_friction_heat`, stepped through `heat_state::Lump::conduction_step` (the step-1
registry deferral, now that a heat source exists) and synced back into `SolidHeat` on the
spec, so save/replication carry the conducted state. Conservative by construction: the lump
carries only the shell/core conduction link with `AmbientLink::Conductance(0.0)` (no ambient
sink on this path; cooling to air is hearth work), the network's backward-Euler ledger closes
inside `Network::step`, `sync_into` preserves enthalpy, and duplicate integration is avoided
by skipping fuel solids a live enclosure actually syncs back (`heat_live_enclosure/sync.rs`,
one shared matching). Equilibrated solids cost one bitwise compare per tick and nothing else;
hot solids reuse one cached lump (rebuild counter proves reuse). Island sleep would freeze a
slowly equilibrating lump, so each stepped lump wakes its island first (`Lump::wake`); parked
islands freeze bit for bit with their island (ADR-0019) and resume on return.

**Gate while the pair touches** (the brief's "inward after the bodies separate"): the
dissipated work stays in the surfaces while any solid it slid against still touches
(`partners`, recorded by `friction_heat.rs`; `slid` closes the gate for this tick's sliders).
A body sliding against matter without a solid partner (ground, avatar, items) has no partner
to close the gate: `record_slid` marks it and its inward migration runs live once that
contact stops sliding — loose bodies outside hot sites included, resting or in motion.

**Save round (REVIEW blocker, fixed here).** The gate's partners rode runtime-only
`Inward` state, so a hot pair saved while still touching loaded with the gate open and
migrated inward while touching. They now ride the save as an optional `HTID` section (additive under save
38 — no version bump, so every original fixture reference stands and an older reader skips
the unknown tag exactly as `from_sections`'s unknown-section rule provides; written only
when a pair ever slid; older saves carry none and load cold-gated — the pre-slice limit
below), restored into `Inward` at the end of `from_save`; `slid` stays per-tick runtime.
(The branch first bumped save 39 and regenerated fixture references by
`write_decoded_references`; the fixtures were reverted pending independent compatibility
verification, and the bump was dropped so original fixtures stand. The lead renumbers or
bumps at merge if verification wants it.) Test
`a_hot_sliding_pair_still_touching_keeps_the_gate_across_save_and_load` slides a real pair by
contact physics, saves mid-contact, and proves the gate holds while touching after load (core
bits frozen in loaded, uninterrupted and two restores replay bit for bit) and migration runs
after separation; red on the pre-fix tree at the gate-holds assertion.

**Limits (also in docs/future-improvements.md, Heat).** Ambient cooling absent on this path
(step 2+'s hearth work); refractory damage hooks skipped (step 7 owns them); one-node collapse
loses the surface/core distribution by enthalpy (step-1 documented); fuel solids inside hot
sites integrated by their live enclosure's own lumps at 1 Hz are skipped here and between
syncs their conducted state waits for the next sync-back; parked islands freeze with their
island; saves without an `HTID` section (every save before this slice) load with the gate open while touching —
history cannot re-derive; partner ids deleted from the world are purged beside the lump retain,
stale ids inside survivors' vecs stay until equilibrate (memory growth only, ids monotonic);
per hot solid with partners the touching scan is a full-world query per tick (perf shape
unproven under clean load; the perf test covers partner-less cubes).

## Addendum 2026-12-21: percussion sparks and ember-to-bulk conduction (forge part 2)

Track forge-ignition (G3.2 Playable Forge Part 2). Two heat paths let a player ignite fuel
with no ignite command: the percussion spark deposit of a strike whose material pair carries a
spark yield, and conduction from a glowing solid into a touching combustible heap. Both follow
LAWS 5's one chain (contact -> forces -> material responds) and law 7 (no activity names: the
pair datum and the temperatures decide, never a tool or activity id).

### Percussion sparks

A strike of head material `a` on target material `b` delivering `energy_j` J turns
`spark_yield(a, b)` of it into spark heat: `spark_j = energy_j * spark_yield`. The yield is a
pair datum in `data/friction.ron` (`PairDef.spark_yield`, optional, default 0.0, validated
finite in [0, 0.5] on both the parse and pack paths; symmetric lookup, explicit row only, no
geometric-mean fallback; a removed pair loses its spark row with its mu). The deposit lands on
every real contact strike before any chip/hardness refusal in `work_entity_ray`
(`contact_work/entity.rs`), so striking steel on harder flint sparks even when the flint is not
cut; `ZeroAim` and non-strikes spark nothing. Receivers are the combustible matter within
`SPARK_REACH_M = 0.25` m of the struck hit point, found in registry order and sorted by
EntityId (deterministic, LAWS 10):

- a combustible solid (its material's reaction carries `ignition_surface > 0`) books surface
  joules through the existing `book_surface_joules` (the friction-heat shell mechanism);
- a combustible `Item::Bulk` heap (dominant constituent has a reaction) gains
  `dT = q / (mass * c_p)` with the material row's real specific heat at its temperature.

The receivers share the budget equally in EntityId order, each capped by what remains, so the
booked sum is exactly `spark_j` when receivers take it and never above it (LAWS 3; the
distribution test pins two heaps at equal shares totalling the budget). No randomness: the same
blow on the same matter deposits the same joules (LAWS 10). A heap that is the bed of a live
awake hot site is fed through the site's bed lumps by mass share instead of the bulk alone, so
the parcel's write-back owns the temperature exactly once; a heap heated past `SLEEP_K`
wakes its site the existing generic way — discovery rebuilds from the hot matter at the next
10 Hz pass and the site steps.

Parameters (dimensionless J of spark heat per J of strike energy, conservative fractions, cited
in `data/friction.ron`): `steel_hardened`/`chert` 0.04 (firesteel: hardened carbon steel,
HRC 52-58, on ~11 GPa silica; the shaved steel particles oxidise pyrophorically and burn
hottest, Livescience's flint-and-steel mechanism), `steel_s235`/`chert` 0.015 (mild steel,
~150 HV: cooler, low-carbon particles), `iron_bloom`/`chert` 0.025 (slag-rich porous iron:
pure iron pyrophoric but coarser particles). Every other pair is unstated and sparks nothing;
wood on chert yields 0 J (negative control pinned).

Prior work: `docs/research/g3-ignition-and-hinges.md` section 1.2 (percussion mechanism,
qualitative; no spark temperature or particle mass found — the fraction is the modelling
choice, recorded here), section 7 ruling 4 (deterministic yield per blow accepted). The
research's option I-B is this path; option I-A (friction heat) was already step 2
(`friction_heat.rs`).

### Ember-to-bulk conduction

At the same 10 Hz island as the hot sites (`step.rs`, every sixth tick,
`transfer_contact_ignition(HOT_DT_S)` before `hot_sites_step`), a solid whose surface is at or
above its material's `ignition_surface` (a glowing ember) conducts into every cooler
combustible bulk heap it touches (`World::touches_body` within the data contact margin, the
join rule the hot-site hooks already use): `Q = G * (T_hot - T_cold) * dt` with
`G = k_hot * A / CONTACT_GAP_M`, `k_hot` the ember material's conductivity at its surface
temperature, `A` a patch at the heap's volume scale (`cbrt(V)^2`) capped by the ember's own
exterior area, `CONTACT_GAP_M = 0.01` m a labelled modelling gap (not a material constant).
Clamps: the heap never passes the ember (its own heat capacity share of the gap caps Q), and
the ember's surface shell never gives more than its share of the gap holds in enthalpy
(`shell_kg * (h(T_hot) - h(T_cold))` on the material curve). The joules move exactly: the
ember's surface shell loses what the heap gains (`take_surface_joules`, the mirror of
`book_surface_joules`' enthalpy inversion), so energy is conserved pair by pair (LAWS 3); a
heap that is a live awake site's bed is fed through its bed lumps by mass share instead.
Solids cooler than their ignition surface, heaps at or above the ember, and non-combustible
matter conduct nothing; iteration is ordered (solids then heaps in EntityId order), no
randomness.

Prior work: contact conduction `Q = k A dT / L` is Fourier's law as every engine's contact
link books it (the hearth's own wall nodes use `kA/L`, ADR-0065 step 7); the glowing-ember
threshold is the material's own piloted-ignition datum (`ignition_surface`, reaction rows).

### Measured

- Deposit rig (staged crucible site, charcoal bed 0.2 kg): steel_hardened on chert,
  3e6 J blow, yield 0.04 -> 120 000 J budget; bed 293.15 -> 793.15 K past ignition
  723.15 K and `SLEEP_K`; gained 120 000 J == budget; after one `hot_sites_step` the site woke
  at bed 786.9 K, charge 294.9 K. Two heaps: equal shares, both 543.15 K, total exactly the
  budget. Invented pair `zz_park_head`/chert yield 0.1 sparks a fuel heap to 1543.15 K with
  zero Rust changes (law 2). Negatives exact 0 J: wood head on chert, fuel 0.5 m away, zero
  and negative energy.
- Conduction rig: spruce ember 1200 K (ignition surface 593.15 K) touching a 0.2 kg charcoal
  heap at 293.15 K conducts it to 724.73 K past ignition 723.15 K in 107 x 10 s calls while
  the ember cools to 1155.40 K; gained 103 579.126 J == lost 103 579.126 J bit for bit on the
  enthalpy books; the heap never passes the ember. A cool solid and a heap 3 m away conduct
  nothing (heap stays 293.15 K bit for bit).
- `cargo test -p creeer_server --release -- ignition conduct`: 10 passed, 0 failed
  (7 deposit + 2 conduction + the matched inward test); `cargo test -p creeer_materials
  --release`: 48 passed (6 spark rows); `cargo run -p creeer_tools -- validate`: 0 errors.

### Limits (also docs/future-improvements.md, Heat)

Ambient cooling is absent on both paths (hearth work owns it, as `heat_inward` states); a
spark or conduction deposit on a parked island's matter is not island-gated here — the physics
contact query is, so a parked glowing solid conducts nothing while parked (ADR-0019 freeze);
one-node solids lose the surface/core distribution by enthalpy exactly as step 1 documents;
the conductance patch is a volume-scale estimate, not a measured contact area.

## Addendum 2026-12-21: spark-hardening fixes (ignition review follow-up, track spark-hardening)

The independent review of forge-ignition found four edge cases; this addendum records the
dispositions. No save/protocol change, no data change, no tick wiring change: the pass shape
(`transfer_contact_ignition` at 10 Hz beside the hot sites) stands.

**1. Surface-aware spark reach.** Receiver discovery measured centre distance only, so a large
touching fuel heap whose centre sat past `SPARK_REACH_M` received nothing although its surface
touched the strike (LAWS 4: the shape you collide with). Reach is now measured from
`hit_world` to the receiver body's nearest bounding surface: each physics shape's ball around
its node (`Shape::bounding_radius` read from `world.bodies[idx].shapes`, the real collision
shape, not the piece's data half-extents), centre distance less that radius floored at zero
inside it, `<= SPARK_REACH_M`. The `0.5 m` surface-separated negative control still receives
exactly 0 J (`fuel_half_a_metre_away_receives_nothing`, green); a regression test pins the
bug: a 20 kg heap whose centre sits 0.35 m from the struck lump (past the old 0.25 m centre
rule) yet touching receives sparks. Prior work: the ball-around-node bound is the engine's own
membership/island measure (`creeer_sim::lod::bounds` uses the same shapes); nothing new.

**2. No dropped spark joules on ineligible receivers.** The budget split gave every receiver
within reach an equal share before asking whether it could hold joules, so a zero-mass heap,
a non-positive-`c_p` matter or a live awake site whose bed lumps hold no mass consumed a share
that `book_spark_bulk` then dropped (LAWS 3: nothing from nothing). Receivers are now filtered
**before** the split: solids need positive finite mass and `c_p` at their surface, bulks
positive mass and `c_p` at their temperature, and an awake-bed heap whose lumps total zero
mass is refused outright (the conduction delivery refuses the same heap before the ember
loses joules). Conservation tests tightened from the `1.000001` slack to
`<= spark_j * (1.0 + 1e-9)` in `ignition_tests.rs` (and the identical slack in
`ignition_tests2.rs`), green at 11/11.

**3. Sequential multi-heap ember cooling.** `ember_conduction_pass` paid the pass-start
`t_hot` to every touching heap while cooling the ember inside the pass, so with two touching
heaps the second could overshoot the ember's live temperature (`t_new.min(t_hot)` clamped to
the stale pass-start value) and the ember could overcool below the heaps. Delivery is now one
heap at a time against the ember's **live** surface temperature: after each delivery the pass
re-reads `surface_k`, `k_hot`, `cp_hot`, the shell and the enthalpy curve, recomputes the
conductance `G = k*A/CONTACT_GAP_M`, the `d_t` gap, both caps (`q_cap_equal` so the heap never
passes the live ember, `q_cap_hot` so the shell never gives more than its share of the gap
holds) and the clamped `t_new.min(t_hot_live)`; a heap at or above the live ember conducts
nothing. Entity order preserved, no randomness (LAWS 10). Regression test
`two_touching_charcoal_heaps_heat_without_the_ember_overcooling_below_them`: two touching
charcoal heaps heat (ember 1200 K -> 1194.54 K, heaps 293.15 -> ~295.79 K each,
joules conserved across both heaps to 1e-6 relative, ember above both heaps' post-step
temperatures). Prior work: sequential pass against stale boundary temperature is the
operator-split error the ADR-0010 lump networks avoid by stepping one network; here the
per-delivery re-read is the same idea per heap, no new solver.

**4. One `SHELL_FRACTION`.** The 0.25 shell weighting existed as a private const in
`creeer_sim/src/heat_state.rs` while `ignition_conduction.rs` duplicated the literal twice
(LAWS 12, one path). Exported `pub const SHELL_FRACTION: f64 = 0.25;` (value unchanged,
`heat_state::contact` already imported it) and both conduction sites read it; tests that
spelled 0.25 keep their numbers.

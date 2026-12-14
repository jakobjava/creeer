# ADR-00XX: Thermal convection fluids as pack data (audit row 27, task T17)

- **Status:** Proposed on branch `agent/mat-thermal-medium` (lead assigns the
  number at merge). Implements the thermal-fluid half of row 27 of
  `docs/audits/audit-special-cases.md` (Group C task T17,
  `docs/plans/material-data-tasks.md` §Row 27 (part)).
- **Authority:** `LAWS.md` laws 2 (behaviour comes only from material/fluid
  data; a new fluid needs data only), 12 (one path, old path deleted in the
  same branch). **No save or protocol change** (g3 save 29 / protocol 53
  unchanged): a `Medium` is a build-time handle into a loaded table, stored in
  runtime thermal links exactly as the old enum was; nothing persisted gains a
  field, and the shipped numbers are unchanged.
- **Evidence:** `fluid.rs` at base `42f80b47` — `enum Medium { Air, Water }`
  (line 23), the hard-coded `AIR` table (line 63), `HOT_AIR_SPECIFIC_HEAT`
  (line 86), `WATER` (line 93), Sutherland constants in code (lines 143/148),
  and the module doc admitting a species database did not exist yet.

## Context

Only two fluids could convect: air and water were enum variants over closed
code tables (19 air rows, 22 water rows), with the table column scales
(μ×10⁻⁷, k×10⁻³ …) and both Sutherland constants hard-coded beside them. A
pack inventing a third fluid needed a code change, and the out-of-table air
rules (Sutherland beyond 100–1000 K, JANAF hot specific heat beyond 1000 K)
lived only in `Fluid::air`'s branches.

## Prior work

| Source | What it does | Taken |
|---|---|---|
| Incropera, *Fundamentals of Heat and Mass Transfer*, Tables A.4/A.6 | Air (100–1000 K) and saturated-water property tables, with scaled μ/k/β columns | The shipped rows verbatim, scales and all, as the `air`/`water` rows of the new file |
| White, *Viscous Fluid Flow*, Sutherland's laws | Viscosity/conductivity beyond a table from its end point, (T/T₀)^1.5·(T₀+S)/(T+S), ±2 % to 1900 K | The extrapolation rule, unchanged arithmetic; S = 110.4 K (μ) / 194.0 K (k) for air now stated in its data row |
| JANAF tables (N₂, O₂, Ar summed) | Specific heat of undissociated air beyond the Incropera table | The `hot_cp_points` of the air row, verbatim (1000 K/1141, 1500 K/1210, 2000 K/1250 J/(kg·K)) |
| `MaterialTable::reference()` / `FrictionTable::{parse,from_data}` (`creeer_materials`) | Shipped text compiled in with `include_str!`, same parse for pack text; packs merged by name through `creeer_data::Data` | `FluidTable::{parse,from_data,reference}` verbatim in shape; merge by fluid id through `Data::table("thermal_fluids", "thermal/fluids.ron")` |
| `data/fluids/presets.ron` + `FluidPresets` (ADR-0073) | One row per fluid, bare SI floats with a units header, no code constants beside the data | The file style: units stated in the header, scaled columns named by their `*_scale` fields rather than silently converted |
| `creeer_building::fasteners::Kind` | Serde enum on `kind` with struct variants written `Nail(diameter: …)` in RON | The schema shape: `kind: Gas(…)` / `kind: Liquid(…)` on each row |
| Churchill/Whitaker/Ostrach correlations (Incropera chs. 7, 9) | Convection needs only the fluid's properties at the film temperature | Unchanged consumers: `coefficient` and the network kernel now take the medium's data row by reference instead of an enum |

## Decision

**New data file `data/thermal/fluids.ron`** — a list of rows
`(id, kind: Gas(…)|Liquid(…))`, `#[serde(deny_unknown_fields)]` on the row
struct and the kind enum, every field required (no defaults). Units are as
the formulas consume them, stated in the file header:

- `Gas { molar_mass_kg_mol, points: [(T K, μ raw, k raw, cp J/(kg·K))],
  mu_scale, k_scale, sutherland_mu_s_k, sutherland_k_s_k,
  hot_cp_points: [(T K, cp J/(kg·K))] }` — density from the ideal-gas law
  with the row's molar mass; μ/k interpolated in-table, Sutherland-extrapolated
  beyond the ends from the end points with the row's S constants; cp from the
  table inside, from `hot_cp_points` (held at the ends) beyond the last point.
  The `air` row carries Incropera A.4, scales 1e-7/1e-3, S 110.4/194.0 K and
  the JANAF hot-cp points, all verbatim.
- `Liquid { points: [(T K, ρ kg/m³, cp J/(kg·K), μ raw, k raw, β raw)],
  mu_scale, k_scale, beta_scale }` — interpolated, held at the ends. The
  `water` row carries Incropera A.6 with scales 1e-6/1e-3/1e-6, verbatim
  (β negative below 4 °C stays data).

**Validation on load** (`FluidDef::check`, run by both `parse` and
`from_data`): positive finite scales, molar mass and Sutherland constants;
non-empty points and (gas) hot-cp points; strictly rising positive
temperatures in every point list; positive finite μ/k/cp (and ρ for liquids);
finite β of either sign. Missing/invalid is a load `Err` naming the fluid and
field — never a silent clamp. Duplicate ids in one file are an error; across
packs a later row replaces an earlier one by id (the `creeer_data` table
rule), and a manifest may remove an id.

**Runtime API.** `FluidDef` is the serde enum and the runtime definition in
one (bare floats, no unit parsing needed). `FluidTable` holds
`(id, Arc<FluidDef>)` rows; `table.medium(id) -> Option<Medium>` is the
handle a convection link carries. `Medium` is no longer an enum: it is a
value holding the row's id and a shared pointer to its definition, with
`at(t, p) -> Fluid` evaluating the row. `Medium::air()` / `Medium::water()`
name the shipped rows by id through a once-parsed cached reference table
(the handle every shipped caller clones into its links; looking the row up
in a caller's own loaded table via `FluidTable::medium` is the pack path).
`coefficient(medium: &Medium, …)` and `Link::Convection { medium }` carry
that handle; the per-tick arithmetic is identical (same interpolation,
same operation order, same Sutherland formula — the data moved, the math
did not).

**Dependency.** `creeer_thermal` gains `creeer_data` (plus workspace `ron`/
`serde`). Cycle check before adding: `creeer_data` depends only on `ron` and
`serde`, so thermal → data is a leaf edge; the only new lockfile edges are
`creeer_thermal → {creeer_data, ron, serde}`.

**Deleted in this branch** (Law 12, one path): `enum Medium`, the `AIR`,
`WATER` and `HOT_AIR_SPECIFIC_HEAT` tables, the in-code Sutherland constants
and column scales, `Fluid::air`/`Fluid::water` and the air molar-mass
constant. Callers (`creeer_sim::heat`, `heat_state`, the client's heat
scenes, the thermal bench) name `Medium::air()` where they named the variant.

## Measured and rejected

| Experiment / alternative | Result |
|---|---|
| Shipped parity, in-table | All pre-existing thermal tests pass with every expected value unchanged (`air_properties`, `water_properties` exact tuple, `correlations`, `convection_in_water`, ledger/determinism in `tests`) — 22 thermal tests green. |
| Shipped parity, out-of-table air | New `fluid_data_tests::shipped_air_outside_its_table_is_unchanged`: 50 K (ρ 7.059695279996267, μ 3.2973570656961615e-6, k 0.003978866673907811, cp 1032, β 0.02) and 1500 K (ρ 0.23532317599987557, μ 5.3759838457898914e-5, k 0.08636815520246625, cp 1210, β 1/1500) match the pre-move code's values to <1e-12 relative. |
| Invented third fluid (Law 2) | New `invented_fluids_convect_from_their_rows`: a RON-only gas (molar mass 0.04 kg/mol, two-point table) reads back interpolated μ/k/cp and its own density at 300 K, and both invented fluids give a still sphere's Nu = 2 conduction h = 2k/d from their stated k alone (0.015 → 0.3, 0.5 → 10 W/(m²·K) at d = 0.1 m), plus natural convection in the invented liquid >10× the same plate in air. Zero code change. |
| Invalid rows | New `incomplete_fluid_rows_are_rejected`: missing `hot_cp_points`, empty `hot_cp_points`, negative Sutherland S, out-of-order point temperatures, zero scale, an unknown Gas field, empty liquid points and a duplicated id are each a load `Err`. |
| Pack merge parity | New `reference_and_pack_read_the_same_fluids`: `FluidTable::from_data(&Data::base()) == FluidTable::reference()`, ids `["air", "water"]` in file order. |
| Baseline vs moved physics | Sim heat suite (`cargo test -p creeer_sim --release heat`): 26 passed, including `MemberHeat` fire/structure and `Lump` still-air convection cases fed by `Medium::air()` links. |
| Keep `Fluid::air`/`Fluid::water` as named constructors over the table | Rejected: two paths to the same properties (Law 12); `Medium::at` is the one path, tests use it directly. |
| `Medium` as a bare id string, resolved per tick against a table held by `Network` | Rejected: threads a table through `Network`, the island kernel and `coefficient` for no gain — links would store an unresolved name and every refresh would look it up. Holding the row (shared) makes a link self-contained and the per-tick cost an Arc deref. |
| Separate serde def structs converted to a runtime type | Rejected: the fields are bare SI floats needing no unit parsing (unlike `LawDef`); one type for file and runtime keeps the schema exactly the brief's `Gas {…}`/`Liquid {…}` and cannot drift. |
| Un-scale the columns in the data (store true μ/k/β) | Rejected: the brief requires the shipped tables verbatim, scales named; silently un-scaling 41 rows invites a factor-of-10⁷ transcription error for no physical gain. The scale fields state the conversion once, in the open. |
| `creeer_data` dependency for `from_data` | Measured: lockfile gains exactly three edges on `creeer_thermal`; no cycle (data is leaf). `reference()` alone would have sufficed for shipped rows, but then a pack's invented fluid could never load — the brief's `from_data` requirement is the point. |

Runtime cost: none per tick — a link holds an `Arc<FluidDef>` and evaluates
the same arithmetic; the reference table parses once (41 rows) behind a
`OnceLock` for the shipped handles. Worst server tick budget untouched.

## Consequences and limits

- Shipped callers still name still air explicitly (`Medium::air()` in
  `MemberHeat`, `Lump`, the client scenes, the bench). Parameterising *which*
  fluid a structure or solid convects into (a pack-supplied medium id at
  world build, via `FluidTable::from_data(...).medium(id)`) is available in
  the API but not yet threaded through those builders — recorded here rather
  than in `docs/future-improvements.md` (out of this branch's touch list).
- `creeer_tools validate` does not yet validate `thermal/fluids.ron` rows
  beyond what loading them checks; the shipped rows are kept whole by
  `fluid_data_tests` (parse + pack/reference equality).
- A gas row whose `hot_cp_points` do not start at its last table temperature
  is legal (held-at-ends interpolation defines the step); continuity at the
  seam is the row author's stated data, as shipped air's is continuous.

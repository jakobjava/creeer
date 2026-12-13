# ADR-00XX: Fluid presets as pack data (audit row 57, fluids half)

- **Status:** Proposed (branch `agent/mat-fluid-presets`; lead assigns the number at
  merge). Implements the fluids half of row 57 of
  `docs/audits/audit-special-cases.md` (Group C task T19,
  `docs/plans/material-data-tasks.md` §Row 57). The electric half is T18's slice and
  is untouched here. **No save or protocol version change:** `Liquid` and `Gas` are
  runtime network parameters set when a world is built (the powerhouse's pipes, a
  bench rig); nothing persisted gains a field, and the shipped numbers are unchanged.
- **Laws served:** 2 (a fluid is complete data — density, viscosity and state in the
  pack, behaviour from those numbers alone; a new fluid needs a row, not code),
  12 (one path: every caller loads the same table; the code constants are deleted,
  not kept beside it).

## Prior work

| Source | What it does | Taken |
|---|---|---|
| `MaterialTable::reference()` and `SpeciesTable::reference()` (`crates/creeer_materials/src/table.rs`, `species.rs`) | The shipped pack's text compiled in with `include_str!`, parsed by the same `parse` a pack file goes through; a test keeps the shipped text whole | The load pattern verbatim: `FluidPresets::reference()` over `include_str!("../../../../data/fluids/presets.ron")`, one `parse(&str)` for shipped and invented text alike |
| `data/tools.ron`, `data/friction.ron` | Bare SI floats with the units stated in the file header, one row per thing, comments citing each row's source | The schema style: bare floats (kg/m3, Pa·s, K, kg/mol) with a units header, no unit strings on these magnitudes |
| IAPWS water properties (as the deleted constant cited) | Water at 20 °C: 998.21 kg/m3, 1.0016 mPa·s | The shipped water row, verbatim: density 998.21, viscosity 1.0016e-3, with its state made explicit as temperature 293.15 K |
| Weymouth / isothermal gas pipelines (`crates/creeer_fluids/src/pipes/gas.rs` module doc) | A gas's density at any pressure follows the ideal-gas law from its molar mass and temperature | The shipped methane row states molar mass, viscosity and temperature — no density — exactly as the solver takes them |
| ADR-0070 (m6) | Kept `Liquid::WATER_20C` / `Gas::METHANE_15C` as documented presets while the fluids audit fixes landed | Superseded for these two presets by this ADR: the audit-special-cases row 57 finding now lands on the post-fix pipes |

## Decision

- **Schema** (`data/fluids/presets.ron`): a `PresetsDef` with two row lists,
  `#[serde(deny_unknown_fields)]` on every struct, every field required (no
  defaults — a missing field is a load error, never a silent water value):
  - `liquids: (id, density kg/m3, viscosity Pa·s, temperature K)` — temperature is
    the state the density and viscosity were measured at.
  - `gases: (id, molar_mass kg/mol, viscosity Pa·s, temperature K)` — density is
    not stated; it follows the ideal-gas law at the network's pressures, as the
    solver has always taken it.
  Load validation refuses a non-positive or non-finite stated value and an id
  stated twice (across kinds too). An invented row therefore states its own numbers
  or fails at load.
- **Rows are today's constants verbatim:** `water_20c` (998.21, 1.0016e-3, 293.15 K)
  and `methane_15c` (0.016043 kg/mol, 1.10e-5 Pa·s, 288.15 K). Both code constants
  are deleted; `Liquid` gains the `temperature` field the state now has a home in
  (the solvers take density and viscosity as constants, unchanged — temperature
  states their condition, it does not yet vary them).
- **Load pattern:** `FluidPresets::parse` / `::reference` in a new
  `crates/creeer_fluids/src/pipes/presets.rs` (kept out of `mod.rs`/`gas.rs` so both
  stay under the 400-line cap: 249 and 336 lines). `creeer_fluids` gains only the
  workspace `ron` and `serde` dependencies — no new internal crate. Every caller
  (fluids and turbine tests, the fluids and water benches, the sim's controls,
  hydro and powerhouse builders, the client's control rig) gets its fluid from
  `FluidPresets::reference().liquid("water_20c")` / `.gas("methane_15c")` at build
  or test setup. Presets load once at startup; no per-tick arithmetic changes, so
  the 5 ms worst-tick budget is untouched.
- **Deviation, recorded:** `crates/creeer_sim/src/mech_world/tests_rotor.rs` is a
  direct preset caller (its flume test samples flow, head and density against the
  water preset). Deleting the constant breaks its build, and the brief's
  must-not-touch of `mech_world/` covers its logic (w3's crowned-solid work), so the
  edit is the minimum mechanical repoint — the preset loaded inline in that one
  test, no behaviour touched, file kept under the 400-line cap. Flagged for the
  lead at merge.
- **Deferred:** a pack's own `fluids/presets.ron` overriding/adding rows through
  `creeer_data` (`FluidPresets::from_data`, table `fluids`, glob `fluids/*.ron`).
  Recorded in `docs/future-improvements.md` (Fluids). v1 loads the shipped reference
  text only, per the task spec.

## Measured and rejected

| Option | Verdict |
|---|---|
| Keep the code constants beside a data copy | Rejected: two truths for one fluid, and law 2's made-up-fluid test stays unwritable (audit row 57's complaint) |
| Load packs via `creeer_data` in v1 | Rejected for v1: forces pack-table plumbing and a new internal dependency for two shipped rows; the `include_str!` reference pattern already proves parse-from-text for invented rows. Deferred, not dropped (future-improvements) |
| One enum list (`Liquid(...)`/`Gas(...)` rows) instead of two lists | Rejected: the two lists match the `Liquid`/`Gas` structs one-to-one, need no externally-tagged variant syntax in RON, and extend the same way (a new row in its kind's list) |
| Make liquid density/viscosity temperature-varied in the solver | Rejected as out of scope: a solver change, not a preset move. Temperature is carried as the row's stated state; varying properties with temperature is future work on the solver, now with the state in data to hang it on |
| Parity evidence | `preset_tests::shipped_presets_keep_their_numbers` asserts water 998.21 / 1.0016e-3 / 293.15 K and methane 0.016043 / 1.10e-5 / 288.15 K field-for-field; the full fluids suite (52 tests) passes with every expected number unchanged, its cases now fed from the table |
| Invented-fluid evidence | `preset_tests::an_invented_fluid_row_flows_with_no_code_change`: test-text liquid (850 kg/m3, 0.05 Pa·s, 300 K) steps a pipe to its Hagen–Poiseuille flow π·D⁴·ρ·g·Δh/(128·μ·L) within 1e-9 relative, and an invented gas (0.039948 kg/mol) carries a measurably different flow than methane on the same 100 km line — no code change |

## Consequences

- A third fluid is a RON row. `creeer_tools validate` does not yet check
  `presets.ron` (it validates packs through `creeer_data`, which v1 does not load);
  the shipped rows are kept whole by `preset_tests` instead.
- Tests that once named a constant now name the pack row they mean
  (`"water_20c"`, `"methane_15c"`), through a small per-file `water()`/`gas()`
  helper where a constant stood before.

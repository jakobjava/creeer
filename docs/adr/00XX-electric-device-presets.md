# ADR-00XX: Electric device presets as pack data

- **Status:** Accepted (agent/mat-electric-presets, Group C task T18)
- **Context:** Audit row 57 (`docs/audits/audit-special-cases.md`), Group C plan row 57
  (`docs/plans/material-data-tasks.md`). Seven named presets lived as code constants in
  `crates/creeer_electric/src/devices.rs`: `Diode::N4148`, `Diode::N4007`,
  `Diode::RED_LED`, `Battery::li_ion_18650()`, `Battery::lead_acid_12v_100ah()`,
  `SolarModule::KC200GT`, `DcMachine::SCOOTER_24V`. The parameter structs were
  pub-constructible, so these were defaults, not gates — but a data pack could not add or
  replace a device, and LAWS law 2's made-up-device test could not be written. ADR-0011
  owns the device equations; this addendum moves only their numbers.

## Prior work

- **The shipped models themselves** (sources restated per row in the data file):
  Fairchild/onsemi SPICE models for the 1N4148 (IS = 2.682 nA, N = 1.836, RS = 0.5664 Ω)
  and 1N4007 (IS = 7.03 nA, N = 1.8, RS = 34 mΩ); the Panasonic NCR18650B discharge/OCV
  data behind the lithium-ion row; Villalva, Gazoli & Filho (IEEE Trans. Power
  Electronics 24(5), 2009, Table II) for the KC200GT module. The equations are ADR-0011's
  and are unchanged.
- **`MaterialTable::reference()`** (`crates/creeer_materials/src/table.rs`): the shipped
  pack text compiled in with `include_str!`, parsed by `parse(text)`, so tests and tools
  read the same numbers the game ships with and no new crate dependency is forced.
- **`data/tools.ron`**: catalogue rows as bare SI floats with the units stated in the
  file header — the schema pattern row 57 names for this task.
- **`LawDef`/`FrictionTable` row discipline**: `#[serde(deny_unknown_fields)]`, every
  field stated, ranges checked at load (`check()` in `law.rs`, the friction validator).
  A missing field is a load error, never a code default.

## Decision

- **New `data/electric/devices.ron`** holds one row per shipped device, under
  `diodes:`, `batteries:`, `solar_modules:` and `machines:`. Every row states `name` plus
  every field of its parameter struct, as bare SI floats with the units in the file
  header: diode saturation (A), emission (—), series (Ω), light share (—); battery OCV
  points ((—), V), capacity (C), R₀/R₁ (Ω), C₁ (F), available share (—), rate (1/s),
  cutoff (V); solar cells (—), I_sc (A), V_oc (V), coefficients (A/K, V/K), ideality (—),
  series/parallel (Ω), area (m²); machine constant (V·s/rad), resistance (Ω), inductance
  (H), inertia (kg·m²), friction (N·m·s/rad).
- **Values are the old code presets verbatim.** Two were written as products in code and
  are stated as their evaluated SI values in data: capacity 3.2 Ah × 3600 = 11520 C and
  100 Ah × 3600 = 360000 C; module area 1.425 m × 0.990 m = 1.41075 m². Each product is
  bit-identical to the parsed literal, and a pin test
  (`device_table_tests::the_shipped_rows_are_the_old_code_presets`) checks every field
  bit for bit, so a changed digit fails there instead of moving a validation number.
- **Load pattern:** `DeviceTable::parse(text)` parses and validates (finite numbers,
  positive/resistance/share ranges per kind, an increasing OCV curve through
  `creeer_materials::Curve`, no repeated name within a kind; unknown or missing fields
  are errors). `DeviceTable::reference()` parses the compiled-in shipped text, exactly
  as `MaterialTable::reference()` does for materials. `diode(name)`, `battery(name)`,
  `solar(name)` and `machine(name)` return `Option`, like `MaterialTable::get`.
- **Code keeps only the equations.** `devices.rs` keeps the four parameter structs and
  their stepping mathematics (`junction`/`limit`, battery wells, solar `sources`, machine
  fields) and loses all seven presets. The loader is `device_table.rs`, split out for the
  400-line file limit. Callers (validation tests, electric tests, the tools bench, the
  client benches/rigs, sim drive/controls tests) load the table once and pass the same
  values they passed before.
- **Presets load at startup; stepping is untouched.** Parsing a 77-line file once is
  startup work; no per-tick path reads the catalogue, and the stepping arithmetic reads
  the same struct fields with the same bits. Worst tick budget therefore does not move
  (the gate is `cargo xtask fast`; ADR-0011's bench budgets are unaffected). No save or
  protocol change: presets are construction parameters, and no saved or wire shape
  states them.

## Pack override is deferred (stated follow-up, not v1)

The compiled-in reference text is the only source in v1. Routing the catalogue through
`creeer_data` pack merging (a `table("electric", "electric/*.ron")` registration in
`data/pack.ron`, with stated extend/replace semantics per kind) is a follow-up: it needs
a pack-table decision this task does not own, and `DeviceTable::parse` already takes
arbitrary text, so a pack loader can feed it without touching the device code. The
invented-device test (`an_invented_device_row_loads_and_steps`) proves the text path:
rows no code names — a 1 pA diode, a cell, a panel, a motor — parse and the diode steps
in a circuit (≈4.4 mA at ≈0.56 V across 5 V/1 kΩ, Newton converged).

## Measured and rejected

| Option | Verdict | Reason |
|---|---|---|
| Keep the seven code presets as a convenience alongside data | Rejected | Two sources for one number is the breach row 57 names; law 12: one path, old path deleted in the same branch. |
| Unit strings (`"11520 C"`, the `LawDef` pattern) | Rejected for v1 | Rows 57's target schema is the `tools.ron` precedent: bare SI floats, units in the header. One pattern per catalogue; the header states every unit. |
| `creeer_data` pack merge in v1 | Deferred (above) | Needs a pack-table registration and merge semantics; the parse-text seam already allows it later with no device-code change. |
| Hand-parsing the RON text | Rejected | `ron`+`serde` are already workspace dependencies (used by materials); a hand parser would duplicate the deny-unknown/required-field discipline badly. |
| Caching `reference()` behind a static | Rejected | `MaterialTable::reference()` parses per call and callers load once at startup; a cache adds global state for no measured need. |

## Consequences

- A new diode, battery, solar module or machine is a data row: `DeviceTable::parse` of a
  pack text that states it steps it with no code change (tested with invented rows).
- The seven shipped devices keep today's numbers: every `validation.rs` case (1N4148
  forward/reverse, LED operating point and light, battery capacities at 0.2C/1C/2C and
  C/20/C/1, KC200GT I–V/P_max, scooter-motor speed–torque, power balance) passes against
  the data-loaded presets with its expected values unchanged — none loosened.
- ADR-0011's device list now reads as shipped *rows* of `data/electric/devices.ron`
  rather than constants in `devices.rs`; the equations and their sources are unchanged.

# ADR-00XX: Real-gas behaviour as pack data (audit row 26, task T16)

- **Status:** Implemented on `agent/mat-chem-data` (base `f99f8baf`); the lead
  assigns the number at merge (parallel ADRs).
- **Authority:** `LAWS.md` laws 2 (behaviour comes only from data), 7 (logic never
  branches on names), 12 (one path, old path deleted in the same branch);
  `docs/plans/material-data-tasks.md` Row 26 (part) and its schema patterns;
  `docs/audits/audit-special-cases.md` row 26.
- **Evidence:** the closed tables and both name comparisons at `f99f8baf`
  (`creeer_chem/src/real.rs:37` `SUBSTANCES`, `:215` `gas == "H2O"`;
  `transport.rs:20` `LENNARD_JONES`, `:80` `s.name == "H2O"`); the shipped-parity
  tests that pin today's numbers (`transport_tests`, `vle_tests`); the
  `from_data == reference` equality in `creeer_sim/src/content_tests.rs`, which
  the loader must keep true on both paths.

## Context

Real-gas and liquid behaviour was keyed on species names over two closed code
tables: 12 critical/Rackett rows and 14 Lennard-Jones rows (7 species in both,
19 distinct). Water was picked out by string in two places — its liquid volume
came from a code formula (`water_density`, with a hard-coded 647.096 K) and its
transport from two IAPWS dilute-gas code functions (same hard-coded Tc). A new
gas in a pack got ideal behaviour no matter what numbers its row stated.

## Prior work

- Critical constants, acentric factors, Rackett parameters: Poling, Prausnitz &
  O'Connell, *The Properties of Gases and Liquids*, 5th ed. (2001), appendix A;
  water's critical point from IAPWS-95. Densities at 298.15 K: CRC Handbook.
- Second virial coefficient: Tsonopoulos, *AIChE J.* 20 (1974) 263; polar terms
  from Tsonopoulos & Heidman, *Fluid Phase Equilibria* 57 (1990) 261.
- Water's saturated liquid density: IAPWS auxiliary equation (Wagner & Pruß,
  *J. Phys. Chem. Ref. Data* 22, 1993, 783) — the formula the old code evaluated.
- Dilute steam transport: IAPWS 2008 (viscosity η₀) and 2011 (conductivity λ₀).
- Lennard-Jones collision integral: Neufeld, Janzen & Aziz (1972); parameters
  from GRI-Mech 3.0 transport data. Chapman–Enskog µP form and the modified
  Eucken correction as before (Poling §10-3).
- Codebase patterns reused, not invented: unit strings parsed with
  `creeer_math::units::parse_as` against a `Dimension` (the `LawDef` pattern in
  `creeer_materials::law`); pack tables merged by name through `creeer_data::Data`
  (the `SpeciesTable::from_data` pattern); bare `f64` only where dimensionless
  or where the formula's own unit is stated in the field name (the Å rule below).

## Decision

**New sidecar `data/chemistry/real.ron`** (table `real`, merged by species
`name`) carrying the 12 + 14 shipped rows verbatim. Fields per row, units
exactly as the consuming formulas take them:

| field | unit | notes |
|---|---|---|
| `critical_t` | K (unit string) | critical temperature |
| `critical_p` | Pa (unit string, shipped as MPa) | critical pressure |
| `acentric` | dimensionless | ω |
| `polar_a`, `polar_b` | dimensionless | Tsonopoulos polar terms |
| `virial` | bool | correlation holds at all (false: alcohols) |
| `rackett_z` | dimensionless | Z_RA |
| `density_298` | kg/m³ | liquid density at 298.15 K (`0.0` = no liquid then, as shipped) |
| `lj_sigma_angstrom` | **Å** | see warning below |
| `lj_epsilon_k` | K | ε/k as tabulated |
| `steam_dilute` | `(Vec<f64>, Vec<f64>)` | IAPWS (H, L) dilute coefficients |
| `liquid_density_points` | `Vec<(f64, f64)>` | (T K, saturated liquid density kg/m³) |

> **Ångström warning (also in the sidecar header and at the field definition):**
> `lj_sigma_angstrom` is in ångström because the Chapman–Enskog formula
> `η = 26.69·√(M·T)/(σ²·Ω)` µP consumes σ in Å. "Converting" the data to metres
> rescales every viscosity by 10²⁰. The invented-species test pins this: its
> σ = 4.0 stated in Å yields η = 1.450513551223359e-5 Pa·s at 300 K; in metres
> the same row would read 1.45e-25 Pa·s and fail by twenty orders of magnitude.

**Schema.** `creeer_materials::species::Species` gains the twelve fields above
as `Option`s (parsed numerics: Tc in K, Pc in Pa). `None` = ideal gas, no
liquid, no transport — today's behaviour for every unlisted NASA species.
`SpeciesDef` gains the same fields with per-field `#[serde(default)]` (only
these fields get defaults), so a pack species row may state real-gas data
inline while the generated NASA `species.ron` (untouched, stating none) keeps
parsing. The sidecar has its own row type (`RealDef`, container `default` +
`deny_unknown_fields`; a row with no `name` merges as `""` and is refused as
unknown). Validation (both paths, one `check_real`): Tc/Pc/Z/σ/ε positive
(Z ≤ 1), density ≥ 0, ω/polar finite; σ with ε, a virial row with Tc/Pc/ω,
dilute coefficients with Tc; density points strictly rising in T with
positive densities, dilute vectors non-empty and finite.

**Loader.** `SpeciesTable::from_data` filters `chemistry/real.ron` out of the
`species` glob (`chemistry/*.ron` otherwise unchanged, so mod species files
such as `chemistry/h2.ron` still load), builds the NASA/inline table, then
merges table `real` onto it by name. A sidecar row naming no species in the
table is a load error. `SpeciesTable::reference()` merges the compiled-in
sidecar the same way, keeping `from_data(Data::base()) == reference()` true.
`SpeciesTable::parse` remains inline-only. A sidecar row states the species'
whole real-gas data and replaces inline fields (pack-table replacement
semantics); across packs, a later pack's `real.ron` row replaces the base row
wholly, as tables merge.

**Consumers.** `creeer_chem::real` is now two free functions over a species'
fields — `second_virial(&Species, t)` (Tsonopoulos, unchanged arithmetic) and
`liquid_volume(&Species, t)` — and `transport::pure` reads dilute coefficients
first, else Lennard-Jones σ/ε, with the Chapman–Enskog/Eucken arithmetic
unchanged. `vle::Volatile` drops its `fluid` field and reads the same two
functions off its gas species; with no stated constants both corrections are
0 and the fixed point is exactly the ideal pressure, as before. Both name
comparisons and both closed tables are deleted; no `== "H2O"` and no Tc
literal remain in chem sources.

**The two water special cases, generalised.** (1) Dilute transport: any
species stating `steam_dilute` uses the IAPWS dilute fits at T over *its own*
`critical_t`; water's H/L coefficients moved into its row unchanged, and its
Lennard-Jones values stay in the row for the record (dilute takes precedence,
as the name check did). (2) Liquid density: any species stating
`liquid_density_points` gets its liquid volume from molar mass over the
linearly interpolated, end-held curve; water's points are the Wagner–Pruß
auxiliary equation sampled every 5 K (273.15 K…647.096 K, 76 points, each
matching the formula to <1e-13 relative). Species stating no points keep the
Rackett path. The `t ≥ Tc ⇒ no liquid` guard applies either way.

**Dependency cycle check.** `creeer_chem` gains `creeer_data` (workspace dep).
Verified before adding: `creeer_data/Cargo.toml` depends only on `ron` and
`serde`, so chem → data is a leaf edge and no cycle appears (`cargo metadata`/
the lockfile edge `creeer_chem → creeer_data` is the only new edge). The merge
itself lives in `creeer_materials::species` (the owner of `Species`, already
dependent on `creeer_data`); chem reads the merged fields, and chem's own
pack test loads through `creeer_data::Data`. No save or protocol change:
`Species`/`SpeciesTable` appear in no save/net code (grep-verified); the data
is pack-load data only.

## Measured and rejected

| experiment / alternative | result |
|---|---|
| Density-point spacing (linear interp. vs Wagner curve, error at 550 K / worst below Tc) | 25 K: 0.036 % / 19 % — rejected. 10 K: 0.016 % / 12 % — rejected. **5 K chosen: 0.0044 % at 550 K, ≤0.0027 % at 300–500 K; 76 points.** 1 K (375 points): ≤0.00009 % at test temperatures — rejected, 5× the file for no test-relevant gain. The last interval stays coarse at any spacing (the curve's slope is singular at Tc); stated in the sidecar header. |
| Keep the Wagner formula in code behind a generic name | Rejected: its coefficients and 647.096 K are water's data (law 2); the brief requires points in data. |
| Sidecar rows parsed as `SpeciesDef` (defaults for atoms/polynomials/phase) | Rejected: partial NASA rows would silently parse (empty atoms ⇒ zero molar mass) instead of failing loudly in `build`. |
| Share one def struct for inline + sidecar via serde flatten | Rejected (design, not measured): ron flatten has no precedent in this codebase, and the explicit duplicated field lists keep each file's strictness visible. |
| Ignore sidecar rows naming unknown species | Rejected: a mistyped name would silently leave that species ideal-gas. Load error instead. |
| Inline fields win over a sidecar row for the same species | Rejected: whole-row replacement matches pack-table merge semantics; documented on `RealDef::apply`. |

Parity evidence: `transport_tests`/`vle_tests` pass with every original assert
unchanged (water vapour pressure ≤0.2 % at 300 K tightening to the IAPWS
values listed, boiling points ≤0.1 K, water densities ≤0.1–0.2 %, organic
boiling points and air mixture values as before). A scripted comparison of
`real.ron` against the base-commit tables (`git show f99f8baf:`) confirms all
12 critical rows, 14 Lennard-Jones rows and both dilute coefficient sets
verbatim. Runtime cost: none measurable — lookups move from const tables to
fields on already-loaded `Species` rows (same arithmetic); the sidecar parses
once at load (19 rows, ~0.2 KB of points).

## Consequences and limits

- `species.rs` is at 397/400 lines: defs, validation and both loaders live in
  one file because `creeer_materials::lib.rs` was out of scope for this slice.
  Splitting it (e.g. a `species` submodule for the real-gas defs) is the first
  follow-up when that file next grows.
- A mod that removes a species which a base `real.ron` row names now fails to
  load (unknown-name error). Loud by design; the mod removes the `real` row too.
- Near Tc, water's linear density curve diverges from the Wagner curve in the
  last few kelvin (singular slope); vapour-pressure work there was already
  1.9 % off at 550 K from the missing third virial term, which remains the
  larger gap (tracked in `docs/future-improvements.md` "Real-fluid gaps").
- One necessary touch outside the brief's file list: `creeer_chem::vle`
  (the only consumer of the deleted `Critical` table) now reads the gas
  species' fields. No other out-of-scope file was touched.

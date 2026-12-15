# ADR-0096 — Geology load guards and layer-position deposit suppression (audit m4)

Status: accepted (mechanism-audit fix slice; the lead renumbers this file at merge).
Closes the three confirmed geology items of `docs/audits/audit-building-terrain.md`
§m4 (items 1–3 there). The §m4 cover-slope item (`cover_on_slope`, 25°–40°) is
explicitly untouched — byte-identical — as that audit flags it a judgment call
for T05a. The §Suspected list is untouched.

## Prior work

- The audit (§m4) proved all three holes on base `42f80b47`, re-verified here
  on `537b7729` by failing-first tests before the fix:
  - duplicate `graded` entries loaded (`graded: [0, 0]`), and `composition()`
    summed volume share over the duplicates — minerals [A 0.5, B 0.5] with
    `graded: ["A", "A"]` yields 100 % A at any grade while bulk density is
    unchanged (LAWS 3: element mass created);
  - `Breaks { grain, fracture_energy }` loaded with no > 0/finite check and
    mineral `hardness` admitted +inf (`is_nan() || <= 0.0` passes +inf);
  - `Geology::sample` suppressed a deposit when the sampled column rock id
    equalled the top layer's rock id, so a province column
    [granite 0.3 m, granite 10 m, granite ∞] never showed ore at any depth.
- Precedents in the same loader: density and surface modulus already use the
  `> 0.0 && is_finite()` shape with messages "… must be positive"; the soil
  spring (`stated`, T08) and strength checks name rock + field the same way.
  These guards extend that existing style — no new error type, no clamping.
- `creeer_math::units::parse_as` splits a leading decimal token, so a literal
  `inf`/`NaN` token is already refused as a bad number; an overflowing token
  such as `1e400` parses to +inf and previously reached the fields unchecked.
  The finite checks below close that path (and any future parser change).

## Decision 1 (items 1–2): load-time guards in `RockTable::parse`

All refusals are `DataError` naming the rock (or mineral) and the field,
in the loader's existing message style; a refused pack states bad data
instead of propagating broken physics (LAWS 2/3/9):

| Data | Refused | Error (field part) |
|---|---|---|
| `graded` repeats a mineral | the second occurrence | `graded "A" is repeated` |
| `grain` (m) | ≤ 0, NaN, or ±inf when a breaks pair is stated | `grain must be positive` |
| `fracture_energy` (J/m²) | ≤ 0, NaN, or ±inf when a breaks pair is stated | `fracture energy must be positive` |
| mineral `hardness` (Pa) | ≤ 0, NaN, or ±inf (was: NaN/≤ 0 only) | `hardness must be positive` (unchanged) |

Legitimate rows stay legal: no breaks pair (loose ground), a positive finite
pair, distinct graded minerals (including none), finite positive hardness.
`rocks.rs` is 399/400 lines after the change; the new checks were bought by
compressing comments, not by shortening names or logic.

## Decision 2 (item 3): suppression by layer position

`column_rock`'s body moved verbatim into a private
`column_rock_and_layer` beside it, which also returns the layer index
(0 = top/cover layer; the fall-through past the last finite layer reports
the last layer's index). `column_rock` is a thin wrapper — public signature
and returned rock are unchanged for every existing caller and test.
`sample` now suppresses a deposit only when the layer index is 0, so soil
and mud still cover shallow deposits, a slope-stripped cover (`cover = 0`
puts the sample in layer ≥ 1 exactly as before) still exposes them, and a
recurring top rock id deeper in the column no longer hides ore forever.

## Consequences

- No save or protocol change: re-checked at HEAD — save `VERSION = 31`
  (`crates/creeer_sim/src/save.rs:124`), `PROTOCOL_VERSION = 54`
  (`crates/creeer_net/src/lib.rs:48`), both unchanged. This is load-time
  validation plus a sampling predicate; no codec, fixture or pack data
  (`data/geology/*.ron`, `data/planets/*.ron`) was touched.
- Shipped-pack probe: every shipped-data test passes unchanged, including
  `computed_rock_densities_match_measured_ones`, `ore_grades_are_realistic`
  and `geology_is_bit_identical_across_platforms` (hash
  `0xfecb5508b28288eb` unchanged — no shipped province's top rock id
  recurs deeper, so item 3 does not alter shipped sampling). No shipped
  row trips a new guard; the STOP condition in the brief was not triggered.
- Perf: validation is O(1) per row at load (the graded check is a contains
  over that row's short graded list); the layer helper walks the same
  column `column_rock` already walked, returns a tuple by value, and adds
  no allocation to `sample`. The 5 ms worst server tick budget is
  untouched; no bench was run for an O(1) load check and a same-walk
  predicate.
- Tests (red first, committed before the fix with the failure output in
  the commit message): `duplicate_graded_minerals_are_refused`,
  `non_positive_breaks_are_refused`, `infinite_hardness_is_refused`
  (`crates/creeer_terrain/src/geology/rocks_tests.rs`) and
  `a_deposit_below_a_recurring_top_rock_still_appears`
  (`crates/creeer_terrain/src/geology/deposit_tests.rs`, split from
  `tests.rs` at 397/400 lines as the brief allows). Red: 13 geology tests
  passed, the 4 new ones failed (duplicate graded loaded, grain 0 loaded,
  hardness +inf loaded, deep sample returned granite instead of ore).
  Green after the fix: all 17 pass.

## Measured and rejected

- Deduping `graded` silently instead of refusing was rejected: the audit's
  scenario shows a repeat is a pack stating broken composition (LAWS 3),
  and the loader's established contract is to name the row and field, not
  reinterpret the data.
- Suppressing by (rock id, depth ≥ top thickness) was rejected in favour
  of the layer index: thickness is a noise-scaled range and the top layer
  is the semantic cover, so position in the column is the direct
  predicate; re-deriving the cover base in `sample` would duplicate the
  walk `column_rock` already does.
- No alternative was benched: the brief pinned the ranges and predicate,
  and the audit had already verified the accepted-value experiments.

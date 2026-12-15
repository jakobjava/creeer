# ADR-00XX: Terrain pack finite guards — infinite and f32-overflowing quantities refused at load

- **Status:** Proposed (fix-audit-terrain-pack branch; renumber at merge). Fixes minor
  m3 of `docs/audits/audit-building-terrain.md` at merge base `5713d4e1`. Load-time
  validation only: no tick cost, no save or protocol change (save VERSION 30 /
  PROTOCOL_VERSION 53 untouched).
- **Builds on:** ADR-0006 (planets and terrain), ADR-0014 (fluids air and water),
  ADR-0018 (data packs).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| `planet.rs::positive()` (existing loader) | Refuses a quantity that is not both positive and finite, naming the field and its text | **Taken.** The new `finite()` / `fits_tiles()` helpers and the air/sea field closures follow this exact shape. |
| `creeer_math::units::parse_as` (existing) | Bare `f64::parse` per numeric token: `"1e400 m"` becomes f64 infinity with no error | **Left unchanged** (lead decision): other callers rely on the bare parse. Guards live in the terrain load validators instead. |
| `tiles.rs` height storage | Tile heights are stored as f32 (`height as f32` at generation), about 18 KB per tile | **Taken as the range bound.** A finite f64 height past f32 range (1e39 m) becomes f32 infinity in tiles, so load must refuse it, naming the field. |
| US Standard Atmosphere layer table (`air.rs` header) | Temperature is linear in each layer, so the layer tops decide the 0 K check | **Kept, completed.** The existing top-temperature check now also refuses a non-finite result (overflow), not only ≤ 0 K or NaN. |

## Root cause

The bare unit parse turns an overflowing literal such as `"1e400 m"` into f64
infinity. Sister fields read through `positive()` already refused that. The fields
below did not:

- elevation-curve heights read through unchecked `quantity()` and flowed into the
  monotone height curve, then into f32 tile storage — a planet with no surface:
  every tile height infinite, density −∞ everywhere, nothing meshed, no error.
  Even finite heights such as 1e39 m became f32 infinity in tiles.
- `axial_tilt` read through `quantity()` likewise accepted infinity.
- All four ocean values accepted infinity (`v > 0` only).
- Atmosphere surface pressure and temperature accepted infinity (`> 0` only);
  a layer top of +infinity with a rising lapse passed the 0 K check, as did an
  infinite lapse rate.

Fields already safe and left alone: curve fractions, octave gains and mask bounds
(negated range checks refuse NaN and infinity), raw wavelengths and amplitudes
(`positive()`), and atmosphere composition (its non-negative sum-to-1 check refuses
infinity and NaN, since either poisons the total).

## Decision

Refuse at load with a `DataError` naming the field. No clamping, no silent repair.

- **`planet.rs` — axial tilt.** New `finite(field, text, dimension)` helper sits
  beside `positive()`: same error shape (`{field}: {text:?} must be finite`). The
  pack-text tilt now reads through it.
- **`planet.rs` — curve heights and layer amplitudes.** New `fits_tiles(field,
  value)` helper refuses a scaled height (m) that is not finite or does not survive
  the cast to f32 tile storage, naming `elevation.curve[i]` or
  `elevation.layers[<name>].amplitude`. The check runs on the scaled value, because
  template planets are scaled by radius at load: what tiles store is the scaled
  height. As a backstop, the built elevation's `max_height()` / `min_height()`
  bounds (curve extremes plus layer peaks) must also fit f32 together, refused as
  `elevation: heights must fit f32 tile storage` — two fields each inside f32 range
  can still sum past it at a peak.
- **`air.rs` — pressure, temperature, layer tops, lapses.** A `finite` closure over
  the existing `field` closure guards all four quantity kinds, naming
  `atmosphere.surface_pressure`, `atmosphere.surface_temperature`,
  `atmosphere.layers[k].top` and `atmosphere.layers[k].lapse`. The layer-top
  temperature check now refuses non-finite values (`t_top <= 0.0 ||
  !t_top.is_finite()`), which also catches a finite lapse × top product overflow.
- **`sea.rs` — ocean values.** The field closure requires finite as well as
  positive: `ocean.{name}: {text:?} must be finite and positive`.

## Shipped-pack probe

Every shipped planet pack still loads clean under the new guards (committed test
`shipped_planet_packs_load_under_the_finite_guards`, through `Planet::load` on the
base pack):

| Pack | Fields exercised | Result |
|---|---|---|
| `planets/home.ron` | curve heights to 1500 m, tilt 23.5 deg, atmosphere (101325 Pa, 288.15 K, 7 layers), ocean (1025.97 kg/m³, 1.22e-3 Pa·s, 1506.7 m/s, 288.15 K) | loads |
| `planets/rocky.ron` | curve to 2200 m, amplitudes to 2800 m, no atmosphere/ocean | loads |
| `planets/moon.ron` | curve to 1800 m, amplitudes to 1500 m, no atmosphere/ocean | loads |
| `planets/asteroid.ron` | curve to 1500 m, amplitudes to 900 m, no atmosphere/ocean | loads |

All shipped heights are kilometres at most, about 35 orders of magnitude inside the
f32 tile range, so no shipped field trips a guard; no pack data was edited. The
example-mod moon (`tests/packs/example/planets/example_moon.ron`, same magnitudes as
rocky) is exercised by the sim content suite in the full gate.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `5713d4e1` (commit `8ea8c7a7`) | `infinite_pack_quantities_are_refused_at_load`, `tilt_and_f32_overflowing_heights_are_refused_at_load`, `infinite_atmosphere_quantities_are_refused_at_load` and `infinite_ocean_quantities_are_refused_at_load` all failed: each infinite or f32-overflowing quantity loaded `Ok` instead of returning `Err`. The shipped-pack probe passed on base, as a regression guard should. |
| After the fix (same tests) | All pass. Full terrain suite: 101 passed, 4 ignored. Curve 1e400 m and 1e39 m refuse naming `elevation.curve[7]`; tilt 1e400 refuses naming `axial_tilt`; ocean density 1e400 kg/m³ refuses naming `ocean.density` (likewise viscosity, sound, temperature); pressure 1e400 Pa refuses naming `atmosphere.surface_pressure`; a +infinity layer top with a rising lapse refuses naming `layers[0].top`. |
| Clamping or saturating quantities at load | **Rejected** (lead decision). A pack stating an infinite height is broken data; silently repairing it hides the error and still invents a world the pack did not describe. |
| Refusing infinity inside `creeer_math::units` | **Rejected** (lead decision; also forbidden here). The bare parse is a systemic choice other callers rely on; the terrain loaders are the boundary that knows which fields must be finite. |
| `is_finite()` only, ignoring the f32 cast | **Rejected.** 1e39 m is a finite f64 and still meshes no surface: tile storage is f32. |
| Guarding at tile generation instead of load | **Rejected.** `HeightTile::generate` is infallible and widely called; refusal at load names the pack field, which generation cannot. |
| Per-field checks only, no combined bound | **Rejected as incomplete.** Curve and amplitude peaks sum in the sampled height; the `max_height`/`min_height` bound check covers the sum. |

## Residual / out of scope

- Override-supplied numbers (`Planet::load_with`): when a generator supplies
  overrides, the pack-text tilt is not read at all and the supplied tilt comes from
  the body's spin geometry in `creeer_sim`, not from pack text. Only the pack path
  is guarded here, per the audit.
- `mu = g·R²` for absurd radius × gravity combinations, and scaled-wavelength
  overflow (raw wavelengths are finite-positive; an infinite template scale is
  already refused at the curve), are outside audit m3 and unchanged.
- Cost: O(1) checks per field at load, plus one pass over the layer list for the
  height bounds. No per-tick cost; no measurement needed beyond the loader and
  terrain suites staying green.

## Validation

- Red-first commit `8ea8c7a7` (recorded above), fix commit `a5ffa4b5`.
- Targeted release tests: the five new tests pass; `cargo test -p creeer_terrain
  --release` — 101 passed, 4 ignored.
- `cargo xtask fast`: **all steps passed** (file length — `planet.rs` at 398 of 400
  lines — banned words, fmt, clippy −D warnings, release workspace tests, including
  the sim content suite that loads the example-mod moon).

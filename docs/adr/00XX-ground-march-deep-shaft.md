# ADR-00XX: `on_ground` bracketed march reaches deep shaft floors (audit m6)

- **Status:** Proposed (fix-audit-ground-march branch; renumber at merge). Fixes minor
  m6 of `docs/audits/audit-building-terrain.md` at merge base `5713d4e1`. Generation-time
  only: no save or protocol change (save VERSION 30 / PROTOCOL_VERSION 53 untouched),
  no fixture or golden edits.
- **Builds on:** ADR-0029 (scatter cells / deterministic generation), the prior terrain
  audit #10 fix (iterate the ground march past three steps to a 1e-4 m break).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| `ground_ray` / `march` in `crates/creeer_physics/src/world/ray.rs` | Keeps the last point outside and first point inside as a bracket, safeguards Newton steps inside it by bisection, 64 iterations | **Pattern taken, code not shared** (physics is read-only for this branch, and its `Ground` trait returns density *and gradient*, which `Terrain::density` does not need here). The bracket-and-bisect shape is reused on the radial line with density readings only. |
| Prior #10 fix (`on_ground` in `crates/creeer_sim/src/scatter/cells.rs`) | 3 Newton steps, then up to 27 more with a `|density| < 1e-4` m break | **Kept exactly as step 1.** The comment there states the constraint honoured here: converged placements are bit-identical on every machine (LAWS 10). |
| Audit `docs/audits/audit-building-terrain.md` §m6 | Named the residual: 30 steps × 0.15 m brush radius ≈ 4.5 m of travel in a dug shaft | **This fix.** Scenario (capsule r = 0.15 m, depth 10 m) is the new test. |

## Root cause

`on_ground` marches inward along the draw direction `d` by Newton steps of size
`density(p)` (the density is a signed distance in metres: positive in air, negative in
rock). On unedited ground the density along the ray is linear with slope 1, so one step
lands on the surface. Down the axis of a dug capsule shaft the edited density is the
constant brush radius (+0.15 m for the standard post-hole capsule) until the floor cap,
so every step advances only 0.15 m. The capped march (3 + 27 steps) therefore travels at
most 30 × 0.15 m ≈ 4.5 m: a draw inside a shaft deeper than that stops mid-shaft,
floating ~5.65 m above the floor of a 10 m shaft (measured density at the returned point
on base: 0.14999999991768193 m — the full brush radius, i.e. no progress toward the
floor in the last steps).

## Decision

Keep the capped march byte-for-byte the first step (the tolerance literal `1e-4` is
named `SURFACE_TOL`, value unchanged; the converged return moves from `break` to
`return p`, same point). Only when the capped march has not converged — including the
case where its final unchecked step lands within tolerance, which one extra reading at
the capped point detects and returns unchanged — continue with `bracketed_surface` in
the same file:

1. **Bracket by doubling.** From the capped point (density `f0`, `|f0| ≥ 1e-4` m because
   the extension is only consulted then), step by `|f0|`, then double the step each
   reading (inward if in air, back outward if in rock), until the density changes sign
   or `|density| < SURFACE_TOL` at a sampled point. In a shaft `|f0|` is the brush
   radius, so this is the doubling step the brief asks for, derived from the field
   rather than from a shaft constant.
2. **Refine by bisection.** Halve the bracket (air end positive, rock end negative)
   until its width reaches `SURFACE_TOL`, returning early on any reading within
   tolerance, else the bracket midpoint (one closing reading).
3. **Bound.** No crossing sampled within `max_travel`, or a non-finite reading, returns
   `None` and the caller returns the capped point exactly — today's result, no new
   fallback behaviour.

### The bound, derived

`max_travel` is not a tuned constant. The capped point lies on the line through the
planet centre; the generated surface it could cross on that line lies between the
near side and the far side of the largest sphere the model can make: the datum's
equatorial radius plus the tallest height the elevation model can produce
(`Datum::equatorial_radius`, `Elevation::max_height` — both already exist for culling).
So `max_travel = |p · d| + (equatorial_radius + max_height)`: distance from the capped
point to the centre, then out to the far side's largest possible radius. For Home
(500 km polar datum, ~1.09 km equatorial bulge, max height 1500 + 3500 + 320 + 22 =
5342 m) that is ≈ 1.01 × 10⁶ m, about one planet diameter along the line.

Density readings (the cost unit; one reading is one `Terrain::density` call):

- Capped march: at most **30** (3 + 27), as before. Converged draws pay nothing more.
- One reading at the capped point to hand `f0` to the extension.
- Doubling: cumulative travel after `n` readings is `|f0| (2ⁿ − 1)`, so reaching
  `max_travel` takes `n = ceil(log2(max_travel / |f0| + 1)) ≤ ceil(log2(max_travel /
  |f0|)) + 1` readings. The bracket found is at most the last step wide, hence at most
  `max_travel` wide.
- Bisection: one reading halves the bracket, so reaching `SURFACE_TOL` width takes
  `ceil(log2(bracket / SURFACE_TOL))` readings, plus one closing midpoint reading.

Total worst case: `31 + 2 · (ceil(log2(max_travel / 1e-4)) + 1)`, using
`|f0| ≥ 1e-4` m for the doubling term. For Home:
`ceil(log2(1.01 × 10⁶ / 1e-4)) = ceil(33.2) = 34`, total ≤ 31 + 2 × 35 = **101 readings**
for a draw the old march left unconverged (old march: 30 readings and still floating).
That worst case needs a capped density at the 1e-4 m floor *and* a bracket a planet
diameter wide; a shaft costs far less because `|f0|` is its brush radius:

- **Measured (10 m shaft test):** 6 doubling readings (steps 0.15, 0.3, 0.6, 1.2, 2.4,
  4.8 m; cumulative 9.3 m from the capped point overshoots the floor, which is 5.65 m
  on), a 4.8 m bracket, then 14 bisection readings until `|density| < 1e-4` m:
  **51 readings total** (30 capped + 1 + 20 extension) against a derived scenario bound
  of 30 + 1 + 6 + `ceil(log2(4.8 / 1e-4))` + 1 = **54**. The test
  `a_deep_shaft_costs_a_bounded_number_of_density_readings` replays the capped march,
  counts every reading through a counting closure, and asserts the bound.
- The extension runs only on unconverged draws (generation-time scatter/tree placement
  in `Cells::place`, `scatter.rs`, `trees/place.rs`); converged draws — the overwhelming
  majority — are untouched. No tick cost.

### Deterministic-generation identity

Draws that converge under today's algorithm return **bit-identical** points:

- The 3 + 27 loop performs the identical arithmetic in the identical order; `SURFACE_TOL`
  is the same `1e-4` f64 literal, now named.
- A draw whose 30th step lands on the surface without the loop re-checking it is caught
  by the one post-cap reading and returned as-is.
- Evidence: `on_ground_keeps_a_converged_shallow_point_bit_identical` records the exact
  base-code result for a draw converging on unedited ground in the first step —
  `DVec3(222127.70589645617, 350472.31846207276, -280951.8005781192)`, bits
  `0x410b1d7da5ad0a8d, 0x41156421461aebee, 0xc11125df33cac01f`, density −9.4 × 10⁻¹² m,
  recorded on base `5713d4e1` by printing `on_ground` for that direction before any fix
  (see the red-test commit message). The guard passes on base and after this change.
  All pre-existing scatter test expectations are unedited and pass.

## Measured and rejected

Alternatives evaluated arithmetically for the 10 m shaft scenario (not run as code):

| Alternative | Why rejected |
|---|---|
| Raise the step cap (e.g. 30 → 300 Newton steps) | Readings grow linearly with depth ÷ brush radius: a 10 m shaft needs 68 steps, a planet-diameter search at 0.15 m/step needs ~6.7 × 10⁶ readings. The bound would be depth/radius, exactly the quantity that blew the old cap. |
| Continue plain Newton past the cap | Identical linear crawl: in the shaft plateau the density is constant, so Newton advances one brush radius per reading regardless of remaining depth. |
| False-position/secant refinement inside the bracket | In the plateau (`density ≡ 0.15` m for most of the bracket) false position creeps by ~one density reading-equivalent per step toward the floor cap and has no clean logarithmic bound. Bisection's bound is `ceil(log2(width / tolerance))` whatever the field does inside the bracket. |
| Reuse physics `ground_ray` directly | Crate boundary: `creeer_sim::scatter` must not depend on the physics march, and `ground_ray` needs a `Ground` (density + gradient) plus a length it marches *forward* from an origin in air. The pattern is adapted; importing it would widen the dependency for one caller. |

## Known limits

- Doubling samples can step over a feature thinner than the local step (e.g. a thin
  rock plug inside a shaft between two samples); bisection then converges to *a*
  crossing inside the bracket, not necessarily the first along the ray. Inside a dug
  shaft the field is monotone along the axis until the floor, so the shaft case (the
  audit scenario) is exact.
- The travel bound covers the generated planet (datum + elevation model). A surface
  built only from stacked fills beyond that radius is outside it; the search then
  returns `None` and the capped point stands, as today.
- A draw whose capped march ends in rock (overshoot) is searched back outward
  symmetrically; this path is untested by a dedicated scenario because no current
  caller reaches it unconverged on the shipped planet — it shares the bracket code the
  deep-shaft test exercises.

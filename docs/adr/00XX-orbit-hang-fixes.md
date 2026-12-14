# ADR-00XX: Orbit hang fixes — coincident-body refusal (B2), non-expanding spacing refusal (B3), rails approach reach (M1)

- **Status:** Proposed on `agent/fix-audit-orbit` (renumber at merge). Fixes
  `docs/audits/audit-building-terrain.md` findings B2, B3 and M1 at base `1b8e8484`
  (audit written at `42f80b47`, merged `08542edc`). Red tests landed first in
  `bbc4d067`. Save and protocol formats are unchanged (no persisted shape moves:
  load-time validation and integrator guards only).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| IAS15 / Radau step control already in this crate (Everhart 1985; Rein & Spiegel 2015; Pham, Rein & Spiegel 2024, see `radau/mod.rs`) | The step-size controller shrinks a step that was too coarse and accepts it after a bounded number of rejections (`MAX_REJECTIONS`). | **Kept as the integrator.** The fixes here do not touch its arithmetic: golden-hash tests (`the_bodies_move_identically_on_every_platform`, `the_default_system_is_identical_on_every_platform`) pass unchanged, so every accepted trajectory is bit-identical. |
| Swept broadphase in collision detection (bounding-volume tests fattened by relative motion over the step; time-of-impact queries in engines such as Box2D) | A pair is only skipped when the *relative* displacement over the step cannot close the gap; both bodies' motion counts. | **Taken (M1).** The rails reject counted only the particle's motion, so a fast body moving into a still particle was swept past. The body travel over the step is now part of the reach, sampled from the ephemeris. |
| Load-time range validation already in `generate/def.rs` (`pair()` rejects reversed ranges) | Bad ranges are `DefError`s naming the field at load, not surprises during generation. | **Extended (B3).** Spacing ranges must additionally expand (low end > 1, finite) and the home axis must be positive — the two conditions the placement walk in `generate/build.rs` actually relies on to terminate. |
| Fail-fast construction in Rust APIs (`try_new` returning `Result`, infallible wrapper panicking with its message) | Callers that can handle the error get a named `Err`; existing infallible call sites keep their signature and refuse loudly instead of accepting a degenerate value. | **Taken (B2).** `Ephemeris::new`/`extend_to` and `Radau::new`/`step`/`integrate_to` have callers in `creeer_sim`/`creeer_tools` (outside this slice's whitelist), so their signatures stay; `try_new`/`try_step`/`try_extend_to`/`try_integrate_to` carry the named refusal and the wrappers panic with it. |

## Decision

### B2 — coincident bodies and zero steps are refused, never integrated

- `Ephemeris::try_new` refuses any coincident pair of centres (zero separation ⇒ zero
  shortest-pair timescale `sqrt(r³/(μi+μj))` and singular gravity), a zero first step
  (timescale underflow), and non-finite states/`mu < 0`. Example refusal:
  `coincident bodies First and Second at the same point: the shortest pair timescale is
  zero and gravity is singular there` (`EphemerisError`).
- `Radau::try_new` refuses `dt ≤ 0` or non-finite (`step dt must be positive and finite,
  got 0 s: a zero step can never advance time`), non-finite time/state, and mismatched
  state counts (`RadauError`). `try_step` additionally refuses a step whose size becomes
  zero/non-finite (including a `dt` zeroed after construction), a step-size request that
  underflows to zero, and any non-finite acceleration or fitted coefficient — checked
  before the step is committed, so NaN never enters stored positions/velocities.
- `Ephemeris::try_extend_to` refuses a non-finite target and any zero-length step, and
  `try_record` refuses to store a sample whose acceleration is not finite. `majors::gravity`
  (and the rails force loops) panic on a massive pair at exactly zero separation instead
  of computing `0 · ∞ = NaN`; pairs where neither side pulls (`mu = 0`) are skipped, which
  is the exact force (zero) rather than NaN. This is an inspection of the step loop, not an
  iteration cap: every iteration with `dt > 0` either leaves the sub-ulp-of-`t` zone by
  growing the step, or shrinks towards it and is refused at exact zero (see the
  `many_tiny_pushes` note under *Measured and rejected*).

### B3 — non-expanding spacing and a zero home axis are refused at load

- One checker, `def::validate_expanding`, used by `Params::from_def` (where the fields are
  assigned) and again by `generate()` for a `Params` built or mutated in code:
  - `planets.spacing` and `moons.spacing`: both ends finite, high end not below the low
    end, and **low end > 1** — every factor drawn from `[lo, hi)` must expand the axis, so
    the guarantee is the low end, named in the error:
    `planets.spacing: spacing low end 0.5 must exceed 1 (range (0.5, 1.0)): factors are
    drawn from the low end up, so a factor at or below 1 never moves the axis outwards`.
  - `home.semi_major_axis`: positive and finite
    (`home.semi_major_axis: 0 m must be positive and finite: placement multiplies it
    outwards, so zero never moves`).
- The shipped `data/systems/default.ron` (planet spacing `(1.35, 1.9)`, moon spacing
  `(1.4, 2.4)`, home axis `13.6 Gm`) still loads; `the_definition_loads_with_the_home_planet`
  and the golden system hash pass unchanged.

### M1 — the rails reach includes the major body's own travel

- `first_approach` still rejects first, but the reach is now the particle's reach
  `( |v| + |a|·dt )·dt·2 + 100 km` **plus the body's travel over the step**, sampled from
  the ephemeris at the step's start, middle and end as
  `2 · max(sampled path length, fastest sampled speed · dt)`
  (the doubling covers a periapsis passage between samples, mirroring the particle
  reach's safety factor). Sampling the body once per body per step keeps the addition at
  the loop's existing order; pairs are still rejected before any 16-point scan.
- The `inside(..., 0)` skip is unchanged in form (a pair that started inside the sphere is
  not an approach), but with the body travel in the reach a crossing is no longer skipped
  undetected into that state: propagation now stops at the crossing (audit M1) instead of
  the body ending a step inside the sphere with detection suppressed thereafter.
- Audit scenario (test `a_moving_body_approaching_a_still_particle_is_seen`): body radius
  100 km, `mu = 0`, from `(2,000,000, 0, 0)` m at `(−3000, 0, 0)` m/s; still particle at the
  origin; steps of 60 s, 240 s, 660 s. Expected crossing of the 100 km sphere at
  `(2·10⁶ − 10⁵)/3000 = 633.333… s`. **Measured:** `propagate(..., Some(0.0))` returns
  `Some(hit)` with `hit.t` within 1 s of 633.333 s (bisection on the dense output), the
  particle still at the origin, and the body–particle separation at the hit within 1 m of
  100,000 m. On the base commit the same test returned `None`.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red run on base `1b8e8484` (commit `bbc4d067`, before any fix) | `coincident_bodies_are_refused_not_integrated` FAILED (no panic; construction returned a live ephemeris). `a_zero_first_step_is_refused_not_integrated_forever` FAILED (no panic). `a_non_expanding_spacing_is_refused_at_load` FAILED (spacing `(0.5, 1.0)`, `(1.0, 1.0)`, moon spacing `(0.5, 1.0)` and `home_a = 0` all loaded). `a_moving_body_approaching_a_still_particle_is_seen` FAILED (`propagate` returned `None`). None of the four hangs the suite: the B2 tests never call `extend_to`/`integrate_to` on a degenerate integrator. |
| Refusing a Radau step whose `t` did not change in f64 (positive step below the spacing of `t`) | **Rejected.** `many_tiny_pushes_add_up_exactly` legitimately takes such steps at push edges: the controller rejects to the `MAX_REJECTIONS` floor (observed step ≈1.6·10⁻¹⁹ s at `t = 1/60` s), the compensated state still moves, and later steps grow back out. Refusing `t` unchanged broke that green test; refusing an *exact zero* step (and a step size that underflows to zero) keeps the B2 refusal with no behaviour change. |
| M1 fix by endpoint gaps only (reject when both start and end gaps exceed the particle reach) | **Rejected.** A body that passes through the particle mid-step and ends far on the other side has both endpoint gaps large while the travel is large; endpoint gaps alone still skip it. The travel bound (path length and speed · dt over the step) is what makes the reject sound modulo sampling. |
| Scanning every particle × body pair at 16 points unconditionally on the tick path | **Rejected** (brief's perf constraint). The reach test remains the gate; the only added work is three ephemeris state samples per body per step, cached across particles. |
| Changing `Ephemeris::new`/`extend_to` (and `Radau::step`) to return `Result` | **Rejected for this slice.** Callers live in `creeer_sim/src/universe/{step,predict,bodies}.rs` and `creeer_tools` (forbidden here). `try_*` variants carry the named `Err`; the infallible wrappers panic with that error's message, so no caller can silently proceed on a degenerate ephemeris. Migrating those callers to `try_*` is a follow-up for whoever owns them. |
| A fixed iteration cap in `Ephemeris::extend_to` / `Radau::integrate_to` as the hang guard | **Rejected as the primary fix.** A legitimate long integration has no principled step bound; the exact-zero refusal terminates the degenerate case in one iteration and cannot fire on a converging one. |
| After the fixes | `cargo test -p creeer_orbit --release`: **55 passed, 0 failed** (48 at audit time + 7 new: B2 ×4 counting `try_*` variants, B3 ×2, M1 ×1). Both golden hashes unchanged. |

## Residual / follow-ups

- **Tangential grazes between scan points** (audit open question 5): the 16-point scan can
  still miss a crossing that enters and leaves the threshold sphere between two scan
  points inside a single step. Out of scope for this slice by the brief; the reach fix
  does not worsen it. A swept (continuous) closest-approach test per pair is the natural
  follow-up if a graze case is ever reproduced.
- **Body-travel sampling:** the bound samples the ephemeris at the step's start, middle
  and end and doubles the result. A body whose speed peaks sharply between samples
  (high-eccentricity periapsis inside one rails step) is covered by the doubling for
  moderate eccentricity; a pathological multi-revolution eccentric passage inside a
  single step is not proven covered. Rails steps are error-controlled against the moving
  majors, which keeps this theoretical today.
- **Exact collisions during integration** are refused (zero/non-finite step) rather than
  merged: if a future collision-merge in the ephemeris can leave two centres equal, it
  must refuse or merge *before* extending, which `try_new` now enforces at construction.
- **Caller migration:** `creeer_sim` universe callers still use the panicking
  `extend_to`; switching them to `try_extend_to` with a world-level refusal is a small
  follow-up outside this slice's whitelist.

## Consequences

- Seeded generation, ephemeris trajectories and rails propagation are bit-identical for
  every non-degenerate input (golden tests pass): no save or protocol change, no
  expected-value changes in any existing test.
- New refusals are all `Err` (`EphemerisError`/`RadauError`/`DefError` naming the field) at
  construction/load/`try_*` call sites, and loud panics (with the same message) at the
  legacy infallible entry points — in place of a hang, unbounded memory growth, NaN stored
  state, or a silently missed collision (LAWS 9/11).
- Tick cost: B2/B3 checks are O(1)–O(n²) at construction/load only; M1 adds three
  ephemeris lookups per body per rails step with the reject-first structure retained
  (LAWS 11 budget argued in the brief; `cargo xtask fast` is the gate).

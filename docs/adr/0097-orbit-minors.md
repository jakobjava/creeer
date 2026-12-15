# ADR-0097: Orbit audit minors m1 + m2 — degenerate inputs never silently NaN

- **Status:** Proposed on `agent/fix-audit-orbit-minors` (renumber at merge).
  Fixes `docs/audits/audit-building-terrain.md` findings m1 and m2 at base
  `3fd84a25`, sequel to ADR-0081 (B2/B3/M1). Whitelist: `crates/creeer_orbit/**`
  plus this ADR. No save or protocol change; no signature change anywhere.
- **Goal:** orbit helpers never silently return NaN/inf on degenerate inputs they
  claim to cover — a finite documented result, or a loud refusal at the call that
  detects it, never garbage formatted into a view or a mid-propagation panic.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Vallado, *Fundamentals of Astrodynamics* (algorithm 8, already the basis of `kepler/mod.rs`) | Hyperbolic initial guess χ ≈ sign(t)·√(−a)·ln(−2μαt/(r₀·v₀ + sign(t)·√(−μa)·(1−r₀α))); when the log argument is ≤ 1 there is no real log guess and implementations fall back to other scales. | **Kept where it works.** The Vallado guess is retained bit-for-bit whenever its argument is > 1; only the ≤ 1 fallback changes (below). |
| Barker's equation (parabolic Kepler equation, Vallado ch. 2) | For e = 1, tan(ν/2) + ⅓·tan³(ν/2) advances uniformly in time from periapsis; it is the parabolic mean anomaly. | **Taken.** `mean_anomaly`/`with_mean_anomaly` dispatch e = 1 to Barker instead of the hyperbolic formulas, which degenerate to 0 / division by 1 + cos π. |
| Safeguarded Newton with bracket ("rtsafe", Numerical Recipes §9.4, already used in `solve_universal`) | Newton steps that leave the bracket or converge too slowly become bisection steps; the residual is monotonic (slope = radius > 0). | **Kept, hardened.** The residual now reports signed infinities past the Stumpff overflow (asymptotic sign of the dominant cubic term), and any non-usable residual forces a bisection step instead of stepping on NaN. |
| `Ephemeris::push` validation (`ephemeris/store.rs`, ADR-0081 era) | Refuses at push time, with named asserts: start in the past, end before start, body index out of range. | **Mirrored** in `Group::push` (`rails.rs`), whose `Push::body` is the particle index in its group. |
| Fail-fast / documented-zero helpers already in this crate (`try_new` refusals, `Spin::new` zero rate for a degenerate period) | Degenerate inputs get a named refusal or a documented finite sentinel, never a poisoned value. | **Taken** for `vis_viva` (0 = "no such orbit") and `Body::density`/`surface_gravity` (0 = "no such body"), both signature-unchanged with the contract in the doc comment. |

## Decision (per instance)

### m1 — near-parabolic hyperbolic propagation (`kepler/mod.rs`, `solve_universal`)

Scenario (audit m1, re-derived): μ = 1, r₀ = (1,0,0), v₀ = (0,1.4143,0),
dt = 100,000 s. Here α = 2/r₀ − v₀²/μ ≈ −2.44e-4 (a ≈ −4090 m, e ≈ 1.00049) and
the Vallado argument is ≈ 0.764 ≤ 1, so the old fallback guess χ = √μ·dt/r₀ =
100,000 sent `stumpff` into `sinh(√|z|/2)` overflow (z ≈ −2.44e6) and the
iteration returned NaN. The true root is χ ≈ 82.0 (|z| ≈ 1.65), because a
near-parabolic root has |z| of order 1 and lives on the parabolic scale
χ ≈ ∛(6√μ·|t|/(1 − α·r₀)) ≈ 84.3 (from S ≈ 1/6 near z = 0).

- The cubic scale replaces the linear fallback **only where the linear guess
  would overflow** (√(−α)·|χ_linear| > 700, inside the sinh overflow threshold
  ≈ 710). Every guess the old code converged from — Vallado for argument > 1,
  linear for small/moderate steps — is kept bit-for-bit, so all previously
  converging propagations are bit-identical (golden-hash tests unchanged).
- The residual returns (sign(χ)·∞, ∞) when the Stumpff evaluation overflows
  (dominant-term sign; slope = radius is positive huge), the bracketing loop
  still terminates on the sign, and the iteration bisects on any non-finite or
  non-positive-slope residual. NaN can no longer enter χ.
- Test `a_near_parabolic_escape_propagates_finite`: finite state, |r| ∈ [500, 5000]
  m (cross-checked by independent bisection in Python: |r| = 3854.5 m), and
  specific energy conserved to < 1e-9 J/kg. Before the fix it returned NaN.

### m2 — parabolic mean anomaly (`kepler/elements.rs`, `kepler/mod.rs`)

- `Elements::mean_anomaly` at e = 1 exactly returns Barker's function
  B(ν) = D + D³/3 with D = tan(ν/2) = sin ν/(1 + cos ν). From r = p(1 + D²)/2 and
  dν/dt = h/r², dB/dt = 2√(μ/p³) is constant, so B is the parabolic analogue of
  M = n·(t − tₚ). Audit scenario Elements{p: 2, e: 1, ν: 1.0} → 0.6006498288743456
  (was 0). `with_mean_anomaly` inverts it: Cardano on D³ + 3D − 3M = 0
  (discriminant (3M/2)² + 1 > 0) plus two Newton polish steps, ν = 2·atan(D)
  wrapped to [0, 2π) like the elliptic branch.
- `hyperbolic_anomaly(0, 1)` returns 0.0: H = 0 is the exact root e·sinh H − H = 0
  for every e, and the old Newton step there was 0/0. At e = 1 with |M| ≤ 1 it now
  also starts from ∛(6M) (near sinh H − H ≈ H³/6) instead of asinh(M), whose first
  Newton step explodes because cosh H − 1 ≈ H²/2 ≈ 0 near the root; the degenerate
  equation sinh H − H = M is then solved for any M (tested at M ∈ {0.001, 2, −3}).

### m2 — `vis_viva` and `Body` density/gravity return the documented 0

- `vis_viva(mu, r, a)`: 0.0 ("no such orbit") when v² = μ(2/r − 1/a) is negative
  or non-finite, r ≤ 0, μ < 0, or any input is non-finite. Negative `a`
  (hyperbola) is unaffected. Signature unchanged.
- `Body::density` / `Body::surface_gravity`: 0.0 ("no such body") when the radius
  is ≤ 0 or non-finite, or μ is non-finite/negative (radius 0 previously gave
  infinite density/gravity). Signature unchanged.

### m2 — Lagrange points and corotating axes with no orbital plane (`analysis.rs`)

Relative angular momentum h = d × (v₂ − v₁) = 0 (parallel relative velocity, or
coincident bodies) previously made `h.normalize()` NaN and poisoned L4/L5 and
every corotating coordinate.

- `lagrange_points`: coincident bodies (r = 0, or non-finite separation) return
  the common position five times. With a separation but h = 0 there is no turning
  frame: L1–L3 keep the positions the separation and mass ratio alone define on
  the line between the bodies (their balance equation never used the plane), and
  L4/L5 keep the equilateral geometry in one deterministic arbitrary plane (the
  world axis least aligned with the separation, projected — `any_perpendicular`),
  so lead/trail labels are void but every point is finite and L4/L5 stay at
  distance r from both bodies.
- `corotating_axes` (private; behind `to_corotating`/`from_corotating`):
  coincident bodies get the identity axes about the primary. With a separation
  but h = 0 the x axis (towards the secondary) is kept and y is the same
  deterministic perpendicular, so the frame remains orthonormal and
  `to_corotating`/`from_corotating` stay exact inverses (the map view can draw
  and un-draw a degenerate frame without NaN or drift).
- The ordinary path still uses glam `normalize()` exactly as before (see
  *Measured and rejected*), so generated systems are bit-identical.

### m2 — `Group::push` validates like `Ephemeris::push` (`rails.rs`)

`Group::push` now asserts, in the same order and words as `Ephemeris::push`
(`ephemeris/store.rs:58-64`): start not in the past (group time), end ≥ start
("a push ends after it starts"), and body < particle count ("no such body").
A bad push refuses at push time; previously an out-of-range body panicked inside
the force loop at `rails.rs` accelerations and a reversed interval was silently
inert. Existing sim callers always push body 0 on single-particle groups
(`crates/creeer_sim/src/universe/bodies.rs:113-118`, vessels/bubble groups), so
the new asserts cannot fire on valid traffic.

### STOP items — left untouched, by lead decision (no finite honest value without a signature change)

1. **`Elements::from_state` on a radial state (h = 0).** Untouched. A radial
   trajectory has p = h²/μ = 0 and e = 1; `Elements` can only encode a planar
   conic, and at p = 0 `to_state` collapses (r = p/(1 + e·cos ν) = 0,
   v ∝ √(μ/p) = ∞), so no angle fallback can round-trip: the epoch radius along
   the line of motion is not representable in the fields. Inventing a plane and
   finite-looking angles would silently clamp the meaning and break the module
   promise that elements turn back into the same state (`elements.rs:3-7`).
   A loud panic was also rejected for this slice: radial states are transient in
   normal play (a focus falling straight at its primary), and the callers below
   format views per frame — crashing the client view is worse than the current
   guarded/NaN display, and fixing it properly means a `Result`/`Option`
   signature plus migrating callers outside this whitelist.
   Callers checked: `crates/creeer_client/src/system_map.rs:93` (skips e ≥ 1
   right after, and a radial state has e = 1, so the NaN angles are never read);
   `crates/creeer_client/src/system_sim.rs:179` (reads e and period only, both
   finite/inf-guarded) and `:264` (stores elements into the focus view);
   `crates/creeer_client/src/system_ui.rs:278` (formats
   `semi_major_axis()` = p/(1−e²) = 0/0 = NaN and the Hill radius at a radial
   focus — the visible symptom that remains, owned by the signature-change
   follow-up). In-crate callers (`generate/stability.rs`, tests) use
   non-degenerate generated states.
2. **`Elements::from_semi_major_axis` with p = a(1−e²) ≤ 0.** Untouched. For
   a > 0 with e ≥ 1, a < 0 with e ≤ 1, a = 0, or e = ±1 the computed p is ≤ 0 and
   `to_state` NaNs on √(μ/p). The constructor returns a plain `Self` with no
   error channel; the only signature-preserving alternatives are silently
   clamping p to an invented orbit (forbidden) or panicking at construction.
   Panicking was not forced in this slice per the lead STOP decision: pack
   eccentricity validation belongs to the definition-load path, and the
   generator callers (`generate/build.rs:61,182`, `testkit.rs:32,34`, plus tests
   and `creeer_sim` predict test) pass validated ranges. No `creeer_client`
   caller of `from_semi_major_axis` exists (checked by grep). Follow-up: validate
   (a, e) ranges at definition load, or a `try_from_semi_major_axis` returning
   `Result`, in the slice that owns those callers.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red run on base `3fd84a25` (new tests only) | `cargo test -p creeer_orbit --release`: **55 passed, 6 failed** — `a_near_parabolic_escape_propagates_finite` (NaN position), `parabolic_mean_anomaly_is_barkers_function` (0 instead of 0.6006…), `hyperbolic_anomaly_at_e_one_is_finite` (NaN), `degenerate_orbit_inputs_do_not_silently_nan` (NaN/inf vis-viva, Lagrange, corotating), `group_push_refuses_a_missing_particle` and `group_push_refuses_a_reversed_interval` (no panic). No hangs. |
| Guess = min(linear, cubic, Vallado) (`solve_universal`) | **Rejected.** It also changed the guess for strongly hyperbolic cases the old Vallado guess already converged on, altering last-ulp roots. Replaced by: cubic scale only past the overflow threshold on the linear fallback, old guesses kept bit-for-bit elsewhere. |
| `h / hn` / `d / r` instead of glam `normalize()` in the ordinary Lagrange/corotating path | **Rejected (measured).** The generated-system golden hash changed (`the_default_system_is_identical_on_every_platform`: got 0x528f434fb6b0d1b5 vs pinned 0x2d3693a894bcf51c) because Trojan placement in `generate/build.rs:315` consumes `lagrange_points` and division-vs-normalize differs in the last ulp. Restoring `normalize()` on the ordinary path made the golden hash pass unchanged; the fallbacks only trigger where the old code produced NaN. The golden test comment ("never regenerate it to make a failure go away") was honoured — the expected value was not touched. |
| Finite fallback angles in `from_state` for h = 0 (arbitrary plane, p = 0) | **Rejected.** Fields would be finite but `to_state` still divides by p, the state does not round-trip, and `semi_major_axis()` still formats NaN — a silent clamp dressed as a fix. See STOP 1. |
| Clamping p > 0 in `from_semi_major_axis` | **Rejected.** Invents an orbit the caller never asked for (laundered garbage, worse than NaN). See STOP 2. |
| Panicking in `from_state` / `from_semi_major_axis` | **Rejected for this slice** (lead STOP decision): both return plain values with callers in `creeer_client` outside the whitelist; the honest fix is a signature change owned with those callers. |
| After the fixes | `cargo test -p creeer_orbit --release`: **61 passed, 0 failed** (55 at base + 6 new). Both golden hashes (`the_bodies_move_identically_on_every_platform`, `the_default_system_is_identical_on_every_platform`) pass unchanged; no existing test weakened or re-valued. |

## Perf / consequences

- Tick path: none of the changed helpers sits on the server tick. Checked
  call sites: `kepler::propagate` (tests/oracles and map prediction only, no
  tick caller); `lagrange_points`/`to_corotating` via
  `creeer_sim/src/universe/predict.rs:50,91` (prediction recompute, plus client
  view) and generation (`generate/build.rs:315`); `vis_viva` via `hohmann`
  (analysis/tests); `Body::density`/`surface_gravity` via generation Roche
  checks (`generate/build.rs:256`) and client labels
  (`system_ui.rs:268-269`). The only per-push cost added is three O(1) asserts
  in `Group::push`. Worst server tick (5 ms budget) is unaffected; the
  `solve_universal` changes are branch-identical on every previously converging
  input.
- No save/protocol change: no persisted shape moves (helpers and validation
  only). Seeded generation and ephemeris trajectories are bit-identical for
  every non-degenerate input, per the unchanged golden hashes.
- Residual: a hyperbolic root with √|z| ≳ 710 at the root itself (hyperbolic
  anomaly so large that M ~ e·sinh H exceeds ~1e5·e, i.e. propagation over
  ~1e5 characteristic periods) still overflows the Stumpff functions inside
  `propagate`'s final f/g evaluation, even though the solver now brackets such a
  root safely. That regime is millions of orbital periods out and no caller
  reaches it; noted here rather than redesigned around in this slice.

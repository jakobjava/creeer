# ADR-0067 — `creeer_mech` boundary guards: degenerate parameters refused, restored grips normalised

Status: accepted (mechanism-audit fix slice; the lead renumbers this file at merge).
Closes audit items m7 and m2 of `docs/audits/audit-mech.md` inside `crates/creeer_mech`
only. M1–M3, m1, m3–m6 and the audit's §4 suspected list are untouched (later branch).

## Prior work

- The audit (`docs/audits/audit-mech.md` §m7, §m2) proved both holes by direct-API
  experiments: `Drivetrain::add` accepted ratio 0 (→ `through/ratio` = ±inf in
  `elements.rs`), efficiency outside (0, 1] (a transmission amplifying power — energy
  created, LAWS 3), negative capacity/backlash/friction/stiffness/damping (pushing
  along a slip, or an indefinite system), `part(+inf)` (the `> 0.0` assert passes inf),
  and a NaN pivot slipped past `cholesky`'s `d <= 0.0` check into NaN speeds. And
  `grip::update` has no transition out of `Free`/`Meshed` for belt, clutch or bearing,
  so a grip restored in such a state (`set_grip` wrote it verbatim — its only external
  caller is `mech_world/topology_build.rs:376`) disables the element for ever.
- Precedents in the same crate: `Drivetrain::add` already refused a crank-slider with a
  pitman no longer than its crank radius by a named assert, and `belt_capacity` already
  guards non-finite/negative inputs to 0. The lead's binding decision for m7 was the
  crank-slider style — assert at the boundary with a named message, no clamping, no new
  error types — because a silently clamped/clipped parameter would hide a caller bug
  instead of naming it, and every caller in the tree is already sane (below).

## Decision 1 (m7): construction refuses degenerate numbers

`Drivetrain::add` now runs `elements::validate` over the element before storing it;
`set_capacity` asserts the same for the new capacity; `part`/`slider` require finite
positive inertia; `dense::cholesky` returns false on a non-finite pivot (the existing
`prepare` assert then names the singular system). Ranges (all finite unless stated;
units are the fields' own):

| Element | Refused |
|---|---|
| Gear | ratio = 0 or non-finite; efficiency ∉ (0, 1]; backlash < 0 or non-finite |
| Planetary | teeth < 1 or non-finite; efficiency ∉ (0, 1] |
| Belt | ratio = 0 or non-finite; efficiency ∉ (0, 1]; capacity < 0 or non-finite |
| Clutch | capacity < 0 or non-finite (also in `set_capacity`, clutch elements only) |
| Bearing | viscous or Coulomb friction < 0 or non-finite |
| Shaft | stiffness ≤ 0 or non-finite; damping < 0 or non-finite |
| CrankSlider | crank radius ≤ 0/non-finite, or pitman ≤ crank radius (unchanged rule, moved) |
| Part/slider | inertia/mass ≤ 0 or non-finite (+inf previously passed) |

Legitimate zeros stay legal: released clutch/belt capacity 0, gear backlash 0, bearing
viscous/Coulomb 0, shaft damping 0, efficiency 1. Validation is O(1) at build/restore
time — nothing per tick.

Caller grep (re-verified on this base over every `Element::` construction and every
`part`/`slider`/`set_capacity` call site in `crates/`): all values already satisfy the
ranges, so nothing outside `creeer_mech` changed. Efficiencies are constants in
[0.94, 1.0] or test variables 0.95/0.97; ratios are constants or guarded derivations
(gear teeth non-zero with radii in [0.01, 1] m per `mech_world/validate.rs`, belt ratio
of two such radii, `belt_capacity` of a pretension clamped to [20, 5000] N — finite and
≥ 0 by its own guard); backlash 0, 0.01 or a test's 0.02 rad; planetary teeth 1, 2, 3.5;
capacities 0, 400, 1e9 N·m or `belt_capacity(...)`; bearing friction ≥ 0 including 0;
shaft stiffness 6e3/2e4 N·m/rad with damping ≥ 0; inertias are positive constants,
`DcMachine::SCOOTER_24V.inertia` = 4e-4 kg·m², ½·60·0.35² for the client flywheel, or
the floored sum of validated part kinds in `topology_build`. `set_capacity` callers pass
0, 20, 200, 900, 4000 N·m: the sim solver (brake capacity 0 or `BRAKE_CAPACITY` =
4000 N·m), `mech_bench`, the drive tests, and the client drive bench's 0..=40 N·m slider
(gearbox rig only; the belt rig drives through `set_load`). The STOP condition in the
brief (a legitimately used value violating a range) was not triggered.

## Decision 2 (m2): `set_grip` normalises to a grip the kind can reach

`Drivetrain::set_grip` — the single restore entry — now writes
`grip::legal_grip(element, grip)`. A grip is legal for a kind when `grip::update` can
leave an element in it and `add` starts a fresh element there:

| Kind | Legal grips | Reset target (fresh `add`) |
|---|---|---|
| Shaft, Planetary, CrankSlider | `Stuck` | `Stuck` |
| Gear, backlash = 0 | `Stuck` | `Stuck` |
| Gear, backlash > 0 | `Free`, `Meshed(±1)` | `Free` |
| Belt (any capacity) | `Stuck`, `Slipping(±1)` | `Stuck` |
| Clutch, capacity > 0 | `Stuck`, `Slipping(±1)` | `Stuck` |
| Clutch, capacity = 0 (released) | `Slipping(±1)` | `Slipping(1)` |
| Bearing, Coulomb > 0 | `Stuck`, `Slipping(±1)` | `Stuck` |
| Bearing, Coulomb = 0 | `Stuck` | `Stuck` |

Derivation: shaft/planetary/crank-slider grips never switch in `update` and `add` starts
them stuck; a gear without backlash likewise, while a gear with backlash only ever
produces `Free`/`Meshed(±1)`; belt and engaged clutch switch only between `Stuck` and
`Slipping(±1)` (and a bearing with Coulomb friction likewise, `is_rigid`/`sliding`
agree); a released clutch is forced to `Slipping` by `add`, by `update`'s
capacity ≤ 0 arm, and by `set_capacity` the moment it is released — so `Stuck` is not a
state it can be in. Legal grips pass unchanged (sign normalised to ±1: 0 → +1, other
magnitudes → their sign), so legitimate saves round-trip bit-identically; only states a
legitimate save never writes are replaced. Normalisation is rebuild-time only, O(1).

## Consequences

- No save or protocol change: no VERSION/PROTOCOL_VERSION bump, no codec or fixture
  edits, and no edits under `crates/creeer_sim` (the sim-side restore in `persist.rs` /
  `save/mech.rs` keeps its clamps; the later full fix may add belt-and-braces there).
- A crafted/corrupt save can no longer dead-end a belt, brake or bearing: the restored
  grip resets at the one restore entry and the machine works again.
- A future caller deriving parameters from measured shapes gets a named panic at
  construction instead of silent inf, created energy, or a NaN-poisoned solve.

## Measured and rejected

No alternative was measured: the lead pinned the assert-at-the-boundary style and the
ranges above before this slice, and the audit had already verified the accepted-value
experiments on its base. Clamping (the `belt_capacity` guard style) was rejected by that
decision: it would silently reinterpret a caller's wrong number instead of refusing it.

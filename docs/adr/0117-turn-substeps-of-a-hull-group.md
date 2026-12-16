# ADR-0117 — Post-severance tick: turn substeps multiply a whole hull group's step

Status: **proposed, needs a design decision** (no engine change landed; the
harness and numbers are). Found 2026-12-16 (`perf-severance-step`).

## Context

`agent/g3-hand-strokes` test `drag_tests4.rs` (154-cell carved blank, saw
dragging, 31 sampled ticks) measures worst tick 18-25 ms against the 5 ms
law (LAWS 11), median ~4.5 ms. The slow ticks follow a severance (a chip
breaks off); the cut handler is 0-4.3 ms, `creeer_physics` `World::step`
13-20 ms.

## Root cause (measured)

Not narrowphase on the compound, not broadphase rebuild, not warm-start loss.
It is the **turn-limit substepping** of `world/turn.rs`:

- A fresh chip leaves the cut spinning (hosted dump: 9.4, 14, 18, 22 rad/s on
  chips resting or dragged against the slab; the slab itself at rest).
- `Plan` counts the chip as a touching hull; any group holding a `Hull` shape
  is `fine` (`MAX_TURN` 0.05 rad, cap 6). `need = ceil(spin*dt/0.05)`:
  9 rad/s -> 3 substeps, 14 -> 5, 22 -> 6.
- The chip touches the slab, so the group is the **whole** contact island
  (16-hull slab, bench, neighbouring chips). `step_in(n)` runs `n` complete
  `detect + pass` (each pass a 4-internal-substep TGS solve) over all of it,
  although only the chip turns fast. Each substep ~0.9-1.1 ms isolated and
  quiet, ~3 ms in the hosted world.
- Hosted profile (`profile` slot `WorldSteps` on the dump ticks): 4-7 world
  steps per tick on the severance ticks, 1 on the others; tick time follows
  the step count (17 ms at 4 steps, 29 ms at 5, 60 ms at 7 with a turn redo
  on the loaded machine).

Isolated reproduction (harness `world/step_spin_tests.rs`, on g3, slab of 16
chamfered hulls + the fragments of `step_perf_tests.rs`, one top fragment
kicked to spin; min of 40 fresh worlds, release, `--features profile`):

| spin (rad/s) | world steps | total ms | detect | pass |
|---|---|---|---|---|
| 0 | 1 | 1.13 | 0.25 | 0.80 |
| 9 | 3 | 3.08-3.99 | 0.65-1.23 | 2.29-2.66 |
| 22 | 6 | 5.35-7.79 | 1.04-2.80 | 4.16-4.78 |

Per substep at spin 0 (temporary timers, removed): hull-hull narrowphase 0.65
ms CPU summed over threads, hull-vs-static 0.17, manifold build 0.11-0.16, TGS
loop 0.46, pass setup 0.30. Nothing is a single hot spot; the cost is the
**multiplier**. The existing isolated gate (1 step) never sees it.

## Why does the chip spin? (measured on the hosted drag test, a22155df)

Per-tick probes around `world.step` (temporary, in a scratch worktree,
removed): spin, body energy, minimum contact gap of the spinning body.

- The spinner is a sub-gram chip, not the slab: total energy (kinetic plus
  gravity) 3.8e-5 J at 22 rad/s, i.e. a few microjoules of spin. Not held
  (`held=false`): the drag grip is **not** whirling it (option 3 below is
  void). Its spin builds inside `world.step`, +2..4 rad/s per tick over
  ticks 295-300 (6 -> 9 -> 14 -> 18 -> 22 rad/s).
- It is spawned **overlapping a neighbour by 0.53 mm** (min gap -5.27e-4 m
  against body 2 on its first tick, -4.12e-4, -2.32e-4, then -1.1e-5 m after
  three ticks of push-out; resting gaps are +1e-6 m). With almost no inertia
  the penetration energy of that overlap (Hertz push-out) is enough for 22
  rad/s. No stroke work reaches it: the cut handler adds no velocity (the
  clamped parent has zero velocity; fragments inherit `vel + spin x r`).
- So: the energy is physical-scale tiny but its source is spawn-time
  **overlap of the fragment hull with a neighbouring hull** (convex hulls of
  the nonconvex remainder reach into the new fragment), an artifact of hull
  geometry at the sever, not stroke work. The large-body spins in the early
  ticks (slab, `held=true`, ~-10.7 J total) are the clamped workpiece, not
  chips.

A generic fix would be to spawn fragment hulls (or the remainder's) without
sub-millimetre overlap, or to relax the push-out so tiny bodies take no spin
from it; both change outcomes (hull derivation / contact response) and are
left to the decision below.

## Why the hulls overlap (isolated, g3, `solid/tests_sever_hulls.rs`)

The bored 162-cell bench blank is parted by four finite through-kerfs
(3.5 mm, `Plane` with `PlaneExtent`) into a square chip and a remainder with a
square hole. Deepest overlap between hulls of different pieces
(`narrow::shapes`, identity poses, parent frame):

| chip (centre, half side) | cells remainder/chip | hulls | overlap |
|---|---|---|---|
| (0.10, 0.10) 0.03 | 161 / 5 | 8 / 5 | 42.3 mm |
| (0.00, 0.00) 0.05 | 158 / 12 | 8 / 8 | 62.0 mm |
| (-0.12, 0.05) 0.02 | 177 / 4 | 8 / 4 | 21.2 mm |
| (0.15, -0.15) 0.06 | 165 / 17 | 8 / 8 | 14.2 mm |

A straight full-width plane sever (convex remainder) gives 0 overlap, so the
cause is the **cap of 8 merged convex hulls** (`MAX_PHYSICS_HULLS`, greedy least
bloat in `solid/hulls.rs`): a remainder with a hole merges its cells across the
hole, and its hull covers the matter of the piece that came out of it. The
hosted 0.53 mm is the same effect at kerf scale. It is not a sever-time
accident that a trim at spawn could fix: the remainder re-derives its hulls
after every later cut (cache keyed on its cells only), and the fragment, once
its own body, is unknown to that derivation.

Fixing it at the source needs the decomposition to know the neighbours or
more hulls:
- **A: exclusion-aware merge** (large): hull derivation takes the matter of
  other bodies (siblings at sever time, then any body overlapping the solid's
  bounds in the world), merges that penetrate it are refused; the cap becomes
  soft or falls back to least penetration; derivation depends on the world, so
  the cache/key, replication (clients derive hulls too) and determinism change.
- **B: raise/adapt the cap by concavity** (medium): more hulls for pieces with
  holes; costs narrowphase (the multiplier measured above applies per hull).
- **C: owed overlap at birth** (small, physics): bodies born inside a neighbour
  start with that overlap booked as owed (`Body::born`, `Coupling::owe_all`
  exist for the first step) for as long as the overlap lasts, so it never
  becomes velocity; chips then stay still instead of gaining ~20 rad/s.
  Needs a measure of where the TGS path creates the velocity first (the hosted
  chip had `born=false` while still inside the neighbour for 3 ticks).

None landed here; the substep multiplier stays the engine-side cost of a
spinning chip (option 1 below remains "still needed" until C or A lands).

## Prior work

ADR-0071 addendum and `step_perf_tests.rs` (engine-fragment-step-perf: slab +
fresh, non-spinning fragments, 1.47 ms clean worst), ADR-0115 (clean-window
estimator), G1.8 notes in `turn.rs` (whole-world substep storms -> per-group
substepping, redo per group).

## Measured and rejected

| Idea | Numbers | Why rejected |
|---|---|---|
| Cache detect/narrowphase across a step's substeps for non-fast pairs | slab pose differs in low bits each substep (solver drift ~1e-10), margin `0.005+2*speed*h` differs | not bit-identical; hit rate zero on exact keys |
| Hull groups that are pure rigid TGS use `RIGID_MAX_TURN` 0.12 / cap 4 (as boxes) | spin 22: 6 -> 4 steps, 5.35 -> 3.97 ms min; chip rests 2.5 mm apart (z -0.228518516 vs -0.226031113 after 240 ticks) | not identical (chaotic landing); still ~12 ms hosted; a turn-limit policy change |
| Micro-optimising pass setup / narrowphase (exact) | at most ~0.2-0.3 of ~1 ms per substep | cannot reach 0.8 ms/substep at 6 substeps, let alone hosted ~3 ms |

## Options needing a decision (not taken)

1. **Fast-body sub-island**: during the outer substeps solve only the fast
   chip (and bodies it touches) against the others held at their start pose
   and velocity, then one normal step for the rest. Cuts the multiplier to
   ~1 for the slab; changes the slab's reaction timing to the chip (outcome
   equal within a tolerance to be stated, rest pins to be re-proven).
2. **Per-pair turn limit** with the TGS internal substeps counted (hulls at
   0.12 rad/outer step): -33%, differs at mm (above); insufficient alone.
3. **Spawn without overlap** (see the section above): trim the hulls at the
   sever so no fragment starts penetrating a neighbour. Removes the cause for
   these chips; hull derivation outcomes change, so it is a decision too.
   (The drag grip is not the cause: the chip is not held.)

## Consequences

The harness (`step_spin_tests.rs`, ignored tests `profile_spin*`) lands for
whoever takes the decision; run with `cargo test --release -p creeer_physics
--features profile --lib profile_spin -- --ignored --nocapture`. No budget was
loosened and no assert weakened. The hand-strokes gate stays red until option 1
(or equivalent) is chosen.

## Handoff (for the concavity-bounded decomposition agent)

State: no engine change landed. Branch `worktree-agent-a58786a7e0b9e4779`
(on g3 6b416a59). All probes are `#[ignore]`, run in release.

Probes:
- Substep multiplier: `cargo test --release -p creeer_physics --features
  profile --lib profile_spin -- --ignored --nocapture` (`profile_spin_min`,
  `profile_spin_final` too); `world/step_spin_tests.rs`.
- Hull overlap after a sever: `cargo test --release -p creeer_sim --lib
  sever_overlap_probe -- --ignored --nocapture` (`solid/tests_sever_hulls.rs`,
  `worst_overlap` helper reusable as the acceptance test: overlap must be
  <= resting tolerance, today 14-62 mm on the pocket scenes).
- Hosted drag test (only on `agent/g3-hand-strokes`, a22155df):
  `tick_budget_worst_tick_mid_cut...`; per-tick probes were temporary (spin,
  `World::energy` and least contact gap before/after `world.step`).

Where the spin does NOT come from (measured, `profile_born_overlap`,
`profile_replace_warm`): a flat chip born 0.5 mm or 2 mm inside a slab face is
pushed out in the first tick with speed <= 0.4 mm/s and spin <= 0.01 rad/s
(TGS position projection adds no velocity: `tgs/contact.rs` bias is 0 for
gap <= 0, `vel_bias = -gap/h` only for gap > 0); a stale warm-start (keyed by
body index and 1 cm cell, `tgs/manifold.rs:8`, kept across
`World::replace`) gave identical results with it cleared. The restitution
branches need closing speed > 0.25 m/s. So penetration recovery is not
leaking into velocity for flat faces: the hosted 22 rad/s source is still
unfound. Candidates to probe next, in order: (1) the merged bulging hulls'
slanted/edge contacts (use the pocket scene's remainder + chip in the
physics harness, born inside), (2) the re-engaged chip being set
`Support::Clamped` each tick (`drag_tests.rs:129`), (3) friction/twist terms
at an edge contact with tiny inertia.
Expected numbers once decomposition is fixed: no overlap at spawn, 1 world
step per tick, post-severance worst ~1.5 ms as in `step_perf_tests.rs`.

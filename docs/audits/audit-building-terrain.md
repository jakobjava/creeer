# Audit — building, terrain, orbit (read-only bug hunt, base `42f80b47`)

Scope: `crates/creeer_building/**`, `crates/creeer_terrain/**`, `crates/creeer_orbit/**`
on branch `agent/audit-building-terrain`, base g3 `42f80b47`. Direct sim/server/client
callers are named only where a bug's cause or effect crosses the crate boundary; whole
other crates were not audited. No code, tests, data, ADR or protocol was changed; this
file is the only tracked diff.

Verification (existing tests only, logs in `target/agent-tmp/`):
`cargo test -p creeer_building --release` — 49 passed; `-p creeer_orbit` — 48 passed;
`-p creeer_terrain` — 94 passed, 4 ignored. All green on this base: every finding below
is one the current suites do not cover. Numeric claims were re-derived arithmetically
(friction/tip factors, chunk-id packing, approach reach, Kepler overflow) rather than
taken from the code's own comments.

Laws applied: 2 (materials are data), 3 (conservation), 4 (seen = simulated), 9 (core
bugs block), 10 (determinism), 11 (5 ms worst-tick budget), 12 (one path, tests play
the game). Findings are ranked blocker > major > minor. "Blocker" means crash, hang,
lost collision, or seen ≠ simulated in core play; frequency and confidence are stated
separately where reachability needs a data pack, a crafted save, or specific geometry.

Two scope notes up front:

- There is **no river, hydrology or biome code** in these three crates (searched), and
  no eclipse/insolation code in `creeer_orbit`. Terrain water is `sea.rs` (ocean data
  only) and atmosphere is `air.rs` (data only; the physics is `creeer_fluids`). Those
  hunt classes found nothing to audit here.
- Findings inside files owned by parallel work are flagged in place: `soil.rs` constants
  → **T08** (moving them to data); `geology/rocks.rs` / `geology/*` data validation →
  **T05a** (`mat-ground-surface`, in review on `rocks.ron`/`rocks.rs`). Fix branches
  should not duplicate those.

---

## Blockers

### B1. Deep or isolated edits are collidable but never drawn (streamer stops descending)

1. **Player sees:** a mine tunnel, deep shaft, or a floating fill you can walk into and
   collide with but cannot see — or, dug deep enough, tunnel walls simply missing while
   the rock collision is all there. Seen ≠ simulated (LAWS 4) in ordinary digging.
2. **Root cause:** `crates/creeer_terrain/src/chunk.rs:228-231` — `occupancy()` returns
   `Mixed` for an edited chunk only if `chunk_edits(key)` is non-empty;
   `crates/creeer_terrain/src/edits.rs:331-344` — `affecting()` drops brushes with
   `radius < 0.5 * cell` (line 338), so a coarse ancestor chunk containing a small brush
   gets an empty edit list and falls through to the generated-surface test
   (`chunk.rs:232-270`), which classifies it `Air`/`Rock` when it does not reach the
   generated surface. `crates/creeer_terrain/src/stream.rs:280-285` — `visit()` returns
   "complete" for a `!mixed` entry and never splits it; the worker sets
   `mixed = occupancy == Mixed` (`stream.rs:381`) and builds nothing
   (`crates/creeer_terrain/src/terrain.rs:269-271`). Physics has no such filter:
   `Terrain::density` (`terrain.rs:175-182`) applies every near edit at the finest grid.
3. **Scenario:** flat test terrain (`home()` in the test suites). (a) Capsule shaft,
   radius 0.15 m, descending more than ~16 m below the surface. At level 2 (cell 0.5 m,
   chunk 16 m) the brush is excluded (0.15 < 0.25) and a level-2 chunk wholly below the
   generated surface classifies `Rock` — yet levels 0–1 (cells 0.125/0.25 m) resolve it
   (0.15 ≥ 0.5·cell). Expected: the streamer descends to level ≤1 and draws the shaft
   walls. Actual: descent stops at the first fully-below-surface ancestor; the shaft is
   solid collision in invisible space. (b) A 0.4 m fill sphere placed 100 m above the
   surface near a coarse chunk boundary whose box stays in generated air: same
   mechanism at level 3–4. The existing tunnel test
   (`edits_tests.rs:81-99`, radius 2.5 m at 200 m depth, level 3, cell 1 m) passes only
   because 2.5 ≥ 0.5 at every ancestor that matters and its coarse ancestors still span
   the generated surface — it tests `mesh_chunk` directly, never the streamer descent.
4. **Severity/frequency:** Blocker (core LAWS 4 break). Confidence high on the mechanism
   (code trace with the level arithmetic above); frequency medium — it needs an ancestor
   chunk that is wholly generated-air/rock while the brush is still unresolved at that
   level, which deep mining (depth ≳ chunk size at the resolving level) reliably
   produces near chunk boundaries, and isolated creative fills produce by construction.
5. **Failing-first test:** `a_deep_tunnel_is_drawn_by_the_streamer`
   (`stream_tests.rs` style): terrain `home()`, capsule dig r = 0.15 m from y = surface
   down 30 m (or r = 2.5 m tunnel centred 600 m down, cf. `edits_tests.rs:142-149`),
   camera at the tunnel mid-point, `settle()`; assert some drawn chunk has
   `distance_to(tunnel_midpoint) == 0` and level ≤ 1 (shaft) — currently no drawn chunk
   contains the midpoint at any level, and `terrain.density(midpoint) > 0` (air you
   collide in) while nothing is drawn there.
6. **Save/protocol/perf:** no save or protocol change (occupancy/streamer logic only);
   fix must stay inside the frame budget — making `occupancy` return `Mixed` when *any*
   edit overlaps the box (regardless of resolvability) costs one index query per chunk
   visit, which `candidates()` already provides (`edits.rs:303-327`); no superlinear
   term is introduced if the query stays index-based.

### B2. Coincident ephemeris bodies hang the integrator forever, growing memory without bound

1. **Player sees:** the server/process freezes and memory climbs until killed — the
   world never answers again.
2. **Root cause:** `crates/creeer_orbit/src/ephemeris/mod.rs:45-56` — with two bodies at
   the same point, the shortest pair timescale is `sqrt(0/(μi+μj)) = 0`, so the first
   step `dt = 0`. Gravity at `r = 0` is `0 * ∞ = NaN`
   (`crates/creeer_orbit/src/majors.rs:69-73`). `Radau::step` with `dt = 0` returns 0 and
   never advances `t` (`radau/mod.rs:215-246`, `finish` at `:330` adds 0; `next_step`
   returns `dt/SAFETY = 0` for the NaN case, `radau/fit.rs:34-38`), and
   `Ephemeris::extend_to` (`ephemeris/mod.rs:109-131`) records another sample at the
   same time every iteration (`:129`) while `end() < t` stays true forever. The same
   zero-step non-termination exists in `Radau::integrate_to` (`radau/mod.rs:365-369`)
   for `Radau::new(..., dt = 0)`.
3. **Scenario:** two bodies with μ > 0, both at `DVec3::ZERO`; call `extend_to(1.0)`.
   Expected: a bounded refusal (constructor error or an explicit singular-collision
   rule). Actual: infinite loop appending samples; `times`/`samples` grow until OOM;
   stored state is NaN.
4. **Severity/frequency:** Blocker impact. Confidence high (trace above). Frequency
   low: no shipped generation path places coincident bodies; reachable via a pack/API
   caller or a future collision-merge that leaves two centres equal. It is the one
   hang in the crate with no iteration bound on the outer loop.
5. **Failing-first test:** `coincident_bodies_are_refused_not_integrated` — construct the
   ephemeris above under a test timeout; assert construction (or the first `extend_to`)
   returns/errors within a bounded step count instead of looping. Today the test hangs
   (which is the failure); the fix branch should convert it to an `Err`/assert at
   construction once `dt == 0` is checked.
6. **Save/protocol/perf:** no format change needed if refusal is at construction;
   otherwise any busy-loop guard must be O(1) — this is an unbounded-loop removal, not a
   budget risk.

### B3. System-definition spacing ≤ 1 makes the generator loop forever

1. **Player sees:** loading/generating a system from an affected data pack never
   finishes; memory grows with generated axes.
2. **Root cause:** `crates/creeer_orbit/src/generate/build.rs:101-123` — the outward
   loop multiplies `a` by `rng.range(spacing)` and only breaks when `a > outer`; the
   inward loop divides. `Params::from_def` assigns `spacing: d.planets.spacing`
   verbatim (`generate/def.rs:297`) with no check that the range exceeds 1 (the `pair()`
   helper at `def.rs:24-30` only rejects reversed ranges, and `spacing` does not even
   go through it). `Rng::range` (`generate/rng.rs:36-38`) returns values in `[lo, hi)`.
3. **Scenario:** system definition with `planets.spacing = (0.5, 1.0)` (or `(1.0, 1.0)`),
   `outer > home_a > 0`. Every outward factor is < 1 (or = 1), so `a` never exceeds
   `outer` and each iteration pushes another axis (`build.rs:111`) — unbounded loop and
   vector growth. `home_a = 0` has the same property under multiplication.
   Expected: `DefError` at load ("spacing must exceed 1"). Actual: hang. Shipped
   `data/systems/default.ron` uses `(1.4, 2.4)`-style values and is safe.
4. **Severity/frequency:** Blocker impact, pack-only frequency. Confidence high.
5. **Failing-first test:** `a_non_expanding_spacing_is_refused_at_load` — `Params` from a
   definition with `spacing: (0.5, 1.0)` must return `Err` naming the field; today
   `load` succeeds and generation hangs (assert with a bounded generation call).
6. **Save/protocol/perf:** load-time validation only; no runtime cost. The same gap
   (ranges checked only for reversal, `def.rs:24-30`) leaves other unvalidated fields —
   eccentricities (`def.rs:293,299,321` are raw `f64`s; `e ≥ 1` flows into
   `Elements::from_semi_major_axis`, see m3) — the fix branch should validate the
   definition ranges it relies on, in one place.

---

## Majors

### M1. Rails approach detection misses a body that moves into the particle

1. **Player sees:** a ship or asteroid on rails is struck by a moving moon/asteroid and
   passes through it — no physics bubble loads, no collision ("hit" never reported).
2. **Root cause:** `crates/creeer_orbit/src/rails.rs:199-207` — the cheap reject computes
   `reach` from the *particle's* starting velocity/acceleration only
   (`(v + a·dt)·dt·2 + 1e5`) and skips the pair when `gap > reach`. The major body's own
   motion during the step is ignored (its position is only sampled at `t0` for the gap,
   `rails.rs:200`). The 16-point scan (`:209-213`) additionally cannot see a graze that
   enters and leaves the threshold sphere between scan points.
3. **Scenario:** one ephemeris body, radius 100 km, μ = 0, at (2,000,000, 0, 0) m moving
   at (−3000, 0, 0) m/s; one stationary rails particle at the origin; steps of 60 s,
   240 s, then 660 s (sizes the adaptive Radau readily takes at these separations). At
   the last step's start (t = 300 s) the body is at x = 1,100,000 m (gap 1,000,000 m)
   while `reach ≈ 100,000 m`, so the pair is skipped — but the body crosses the
   threshold sphere at t ≈ 633 s inside that step. Expected:
   `Approach { t: 633.3, .. }` and propagation stops there. Actual: `None`; the particle
   stays at the origin and the body passes through to x ≈ −880,000 m by t = 960 s (and
   the `inside(..., 0.0)` skip at `rails.rs:205` then suppresses detection on later
   steps too, if it ends a step inside). Production callers pass `Some(0.0)`
   (`crates/creeer_sim/src/universe/step.rs:129`, `predict.rs:72`, `bodies.rs:132`), so
   this is the live collision path for minors and predicted ships.
4. **Severity/frequency:** Major (missed collision in the core loop, LAWS 9). Confidence
   high on the mechanism (exact arithmetic above); frequency medium — needs the body's
   step-travel toward the particle to exceed the particle-based reach + 100 km slack,
   i.e. a fast body and a slow/stationary particle, or a long step.
5. **Failing-first test:** `a_moving_body_approaching_a_still_particle_is_seen`
   (`rails_tests.rs`): the scenario above; assert `propagate(..., Some(0.0))` returns
   `Some(hit)` with `hit.t` within 1 s of 633.3 s (currently `None`).
6. **Save/protocol/perf:** no format change. Fix cost: the reject must include the
   body's displacement over the step (sample the ephemeris at `t0 + dt`, or bound body
   speed from the segment velocities) — O(bodies × particles) extra ephemeris lookups
   per step, already the loop's order; the 5 ms tick budget is unaffected if the scan
   stays reject-first. Flag: do not "fix" by scanning all pairs × 16 samples
   unconditionally on the tick path.

### M2. `assemble()` panics instead of returning `Err` on degenerate parts and joints

1. **Player sees:** (on the paths that reach it) the server thread dies when a player
   assembles a piece under 1 cm long, or a structure is joined at coincident points —
   instead of the operation being refused. The function documents `Err` for exactly
   these cases (`assembly.rs:126-128`).
2. **Root cause:** `crates/creeer_building/src/assembly.rs` —
   (a) length < `SAME_NODE` (0.01 m, `:20`): stations `[0, length]` are deduped at
   `:144`, deleting the 0.0 station; the windows loop (`:146-154`) then emits nothing
   and `along = [length]` (`:155`) — one node, no elements, no shapes — and
   `StructureBuilder::build()` asserts every node has mass > 0
   (`crates/creeer_physics/src/structure/builder.rs:124-127`), panicking at
   `assembly.rs:192`.
   (b) Coincident fastening points: `assembly.rs:187-189` rejects only equal node
   *ids*; two distinct parts whose nearest nodes sit at the same position (distinct
   ids, `:177-182`) pass, and `builder.fasten` calls
   `law.equivalent(0.0)` (`builder.rs:94-96`), which asserts `length > 0`
   (`fastened.rs:97-110`) — panic.
   (c) Unvalidated part fields generally: negative `Board` width gives a mirrored
   prism and negative section area → the same builder assert; negative `Round`
   diameters keep positive area/I but negative plastic modulus/perimeter (wrong-signed
   FEA capacities returned as `Ok`); material density 0 → zero-mass assert; infinite
   length → `pieces as usize` saturates at `usize::MAX` (`:147-153`) and the station
   loop allocates until OOM. Only the fastening range check (`:134-136`) and the hull
   `Err` (`:172`) guard anything.
3. **Scenario:** one part `(0,0,0) → (0.005,0,0)`, round profile Ø0.2 m, valid material,
   no fastenings. Expected: `Err("part shorter than …")` or a two-node member. Actual:
   panic "every node needs a member or a lumped mass". Second: parts `(0,0,0)→(2,0,0)`
   and `(1,−1,0)→(1,1,0)` fastened at `on_a = on_b = 1.0` — both nearest nodes are at
   (1,0,0); expected `Err`; actual panic in `equivalent`.
4. **Severity/frequency:** Major (crash, LAWS 9). Confidence high (trace through builder
   asserts). Frequency low–medium in shipped play: the server's `make_built` passes no
   fastenings (`building_parts.rs:137`) and kit pieces are ≫ 1 cm, and no minimum-size
   guard exists in `piece_profile` (`building_part_solid.rs:165-188`) — a sub-centimetre
   offcut from a cut, or a crafted save piece, reaches (a) directly.
5. **Failing-first test:** `a_part_shorter_than_a_centimetre_is_refused_not_a_panic`
   and `coincident_fastening_points_are_refused` — both as above; assert `Err` (any
   message) and no panic. Add the negative-profile and zero-density cases as
   `assemble_refuses_out_of_reason_parts` asserting `Err` for each.
6. **Save/protocol/perf:** validation at assembly time is O(parts); no save change.
   Note `make_built` already propagates `Err` with `?`, so refusal is safe on every
   caller.

### M3. Soil friction near 90° turns a post's foot bearing into NaN (panic) or astronomic force

1. **Player sees:** setting a post in a particular soil crashes the server, or the post
   becomes utterly immovable (bearing ~10¹² N where ~10⁴ N is sane) — depending on the
   soil's cohesion.
2. **Root cause:** `crates/creeer_building/src/soil.rs:97-100` — `passive()` is
   tan²(π/4 + φ/2), singular at φ = 90°; `soil.rs:86-92` — `tip()` computes
   `Nq = exp(π·tan φ)·Kp` and `Nc = (Nq−1)/tan φ`. The geology loader accepts friction
   up to (but excluding) 90° (`crates/creeer_terrain/src/geology/rocks.rs:210`,
   `(0.0..90.0)`), and `Soil::spring`/`tip` validate nothing (see also m4). The server
   adds `tip` into the deepest spring's bearing and anchors it
   (`crates/creeer_server/src/world/posts.rs:58-62`); `JointLaw::equivalent` asserts
   `bearing > 0` (`fastened.rs:103`), which NaN fails.
3. **Scenario:** pack soil rock with friction 89.9°, cohesion 0, density 1800 kg/m³;
   post foot Ø0.15 m at 1 m depth. tan φ ≈ 573, `exp(π·573) = inf`, `Nc = inf`,
   `Nc·c = inf·0 = NaN` → `tip = NaN` → panic in `set_post`. With cohesion > 0 instead,
   `tip = inf` passes the assert and poisons the section math downstream. Even at
   φ = 80° the computed tip is ≈ 2.2×10¹² N (re-derived: Nq·σ′v·A with the same
   inputs), versus ≈ 2×10⁴ N at φ = 40° — physically absurd for any soil (real φ for
   soils stays below ~45°; φ is unbounded input here, not a soil property range).
   Expected: the soil range is refused/clamped at load (φ ≲ 55° covers every real
   soil/rock-fill), or `spring`/`tip` refuse non-physical laws like `law::physical`
   does. Actual: panic or garbage bearing.
4. **Severity/frequency:** Major. Confidence high (overflow arithmetic re-derived;
   friction 89.9° passes the current loader). Frequency: pack-only today — shipped
   soils are ≤ 42° — but the loader's own `(0.0..90.0)` range advertises the crash.
5. **Failing-first test:** `a_post_in_a_near_vertical_friction_soil_is_refused` —
   `Soil { density: 1800.0, friction: 89.9° in rad, cohesion: 0.0 }`, assert
   `tip(0.15, 1.0, 9.81)` is finite and < 10⁶ N (or that `spring`/`tip` refuse); and a
   band assert at φ = 60°: tip < 10⁷ N. Currently NaN / ≈10⁶·(60° case ≈1.0×10⁶ N at
   the inputs above — the fix's bound must be chosen from soil mechanics, not fitted).
6. **Save/protocol/perf:** none (validation + clamping in `soil.rs`, optionally the
   loader range in `rocks.rs` — **T05a owns `rocks.rs`**; coordinate so the range fix
   lands once). No tick cost.

### M4. `Soil::spring`/`tip` accept any numbers and manufacture phantom or poisonous laws

1. **Player sees:** (API-level today) a post spring that is infinitely stiff, negative,
   or a 1 N phantom spring in ground that should hold nothing — posts that cannot be
   pulled out of loose sand, or that fall through where soil should hold them.
2. **Root cause:** `crates/creeer_building/src/soil.rs:46-93` has no validation at all
   (contrast `law::physical`, `law.rs:115-147`, which every dowel/lashing law passes
   through). Trace: `d = 0` → `axial = skin/(0.01·0) = inf` (`:63`),
   `lateral = ultimate/0 = inf` (`:68`), `twist = NaN` (`:73`, 0/0) → `equivalent`
   assert panics downstream. `d < 0` → negative slips (`:61,71`) → assert panic.
   `span ≤ 0` or cohesionless `z ≤ 0` → the `.max(1.0)` floors (`:54,56,59`)
   manufacture a 1 N / 1 N·m⁻¹ spring where there should be none. NaN inputs are
   masked by `f64::max` in ultimate/stiffness/skin (Rust `max(NaN, x) = x`), leaving
   only `twist = NaN` to trip the assert.
3. **Scenario:** `Soil{sand}.spring(d=0.0, z=1.0, span=0.1, g=9.81)` — expected `Err` or
   no spring; actual a `JointLaw` with inf/NaN fields that panics when anchored.
   Mitigation on the one server path: `posts.rs:45` skips `span <= 0`, `:179` clamps
   depth ≥ 0.01 m, and thickness from a real member is > 0 — hence API-severity, not
   shipped-play severity.
4. **Severity/frequency:** Major (API contract; feeds M3's crash). Confidence high.
   Frequency: low through the current server caller; any future caller (T08's data
   move) inherits it.
5. **Failing-first test:** `soil_springs_refuse_out_of_reason_inputs` — table over
   `d ∈ {0, −0.15}`, `span ∈ {0, −1}`, `z = 0` cohesionless, NaN friction: assert each
   is refused (or returns a law passing the same checks as `law::physical`); today all
   return infallible poisonous laws.
6. **Save/protocol/perf:** none; validation is O(1) per spring (posts only).

### M5. Edit-log scaling residuals: whole-log clone per edit version, whole-log scans per coarse chunk, prefix scan per client tick

1. **Player sees:** in a mature world, every dig blow and every coarse-chunk settle
   gets slower the more editing has ever happened — frame/tick spikes that grow with
   world age (LAWS 11 worst-tick budget), even far from any edit.
2. **Root cause:** three residuals of prior terrain #8/#9 (see reconciliation):
   (a) `crates/creeer_terrain/src/terrain.rs:145-155` — the first density call after
   each version bump deep-clones the whole `Edits` (log + `HashMap` index + stamps,
   `edits.rs:182-196` derive `Clone`) under the snapshot write lock; every blow bumps
   the version (`terrain.rs:93-110`). Cost per blow is O(total edits + index entries)
   on the tick thread.
   (b) `crates/creeer_terrain/src/edits.rs:303-312` — `candidates()` falls back to
   *every* id when the query box spans more cells than the log has edits (coarse
   chunks), allocating a whole-log `Vec<u32>` per call; one `mesh_chunk` build calls
   `affecting`/`chunk_edits` separately at `chunk.rs:229,278,288`, `levels.rs:41,166`,
   `bands.rs:52`, `terrain.rs:301` — about six scans per chunk.
   (c) `crates/creeer_terrain/src/edits.rs:289-297` — `replaced_since` scans
   `take(told)` unconditionally, called every `update_view` per client
   (`crates/creeer_server/src/session.rs:232`), i.e. O(log length) per client per tick
   even when nothing was replaced.
3. **Scenario:** a world with 10⁵ edits (seasons of digging). Expected: blow and chunk
   cost ~ local edits. Actual: each blow pays a full clone of the 10⁵-entry log +
   index; each coarse chunk near a fresh area pays several whole-log scans — tens of
   ms of pure bookkeeping on spike frames, growing with total history, not world size.
4. **Severity/frequency:** Major (LAWS 11). Confidence high on mechanism, medium on
   magnitude (no benchmark run in this audit; the existing 4,000-blow test already
   notes ~2 ms/blow re-measuring in `digging_tests.rs:191-195`).
5. **Failing-first test:** `mesh_chunk_cost_does_not_grow_with_far_edits` (ignored
   timing test in the style of `chunk_tests::print_chunk_costs`): mesh one surface
   chunk with 0 vs 50,000 far-away edits and assert comparable cost; plus
   `density_after_one_blow_does_not_clone_the_log` — assert snapshot refresh cost is
   independent of log length (e.g. by counting clones, or a generous time band).
6. **Save/protocol/perf:** no save/protocol change. This *is* the perf finding: the
   fix (share-on-write index, memoised per-chunk edit list under one version snapshot,
   cursor-based `replaced_since`) removes the superlinear terms; until then the
   5 ms worst-tick budget is not defensible in a long-lived world.

### M6. `ChunkKey::id()` collides on planets over ~1,049 km radius

1. **Player sees:** on a large planet, chunks appear at the wrong place or vanish —
   one chunk's mesh replaces another's, and evicting one deletes the other's slot.
2. **Root cause:** `crates/creeer_terrain/src/chunk.rs:98-107` packs 19 bits per
   coordinate (`& 0x7_ffff`), so ids wrap every 2¹⁹ chunks = 2,097,152 m at level 0
   (chunk = 4 m). The doc comment claims "a unique 64-bit id"; the inline comment
   admits ±262,144 chunks (±1,048 km at level 0). The client keys GPU terrain by this
   id (`crates/creeer_client/src/planet_view.rs:226-233` insert/remove/draw;
   `system_view.rs:232-240`), and the render store is keyed by id alone
   (`crates/creeer_render/src/renderer/terrain_pass.rs:195-240`).
3. **Scenario:** level-0 chunks at pos.x = +262,144 (x = +1,048,576 m) and
   pos.x = −262,144 pack to the *same* id (re-derived arithmetically); likewise pos 0
   and pos 524,288. Any planet with a surface radius over ~1,049 km has colliding
   level-0 ids — the brief's hunt range is 10⁶–10⁷ m, and shipped *giant* radii reach
   7,000 km (`data/systems/default.ron:48`), though giants carry no surface template
   today; shipped rocky/home/moon radii (≤650 km) are safe. Expected: unique id per
   chunk (or an explicit load-time radius refusal). Actual: silent aliasing in the GPU
   store.
4. **Severity/frequency:** Major. Confidence high (integer arithmetic). Frequency low
   on shipped planets; certain on any modded/future rocky planet over the limit —
   exactly the class this engine generates by scaling templates.
5. **Failing-first test:** `chunk_ids_stay_unique_past_a_thousand_kilometres` — assert
   `id()` differs for pos.x ∈ {−262,144, 0, +262,144, +524,288} at level 0 (today the
   pairs above collide), plus antipodal surface points on a 2,000 km test planet.
6. **Save/protocol/perf:** id is in-memory/client only (no save or wire use found);
   widening the packing (e.g. hash of the key, or 21 bits × 3 + level in a different
   split) is free. Tick cost nil.

### M7. Hammering table is loaded unfiltered; degenerate entries make nailing infinite or instant

1. **Player sees:** with an affected pack, a nail never finishes (the player holds the
   part forever), or completes instantly with no hammer blows — work time comes from
   nowhere / goes nowhere.
2. **Root cause:** `crates/creeer_building/src/hammering.rs:47-55` — `blows()` and
   `seconds()` compute unguarded (`work/(blow·share)`, `blows/rate`);
   `problems()` (`:70-80`) knows the sane ranges but the server takes the first entry
   unfiltered: `Hammering::all(data).ok().and_then(|h| h.into_iter().next())`
   (`crates/creeer_server/src/world/building.rs:120-121`) — grep confirms `problems()`
   is only called by the validator and a test. Fasteners, by contrast, *are* filtered
   at load (`building.rs:103-116`, the structure-fea #5 fix).
3. **Scenario:** first pack entry `{ blow: 20, share: 0.5, rate: 0 }` →
   `seconds(3) = inf` → server schedules completion at `u64::MAX` ticks
   (`building.rs:177`, saturating cast) — the nail never finishes. `{ share: NaN }` →
   `work/(blow·NaN) = NaN`, `.ceil().clamp(1,1000)` stays NaN, `NaN as u32 = 0` →
   0 blows, 0 s, instant silent completion (contradicting the "at least one" doc at
   `hammering.rs:43-45`). Negative `blow·share` clamps to 1 blow for every nail.
   Expected: the offending entry is dropped/refused at load under `problems()`, as
   fasteners are. Actual: nonsense timings flow straight into gameplay.
4. **Severity/frequency:** Major (pack-dependent core-loop corruption). Confidence
   high (trace to the tick computation). Frequency: shipped `data/hammering.ron` is
   valid; any modded table that puts a bad entry first triggers it.
5. **Failing-first test:** `a_hammering_entry_out_of_reason_gives_no_timing` — build
   `Hammering { blow: 20.0, share: 0.5, rate: 0.0 }` (and the NaN-share variant);
   assert `seconds(blows(..))` is never inf/NaN and `blows(..) ≥ 1` — today `inf` and
   `0`. The load-side half: `Building::from_data` with a pack whose first entry fails
   `problems()` must not select it.
6. **Save/protocol/perf:** none; it is load validation plus a total function. Note the
   already-recorded sibling item "tables a world drops without a word"
   (`docs/future-improvements.md:434`) — this finding is the *uncaught* half of that
   row for hammering specifically.

### M8. `soil.rs` and `fasteners::side()` supply material behaviour from code constants (LAWS 2) — T08-flagged

1. **Player sees:** gravel at φ = 35° lags exactly like loose sand at φ = 35°; a steel
   or stone post gets timber's skin-friction ratio (δ = ⅔·φ) because `spring()` takes
   no post-material argument at all; a made-up soil/fastener material cannot change
   any of this without a code change — the LAWS 2 made-up-material test cannot pass.
2. **Root cause:** `crates/creeer_building/src/soil.rs:21-100` — `Soil` carries only
   density/friction/cohesion; everything soil-specific is a code constant: Terzaghi
   `n_h` table 2.2→7.0 MN/m³ by friction alone (`:32-36`), cohesive stiffness
   `67·c/d` (`:56`), Broms `9·c·d` step (`:49-53`), Fellenius α = 0.5 adhesion
   (`:59`), δ = ⅔·φ (`:57`), slips `0.1·d`/`0.01·d` (`:41,63`), `interaction: 2.0`,
   `damping: 0.02` (`:75-76`), Meyerhof tip factors (`:86-92`). Separately,
   `crates/creeer_building/src/fasteners.rs:195-202` invents missing properties:
   `across = compressive/10` and `across_stiffness = E/30` instead of refusing the
   data gap the next line already implements for the both-missing case.
3. **Scenario:** invent a soil "denseAngularFill" with φ = 35° but `n_h` of dense
   gravel in a test pack; dig a post hole in it. Expected (LAWS 2): the pack's numbers
   drive the spring. Actual: `n_h(35°) = 4.6 MN/m³` (interpolated sand table) whatever
   the pack says; the pack has no field to say otherwise.
4. **Severity/frequency:** Major (systemic wrong physics outside sand-on-timber).
   Confidence high. **This is the known T08 item** — brief-mandated flag so the T08
   fix branch owns it; M3/M4 (the crash/validation half) are *not* part of T08's
   constants move and should land independently if T08 slips.
5. **Failing-first test:** `a_made_up_soil_drives_its_post_spring` — two `Soil`
   values identical in (density, friction, cohesion) but differing in the new
   pack-driven fields must produce different `spring()` laws in the direction the
   data says; today the type cannot even express the difference.
6. **Save/protocol/perf:** T08's data move may touch geology save shape — that branch
   owns the migration; O(1) per spring at runtime either way.

---

## Minors

### m1. Near-parabolic hyperbolic Kepler propagation returns NaN

1. **Player sees:** nothing today (no production caller churns `kepler::propagate`
   outside tests/oracles) — but the oracle itself, and any future escape-trajectory
   caller, silently gets NaN positions.
2. **Root cause:** `crates/creeer_orbit/src/kepler/mod.rs:118-135` — for a hyperbola
   whose Vallado argument is ≤ 1, the guess falls back to `χ = √μ·dt/r0` (`:130`);
   `stumpff()` (`:50-54`) then evaluates `sinh(√|z|/2)` with `z = αχ²` huge negative,
   which overflows to inf; the safeguarded iteration (`:162-185`) propagates inf/NaN
   and returns NaN after 200 iterations.
3. **Scenario (re-derived):** μ = 1, r0 = (1,0,0), v0 = (0,1.4143,0), dt = 100,000 s.
   α ≈ −2.44×10⁻⁴ (a ≈ −4090, e ≈ 1.00024), Vallado argument ≈ 0.764 < 1, fallback
   χ = 100,000, z ≈ −2.44×10⁶, `sinh(√|z|/2) = sinh(781)` overflows. Expected: a
   finite escape state (r ≈ 2×10³ m). Actual: (NaN, NaN) for position and velocity.
4. **Severity/frequency:** Minor today (oracle/test-only use), confidence high.
   Frequency grows with any long-dt hyperbolic use (interplanetary escapes are the
   natural future caller).
5. **Failing-first test:** `a_near_parabolic_escape_propagates_finite` — the scenario
   above; assert both returned vectors are finite and |r| ∈ [500, 5000] m.
6. **Save/protocol/perf:** none; fix is a better initial guess / bracket (e.g. start
   from the hyperbolic log guess clamped, or seed the bracket from `|v∞|·dt` scale).

### m2. Orbit public helpers silently NaN on degenerate domains they claim to cover

1. **Player sees:** NaN coordinates in map/analysis views for radial (collision-course)
   configurations; any future caller inherits silent garbage instead of a refusal.
2. **Root cause (one finding, several instances):**
   - `Elements::from_state` (`crates/creeer_orbit/src/kepler/elements.rs:58-82`):
     radial trajectory `h = r×v = 0` → `h_hat = 0/0 = NaN`, contradicting the module
     promise "every state has elements" (`elements.rs:3-7`); all angles NaN.
   - `mean_anomaly`/`with_mean_anomaly` (`elements.rs:134-160`) dispatch only on
     `e < 1`: exact parabola e = 1 takes the hyperbolic branch — mean anomaly 0 for
     every ν, and the inverse divides by `1 + cos π = 0` → inf position.
     (`hyperbolic_anomaly(0, 1)` is `0/0` = NaN, `kepler/mod.rs:207-218`.)
   - `lagrange_points` / `corotating_axes` (`crates/creeer_orbit/src/analysis.rs:100-109,152-157`):
     relative velocity parallel to separation (or coincident bodies) →
     `h.normalize()` on a zero vector → NaN L4/L5 and NaN corotating coordinates.
   - `vis_viva(1, 3, 1)` (`analysis.rs:39-41`) takes √negative → NaN;
     `Body::density/surface_gravity` (`body.rs:106-113`) at radius 0 → inf;
     `Elements::from_semi_major_axis(μ, 1, 2, ..)` gives p = −3 → NaN velocity from
     `to_state` (`elements.rs:94-97`).
   - `Group::push` (`rails.rs:117-120`) validates only the start time: a push with
     `body ≥ particles.len()` panics mid-propagation at `rails.rs:86`, where
     `Ephemeris::push` (`ephemeris/mod.rs:165-168`) checks body and interval —
     inconsistent APIs for the same concept. A reversed interval is silently inert.
3. **Scenario:** radial state (μ=1, r=(1,0,0), v=(1,0,0)) through `from_state` then
   `to_state`. Expected: a documented singular representation or refusal. Actual: NaN
   in, NaN out. Parabola: `Elements { p: 2, e: 1, true_anomaly: 1.0, .. }.mean_anomaly()`
   — expected Barker's ≈ 0.601; actual 0.
4. **Severity/frequency:** Minor. Confidence high (each instance traced). Frequency:
   radial/collision-course states are transient in normal play (generated systems are
   non-degenerate); the map-view Lagrange/corotating use in `creeer_sim` formats the
   NaN rather than crashing.
5. **Failing-first test:** `degenerate_orbit_inputs_do_not_silently_nan` — table of the
   cases above, each asserting finite-or-refused per the fix branch's chosen contract;
   today every case returns NaN/inf silently (and the `Group::push` case panics).
6. **Save/protocol/perf:** none; contract/documentation fixes in the helpers.

### m3. Planet/atmosphere/ocean pack fields accept infinite values that sister fields refuse

1. **Player sees:** a modded planet with no surface at all (density −∞ everywhere, no
   mesh) or infinite ocean/atmosphere numbers — a silent empty world instead of a
   load error naming the field.
2. **Root cause:** `crates/creeer_terrain/src/planet.rs:110-121` — `positive()` checks
   finiteness, but the elevation-curve heights use unchecked `quantity()`
   (`planet.rs:228`), as does `axial_tilt` (`:299`). `"1e400 m"` parses to ∞
   (`creeer_math::units` `parse_as` does a bare `f64::parse`, `units/mod.rs:185,208`),
   flows into `Monotone` and is cast to f32 ∞ in tiles (`tiles.rs:133-134`); even
   finite-huge heights ("1e39 m") become f32 ∞. `air.rs:56-82` — surface pressure
   `∞` passes `> 0`; a +∞ lapse top passes the 0 K check. `sea.rs:30-34` — all four
   ocean values accept ∞ (`v > 0` only).
3. **Scenario:** planet file with curve point `"1e400 m"`. Expected: `DataError`
   naming `elevation.curve[i]`. Actual: planet loads; every tile height is ∞/−∞;
   surface density is −∞; nothing meshes, no error anywhere.
4. **Severity/frequency:** Minor (absurd magnitudes only; silent corruption, no
   panic). Confidence high on acceptance, low on likelihood.
5. **Failing-first test:** `infinite_pack_quantities_are_refused_at_load` — curve
   `"1e400 m"`, ocean density `"1e400 kg/m^3"`, atmosphere surface pressure `"1e400 Pa"`
   each must `Err` naming the field.
6. **Save/protocol/perf:** load-time only.

### m4. Geology rock-table residuals that survive the #3 fix (T05a-flagged)

1. **Player sees:** digging a deposit whose rock lists a graded mineral twice yields
   pure-mineral ore at any grade (element mass created from nothing, LAWS 3);
   zero/negative grain or fracture values load and propagate into breaking physics;
   soil cover follows a universal 25°–40° rule regardless of the top rock's own
   friction; a deposit in a province whose top rock id recurs deeper never appears.
2. **Root cause:** `crates/creeer_terrain/src/geology/rocks.rs:226-232` — `graded`
   entries are never deduped, and `composition()` (`:262-283`) sums share over entries
   including duplicates; `rocks.rs:195-200` — `Breaks` grain/fracture_energy parsed
   with no > 0/finite check (contrast density `:153-155`), and hardness admits ∞
   (`:150-152`); `crates/creeer_terrain/src/geology/mod.rs:232-236` — cover hard-codes
   25°–40° while both callers use it (`terrain.rs:240-241`, `bands.rs:82-83`);
   `mod.rs:213-218` — deposit suppression compares rock *ids* (`rock == top`), not
   layer depth.
3. **Scenario:** rock minerals [A 0.5, B 0.5], `graded: ["A", "A"]` → share = 1.0,
   rest = 0, composition returns 100% A at any grade while bulk density (set at
   `rocks.rs:239`) is unchanged — element mass is created/destroyed. Column
   [granite 0.3 m, granite 10 m, granite ∞] + any deposit in that province → ore never
   appears at any depth.
4. **Severity/frequency:** Minor individually (graded-duplicate is the worst: silent
   LAWS 3 break in a pack-only configuration). Confidence high on mechanism; the
   cover-slope item is a judgment call for T05a (a universal soil-slide rule may be
   intended — flagging, not asserting).
5. **Failing-first test:** `duplicate_graded_minerals_are_refused` and
   `non_positive_breaks_are_refused` — `RockTable::parse` with the inputs above must
   `Err`. For suppression: `a_deposit_below_a_recurring_top_rock_still_appears` on the
   column above.
6. **Save/protocol/perf:** none (load validation / sampling predicate). **Owned by the
   T05a review** — land there, not in a building-terrain fix branch.

### m5. Folio load caps sheets/members/guides but not outlines or name lengths

1. **Player sees:** opening a hostile/corrupt folio RON stalls the pad proportionally
   to the file's outline count, despite the load boundary's stated purpose ("a corrupt
   or hostile dump whose pad would freeze", `draft.rs:18-20`).
2. **Root cause:** `crates/creeer_building/src/draft_validate.rs:15,22,29` caps
   sheets/members/guides; `draft.rs:334-336` validates each outline's *contents*
   (expanded contour ≤ 512 via `radial_pattern.rs:316-318`) but no total outline
   count per sheet is checked anywhere; sheet/member/part name lengths are likewise
   uncapped at the same boundary.
3. **Scenario:** a RON sheet with 100,000 outlines of
   `RadialPattern { symmetry: 1, pitch_radius: 0.2, bore_radius: 0.05, thickness: 0.05,
   sector_points: [] }` — each passes `validate()`, the folio passes `from_ron`;
   costs are paid at parse, validate and re-serialize with no bound related to what a
   hand drawing can mean.
4. **Severity/frequency:** Minor (bounded by the file the player chooses to open;
   local process only). Confidence high on the absence.
5. **Failing-first test:** `a_folio_with_endless_outlines_is_refused` — construct the
   RON above with > MAX_OUTLINES_PER_SHEET (new constant beside the existing caps);
   assert `Err`.
6. **Save/protocol/perf:** load-boundary only; folio RON is a local file format, no
   protocol impact.

### m6. `on_ground` 30-step cap still floats placements in shafts deeper than ~4.5 m (residual of prior terrain #10)

1. **Player sees:** a stone or tree base whose draw falls in a freshly dug shaft deeper
   than ~4.5 m is placed floating mid-shaft (then falls, or stands rooted on air).
2. **Root cause:** `crates/creeer_sim/src/scatter/cells.rs:182-195` (named direct
   caller) — 3 Newton steps plus at most 27 more, each advancing only the brush radius
   (0.15 m for the standard post-hole capsule) while the density along a shaft axis is
   the constant brush radius; 30 × 0.15 m ≈ 4.5 m of travel. The #10 fix (iterate past
   3 steps) is present; the cap is the residual.
3. **Scenario:** capsule shaft r = 0.15 m, depth 10 m; a scatter/tree draw inside it.
   Expected: the floor (or rejection). Actual: stops ~5 m above the floor.
4. **Severity/frequency:** Minor. Confidence medium (needs the draw to fall inside the
   shaft; the scatter cell gate empties some of these draws earlier).
5. **Failing-first test:** `on_ground_reaches_a_deep_shafts_floor` — the scenario
   above; assert `|density(on_ground(..))| < 1e-3` after ≤ some bounded steps. (Fix
   direction: bracketed march like `ground_ray`, keeping the first-3-steps
   bit-identity the current code deliberately preserves.)
6. **Save/protocol/perf:** generation-time only; deterministic-generation identity must
   be preserved for converged placements (LAWS 10) — the current comment at
   `cells.rs:175-181` states that constraint and the fix must honour it.

---

## Suspected, unverified (not findings)

None of these is traced end-to-end; each is recorded so a fix branch can confirm or
kill it. Do not pad findings from this list without a reproduction.

- **Building `law.rs` residual holes.** `dowels` checks sides but not
  `Placement.spread`/`Side.damping`/`Dowel.head` (`law.rs:183-194`); `lashing` checks
  neither sides nor placement (`:292-309`). Passing inputs exist on paper (negative
  `across_stiffness` on one lashing side → series stiffness stiffer than either side,
  all-positive law; `spread = −(n−1)d²` collapses `arm2`, `law.rs:253`; `head = 0`
  floors withdrawal to 1 N, `:231`). Server mitigations make player reachability low
  (spread computed from real positions, catalogue `problems()` requires
  `head > diameter` and drops offenders). Confidence: mechanism high, reach low.
- **Building radial-pattern NaN handling.** `add_radial_point` (`radial_pattern.rs:124-127`):
  NaN radius fails both guards (`r < .. || r > ..` is false for NaN), pushes a NaN
  point and sets `pitch_radius = NaN` permanently. `contour_is_simple` (`:337-351`)
  returns true for a NaN contour (orientation test maps NaN to 0). `full_contour`
  (`:227-233`) allocates from raw `symmetry` (u16) off the load path; the ≤512 cap
  lives only in `validate()`. Direct-API only; UI coordinates are finite.
  `validate()` also never checks sector points lie in the canonical sector
  (`:319-324`) — replicas can overlap; client warns via `contour_is_simple`.
- **Building draft runtime guards** (direct construction only): `world_slots`
  coerces negative width/thickness to 1 cm via `.max(0.01)` (`draft.rs:281-282`)
  instead of skipping as its comment intends; `mirror_u` has no finiteness check on
  `axis_u` (`:225-240`); `draft_cross.rs:44,64-65` uses `abs()` where `validate()`
  would reject. Load path caps everything to sane ranges.
- **`assemble` same-part fastening** at distinct stations (`assembly.rs:183-191`)
  creates a joint parallel to its own member segment. No server caller does this;
  physical effect unverified.
- **Per-frame O(n²) contour check.** `contour_is_simple` is O((points·symmetry)²)
  and the client calls it per frame (`radial_pattern.rs:328-351`); worst validated
  case 512 points ≈ 131k segment tests/frame plus a fresh `full_contour`
  allocation. Cost unverified (no runs); a sibling caller already caches per revision.
- **Terrain occupancy vs Catmull-Rom overshoot.** `chunk.rs:236` margin is 2 cells;
  CR interpolation can overshoot tile min/max by up to ~12.5% of the local 4-sample
  range, which on >~79° sampled slopes could exceed the margin and cull a real surface
  chunk as `Rock`/`Air`. Band-limited elevation may prevent this on shipped planets.
- **Terrain brush-gradient axis fallback in mesh normals.** `edits.rs:64-74` returns
  world +Y on a brush axis (the physics path overrides to zero,
  `edit_gradient.rs:51-53`), but the exact-gradient mesh path (`levels.rs:80-92`)
  uses `Brush::gradient` directly; a vertex exactly on a capsule axis could get a
  world-Y normal. Needs exact f64 alignment; cosmetic.
- **Terrain `Bands::beyond` binary search** (`bands.rs:102-118`) assumes one
  transition; with cells spanning many geology bands the predicate is non-monotone
  and the blend rock/share can be wrong. Colour-only.
- **Terrain millimetre wavelengths.** `data.rs:82-89` requires only > 0: a
  `variation: "1 mm"` makes layer noise vary per-point; an elevation wavelength below
  2× finest spacing contributes exactly zero everywhere (`elevation.rs:233-235`) —
  silent dead layers from a unit typo. Pack-only.
- **Orbit Radau corrector acceptance on close encounters.** Convergence is estimated
  from the final substep's change (`radau/mod.rs:251-295`); iteration also breaks when
  the error stops improving after iteration 1 (`:291`). A step spanning a narrow
  periapsis spike but ending in a quiet region might be accepted under-converged.
  Needs numerical experiments against tiny-step references.
- **Orbit push starting exactly at `radau.t`.** `Group::push` (`rails.rs:117-120`)
  permits `start == t` without `radau.reset()`, so the first fit interpolates a
  discontinuity at h = 0 with a stale anchor (`radau/mod.rs:191-211,241-243`). Step
  rejection probably shrinks it away; impulse error unverified.
- **Orbit primary-of uses instantaneous distance for SOI** (`analysis.rs:55-94`)
  while `sphere_of_influence` is defined on semimajor axis (`:12-14`): for eccentric
  moon orbits the displayed primary can flicker near the boundary. Classification
  only; gravity is unaffected (everything pulls on everything).
- **Orbit generated minors/Trojans are not stability-checked** (`generate/mod.rs:75-91`):
  only majors and moons are integrated for stability; Trojans get jittered positions
  and circular-style velocities, which on eccentric giant orbits may not librate.
- **Orbit cross-platform determinism** rests on `creeer_math::det` transcendentals
  (outside this scope): within the crate, PRNG/sorts/loops are deterministic and no
  HashMap iteration exists, but last-ulp libm differences could flip a borderline
  stability attempt. Unverified — `creeer_math` was not audited here.

---

## Reconciliation with prior audits

### `docs/audits/bug-hunt/terrain.md` (#1–11), on base `42f80b47`

All eleven fix commits are ancestors of HEAD. Verdicts below are from re-reading the
current code, not from the fix notes.

| # | Verdict | Evidence on this base |
|---|---|---|
| 1 invalid fill rock panics | FIXED | Command check rejects unknown rock (`crates/creeer_server/src/world/commands.rs:241-246`); save load drops bad fills (`persist.rs:31-39`); terrain belt-and-braces `terrain.rs:234-235`, `bands.rs:65-68`. (`Edits::from_bytes` alone still accepts any u16, `edits_codec.rs:106-110` — boundary is covered.) |
| 2 unbounded brush decode hang | FIXED | Decode refuses oversized brushes before indexing (`edits_codec.rs:98-110`, `MAX_BRUSH_RADIUS`/`MAX_TUNNEL_LENGTH` at `edits.rs:25-27`); indexing uses a wide list instead of enumerating cells (`edits.rs:175-205,241-247`). |
| 3 degenerate geology loads then panics | FIXED* | Empty provinces, zero variation/wavelengths, zero deposits, zero-density minerals refused (`geology/data.rs:115-119,146-152,181-193,231-235`; `rocks.rs:153-155`). *Residuals are m3/m4 above (infinite values, `Breaks`, graded duplicates) — new findings, not #3 reopened. |
| 4 streamer loses edits applied mid-build | FIXED* | Builds stamped at take (`stream.rs:380-383`), stale-on-arrival if the version moved (`:204-222`), re-queued (`:277-279`). *Residual is B1 (descent stopping), a different mechanism. |
| 5 digging the last dent's centre digs nothing | FIXED | Server projects an in-air blow to the ground before probing (`digging.rs:95-109`). |
| 6 ore grade vs slope cover | FIXED | One slope-scaled sample returns rock + deposit hit together (`terrain.rs:223-245`); digging grades from that hit. |
| 7 maxed hole's owed volume dropped | FIXED | Occupant pit absorbs the volume and adopts the heap (`holes.rs:104-121`, server). |
| 8 replacement history grows; whole-log clone per version | PARTIAL | Queue fixed (one stamp per edit, `edits.rs:189-195,277-297`). **Still present:** per-version deep clone (`terrain.rs:145-155`) and full-prefix `replaced_since` scan per client tick — carried as M5. |
| 9 whole-log scans per chunk/blow | PARTIAL | Spatial index answers point/box queries (`edits.rs:303-344`, `dug.rs:80-91`). **Still present:** ~6 separate `affecting` calls per `mesh_chunk` and the all-ids fallback for coarse boxes (`edits.rs:308-312`) — carried as M5. |
| 10 `on_ground` stops mid-shaft | FIXED* | Iterates past 3 steps to 30 with a 1e-4 break (`crates/creeer_sim/src/scatter/cells.rs:182-194`). *Residual cap: shafts deeper than ~4.5 m — carried as m6. |
| 11 `min_height` overstates the floor | FIXED | Subtracts every Fbm layer regardless of `land_only` (`elevation.rs:166-180`). |

Nothing is obsolete: every prior item is fixed or partially present as above.

### `docs/audits/bug-hunt/structure-fea.md` (building-relevant items)

The FEA solver itself lives in `creeer_physics` and was **not** re-audited here; the
fix commits for #1–#7 are all ancestors of HEAD (merge `333c2407`). Building-side
items re-verified on this base:

| # | Verdict (building side) | Evidence |
|---|---|---|
| 2 cut pieces keep wrong hulls | FIXED downstream | `assembly.rs:169-174` still emits two half-prisms per element (correct for uncut members); the cut fix clips hulls at the cut plane in physics (`crates/creeer_physics/src/world/apart.rs:165-169` `recut_shapes`, called from server `building_cut.rs:197-199`). Residual recorded in `docs/future-improvements.md:50`. Not re-reported. |
| 5 `JointLaw::equivalent` panics on unvalidated packs | FIXED* | `law.rs:115-147` `physical()` rejects any non-finite/non-positive law; input guards at `law.rs:163-194,292-309`; server drops `problems()`-condemned fasteners at load (`building.rs:103-116`). *Residual validation holes (lashing sides/spread) are in the suspected list, not findings — server mitigations cover them today. |
| 4 refasten drawn joint | FIXED (physics-owned, out of scope) | Per-batch withdrawal present (`fastened.rs:80-87,148`, `nails.rs:66-93`); lateral remainder in `docs/future-improvements.md:112`. Building side (`law.rs`) unaffected. |
| 8 heating fastened joints | SKIPPED by prior audit (unreachable); still latent, still no caller heats a jointed structure. Not a building-crate issue. |
| 1, 3, 6, 7, 9 | Physics/server-owned; fix commits present (`dfd59572`, `9b7a5ef`, `bed7a0c`, `657bb4a`, #9 skipped-unreachable). Not re-audited in this scope. |

---

## Checked and found sound (no findings)

- **Determinism (LAWS 10):** no `HashMap`/`HashSet` iteration feeds output ordering in
  `creeer_building` (none at all) or `creeer_orbit` (none); in `creeer_terrain`,
  `candidates()` sorts/dedups ids (`edits.rs:324-325`), the streamer sorts wanteds
  (`stream.rs:230`), caps/clip use maps only for welding with deterministic insertion
  order, and tile/deposit generation is pure. Orbit RNG is SplitMix64 (integer);
  parallel stability results are collected in body order. (Cross-platform libm is the
  suspected item above.)
- **Poles:** cube-sphere puts ±Y faces at the poles (`cube.rs:29-36`); elevation noise
  is 3D (no lat/lon singularity); `tangent_frame` falls back at the poles
  (`deposits.rs:123-131`); datum axis gradient is handled (`datum.rs:52-57`).
- **Precision at planetary radius:** positions are f64 planet-centred throughout;
  f32 is confined to heights-above-datum (≤ ~10⁴ m sane: ulp ≈ 2 mm at 16 km),
  chunk-local mesh coordinates and chunk density samples (values near the surface are
  small; coarse-chunk values are ≪ their cell size). No f32 in `creeer_orbit`.
  The exception is already covered by M3 (insane heights overflow f32).
- **Datum equipotential and gradient** (`datum.rs:32-64`): Newton converges as
  documented; axis case guarded. Elevation `min_height`/`max_height` bounds sampling
  the model produces (prior #11) hold.
- **Orbit core conservation:** mutual gravity is pairwise equal/opposite in fixed
  order (`majors.rs:65-76`); Radau (IAS15) nodes/coefficients/step control are the
  published scheme (`(ε·7!)^(1/7)` correctly as `(ε·5040)^(1/7)`, `radau/fit.rs:35`);
  elliptic/hyperbolic Kepler paths are sound for moderate arguments; existing tests
  assert energy/momentum conservation (`ephemeris/tests.rs`, `radau/tests.rs`) and pass.
- **Building units:** Johansen/embedment/withdrawal arithmetic, slip-modulus ×1e3
  conversion (`law.rs:244-248`) and soil dimensional consistency (pressure·span = N,
  skin Pa·m², twist N·m/rad) check out for sane inputs; bench `between` constants
  match the server's node-distance definition. No file exceeds 400 lines
  (`radial_pattern.rs` 399 KB-limit is the max); no banned-word identifiers in these
  crates' production code; no `unsafe`.

## Scope covered / not covered

Covered: every non-test `.rs` in the three crates read in full (building 2,526 lines;
terrain incl. `geology/*`; orbit incl. `ephemeris/generate/kepler/radau`), plus named
direct callers: server `posts.rs`, `building.rs` (load + timing), `nailing.rs`,
`commands.rs`/`persist.rs`/`digging.rs`/`holes.rs`/`session.rs` (terrain #1,5,6,7,8
sinks), sim `universe/{step,predict,bodies}.rs` (rails callers), `scatter/cells.rs`
(on_ground), client `planet_view.rs`/`system_view.rs` (chunk-id use), physics
`builder.rs`/`fastened.rs`/`grow.rs`/`apart.rs` (builder-side asserts behind M2/M3).

Not covered: the FEA solver internals in `creeer_physics` (structure-fea's scope;
only its asserts as they receive building inputs); `creeer_fluids` atmosphere physics
and `creeer_sim` sea/river/biome systems (outside the three crates — no such code
exists inside them); `creeer_math::det`/units internals (only their call sites);
all other server/sim/client crates beyond the named callers; shipped-data correctness
(values in `data/*.ron` were sampled, not audited); save/net codecs.

## Open questions for the lead

1. B1's fix shape: should `occupancy()` treat *any* overlapping edit as `Mixed`
   (simpler, possibly more chunk builds near dense edit clusters), or should the
   streamer descend through `!mixed` ancestors that contain an unresolved brush?
   The first is one predicate change; the second touches `visit()`. Either must keep
   the "coarse chunks leave out brushes they cannot resolve" mesh behaviour
   (`edits_tests.rs:142-149`) intact.
2. M6: is there a designed maximum planet radius for terrain streaming? If 1,049 km
   is a real product limit, refuse it at load/planet-build instead of fixing the
   packing; if not, widen the packing. The generated-giant radius range (≤7,000 km)
   suggests the limit will be hit the moment giants get surfaces.
3. M5(a): the edits snapshot clone is on the density hot path for every terrain
   consumer (physics contacts included) — is there an ownership design (e.g.
   `Arc<Edits>` rebuilt incrementally) already planned, or should the fix branch
   choose? It interacts with the thread-local snapshot in `terrain.rs:23-27`.
4. m3/m4 and B3 share a theme — pack ranges validated only for reversal/positivity.
   Is there a shared "finite, sane range" helper the fix branches should converge
   on, or per-file fixes? (T05a owns `rocks.rs`; B3 is `generate/def.rs`.)
5. M1's scan-resolution question: with body motion included in the reject, is the
   16-point scan still adequate for tangential grazes at long steps, or should the
   fix bound the scan by relative speed × dt / threshold-radius?

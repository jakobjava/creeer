# W3-12 `one-aim` — implementation plan

Row: `ARCHITECTURE.md` §5 W3-12 (F11/F14), after W3-9 (parallel W3-10, W3-13). Laws 4, 6, 9, 10, 12.
Line refs at g3 tip `8aff694`; re-grep at start (step 0 — W3-9 changes the tree inputs).

## 1. Goal (3 lines)

One raycaster decides what the crosshair is on — bodies, solid cells, capsules, loose things and
terrain through a single `creeer_sim::aim::cast`, origin explicit, eye-occlusion applied to every
kind on client *and* server. The player-visible change: a tree or stone behind a crate now
correctly names the crate (today the click cuts through it, F11), and the frame aims once instead
of 3–4 times (F14). Same hit points as today on unobstructed aims — bit-exact arithmetic preserved.

## 2. Current code map

The de-facto player raycaster lives in the server crate's client half (`Connection`), not in sim:

| Symbol | Site | Role / callers |
|---|---|---|
| `Connection::aim` / `aim_skipping(origin,dir,length,skip)` | `creeer_server/src/client/aim.rs:122,127-247` | iterates `poses()`; per kind: `Structure`→member capsules (`:145-179`), `Solid`→`solid_ray` (`:184-196`), generic `Shape::ray` with distance prefilter (`:197-228`, cache `reach_of`/`bounding_radius` `:69,94`), terrain `ground_ray` last capped by `within` (`:230-245`). Skips own avatar + `skip` (held load). `seen` = drawn/predicted tick (`:218-221`) |
| `solid_ray(spec,pose,…)` + F10 decoded-body cache | `client/aim_rays.rs:33`; cache keyed by spec bytes in `AimShapes` | decodes+replays spec once per change. **Preserve exactly** (§6) |
| `member_ray` (capsule or oriented rect) | `client/aim_rays.rs:9-31` | built members are capsules round axes (`aim.rs:143-144`) |
| `capsule_ray` (single definition now) | `physics/src/world/ray.rs:109` | callers: `aim_rays.rs:17`, `client/src/people_ground.rs:86` (feet). Physics-internal after this row (ARCH §2) |
| `World::ray` legs/ground | `physics/src/world/ray.rs:~40` | callers `sim/src/character/footprint.rs:67`, `ragdoll.rs:179,197` — **stays physics-internal, untouched** |
| `SolidBody::raycast` | `sim/src/solid/body.rs:46` → `clip.rs:131` cell raycast | the solid-cells test `cast` reuses verbatim |

Client aim assembly (`creeer_client`):

| Symbol | Site | Role |
|---|---|---|
| `planet_aim::target(view,camera)` | `planet_aim.rs:39-119` | camera `aim_skipping` (`:49`) → **loose early-return `:57-74`** → **tree early-return `:82-99`** → eye-occlusion `:100-106` (body path only). F11 = the two early returns |
| `loose_view::aim(things,…)` | `loose_view.rs:149` | own segment maths for scattered things (not bodies until taken/laid) |
| `TreeView::aim` (centreline `segment_hit` over `aim_points`) | `tree_view.rs:221-…` | far/unmaterialised trees; W3-9 plan §4 defers its deletion here if aim-by-body didn't land |
| `mech_aim::{aim_mech, aim_axle, ray_sphere, ray_segment, hit_radius}` | `mech_aim.rs:24,93,220,231,207` | mech-panel picking: spheres/segments round mech parts (not world bodies) |
| `draft_snap::ray_to_segment` + segment distance | `draft_snap.rs:234,221` | LAWS-8 aid snap (closest-point, not hit-cast) — moves home, semantics kept |
| `target()` call sites (F14) | `hud.rs:78`, `sounds.rs:165`, `fastening.rs:93`, `planet_view.rs:326` (click), `inventory_ui.rs`, `build_play_shot.rs:176,316`, `play_bench.rs:169` | 3–4 full-scene casts/frame on top of the click cast |
| blow sound at playback time (F7 residue) | `sounds.rs:165` | recomputes `target()` when the blow sounds; server-side locked `Aim` landed (strike-followups), client sound target did not |

Server judging: `server/reach.rs` — `reached()` checks hands-distance against history + terrain
ray only; **no eye occlusion** (grep: no eye/ray hits). Commands carry `Target{body,at,seen}`
(net `message/command.rs`); the tick-translation exception is `TakeToPlace` (deleted already).

## 3. Steps in order (each commit: `cargo xtask fast` green; bench `fell` at steps 2,4)

0. **Re-baseline.** Grep §2 post-W3-9 (tree aim may already be body-path; loose may have
   changed under W3-5/W3-7). Record current hit points for a fixed aim battery (scripted poses:
   crate, log, tree at 2 heights, loose stone, mech part, terrain) — these are the bit-exact
   regression pins for steps 1–3. ADR addendum to 0046 (Prior work: interaction audit F10/F11/F14,
   arch audit §3.3 raycaster census; decisions D1/D2 below).
1. **`sim::aim::cast` (new module, no caller switched).** Signature (D1): shapes are data the
   caller pre-builds, sim owns only the maths:
   `pub fn cast<'a>(shapes: impl Iterator<Item = CastShape<'a>>, origin, dir, length,
   skip: Option<EntityId>) -> Option<AimHit>` with
   `CastShape::{Hull{entity,shape:&Shape,pose}, Solid{entity,body:&SolidBody,pose},
   Capsule{entity,a,b,radius,rect:Option<(half,Quat)>}, Sphere{entity,c,r}}` and
   `AimHit{entity:Option<EntityId>, point, distance, surface}`. Terrain stays caller-side: a
   `ground: Option<AimHit>` precomputed by the existing `ground_ray`, capped by the best shape
   distance exactly as `aim.rs:230` does today (D1 rationale: terrain is creeer_terrain's, the
   cast must not grow a terrain dep for one march). Total order: nearest distance, ties by
   entity id ascending (stated; replaces map-iteration luck). Unit tests §5a against step-0 pins:
   identical points for Hull/Solid/Capsule cases, using today's code paths as oracle in-test.
2. **Switch the shared cast.** `Connection::aim_skipping` builds `CastShape`s from its caches
   (shape cache `aim.rs:200`, decoded-solid cache F10 — both move with the builder, keyed
   identically) and calls `sim::aim::cast`; `aim` wrapper unchanged. `member_ray`/`solid_ray`
   bodies delete into `cast` (capsule test = `capsule_ray` arithmetic verbatim, rect case =
   today's oriented-box test). `planet_aim`: loose and tree candidates become `CastShape`s
   (loose thing → `Capsule`/`Sphere` per its current segment maths, `loose_view::aim` deleted;
   far tree → capsules along `aim_points` centreline, `segment_hit` maths replaced by the one
   capsule test) so **one** camera cast returns the nearest across all kinds, then the existing
   eye cast (`:100-106`, also `cast`) runs for every kind. F11 dies here. Bench `fell` aim p50
   vs step-0 (budget §6).
3. **Server eye occlusion.** `reach.rs::reached` (and the strike/loose/tree entry checks it
   feeds): after hands-distance passes, cast from the eye (`reach::eye` on the *history*
   avatar, as reach judging already rewinds) over server shapes — `world.bodies` hulls via the
   same `Shape::ray`, `solids.bodies`/`standing` via `SolidBody::raycast`, statics — built per
   judgement into `CastShape`s, skip = the aimed body itself. Blocked ⇒ refuse with the blocker
   named in the note. Hit-point tolerance vs client: replication quantisation may shift client
   shape data; assert §5b within `SAME = 0.05` m (the existing eye slack), not bit-equality,
   and record measured drift. If drift exceeds slack on any battery case, stop and escalate —
   do not widen `SAME` silently (it is the reach tolerance, LAWS 9).
4. **One `Target` per frame (F14) + locked sound (F7).** `PlanetView` caches the frame's
   `Target` at camera update; `hud`/`sounds`/`fastening`/`inventory_ui` read it; the click path
   (`planet_view.rs:326`) recomputes at click time as today. `sounds.rs:165` uses the target
   locked at click (threaded with the swing), so a blow that lands sounds on the struck matter
   even if the crosshair moved. Bench: single `target()` p50 (step 0: 0.19 ms loaded-machine
   figure from the audit — re-measure) × calls/frame drops to 1.
5. **Mech + draft picking onto shared maths.** `mech_aim`: `aim_mech`/`aim_axle` enumerate
   `CastShape::Sphere`/`Capsule` and call `cast` (skip=None, length=∞-equivalent budget);
   `ray_sphere`/`ray_segment` delete. `draft_snap`: `ray_to_segment` + segment-distance move to
   `sim::aim` as `closest_segment` helpers (aid semantics — capture radius, hold-snap — unchanged;
   the *maths* has one home). Client mech/draft logic above the cast untouched.
6. **Close-out.** Delete `aim_rays.rs`, `loose_view::aim`, residual `TreeView::aim` segment maths
   (if step 0 left any), `Connection::aim_skipping`'s per-kind loops. ADR final: tie-break rule,
   terrain-caller decision, measured client/server drift. Bench `fell` + full reach-test battery.

## 4. Deletion list

| Gone | Site | Allowlist |
|---|---|---|
| `aim_rays.rs` (`solid_ray`, `member_ray`) | `server/src/client/aim_rays.rs:9,33` | — |
| per-kind loops in `aim_skipping` | `server/src/client/aim.rs:142-245` | — |
| `loose_view::aim` | `client/src/loose_view.rs:149` | — |
| `TreeView::aim` segment maths (residue) | `client/src/tree_view.rs:221-…` | — |
| `mech_aim::ray_sphere`, `ray_segment` | `client/src/mech_aim.rs:220,231` | — |
| `draft_snap::ray_to_segment` local copy | `client/src/draft_snap.rs:221,234` | — |
| duplicate `target()` call sites | §2 F14 list | — |

Kept on purpose: `capsule_ray`+`World::ray` (physics-internal legs/feet, ARCH §2), F10 solid
cache + shape cache (moved, not deleted), `ground_ray` terrain march (caller-side).

## 5. Tests (physical fact + numbers)

a. **Arithmetic identity.** Step-0 battery: for Hull, Solid (carved log), Capsule-member,
   Sphere, loose-capsule cases, `sim::aim::cast` hit `(t, point)` == legacy path bit-for-bit
   (same fns; assert exact equality, `distance` and each `point` component). Tie case: two
   shapes at equal t → lower entity id wins (D1 rule, asserted).
b. **Occlusion both sides (the row's proof).** Tree/log behind a crate: client `target()` names
   the crate and the server refuses the strike through it (ABSENT before: F11 cuts through);
   unobstructed control hits the tree at the §3a point ±`SAME` (0.05 m). Through a `Game`-
   harness reach test (`Conditions` 100 ms/5% loss, the existing pattern), not only in-process.
c. **Eye-origin honesty.** Overhead-camera pose: camera ray clears a wall the eye ray hits →
   target is the wall-side point (eye cast), from both `cast` origins asserted in-test.
d. **One-per-frame.** Frame harness counts `cast` invocations over a scripted frame
   (hud+sounds+fasten readers): exactly 1 camera cast + 1 click cast on click frames; sound
   target == click-locked target after a mid-swing crosshair move (headless sound test pattern).

## 6. Risks and early detection

- **Bit-exactness (highest):** any reordering of float ops in capsule/hull tests breaks
  client/server aim agreement invisibly. Detect at step 1 with §5a oracle tests *before*
  switching callers; keep legacy fns alive in-test until step 2 lands.
- **Perf:** building `CastShape` vecs per cast could allocate — build on the stack/iterator,
  reuse the existing caches; gate steps 2+4 on bench `fell` aim p50 ≤ step-0 +10%.
- **Server judging cost:** per-strike cast over all bodies is O(nearby) with the existing
  prefilter (`aim.rs:197-213` maths is client/cache-side; server side needs its own bounding
  prefilter — reuse `Shape::bounding_radius`+reach rule, stated in code).
- **Determinism:** tie-break total order (D1) is the only new ordering; server cast iteration
  must be id-sorted (world bodies are index-ordered — assert, don't assume).
- **Save/protocol:** none expected (no wire change; `seen` semantics preserved). If step 0 finds
  `seen` must change, that is a protocol bump — flag in report, don't fold in silently.

## 7. Dependencies on in-flight branches

- **W3-9 `rooted-tree` (must land first):** assumes materialised trees aim as `Kind::Solid`
  bodies (its plan §3 step 6) and `Command::StrikeTree`/`Aim::Tree` are gone; far-tree capsule
  aim is then this branch's only tree residue. If W3-9 instead keeps `TreeView::aim`, step 2
  absorbs it as planned — either way step 0 re-derives the list.
- **W3-10 `beam-cut` (parallel):** built members stay `Kind::Structure` capsules for aim
  (member solids are server-side truth; replicated drawn shapes unchanged) — no conflict; the
  rect-capsule case (`aim_rays.rs:9`) must survive W3-10's hull refresh untouched.
- **W3-13 `hand-feel` (parallel):** owns `steered.rs`/`held.rs` predicted-load skip logic;
  `aim_skipping(skip)` semantics (passing through the held load) cross the border — coordinate
  so `cast`'s `skip` is the one mechanism (today: `planet_aim` load filter `:48`).
- **`agent/w3-stone-chip`:** no aim surface. Assumed merged into g3 before step 0.

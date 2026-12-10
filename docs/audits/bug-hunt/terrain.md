# Bug hunt — terrain

Area: terrain SDF (`creeer_terrain`), the `Edits` brush log, digging (`creeer_sim::dig` +
server `digging`/`holes`), geology/rock catalogues, terrain collision and meshing.
Read-only trace (no compiling, per brief). Findings are new: the known items in
`docs/future-improvements.md`, `LAWS.md`'s known breaches, ADR-0032's Limits (a pit spanning
two grounds; a fill's rounded skin), ADR-0005's ridge/concrete-contact limits, and code
ARCHITECTURE.md §5 wave 3 deletes (trunk statics, duplicate aim paths) are excluded.

Checked and found sound (no finding): datum equipotential and its gradient; cube-sphere
warp/round-trip; tile Catmull-Rom continuity across tiles/faces; exact edit gradients
(`edit_gradient.rs`); `Field` volume measurement vs resampling (`dug_tests.rs`); Surface
Nets + clip + caps closure on real chunks (`caps_tests.rs`, `chunk_tests.rs`); deposit
hashing/caching determinism; `Bulk::merge` mass/composition accounting; edit-log
replication ordering (`session.rs` → `client/apply.rs`) under the reliable channel.

## 1. A fill's rock id is never validated — digging it panics the server — crash, confidence high

- **Where:** `crates/creeer_server/src/world/commands.rs:200-208,231-246` (`check()` tests
  only brush geometry); `crates/creeer_terrain/src/edits.rs:378-382` (`from_bytes` accepts
  any `u16` rock); `crates/creeer_terrain/src/terrain.rs:206-211` (`rock_at` returns it);
  then unchecked indexing at `crates/creeer_server/src/world/digging.rs:93`,
  `crates/creeer_server/src/world/posts.rs:159`, `crates/creeer_client/src/planet_ui.rs:203`.
- **Failure:** a creative client sends `Command::Edit` with `Fill(brush, 9999)`. The brush
  passes `check()`, is appended and replicated to everyone (and saved). The first pick blow
  that lands in the fill, the first post set beside it, or the client probe UI does
  `rocks.rocks[9999]` → panic. On a dedicated server that is a process crash; the invalid
  edit is also persisted, so the world stays poisoned. Should happen: refused at the
  command boundary with the other invalid edits (`world/tests.rs:82-100` already asserts
  that contract for size/malformed bytes).
- **Fix:** in `check()` (and when restoring a save's edits) reject `Edit::Fill(_, rock)`
  with `rock as usize >= geology.rocks.rocks.len()`; belt-and-braces `.get()` at the three
  indexing sites. **Test:** `an_edit_filling_an_unknown_rock_is_refused` — apply
  `Fill(Sphere, u16::MAX)`, assert `Err` and `terrain.edits().len() == 0`.

## 2. `Edits::from_bytes` accepts unbounded brushes — decoding hangs before any validation — crash, confidence high

- **Where:** `crates/creeer_terrain/src/edits.rs:364-377` (finiteness and `radius > 0` only),
  `:209-215` (`push`), `:183-190` (`index_cells` iterates every 16 m cell of the brush
  bounds); caller `crates/creeer_server/src/world/commands.rs:201-207` decodes the whole log
  (pushing each edit into the index) *before* `check()` applies the 10 m/60 m limits.
- **Failure:** a creative client sends `Command::Edit` bytes for a sphere of radius 1e6 m
  (or a crafted save names one): `index_cells` ranges over ~(125000)³ cells, growing the
  index `HashMap` until the process hangs/OOMs — the radius check at `commands.rs:233`
  is never reached. Should happen: clean decode error in milliseconds.
- **Fix:** bound decoding before indexing (radius/span at most what a tool makes:
  10 m / 60 m, cf. `MOST_BRUSH`/`MOST_TUNNEL`; every edit a real game saves is within
  that), and/or make `index_cells` overflow into an always-scanned list instead of
  enumerating cells. **Test:** `a_saved_edit_log_with_an_absurd_brush_is_refused` —
  hand-build bytes with radius 1e9, assert `from_bytes` returns `Err` promptly.

## 3. Geology data loading accepts degenerate values that later panic or silently corrupt rock choice — crash, confidence high

- **Where:** `crates/creeer_terrain/src/geology/data.rs:104-129` (a province list may be
  empty; only an empty *column* is refused), `:130-136` (fold wavelength any length, incl.
  0), `:200-212` (province-noise wavelength and `variation` unchecked);
  `crates/creeer_terrain/src/geology/mod.rs:143-157` (`province_at` defaults to province 0
  when there are none), `:208-214` (`provinces[0]` panics), `:170-203` (`column_rock` with
  `variation = 0` samples noise at ∞/NaN and silently returns the last layer);
  `crates/creeer_terrain/src/geology/rocks.rs:146-152` (mineral *density* unchecked —
  only hardness is — so `composition()` at `:259-290` can divide by a zero/negative solid
  density); deposit `size`/`thickness` may be 0 (`data.rs:163-167`), making radii 0 and
  `hit()` divide by them (`deposits.rs:78-82`).
- **Failure:** a mod pack with `provinces: []` passes `creeer_tools validate`
  (`content::validate` only loads the planet) and the game loads — then the first
  `rock_at`/mesh build panics. On the client the panic is in a streamer worker
  (`stream.rs:373-374` builds via `mesh_chunk` → `Bands::rock` → `Geology::sample`), which
  kills the worker and leaves the chunk in `taken` forever: terrain streaming stalls and
  each further worker dies the same way. The `variation = 0` / zero-wavelength variants
  don't crash; they quietly make every point the bottom layer (or a fixed sub-cover layer).
- **Fix:** refuse at build: non-empty provinces, `variation > 0`, positive noise/fold
  wavelengths, mineral density > 0 (finite), deposit size/thickness upper bounds > 0 —
  the same style as the existing column/hardness checks. **Test:**
  `degenerate_geology_is_refused_at_load` — `provinces: []` (and `variation: "0 m"`) must
  make `GeologyDef::build`/`Planet::load` return `Err`, not a usable planet.

## 4. The terrain streamer loses edits applied while a chunk is being built — mesh permanently disagrees with collision — desync, confidence high

- **Where:** `crates/creeer_terrain/src/stream.rs:189-216` (results inserted with
  `stale: false`, unconditionally), `:265-272` (a stale chunk already in flight is not
  re-queued), `:373-374` (worker decides occupancy, then builds); invalidation happens
  just before, at `crates/creeer_client/src/planet_view.rs:212-220`; the build itself
  re-reads the edit log repeatedly (`crates/creeer_terrain/src/terrain.rs:241-261`,
  `crates/creeer_terrain/src/chunk.rs:285-289`, `crates/creeer_terrain/src/bands.rs:52`),
  so one mesh can also mix pre- and post-edit data.
- **Failure:** a worker starts chunk K (occupancy sampled as `Air`, or a surface chunk
  rebuild queued by an earlier edit). While it builds, the main thread applies a fill/dig
  edit in K and calls `invalidate_edit`. If K had no entry yet nothing is marked; if it
  did, `visit` sees it in flight and does not re-queue. The worker's result — sampled
  before, or torn across, the edit — is then inserted with `stale: false`. For the
  `Air` case the entry is `mixed: false`, `visit` returns "complete" forever and touches
  `used` every frame, so the chunk is never evicted or rebuilt: a solid fill mound you
  collide with but cannot see (or a dug hole still drawn filled). (`GroundCover` already
  avoids exactly this with a generation epoch, `ground_cover.rs:148-155`; the streamer
  has none.)
- **Fix:** stamp each take/build with `Terrain`'s edits version (add an accessor for
  `edits_version`, `terrain.rs:36`); on insert, if the version moved during the build,
  insert with `stale: true` instead of `false`. **Test:**
  `a_chunk_built_across_an_edit_is_built_again` (`stream_tests.rs`) — a build closure that
  applies an edit to the terrain mid-build; after settling, assert the chunk was rebuilt
  and its data reflects the edit.

## 5. Digging exactly where the last dent was centred silently digs nothing — wrong physics, confidence medium

- **Where:** `crates/creeer_server/src/world/digging.rs:85-91` (`inside = at - up·0.02`,
  then `rock_at(inside)`); at a dent's centre the edited gradient is zero
  (`crates/creeer_terrain/src/edit_gradient.rs:51-53`), so `up` falls back to radial and
  the probe point is still inside the dent's brush → `rock_at` returns `None` → early
  return, no heap, no note. Caller: `crates/creeer_server/src/world/strikes.rs:205-221`
  lands the blow at the aim point captured for the swing.
- **Failure:** two players strike the same soil spot with swings landing in the same tick
  (or any caller reusing a just-dug surface point): the first blow cuts a dent of radius
  ~8 cm (> 2 cm), the second blow arrives at the dent's centre in mid-air and does
  nothing — no volume, no wear, no feedback — though the tool is swinging into the ground
  below it. Should happen: the blow finds the ground under the aim point and digs it.
  (The server's own tests call `w.dig(ada, at, ..)` repeatedly at one point,
  `digging_tests.rs:227,302` — after the first call those are no-ops, so they pass
  vacuously for volume.)
- **Fix:** if the surface point is in air (`density(at) > 0`), first march/project down
  to the surface (e.g. along `-up` with `ground_ray`), then probe 2 cm into rock.
  **Test:** `digging_the_same_point_twice_digs_twice` — two `w.dig` calls at one soil
  surface point; assert the pit volume and heap mass both increase on the second call.

## 6. Dug ore grade is sampled with full soil cover, ignoring the slope cover `rock_at` used — wrong physics, confidence medium

- **Where:** `crates/creeer_server/src/world/digging.rs:173-177` grades with
  `geology.sample_at(..)` (always cover 1.0, `geology/mod.rs:226-230`), while the rock
  whose density paid for the heap came from `Terrain::rock_at`
  (`terrain.rs:210-220`), which scales soil by `cover_on_slope`. `sample()` suppresses
  deposits wherever the column rock is the top layer (`geology/mod.rs:212-218`).
- **Failure:** on a steep (>25–40°) slope a shallow deposit vein is exposed bedrock:
  `rock_at(2 cm in)` returns the deposit rock, so heap mass is paid at ore density, but
  `sample_at` at 2 cm depth is still inside the (full-thickness) soil column, finds no
  deposit, and the grade defaults to 1.0. Digging the core of the vein (local grade 2)
  yields average-grade ore; digging its rim (grade 0.2) yields five times the valuable
  mineral actually there — element mass created from nothing (LAWS 3), total mass intact.
- **Fix:** grade with the same sample `rock_at` made — have `rock_at` return the
  `GeoSample` (or recompute cover from `natural_slope` in `dug()`). **Test:**
  `grade_matches_the_rock_actually_dug_on_a_steep_outcrop` — at a point where
  `rock_at` gives a deposit rock but `sample_at` gives soil, assert the heap composition
  equals `composition(rock, hit.grade)`, not grade 1.

## 7. A maxed-out hole's owed volume is dropped when its floor spot is already taken — wrong physics, confidence medium

- **Where:** `crates/creeer_server/src/world/holes.rs:92-101` —
  `pits.entry(spot(floor)).or_insert(next)` discards `next` (and its heap pointer) if a
  pit already occupies the floor cell.
- **Failure:** two neighbouring spots both dug to the widest brush (0.6 m) whose floor
  points (1.6 m below their centres) land in the same 0.5 m ledger cell: the second
  transition's `owed` volume (the last blow's worth beyond the max brush, up to a few
  litres) is neither cut from the terrain nor carried in any ledger — the heap already
  handed out that mass, so ground and heap both hold it (LAWS 3), and the save loses
  track of it too (`persist.rs:155-159` only saves existing pits' `owed`).
- **Fix:** merge instead of discarding: `entry(..).and_modify(|p| p.volume += owed)`,
  adopting the heap if the occupant has none. **Test:**
  `a_maxed_hole_passes_its_owed_volume_to_an_occupied_floor_spot` — pre-seed a pit at the
  floor spot, dig a hole to max, assert heap mass == density × (cut + Σ owed).

## 8. The replaced-edit history grows forever, and every edit version clones the whole edit log — leak, confidence high

- **Where:** `crates/creeer_terrain/src/edits.rs:170-175,235` (`replaced` is pushed on
  every `replace` — i.e. every dig blow — and never pruned; the design constraint is the
  per-session cursor at `crates/creeer_server/src/session.rs:230-237`);
  `crates/creeer_terrain/src/terrain.rs:145-147` (the snapshot refresh deep-clones log +
  spatial index + `replaced` on the first density call after each version bump).
- **Failure:** a long session digging one hole appended 10⁶ entries (8 MB) to the server
  terrain, to every client mirror (`client/apply.rs:47-59` replaces in both), and every
  snapshot clone and save clone (`persist.rs:124`) copies all of it. Combined with the
  per-version clone of the index, the cost of one blow grows with the total number of
  blows ever landed, not the size of the world — a slow quadratic leak under LAWS 11
  (the 10 000-blow test already clones a 10 000-entry history per blow).
- **Fix:** keep replaced-tracking out of `Edits` (e.g. a per-edit generation `Vec<u32>`
  sized by the log, sessions remembering the generation they last sent), and/or prune the
  queue when every session cursor has passed it. **Test:**
  `replacing_one_edit_many_times_keeps_its_history_bounded` — 100 000 `replace(0, ..)`
  calls; assert the retained history does not grow per call.

## 9. Meshing and digging scan the whole edit log per chunk/blow — perf, confidence high

- **Where:** `crates/creeer_terrain/src/edits.rs:245-257` (`affecting` is a full-log scan
  despite the spatial index existing for point queries), called ~7 times per chunk build
  (`terrain.rs:234,242,250-252,274`; `chunk.rs:229,278,285-289`; `bands.rs:52`);
  `crates/creeer_terrain/src/dug.rs:78-86` (full scan per blow);
  `crates/creeer_server/src/world/digging.rs:204-213` (`spot_of` scans every pit per
  blow); `crates/creeer_server/src/world/holes.rs:110-121` (`last_near` scans the log
  tail per blow).
- **Failure:** nothing ever compacts the log — one edit per 0.5 m dig spot, forever — so
  building a chunk far from any edit still costs O(total edits), seven times over, and a
  blow costs O(edits + pits). A mature world (10⁵ edits from seasons of digging/creative
  tunnels) pays milliseconds per chunk and per blow in pure log scanning, on the tick and
  frame budgets (LAWS 11), even though almost every edit is kilometres away.
- **Fix:** answer `affecting` from the spatial index for chunk-sized boxes (with a short
  always-scanned list for very large brushes), memoise one chunk's edit list across its
  sub-builders under one edits-version snapshot, and index `spot_of` by the hole brushes'
  cells. **Test:** `mesh_chunk_cost_does_not_grow_with_far_edits` (ignored timing test,
  in the style of `chunk_tests::print_chunk_costs`) — mesh one surface chunk with 0 vs
  50 000 far-away edits; assert the costs are comparable.

## 10. `on_ground` stops mid-air inside a dug shaft — minor, confidence high

- **Where:** `crates/creeer_sim/src/scatter/cells.rs:174-182` (three Newton steps of size
  `density` along the ray); caller `place()` at `:139-141` for scatter (and tree bases,
  `trees/place.rs:72`).
- **Failure:** along the axis of a shaft capsule (radius 0.15 m, depth 1 m — the standard
  post hole) the edited density is the constant brush radius, so each step only advances
  0.15 m; three steps stop 0.55 m above the floor. A stone (or tree base) whose direction
  falls in a freshly dug shaft is placed floating in mid-air instead of on the shaft
  floor (or rejected). Should happen: iterate to `|density| < tol` (with a bracketed
  march like `ground_ray`) so the point lands on the surface.
- **Fix:** loop until the density is ~0 or an iteration cap scaled to the depth (or march
  down in bounded steps as `ground_under` does with 30). **Test:**
  `on_ground_reaches_a_dug_shafts_floor` — capsule shaft r=0.15/depth 1 at the test
  point; assert `terrain.density(on_ground(..)).abs() < 1e-3`.

## 11. `Elevation::min_height` can overstate the lowest height — occupancy culls real surface — minor, confidence medium

- **Where:** `crates/creeer_terrain/src/elevation.rs:166-176` (only non-`land_only` Fbm
  amplitudes are subtracted; a `land_only` Fbm layer still goes negative wherever the
  base curve is above −50 m, where its weight ramps in); consumer
  `crates/creeer_terrain/src/chunk.rs:237-242,264-270` (`far < polar + min_height − margin`
  → `Occupancy::Rock`, never meshed).
- **Failure:** on a shipped planet the curve bottom (−2000…−3400 m) hides this. On a
  data-pack planet whose curve bottom is, say, −100 m with a 500 m `land_only` Fbm layer,
  real valleys reach ≈ −450 m while `min_height()` claims −100 m; chunks in those valleys
  are classified solid rock, `mesh_chunk` returns `None`, and the player walks on
  collidable but invisible ground. `max_height` (which counts every layer) is safe; only
  the minimum is wrong.
- **Fix:** subtract every Fbm amplitude in `min_height` (conservative, like `max_height`).
  **Test:** `min_height_bounds_every_height_the_model_produces` — build an `Elevation`
  with curve bottom −100 m and a 500 m land-only Fbm layer; assert
  `min_height() <= -400.0` (or that sampled heights over the sphere are all ≥ it).

## Verification

Independent re-trace of every finding (callers, upstream guards, existing tests), read-only,
no compiling. All eleven are real, but several are narrower than the report states (noted in
the table): #5 needs a stale aim point, #6 a shallow deposit in the scaled-soil depth band on
a slope, #7 two maxed holes whose floor points share a 0.5 m cell, #10 a scatter/tree draw
falling inside a shaft, and #11 a data-pack planet (the shipped planets are safe). None is
already listed in `docs/future-improvements.md`, the other audits, or LAWS.md's breaches.

| Finding | Verdict | Reason (one line, with file:line) |
|---|---|---|
| 1 | CONFIRMED | Creative `Command::Edit` reaches `apply` from the network (`server.rs:258-267`, creative gate only `commands.rs:40-42`); `check()` (`commands.rs:231-246`) tests brush geometry only, `Edits::from_bytes` accepts any u16 rock (`edits.rs:378-382`), `rock_at` returns it (`terrain.rs:206-211`), and digging/posts/probe index it unchecked (`digging.rs:93`, `posts.rs:159`, `planet_ui.rs:203`); the edit is also saved (`persist.rs:124`). |
| 2 | CONFIRMED | `from_bytes` checks only finiteness and `radius > 0` then `push`es (`edits.rs:364-382`), and `push` enumerates every 16 m index cell of the brush bounds (`edits.rs:183-190,209-215`) — all before the 10 m/60 m `check()` in the caller (`commands.rs:201-207`); the same decode path serves crafted saves (`save.rs:303-304`). |
| 3 | CONFIRMED | `GeologyDef::build` never requires non-empty provinces (only a non-empty column, `data.rs:104-129`), folds (`data.rs:130-136`), province-noise wavelength and `variation` (`data.rs:200-212`) are unchecked, mineral density is unchecked (`rocks.rs:146-152`); empty provinces then panic at `provinces[province]` (`geology/mod.rs:145,171`), `variation = 0` makes every sub-cover layer's thickness NaN so `column_rock` falls through to the bottom layer (`geology/mod.rs:170-202`), and zero deposit radii make `hit()` divide by zero into inf/NaN so the deposit never hits (`deposits.rs:78-82`); `Planet::load` succeeds, so `creeer_tools validate` passes it (`content.rs:238-251`). |
| 4 | CONFIRMED | Worker result is inserted `stale: false` unconditionally (`stream.rs:207-215`); `visit` will not re-queue an in-flight chunk (`stream.rs:263-272`) and treats `!mixed` as complete forever (`stream.rs:273-275`); invalidation happens on the main thread before the update that inserts the result (`planet_view.rs:212-220`), while occupancy and the mesh are sampled before (worker, `stream.rs:373-374`) and re-read repeatedly during the build (`chunk.rs:285-289`, `bands.rs:52`, `levels.rs:41`), so an edit applied mid-build is lost or torn into the mesh; `GroundCover`'s epoch check (`ground_cover.rs:148-155`) is exactly the missing guard. |
| 5 | CONFIRMED | `dig()` probes 2 cm along the (zero, hence radial-fallback) gradient from the aim point and returns early when `rock_at` finds air (`digging.rs:85-91`); at a dent's centre — the pit's centre is the first blow's aim point (`digging.rs:191`, `holes.rs:15-18`) — the edited gradient is zero (`edit_gradient.rs:48-53`), so the probe stays inside a dent wider than 2 cm and nothing is dug. Reachable when a swing's stored aim (`strikes.rs:72,195,221`, rechecked only for reach at `strikes.rs:207`) was captured before another blow cut the dent; a fresh sequential aim at the dent's new surface works (cf. `digging_tests.rs:37-55`), so single-player re-aiming is unaffected. |
| 6 | CONFIRMED | The rock paid for comes from `rock_at` with slope-scaled cover (`terrain.rs:210-220`), but the grade is recomputed with `sample_at` at full cover 1.0 (`digging.rs:173-177`, `geology/mod.rs:227-230`); where depth lies between the scaled and full soil thickness (`geology/mod.rs:183-186`) the full-cover sample is still in the top layer and suppresses the deposit (`geology/mod.rs:212-218`), so grade defaults to 1.0 while heap density/composition use the deposit rock. Needs a shallow deposit reaching that band on a 25°+ slope (home's placer/laterite depths, `data/planets/home_geology.ron:117-140`). |
| 7 | CONFIRMED | At max brush the pit is removed and its owed volume is offered via `entry(spot(floor)).or_insert(next)`, silently discarding `next` and its heap pointer when a pit already occupies the floor cell (`holes.rs:92-101`; owed = volume − took, `digging.rs:52-58,71-73`); the heap was already laid before the cut (`digging.rs:190-200`), `grown_for` returns the cap when capacity falls short (`dug.rs:151-153`), and saves record only surviving pits' owed (`persist.rs:155-159`). Occupant floor pits persist indefinitely (no expiry), and neighbouring maxed holes can land their floor points in one 0.5 m cell — rare, but constructible with continuous aim points. |
| 8 | CONFIRMED | `replaced` is pushed on every `replace` and never pruned (`edits.rs:170-175,235`); the per-session cursor only slices it (`session.rs:230-237`); every dig blow replaces its spot's brush (`holes.rs:76-77`); the client's mirror replaces likewise (`client/apply.rs:47-55`); and the snapshot refresh deep-clones log + index + `replaced` once per version bump (`terrain.rs:141-148`). Cost per blow therefore grows with total blows and retained history — the 10,000-blow test already clones a 10,000-entry history per blow. |
| 9 | CONFIRMED | `affecting` is a full-log scan despite the point-query index existing (`edits.rs:245-257`), called about seven times per chunk build (occupancy `chunk.rs:229`, sample `chunk.rs:278`, both level fields `levels.rs:41,166`, bands `bands.rs:52`, sky-view gate and scan `terrain.rs:234,274`); digging re-scans the log per blow (`dug.rs:80-86`), every pit per blow (`digging.rs:204-213`), and the log tail after the spot's edit per cut (`holes.rs:110-121`); nothing compacts the log. |
| 10 | CONFIRMED | `on_ground` takes exactly three Newton steps of size `density` (`cells.rs:176-182`); along a 0.15 m-radius shaft capsule (`holes.rs:19-23`, `digging.rs:23,26`) the density is the constant brush radius, so three steps stop 0.45 m down, about 0.7 m above the capsule's floor at 1.15 m; neither the stone caller (`scatter.rs:108-133`) nor the tree caller (`trees/place.rs:72-86`) rechecks the density. Narrow: the draw direction must fall within the shaft (and if the cell's mid direction does, the whole cell is instead emptied by the `rock_at` gate at `scatter.rs:89-93`). |
| 11 | CONFIRMED | `min_height` subtracts only non-`land_only` Fbm amplitudes (`elevation.rs:166-176`), but a land-only Fbm still contributes wherever the base curve is above −50 m, with weight ramping in over −50…50 m (`elevation.rs:130-148`), so on a shallow-curve pack it can push real heights far below the claimed bound; `occupancy` then culls those chunks as solid rock, never meshed (`chunk.rs:237-242`). Shipped planets are safe (home curve bottom −3400 m at `data/planets/home.ron:21-29`, its land-only layer is Ridged, hence ≥ 0, at `data/planets/home.ron:33-38`); the bounds test covers only home (`tests.rs:73-80`). |

### CONFIRMED, ranked by what a player would notice first

1. **#2 — server hangs/OOMs on one tiny edit packet.** A single creative `Command::Edit`
   with a huge brush freezes the decode enumerating index cells before any size check;
   everyone loses the server at once, no second action needed.
2. **#1 — invalid fill rock panics the server, and the poisoned edit is saved.** The first
   dig, post or probe touching the fill crashes the process; reloading the save keeps the
   bad rock id, so the world stays armed.
3. **#4 — terrain you collide with but cannot see (or a hole still drawn filled).** Ordinary
   gameplay in a newly streamed area: dig/fill while its chunk is building and the stale
   result is kept `stale: false` permanently while cached — mesh and collision disagree in
   plain sight, with no error.
4. **#3 — a mod pack with degenerate geology loads, then panics on the first terrain sample.**
   Empty `provinces` kills the meshing worker (chunk stuck in `taken` forever, then each
   next worker), and the server equivalent crashes outright; the zero-wavelength /
   zero-variation variants silently flatten provinces and layers instead.
5. **#5 — a blow landing exactly on the previous dent's centre does nothing.** Two players
   swinging at the same spot (aims captured before the first dent): the second blow finds
   air 2 cm below the old surface point and silently digs nothing — no heap, no wear, no note.
6. **#8 — blow cost grows quadratically over a long session.** The never-pruned replacement
   history is deep-cloned with the whole log and index after every edit version, on server
   and every client mirror; after 10⁵–10⁶ blows each blow pays for all previous blows.
7. **#9 — every chunk build and blow scans the entire edit log, ~7× per chunk.** In a mature
   world, building a chunk kilometres from any edit still costs O(total edits) repeatedly,
   taxing the tick and frame budgets (LAWS 11) while exploring new ground.
8. **#6 — ore grade is wrong on steep outcrops.** Digging a shallow deposit exposed on a
   >25° slope pays heap mass at ore density but composition at grade 1.0 instead of the local
   grade — visible only in the heap's composition (rich cores underpaid, rims overpaid).
9. **#7 — a maxed hole's last owed litres vanish from the ledger.** When two neighbouring
   holes bottom out in the same 0.5 m cell, the second transition's uncut volume is dropped:
   ground and heap both keep the mass (LAWS 3), invisibly, until the same ground is dug again.
10. **#10 — a stone or tree base floats mid-shaft.** A scatter/tree draw falling inside a
    freshly dug 0.15 m post hole stops 0.45 m down instead of reaching the floor; the stone
    then falls in when materialised, a tree stands rooted on air — rare alignment, minor.
11. **#11 — whole valleys invisible on a shallow-curve custom planet.** Needs a data-pack
    planet whose curve bottom is within a few hundred metres of datum plus a land-only Fbm
    layer; `min_height` then overstates the floor and occupancy culls real surface chunks
    (collidable, unmeshed). Shipped planets unaffected.

## Fixes (agent/fix-terrain, 2026-12-10)

FIXED e88d0cb — #1 invalid fill rock refused at the command boundary and dropped on save
load; `rock_at`/bands never hand a bogus rock id to a caller (`.get()` at dig/post/probe).
FIXED e18ce04 — #2 absurd brushes refused at decode (`MAX_BRUSH_RADIUS`/`MAX_TUNNEL_LENGTH`,
shared with the server check) and indexing never enumerates unbounded cells (wide list).
FIXED c18ca2f — #3 degenerate geology refused at load: no provinces, zero variation /
province-noise / fold wavelengths, zero-size deposits, zero-density minerals.
FIXED da9fb95 — #4 builds stamped with the edits version at take; a result built across
an edit arrives stale and is rebuilt.
FIXED 79b454e — #5 a blow arriving in mid-air over a fresh dent projects to the ground
under its aim point and digs it.
FIXED dc55c7a — #6 dug grade is the deposit hit of the same slope-scaled sample that paid
for the rock (`Terrain::rock_deposit`).
FIXED 24f2be1 — #7 a maxed hole merges its owed volume (and heap, if the occupant has
none) into the pit occupying its floor spot.
FIXED 565cec4 — #8 replacement history is one stamp per edit (sequence + per-edit
`replaced_at`), not a queue per blow; sessions resend by sequence cursor.
FIXED c7f6d8b — #9 `affecting`, dug fields, `last_near` and `spot_of` answer from spatial
indexes (candidates/box cells, pit brush cells), not whole-log scans.
FIXED 6228566, refined abc8afb — #10 `on_ground` iterates on past the usual three Newton
steps only when still off the surface (converged placements stay bit-identical).
FIXED 7a037f3 — #11 `min_height` subtracts every fractal layer's amplitude, land-only
included, like `max_height`.

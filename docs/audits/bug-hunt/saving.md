# Bug hunt — saving (`creeer_sim::save`, `save/*`, fixtures, server save assembly)

Scope per brief: `crates/creeer_sim/src/save.rs` and `save/*`, the fixtures and migration,
and the server's save assembly (`crates/creeer_server/src/world/persist.rs` and the
`to_save`/`from_save` helpers), **except solid shapes** (being rewritten; the known
unsaved-`SolidBody` loss in `docs/future-improvements.md` and ARCHITECTURE §4 is not repeated).
Also not repeated, because already known or scheduled: `Person.hurt`, `blade_turned`,
`Trees.debarked`, looks and `wields` not saved, cuts/work under way not saved
(ADR-0033:180), held loads let go on load (tested, `carry_tests`), and the missing
v12–v15 fixtures (ARCHITECTURE §4).

## 1. Mech parts mounted on a parked body are deleted on the next tick — wrong physics, high confidence

- **Where:** `crates/creeer_server/src/world/mech.rs:201-202` (`mech_before` builds
  `ids_present` from `self.ids` only, then `retain_hosts`), called every step
  (`world/step.rs:17`); `crates/creeer_sim/src/mech_world/solver.rs:262-274`
  (`retain_hosts` removes parts whose host is "gone", cascading to axle children);
  parking in `world/regions.rs:84-118` knows nothing about mech hosts (it spares only
  ragdoll islands, line 87).
- **Failure:** mount a winch/axle on a crate or post (`MountHost::Entity(e)`), walk away
  until the resting island parks — or simply save while the host is parked and reload
  (`persist.rs:41-53` restores it into `parked`, `persist.rs:80-91` restores the parts).
  Next tick `mech_before` sees the host id absent from `ids` (parked bodies are removed
  from `ids`/`players`) and permanently deletes the part and its children. The machine
  vanishes; an autosave after that loses it for good. It should stay (its host exists,
  parked) and resume when the island returns.
- **Fix sketch:** make the existence test include parked and returning ids
  (`is_parked`), or retain islands containing a mech host in `park()` like ragdolls.
- **Test:** `a_mech_mounted_on_a_parked_body_survives_a_step` — mount a winch on a crate,
  park the crate via `regions(&[far])`, step, assert the part is still in `mech.world`
  (and the same through `to_save`/`from_save` with the host parked).

## 2. Loaded (and unparked) avatars lose their surroundings sparing; saved water shifts onto them — desync, high confidence

- **Where:** sparing is only set when an avatar body is first added
  (`crates/creeer_server/src/world.rs:239-242`); `from_save` restores bodies directly
  and never re-spares (`world/persist.rs:27-34`), and `put_back` doesn't spare either
  (`world/regions.rs:75-81`). On the first step, `Surroundings::meet`
  (`crates/creeer_sim/src/surroundings.rs:83-109`) therefore creates air/sea surfaces
  for the avatar and zips the restored `SURR` water onto floaters in body order —
  including the avatar's, which the writer excluded.
- **Failure:** save a world (avatar plus a floating crate with moving water), load it,
  step. The avatar now takes wind drag and buoyancy the client prediction never applies
  (the reason for sparing at `world.rs:241`), so the server avatar drifts/rubber-bands
  against its prediction; the crate gets the *next* floater's added water (or none),
  and re-saving emits a different, longer `SURR`. The same happens without any save
  when an offline player's parked avatar is unparked on return. Should: a loaded or
  unparked avatar is spared exactly as a freshly added one, and water round-trips
  bit-for-bit (LAWS 10).
- **Fix sketch:** in `from_save`, spare the index of every entity with a player; in
  `put_back`, spare when `tag.player.is_some()` (parked avatars are covered by the tag).
- **Test:** `a_loaded_avatar_is_spared_the_wind_and_keeps_its_floaters_water` — sea
  world, avatar + floater with water; save/load/step both copies 60 ticks; assert
  `loaded.world.to_bytes() == original.world.to_bytes()` and water lengths unchanged.

## 3. `next_laid` is rebuilt from surviving laid items only, so a taken laid id is reissued — desync (ghost items), high confidence

- **Where:** `crates/creeer_server/src/world/persist.rs:62-65` derives
  `next_laid` from `save.items.laid` alone; ids are handed out as `LAID | next_laid`
  (`world/laid.rs:42-43`); a pickup only logs `taken` when the id is newly inserted
  (`world/loose.rs:146-152`); clients remove a laid item only on `Taken`
  (`crates/creeer_server/src/client/held.rs:97-107`).
- **Failure:** lay three small items (ids `LAID|0,1,2` — this happens automatically when
  small item bodies come to rest), pick up the last one, save and reload. `next_laid`
  reloads as 2, so the next laid item reuses `LAID|2`, which is already in the saved
  `taken` set. Picking *that* item up never appends to `taken`, so no `Taken` message
  is ever sent: clients keep drawing and aiming at a stone the server says is gone
  ("taken" on pickup) until they reconnect. Should: laid ids are never reissued
  (the counter is monotonic, `laid.rs:36-40`).
- **Fix sketch:** take the max over laid **and** taken ids carrying the `LAID` bit in
  `from_save` (or save `next_laid` in `ITEM` with a version bump — the max-scan is
  migration-free).
- **Test:** `a_laid_id_taken_before_a_save_is_not_reissued_after_it` — lay two items,
  take the second, save/load, lay a third; assert its id is not in `taken_set`, and
  that picking it up appends it to `taken_since(0)`.

## 4. A `MACH` section with wrong-length stocks panics the server on load instead of being refused — crash, high confidence

- **Where:** `crates/creeer_sim/src/save/machines.rs:73-121` decodes with no length or
  finiteness checks and ignores `kind` semantics; restore indexes blindly:
  `crates/creeer_sim/src/powerhouse/machine.rs:70-87` (`amounts[0]`, `amounts[9]`,
  `amounts[2..5]`) via `crates/creeer_sim/src/abstraction/snapshot.rs:80-81`, and
  `crates/creeer_sim/src/abstraction/probe.rs:170-185` (`rates[k]`, `trends[k]`,
  `self.ids[k]`, `end[k]`). Assembly: `world/persist.rs:92-95` — also
  `m.id + 1` overflows at `u32::MAX`, and every machine is restored as a `Powerhouse`
  whatever `kind` the save names (`world/machines.rs:56-69`).
- **Failure:** a damaged, hand-edited, or future-shaped save whose `amounts` has fewer
  than 10 numbers (or stretch `rates`/`trends` longer than the powerhouse's stocks)
  passes `Save::from_bytes` and then **panics inside `ServerWorld::from_save`**,
  contradicting ADR-0008 ("refused with where, never a crash"). The same path is what
  an older save hits if the powerhouse ever gains or loses a stock. Should: `Damaged`
  at decode time.
- **Fix sketch:** validate in `machines_from` (amounts/rates/trends/scale lengths
  against the powerhouse's, `kind == "powerhouse"`, finite — see finding 5), and use
  `saturating_add` for `next_machine`.
- **Test:** `a_machine_with_short_amounts_is_refused_not_a_panic` — build a `Save`
  with `amounts: vec![]` (and a stretch with 99 rates); assert `Save::from_bytes`
  returns `Err(Damaged(_))` and `from_save` is never reached.

## 5. `MACH`, `SURR`, `PARK` and `AGES` accept non-finite floats that every other section refuses — crash/wrong physics, medium confidence

- **Where:** `r.f64()` instead of `r.finite()` at `save/machines.rs:27,79,87,89,101`,
  `save.rs:333` (SURR water), `save/park.rs:41` (parked water), and
  `crates/creeer_sim/src/ageing.rs:97-104` (`Weathering::read`, used by `save/ages.rs`).
  Contrast `people.rs:43`, `pits.rs:28-29`, `mech.rs` and `trees.rs`, which all use
  `finite()`; the codec's `Decode for f64` also refuses non-finite (`codec/impls.rs:13-17`).
- **Failure:** a bit-flipped or crafted save with `NaN`/`∞` in a machine stock, a
  floater's added water, or a weathering rate loads "successfully": `NaN` spreads into
  tank heads/reactor temperature or buoyancy on the next steps, and the resulting world
  may then fail its own finite checks on the *next* load, bricking the save. Should:
  `Damaged` at decode, like the neighbouring sections.
- **Fix sketch:** switch those readers to `finite()` (`Item::Made.hold` at
  `items/codec.rs:192` is deliberately exempt — an unbounded joint may be infinite).
- **Test:** `nan_in_a_machine_stock_or_a_floaters_water_is_damaged` — flip a stock/water
  word to a NaN bit pattern in an otherwise valid save; assert `Err(Damaged(_))`.

## 6. Cross-section entity references are validated for `ENTS`/`PARK`/`PEOP.parts` but not for the other sections — minor, medium confidence

- **Where:** `save.rs:314-328` checks live+parked ids are unique and below `next_id`,
  and `save.rs:354-360` checks a fallen person's parts are live — but `ITEM`
  (`save/items.rs:77-85` checks ordering only), `BILT` (`save/built.rs:27-36`, no
  checks at all), `AGES`, `PEOP` ids, `TREE` part/buck/limbing/hinged ids and mech
  hosts are never checked against the entity set or `next_id`. Assembly inserts them
  blindly (`world/persist.rs:38-73`): duplicate `BILT` records silently last-win in the
  `BTreeMap`, ghost items/built/ages for non-existent entities persist and are re-saved
  forever, and an id `>= next_id` is handed out again to the next real body, overwriting
  the ghost.
- **Failure:** needs a damaged/crafted save (the writer never produces these), but the
  loader's contract (ADR-0008: "indices in range") is only half kept, and the failure
  mode is silent wrong state rather than `Damaged`. Should: any section naming an
  entity outside live∪parked, or duplicate ids within a section, is `Damaged`.
- **Fix sketch:** one `live_or_parked(id)` check per section in `from_sections`,
  reusing the sorted id list already built at `save.rs:321-324`.
- **Test:** `an_item_body_for_no_entity_is_damaged` — take `scene()`, set an
  `items.bodies` id to `next_id` (and separately duplicate a `built` id); assert
  `Err(Damaged(_))` for both.

## 7. `SavedTrees::is_empty` and `SavedMech::is_empty` omit fields, so whole sections can be dropped on save — minor (perf/data), medium confidence

- **Where:** `crates/creeer_sim/src/save/trees.rs:31-39` ignores `hinged`, `bucks`,
  `limbing` and `edits`; `crates/creeer_sim/src/save/mech.rs:24-26` ignores
  `next_id`/`next_belt`/`revision`. `Save::to_bytes` gates both the section count and
  the section itself on these predicates (`save.rs:165-176,214-225`).
- **Failure:** live, `bucks`/`limbing`/`hinged` imply a part exists, but `edits` does
  not: dig a hole, walk away until the tree cells are evicted and the trunk tail empties
  (`world/trees.rs:169-173`), and the world saves with no `TREE` section. On load
  `trees.edits` resets to 0 (`world/trees.rs:354-355`), so the first step re-processes
  **every terrain edit ever made** through `remake_edited_cells`
  (`world/trees.rs:108-131`) — a load-time hitch that grows with the world's digging
  history. Likewise a fully dismantled drivetrain saves no `MECH`, resetting its id
  counters and revision to 0. Should: `is_empty` covers every field the section writes.
- **Fix sketch:** add the missing fields to both predicates (no format change: the
  sections already encode them).
- **Test:** `a_trees_section_with_only_edits_seen_round_trips` — `SavedTrees { edits: 7,
  ..Default::default() }` (and a `SavedMech { next_id: 9, revision: 41, .. }`) survives
  `to_bytes`/`from_bytes` unchanged; today both come back empty/default.

## 8. Deadwood flags are not saved, so weathered branches change colour on load — minor, high confidence

- **Where:** `crates/creeer_server/src/world/items.rs:41-43` (`deadwood`,
  `deadwood_laid`) has no counterpart in `SavedItems` (`save/items.rs:11-22`) and is
  not restored in `world/persist.rs:54-69`. The flag is purely the weathered-bark
  colour: bodies via `world/loose.rs:15-25`, laid items via `world/laid.rs:86-96`.
- **Failure:** pick up a weathered deadwood branch (or let one be laid), save, load —
  it is drawn in fresh wood colour, and the scatter's grey branch it came from is drawn
  correctly again only because that path re-derives the flag. A visible pop (LAWS 4:
  moving between representations must be invisible). Should: colour survives the load.
- **Fix sketch:** add the two id sets to `ITEM` (or derive laid deadwood from the item:
  a branch-shaped rod that came from the scatter — simplest is saving the sets).
- **Test:** `a_deadwood_branch_keeps_its_colour_through_a_save` — rouse a branch,
  save/load, assert `item_colour(id)` is still `timber_weathered`.

## 9. The world's wind is not saved — minor, medium confidence

- **Where:** `sky.wind` (`crates/creeer_sim/src/surroundings.rs:44-50`, set by command
  at `crates/creeer_server/src/world/mech.rs:188` and `set_wind` at `mech.rs:328-331`)
  has no field in `Save`; `from_save` builds fresh `Surroundings::of(...)` with wind
  `ZERO`.
- **Failure:** set a wind (creative command/bench), autosave, restart — the air is calm
  again, and every wind-driven machine and drifting body changes behaviour with no
  explanation. Should: wind is world state and round-trips like the water beside it.
- **Fix sketch:** three `f64`s in `META` (bump `VERSION`, or an optional section to
  stay migration-free).
- **Test:** `the_wind_survives_a_save` — `set_wind(east * 7)`, save/load, assert the
  loaded world's wind equals it.

## 10. The fallen-persons check on load is quadratic in entity count — perf, medium confidence

- **Where:** `crates/creeer_sim/src/save.rs:354-360`: `live` is a linear
  `entities.iter().any(...)` per person-part, i.e. O(people × 15 × entities) on every
  load, over a list the same function has already sorted at lines 321-324.
- **Failure:** with ~10⁵ entities (the stress scene's scale) and even a handful of
  fallen people, loading does ~10⁷–10⁸ string-free comparisons for a check that is
  already almost free with the sorted ids the function just built. Only load time is
  affected. Should: binary search (or a `HashSet` built once).
- **Fix sketch:** reuse the sorted `ids` vec with `binary_search`, keeping the
  "segments must be live, not parked" distinction with a second sorted list.
- **Test:** `the_persons_check_does_not_scan_entities_per_part` — a scene with many
  entities and a fallen person still loads as `Damaged` when a part id is wrong
  (behaviour identical, just no longer O(n) per part).

## 11. `write_save` renames without `fsync`, so a power loss can still zero the save — minor, medium confidence

- **Where:** `crates/creeer_server/src/host.rs:23-29`: write `.part`, then `rename`.
  The doc comment promises "a crash while saving leaves the last save as it was"
  (ADR-0008:65) — true for a process crash, not for an OS crash/power loss, where the
  rename can persist without the file's data.
- **Failure:** machine loses power during the rename window: the new path exists but
  the bytes never reached disk — the previous good save is gone and the new one reads
  as damaged. Autosave every 60 s keeps this window in regular reach. Should: sync the
  file before the rename (and the directory after, where the platform allows).
- **Fix sketch:** `sync_all()` on the `.part` file before `rename`; best-effort
  directory sync after.
- **Test:** not unit-testable without fault injection; assert by inspection that the
  write path calls `sync_all` before `rename` (e.g. a test double/`#[cfg(test)]` hook
  recording call order in `write_save`).

## Checked and found sound (no findings)

- Section framing: writer count and reader skip-unknown (`save.rs:165-225,276-297`),
  trailing-byte `end()` checks in every section reader, `Reader::count` bounds before
  allocation (`crates/creeer_math/src/codec.rs:287-293`), version `> VERSION` refused.
- Determinism of assembly order: every map assembled in `to_save` is a `BTreeMap`
  (`ages`, `items.bodies/pockets`, `trees.*`, `built`, mech `parts/belts`), matching
  the strict-order checks in `ages_from`/`items_from`.
- `PARK` round-trip (island flattening order, body-count agreement, ragdoll-never-parked
  invariant at `world/regions.rs:87`), `PITS` owed-volume accounting across restore
  (`world/holes.rs:44-48`), `PEOP` health clamping on restore, mech id counters raised
  past restored ids (`mech_world/persist.rs:37-38`), machines joined before save
  (`host.rs:42-45`), and the v1–v11/v16 fixtures pinned by `save/decoded.rs`.
- No `f32` anywhere in the sim save format; all saved floats are `f64` bit-for-bit.

## Verification

Each finding re-traced through callers, guards and assembly. Verdicts:
CONFIRMED = reachable from game state (a crafted/damaged save file counts where the
load path is the reachable entry — ADR-0008:63 promises such files are refused, never
crash); UNREACHABLE = wrong in isolation but guarded upstream; WRONG = misreads the
code; KNOWN = already in `docs/audits/*`, `docs/future-improvements.md` or LAWS.md.

| Finding | Verdict | Reason (one line) |
|---|---|---|
| 1. Mech parts on parked hosts deleted | CONFIRMED | `mech_before` retains over live `self.ids` only (`world/mech.rs:201-202`), `park()` spares only ragdolls (`world/regions.rs:87`), `retain_hosts` deletes and cascades (`mech_world/solver.rs:262-274`); `regions` runs before `step` (`server.rs:163-164`). Also `mech.md:20-31`, verified there (`mech.md:299`). |
| 2. Loaded/unparked avatars lose sparing; SURR shifts | CONFIRMED | Sparing set only at first add (`world.rs:239-242`); `from_save` (`world/persist.rs:34`) and `put_back` (`world/regions.rs:75-81`) never re-spare, so `meet()` creates avatar surfaces and zips restored water onto floaters in body order (`surroundings.rs:83-107`) — water shifts when the avatar precedes floaters, and re-saved `SURR` changes length either way. |
| 3. `next_laid` reissues a taken id (ghost items) | CONFIRMED | Counter rebuilt from surviving `laid` only (`world/persist.rs:62-65`); reissued id is already in `taken_set`, so pickup's insert-gated `taken.push` never fires (`world/loose.rs:146-152`) and clients only remove laid items on `Taken` (`client/held.rs:97-102`). |
| 4. Short `MACH` stocks panic on load | CONFIRMED (crafted/damaged save) | `machines_from` does no length/kind/finite checks (`save/machines.rs:73-121`); restore indexes `amounts[0..9]` (`powerhouse/machine.rs:70-87` via `abstraction/snapshot.rs:81`) and stretch `rates[k]`/`ids[k]`/`end[k]` (`abstraction/probe.rs:170-185`) during `from_save` (`world/persist.rs:92-95`), with no `catch_unwind` in the host load path (`host.rs:52-64`) — breaches ADR-0008:63. |
| 5. Non-finite accepted by `MACH`/`SURR`/`PARK`/`AGES` | CONFIRMED (crafted/damaged save) | `r.f64()` not `r.finite()` at `save/machines.rs:27,79,87,89,101`, `save.rs:333`, `save/park.rs:41`, `ageing.rs:97-104` (via `save/ages.rs:27`), unlike `people.rs:43`, `pits.rs:28-29`, `mech.rs`, `trees.rs`; NaN/∞ then writes into tank heads, moles, floater added mass and weathering rates. The "bricks the next load" step is a *may*, not shown. |
| 6. Cross-section entity references unvalidated | CONFIRMED (crafted/damaged save, minor) | Only live+parked uniqueness/`next_id` (`save.rs:321-328`) and person parts (`save.rs:354-360`) are checked; `ITEM` checks ordering only (`save/items.rs:77-85`), `BILT` nothing (`save/built.rs:27-36`), `AGES` ordering only (`save/ages.rs:30-34`), `PEOP` ids (`save/people.rs:37-52`), `TREE` part ids and mech hosts unchecked, and assembly inserts blindly (`world/persist.rs:38-73`) — ghosts persist/re-save and duplicate `BILT` silently last-wins. Exception: a ghost mech host self-heals, since `retain_hosts` deletes the part next tick (`mech_world/solver.rs:262-274`). |
| 7. `is_empty` omits fields; sections dropped | CONFIRMED (narrow path) | `SavedTrees::is_empty` omits `edits` (`save/trees.rs:31-39`) and `SavedMech::is_empty` omits counters/revision (`save/mech.rs:24-26`), gating sections at `save.rs:165-176,214-225`. The `edits` loss needs every checked field zero — reachable on an empty/paused server after `lay_trunks` evicts cells (`world/trees.rs:144-172`) before the 60 s autosave (`main.rs:155-157`), then the first step re-scans the whole edit log (`world/trees.rs:108-131`); with a player present, cells keep the section alive. Mech counter reset after dismantling everything is real but near-invisible (revision mismatch just forces one resync, `session.rs:369-374`). |
| 8. Deadwood flags not saved (colour pop) | CONFIRMED | `deadwood`/`deadwood_laid` (`world/items.rs:41-43`) have no counterpart in `SavedItems` (`save/items.rs:13-22`) and are not restored (`world/persist.rs:54-69`); the flag is purely the weathered-bark colour (`world/loose.rs:15-25`, `world/laid.rs:86-96`), so a roused or laid deadwood branch changes colour on load. |
| 9. Wind not saved | CONFIRMED (debug/creative-set wind only) | `sky.wind` (`aero.rs:33-34`) is zeroed by `Surroundings::of` (`surroundings.rs:49`, via `world.rs:127-128`) and `Save` has no wind field; it is settable today only via the debug slider/`SetWind` (`world/mech.rs:183-191`, `planet_ui.rs:125-132`), `bridge_site`, and showcases, and is replicated in `MechNetState` (`world/mech.rs:387-392`) — reload silently calms it. |
| 10. Fallen-persons check quadratic | WRONG (as quantified) | The scan is over `entities`, the live list only (`save.rs:307-316`, `355-356`); the stress scene's 100,000 bodies are parked, with ~400 live (`lod_bench.rs:128,136-140`), so the claimed 10⁷–10⁸ comparisons at that scale do not occur. A linear scan over live entities remains, but people ≤ avatars × ≤15 parts. |
| 11. `write_save` renames without `fsync` | CONFIRMED (minor, platform-dependent) | `host.rs:23-29` writes `.part` then renames with no `sync_all` anywhere in `crates/`; process-crash safety holds (the `host.rs:18-19` claim), power-loss safety does not on filesystems that persist rename before data. Autosave every 60 s (`main.rs:155-157`) keeps the window in regular reach. |

Not KNOWN: none of findings 2–11 appears in `docs/future-improvements.md`, the
LAWS.md known breaches (`LAWS.md:163-172`), or earlier audits (the excluded
`SolidBody`/looks/`hurt`/`debarked` items in the scope note above are separate).
Finding 1 is duplicated as `docs/audits/bug-hunt/mech.md` finding 1 (verified
there). Finding 2's *policy* is contested by ADR-0023:27 (avatars should feel air
and sea, prediction included); the confirmed defect is the inconsistency itself —
loaded/unparked avatars are treated unlike fresh ones, and `SURR` does not
round-trip bit-for-bit (LAWS 10) — whichever treatment is chosen must match.

### Confirmed, ranked by what a player notices first

1. **#1 — machines vanish when their host parks.** Ordinary play (mount a winch,
   walk away); the part and its axle children are deleted next tick and the next
   autosave cements the loss.
2. **#2 — loaded avatar unsparred, water shifted.** Every sea-world load: server
   avatar drifts/rubber-bands against prediction, floaters get the wrong added
   water, and re-saving emits a different `SURR`.
3. **#3 — ghost laid items after save/load.** Ordinary pickup → save → reload →
   lay → pickup: existing clients keep drawing and aiming at a stone the server
   says is gone, until they reconnect.
4. **#4 — crafted/damaged `MACH` panics the server on load** (needs a crafted
   file; contradicts ADR-0008's "refused, never a crash").
5. **#5 — non-finite floats accepted** from `MACH`/`SURR`/`PARK`/`AGES`:
   silent NaN spread into physics (needs a damaged/crafted file).
6. **#6 — unvalidated cross-references**: ghost items/built/ages/people/tree
   parts persist and re-save forever; duplicate `BILT` silently last-wins
   (needs a damaged/crafted file).
7. **#7 — dropped `TREE` section**: load-time hitch re-scanning every terrain
   edit (empty-server autosave path); mech counters/revision reset is
   near-invisible.
8. **#8 — deadwood colour pop** on save/load (cosmetic, common).
9. **#9 — set wind forgotten on reload** (only debug/creative-set wind exists
   today).
10. **#11 — no `fsync` before rename**: only a power loss inside the rename
    window can zero the newest save.

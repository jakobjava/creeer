# Bug hunt — drafting (pen-and-paper pad, staked outlines, jig snap)

Read-only review of `crates/creeer_building/src/draft.rs` (+ starters/tests),
`crates/creeer_client/src/draft_ui/*`, `draft_site.rs`, `draft_snap.rs`, and the
callers `holding.rs` / `held_load.rs` / `app/planet.rs`. No code was compiled or edited.

Checked and excluded as already known: the server has no draft code at all and a
stake is not replicated or saved in `.creeer` (ADR-0044 "Limits" states this
plainly; snapping only changes the owner's own `Hold` target, which the server's
existing hands law clamps and grips, so no matter is created or desynced).
The Carve pattern having no consumer is review L2 (`review-7571bdc-a5c339e.md:658`).

Checked sound (no finding): `WorldSlot` frame handedness for all three planes
(`draft_tests` right-handedness test holds by construction); `point_to_seg3`;
`aligned_turn`'s 8 candidates; sheet-index accesses in the pad (all are behind
`DraftPad::window`'s `clamp_sheet()` in the current call order, and an empty
loaded folio recovers there); determinism (BTreeMap iteration in
`slot_filled_in`, sheet-order slot pools with first-wins ties, `det::` trig,
no HashMap/time in the maths); no `unsafe`.

## 1. Overhang flush-end choice flips: the guided centre is not a fixed point — wrong physics, confidence: high

- Where: `crates/creeer_client/src/draft_snap.rs:136-146` (`snap_centre`), called every frame via `guided` at `draft_snap.rs:67-73` from capture and the engaged path (`:87-88`, `:127-129`); caller `holding.rs:365-376`.
- Failure scenario: carry a timber 0.6 m longer than its slot (the intended "sawn flush" use). `snap_centre` shifts the target centre by `+diff/2` if that centre is nearer the slot start, else `-diff/2`. But the guided centre itself at `centre + diff/2` is nearer the slot *end* — feeding it back reverses the shift. In play the reference point is the aim/hold centre (`holding.rs:366`), so aiming at the slot centre (the natural ray-capture aim) and jittering across the midpoint makes the target jump the full overhang (0.6 m) between flush-at-start and flush-at-end; the hands slide the part back and forth along the slot. What should happen: the flush end chosen on capture is remembered while engaged (a jig seat does not change its mind mid-travel).
- Fix sketch: store the chosen end/sign in the engaged state (set at capture, cleared on release), pass it to `snap_centre` instead of rederiving it from the current centre each frame. Test: `snap_hold_overhang_target_is_idempotent` — engage a 3.6 m part in a 3.0 m slot, call `snap_hold` again with `centre` = the previously returned centre, assert the returned centre is unchanged (fails today: it flips by 0.6 m).

## 2. `slot_filled_in` ignores Solid/Tree bodies and judges loose bodies by centre distance only — wrong physics, confidence: high

- Where: `crates/creeer_client/src/draft_snap.rs:174-219` (Body branch `:189-193`, Structure branch `:194-214`, `_ => {}` at `:215`); consumers `draft_snap.rs:66` (`free()` gating capture/engagement) and `draft_site.rs:208` (green "built" colour).
- Failure scenario: (a) a `Kind::Solid` or `Kind::Tree` part lying flush in a slot never counts as filling it — the slot stays white and the jig will guide the next part into the same space. (b) A loose `Kind::Body` counts as filling if its frame origin is within 0.12 m of the slot centre, whatever its length/orientation: a 0.3 m offcut standing at the centre of a 3 m stringer slot blocks the jig for the real stringer. (c) Conversely a correctly seated long part (centre shifted `diff/2` by `snap_centre`, or a tapered hull whose AABB centre differs from its centroid-origin pose by >0.12 m — `held_load::bounds` exists precisely because origin ≠ centre) never reads as filled. What should happen: occupancy judged on the shape's extent along the slot (as the Structure branch roughly does), for every kind that can lie in a slot.
- Fix sketch: compute each candidate body's shape centre (`bounds`-style) and long-axis extent; filled iff centre near the segment *and* axis aligned *and* extent overlaps most of the slot; handle `Solid`/`Tree` via their bounds. Test: `a_solid_part_in_the_slot_fills_it` (Solid at slot centre ⇒ `slot_filled_in == true`); `a_short_crossed_body_at_the_centre_does_not_fill` (0.3 m body across the slot ⇒ false); `an_overhanging_part_seated_flush_fills` (centre offset 0.3 m along axis ⇒ true).

## 3. Non-finite and absurd drafting values are accepted everywhere: inf typed lengths, NaN/negative RON members — wrong physics, confidence: high

- Where: typed length parsed at `crates/creeer_client/src/draft_ui/canvas.rs:91`, applied uncritically at `crates/creeer_client/src/draft_ui/tools.rs:182-192` (`l > 0.01` passes `inf`); creation at `canvas.rs:171-188` (only gate `r > 0.01`, which `inf` passes); load path `crates/creeer_building/src/draft.rs:280-282` (`from_ron` = bare `ron::from_str`, no validation); `world_slots` length filter at `draft.rs:216` (`len < 1e-4` is false for NaN).
- Failure scenario: type `inf` (Rust's `f64` parser accepts it) as the exact length, draw a member: preview/member endpoints go infinite/NaN, the member is pushed and saved to RON. Thereafter it cannot be erased by hand — `hit_member` (`tools.rs:197-209`) requires `d <= 0.5*width + tol`, false for NaN distances/limits — and `world_slots` turns it into a NaN-centre/NaN-turn slot drawn every frame. Same for a shared/hand-edited `drawings/*.ron` containing `NaN`/`inf` coordinates or negative width/radius: `world_slots` clamps width for display (`draft.rs:236-237`) so the member still stakes, but `hit_member` uses the raw negative width, so it can never be hit with the eraser. Only Clear Page/undo can remove it.
- Fix sketch: validate at the boundaries — typed length must be finite and in a sane range (e.g. `0.01..=100` m); `Folio::from_ron` rejects (or drops) sheets/members/guides with non-finite coordinates, non-positive width/thickness/radius, or absurd lengths/offsets. Test: `snap_point_rejects_an_infinite_typed_length` (result stays finite); `from_ron_rejects_a_nan_member` (`Err`); `hit_member_finds_a_loaded_negative_width_member` or its rejection at load.

## 4. Engaged slot IDs are raw sheet/member indices and go stale when the folio is edited while staked — wrong physics, confidence: high

- Where: IDs stored at `crates/creeer_client/src/draft_site.rs:41-46`; resolved by index search at `crates/creeer_client/src/draft_snap.rs:75-80`; mutations that shift indices (`crates/creeer_client/src/draft_ui/mod.rs:190-205` delete, `canvas.rs:140-151` erase, `bars.rs:267-279` clear/tear page, undo/redo/load in `mod.rs:103-188`) never clear `Drafting.engaged` (only load-change/brace/fine and `clear_stake` do).
- Failure scenario: engage member 5 of a sheet, open the pad, erase member 2 (or undo a drawing step). Every later member shifts down one index, so `(sheet, 5)` now denotes the former member 6: `snap_hold` finds it and guides/yaws the held part into the *neighbouring* member (release checks use the new slot, so a nearby neighbour silently adopts the engagement). Tearing/deleting sheets likewise shifts sheet indices under a staked filter. What should happen: any folio mutation that can renumber members/sheets drops the engagement (and the staked filter is re-clamped, not silently reinterpreted).
- Fix sketch: give `DraftPad` a revision counter bumped by every folio mutation; `Drafting` clears `engaged`/`highlighted` when the revision changes under a stake (or snapshot the folio into `StakedFolio` at pin time). Test: `editing_the_folio_releases_the_engagement` — engage (0,5), delete member 0 through the pad, assert `engaged == None` and the next `snap_hold` does not return the shifted member's pose.

## 5. Pinning a stake uses last frame's preview, which is only refreshed while walking — minor, confidence: high

- Where: pin at `crates/creeer_client/src/draft_site.rs:134-146` uses cached `stake_preview`; preview refreshed only in `Drafting::update` (`draft_site.rs:172-177`), which `app/planet.rs:116-136` calls only in the walking branch; the tape measure by contrast re-aims at click time (`crates/creeer_client/src/measure.rs:53-57`).
- Failure scenario: (a) stake in fly/walk-or-fly mode: `update` never runs, so the preview is frozen from before the toggle (or `None`), and clicking pins that stale origin — or nothing at all, while still swallowing the click. (b) Scroll to rotate/lift and click within the same frame batch: the pin uses the pre-scroll preview. (c) `toggle_pad` (`draft_site.rs:64-69`) stops staking without clearing `stake_preview`, so a later stake can pin a previous session's preview before its first refresh. What the player sees (the drawn preview) and where the folio lands can disagree by metres/degrees.
- Fix sketch: recompute the aim + horizon frame inside `click` at current camera/yaw/lift (as `MeasureTape::click` does), and call `draft.update` in the fly branch too (or clear the preview whenever staking stops). Test: `a_stake_click_pins_the_current_aim_not_the_cached_preview` — set a preview, move the aim, click, assert the staked origin matches the new aim; and a fly-mode `update` refreshes `stake_preview`.

## 6. Stake yaw is relative to the live camera forward, and yaw/lift leak across stakes — minor, confidence: high

- Where: `crates/creeer_client/src/draft_site.rs:173-176` rebuilds the frame from `camera.forward()` plus `stake_yaw` every frame; `horizon_frame` at `:288-297`; `stake_yaw`/`stake_lift` are only ever written in `wheel` (`:120-131`) — never reset on pin/cancel/toggle.
- Failure scenario: scroll +45° to orient the folio, then pan the view 20° to check alignment: the preview rotates the extra 20° (the scroll was an offset from wherever the camera points *now*), so the pinned orientation is not the one the player dialled in. Near-vertical aim is worse: the projected-forward base direction spins wildly and degenerates to `any_orthonormal_vector()` looking straight down. Separately, a +4 m lift dialled in for a deck survives pinning/clearing, so the next stake session starts floating until the player notices. What should happen: scroll sets an absolute folio yaw (captured once staking starts); lift/yaw reset (or are shown) per stake.
- Fix sketch: on entering staking, capture the absolute yaw from the first preview; apply wheel deltas to that; reset `stake_yaw`/`stake_lift` on pin and cancel. Test: `panning_does_not_rotate_a_stake_preview` — update twice at the same aim point with different camera forwards after scrolling, assert identical slot axes; `pinning_resets_stake_lift_and_yaw`.

## 7. Reach is gated on the slot centre at capture but not at all while engaged — wrong physics, confidence: medium

- Where: capture filter `crates/creeer_client/src/draft_snap.rs:104` ((slot centre − eye) ≤ `reach::PLACING`); engaged path `draft_snap.rs:75-95` has no reach term; server consequence at `crates/creeer_server/src/world/hands.rs:290-294` (grip target clamped to placing reach, turn untouched).
- Failure scenario: (a) a 6 m slot: standing at its near end with the part beside the near segment (well within hand reach) never captures, because the slot *centre* is 3 m from the eyes. (b) Once engaged, walk/step away while still aiming back along the ray: `near` stays true via the ray term (`draft_snap.rs:85-86`), the guide keeps emitting the distant slot pose; the server clamps the grip point but still applies the slot's turn, so the carried part twists toward an unreachable slot's orientation from metres away. What should happen: one reach law — capture and engagement both keyed to the guided target (or segment) being within placing reach, with hysteresis.
- Fix sketch: replace the centre test with distance from eye to the guided centre (or segment); add the same test (with margin) to the engaged release. Test: `a_long_slot_captures_at_its_near_end` (eye at one end of a 6 m slot, part at the near segment ⇒ captured); `walking_away_releases_the_guide` (engaged, then eye 4 m away still aiming ⇒ `engaged == None`).

## 8. The jig never compares cross-sections: any aligned part captures any slot — wrong physics, confidence: high

- Where: `guide_shape` returns only (centre, long axis, length) at `crates/creeer_client/src/held_load.rs:120-126`, discarding the other two half-extents from `bounds`; capture at `crates/creeer_client/src/draft_snap.rs:102-126` checks only axis alignment and distances; `WorldSlot.half` y/z and `part_name` are never read in `draft_snap.rs`.
- Failure scenario: carry a 300×300 mm sill past the 150×75 mm stringer slot, axis aligned, part centre within 0.45 m of the segment (or aim at the slot): the jig engages and the hands drive the sill's centreline into the stringer seat, where it physically cannot seat (section 4× too large) — it strains against neighbours already built in adjacent slots instead of simply not engaging. Length mismatch is handled deliberately (overhang/shortfall at `draft_snap.rs:133-146`), but section mismatch has no such story. What should happen: a jig for a 75 mm seat refuses a 300 mm beam.
- Fix sketch: return the part's full half-extents from `guide_shape`; capture only if the section matches the slot's (either roll orientation) within a tolerance of a few mm. Test: `a_sill_does_not_capture_a_stringer_slot` (300 mm square part aimed dead-on at the starter stringer slot ⇒ `None`, `engaged == None`); matching 150×75 part still captures.

## 9. Ray capture misses collinear slots and ignores occlusion — minor, confidence: medium

- Where: `ray_to_segment` parallel branch at `crates/creeer_client/src/draft_snap.rs:247-252`; capture test at `:111-113`; `snap_hold` has the `Connection` but never calls `connection.aim` for occlusion.
- Failure scenario: (a) sight along a slot from its own end — the natural way to check a stringer line: ray and segment are parallel, `denom ≈ 0`, the code returns `ray_t = 0`, and `by_ray` requires `ray_t > 0.15`, so a dead-on collinear aim never captures by ray (e.g. origin `(−3,0,0)`, dir `+X`, segment `(0,0,0)..(2,0,0)`: true distance 0 at `ray_t=3`, code returns distance 3). (b) A slot behind a wall/crate/tree within 2.5 m of the eye captures through the obstacle, since the segment test is purely geometric; the hands then pull the part into the obstruction. What should happen: parallel-overlap closest points computed properly, and the ray first-hit (already available) must not be closer than the slot.
- Fix sketch: in the parallel case project both segment ends onto the ray and clamp the overlap interval; reject capture when `connection.aim(ray_origin, ray_dir, ray_t)` hits something nearer. Test: `ray_to_segment_collinear_overlap` (case above ⇒ `(3.0, _, ~0)`); `a_slot_behind_a_wall_does_not_capture` (body between camera and slot ⇒ `None`).

## 10. Cross-reference ticks: near-plane tips land at the segment midpoint, and half-extents are swapped — minor, confidence: high

- Where: `crates/creeer_building/src/draft.rs:302-335` — margin skip `:316-319`, fallback midpoint `:323-325`, halves `:328-329`; drawn at `crates/creeer_client/src/draft_ui/draw.rs:223-249`; used as snap targets at `crates/creeer_client/src/draft_ui/tools.rs:126-130`.
- Failure scenario: (a) a diagonal brace on another sheet ending 1 cm short of the active sheet's plane (both signed distances same sign, tip inside the margin): the tick is placed at the projected *midpoint* of the whole member instead of near its tip — decimetres off for a diagonal — and cursor snapping inherits the error. (b) The tick box sizes are systematically swapped for perpendicular sheets: a handrail post (width 0.10 in X, thickness 0.075 in Z) crossing the Deck Plan should draw `half_u=0.050, half_v=0.0375`; the code emits the reverse (`draft.rs:328-329` assigns thickness to `half_u`, width to `half_v` regardless of the planes involved) — likewise deck boards crossing a Side sheet. Zero-length members (reachable via loaded RON) also emit ticks. What should happen: tick at the crossing/nearest point with the member's true footprint extents on the target plane.
- Fix sketch: clamp the segment parameter to the crossing (or nearest endpoint) for near-plane members; compute `half_u`/`half_v` from the member box axes projected onto the target plane's axes; skip degenerate members. Test: `cross_ref_at_a_near_miss_tip_and_with_true_extents` — post ending 1 cm below the deck plane ⇒ tick at the post's `(u,v)`; starter footbridge post on `Deck Plan` ⇒ `half_u≈0.05, half_v≈0.0375` (today reversed).

## 11. Pad hover is O(n²) per frame and nothing caps folio size — perf, confidence: medium

- Where: `segment_intersections` at `crates/creeer_client/src/draft_ui/tools.rs:244-264`, called from `snap_point` (`:150-152`) on every hover frame via `crates/creeer_client/src/draft_ui/canvas.rs:93-104`; `cross_references` recomputed per frame at `canvas.rs:46`; `world_slots` clones every `part_name` per call (`crates/creeer_building/src/draft.rs:242`) and is rebuilt per frame by both `draw_world` and `snap_hold`; no cap on sheets/members in `from_ron` (`draft.rs:280-282`) or on creation (`canvas.rs:165-215`, a Ring click adds up to 64 members).
- Failure scenario: a large folio (a few thousand members — reachable by drawing, or instantly by loading a shared `drawings/*.ron`) makes simply hovering the open pad cost ~n²/2 intersection tests plus allocations per frame at 60 Hz, and the staked-guide path rebuilds all slots plus `slot_filled_in`'s slots×entities scan every walking frame. The pad freezes long before the physics does. What should happen: intersections/cross-refs/slots cached against a folio revision and rebuilt on mutation only; loaded folios bounded.
- Fix sketch: revision-keyed caches for intersections, cross-references and world slots (invalidated in `push_undo`/mutators); sane caps (with a status message) on load and creation. Test: `snap_point_on_a_large_sheet_is_not_quadratic_per_frame` — 2 000-member sheet, second and subsequent `snap_point` calls reuse the cached intersections (assert via a call counter or a time bound); `loading_an_oversized_folio_is_rejected_or_clamped`.

## 12. Guide-shape decoding replays the whole solid spec every frame while carrying it — perf, confidence: medium

- Where: `crates/creeer_client/src/holding.rs:357-363` calls `guide_shape` every frame (unbraced, not fine) whenever a draft object exists — *before* `snap_hold` checks whether anything is staked; `crates/creeer_client/src/held_load.rs:101-107` decodes the `SolidSpec` and replays all cuts (`SolidBody::from_spec`) to get bounds; `guide_shape` at `:120-126`.
- Failure scenario: carry a heavily cut solid (e.g. a log with hundreds of cuts) anywhere in walking mode, nothing staked: every frame replays the full cut log and rebuilds cells just to learn the part's long axis/length, 60 times a second. The drawn-load path has the same per-frame `bounds` call for solids (unlike hulls, which go through the `shared_points` fingerprint cache at `held_load.rs:48-71`). What should happen: guide shape (and bounds) cached per entity + spec fingerprint, and not computed at all when no folio is staked.
- Fix sketch: gate `guide_shape` on `draft.staked.is_some()` in `holding.rs`; cache solid bounds by (entity, spec hash) like `shared_points`. Test: `guide_shape_for_a_solid_is_cached` (second call does not re-decode — assert via an instrumented counter or a 500-cut solid bench bound); `no_guide_shape_computed_when_nothing_is_staked`.

## 13. Page-slip edits (name, plane, offset) bypass undo and don't clear redo — minor, confidence: high

- Where: `crates/creeer_client/src/draft_ui/bars.rs:234-253` mutates `sheet.name`, `sheet.plane` and `sheet.offset` directly in the widgets; every other folio mutation snapshots first (`push_undo` at `bars.rs:255-279`, `mod.rs:95-101`).
- Failure scenario: change a Side sheet's plane to Top in the Page slip: its members' `(u,v)` are instantly reinterpreted on a different plane (and the numeric offset changes meaning), staked slots teleport — and Ctrl+Z does not reliably restore it (there is no snapshot; undo jumps to whatever member-edit snapshot happens to be on the stack, also discarding unrelated later edits). Symmetrically, rename a sheet after an undo: the redo stack is not cleared, so Ctrl+Y silently overwrites the rename with the pre-rename snapshot. What should happen: every folio mutation is one undo step and clears redo.
- Fix sketch: snapshot once when a Page-slip editing session first changes anything (or on each widget `changed()`), like the other mutators. Test: `changing_sheet_plane_is_undoable` — apply a plane change through the editing path, `do_undo`, assert the original plane/members/offsets are back; `a_sheet_edit_clears_redo`.

## 14. Sanitised save filenames collide silently; saves are non-atomic — minor, confidence: high

- Where: `crates/creeer_client/src/draft_ui/mod.rs:150-170` (`save_folio` writes `drawings/{sanitise(name)}.ron` with `std::fs::write`) and `sanitise_name` at `:270-281`.
- Failure scenario: name one folio "Bridge!" and another "Bridge?" — both sanitise to `Bridge_`, and the second save overwrites the first with only a cheerful "Saved …" status; the only copy of the first design is gone. A crash/power loss mid-`fs::write` truncates the target file in place, after which the folio fails to load entirely (no temp-file rename, no backup). What should happen: a name that maps onto a different existing folio is refused or made distinct; writes are temp-file + rename.
- Fix sketch: on save, if the target file exists and its stored folio name differs, report the collision instead of overwriting; write to a temp name in the same directory and rename over the target. Test: `saving_a_colliding_name_does_not_overwrite` — save "Bridge!", then save "Bridge?" with different content, assert the first file's content is intact (and a status/error explains); `a_failed_save_leaves_the_previous_file_intact`.

## 15. Changing Carve symmetry corrupts the drawn sector points — minor, confidence: medium

- Where: symmetry stepper at `crates/creeer_client/src/draft_ui/bars.rs:89-96` sets only `carve_pattern.symmetry`; `add_radial_point`/`full_contour` at `crates/creeer_building/src/carve_pattern.rs:125-180` assume `sector_points` are canonical for the *current* fold (`θ ∈ [0, TAU/symmetry)`).
- Failure scenario: draw points at 12× (all within a 30° sector), then step symmetry up to 36×: old points are never re-canonicalised, so `full_contour` replicates a 30°-wide doodle every 10° — overlapping, self-intersecting teeth. Step down to 6× instead and the copies are 60° apart with 30° gaps chorded straight across. The boundary dedup in `add_radial_point` (`:136-144`) also misses the wrap: a point just past the sector boundary is not recognised as replacing one just before it, leaving duplicate near-boundary vertices. (The pattern still has no consumer — known, review L2 — but the paper drawing itself becomes nonsense the moment the fold is touched after drawing.)
- Fix sketch: re-canonicalise/filter `sector_points` when symmetry changes (or reset points with a visible note), and make the dedup wrap-aware (`min(|a−b|, step−|a−b|) < eps`). Test: `changing_symmetry_recanonicalises_sector_points` — points drawn at 12×, set symmetry 36, assert every point's angle rem_euclid(new step) is that point's angle and `full_contour` has no duplicate consecutive points; `a_point_across_the_sector_boundary_replaces_not_duplicates`.

## Verification

Independently re-traced against the code (no compiling, per brief). No finding was already
recorded in `docs/audits/*`, `docs/future-improvements.md` or the LAWS known breaches, other
than the Carve no-consumer item already excluded by the hunt itself.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | CONFIRMED | `snap_centre` is not a fixed point (`draft_snap.rs:136-146`): guided centre `centre+diff/2` is nearer the end, so re-deriving flips it; reachable in play because the reference is the freshly aimed hold centre (`holding.rs:365-374`, from `direct_hold` at `place.rs:107-160`), and aiming/jittering at the slot centre crosses the bisector. No stored-pose feedback loop exists — the flip needs the aim centre to cross, which centre-aiming does. |
| 2 | CONFIRMED | `slot_filled_in` Body branch checks only frame origin within 0.12 m of slot centre, any size/turn (`draft_snap.rs:189-193`); `_ => {}` (`draft_snap.rs:215`) ignores `Kind::Solid`/`Kind::Tree` (`entity.rs:115-119`), which `guide_shape` itself can carry (`held_load.rs:96-107`); an overhang part seated flush has centre shifted `diff/2` (`draft_snap.rs:136-146`), >0.12 m from slot centre, so never reads filled. |
| 3 | CONFIRMED | Typed `inf` parses (`canvas.rs:91`), passes `l > 0.01` (`tools.rs:182`) and `r > 0.01` (`canvas.rs:172-173`), pushing a non-finite member; `Folio::from_ron` is bare `ron::from_str` with no validation (`draft.rs:280-282`); `world_slots` filter `len < 1e-4` is false for inf/NaN (`draft.rs:216`); `hit_member` uses raw width (`tools.rs:203-205`), so a sufficiently negative loaded width can never be hit. Correction: a typed `NaN` length is filtered out (`NaN > 0.01` is false) — the typed path is `inf`, NaN/negative arrive via RON. |
| 4 | CONFIRMED | Engaged/highlighted are raw `(sheet, member)` indices (`draft_site.rs:41-46`) resolved by search (`draft_snap.rs:75-80`); pad deletions/erase/undo/load (`mod.rs:103-205`, `canvas.rs:140-151`, `bars.rs:267-279`) never clear `engaged` — only load change (`holding.rs:232-238`), brace/fine (`holding.rs:353-356`) and `clear_stake` (`draft_site.rs:83-89`) do. A shifted index silently rebinds to the neighbouring member. |
| 5 | CONFIRMED | `click` pins cached `stake_preview` (`draft_site.rs:134-146`); refresh is only in `Drafting::update` (`draft_site.rs:172-177`), called only in the walking branch (`planet.rs:116-136` vs fly branch `planet.rs:141-150`), while clicks dispatch in both (`input.rs:110`). `toggle_pad` stops staking without clearing the preview (`draft_site.rs:64-69`). `MeasureTape::click` re-aims instead (`measure.rs:53-57`). |
| 6 | CONFIRMED | Preview frame is rebuilt from live `camera.forward()` + `stake_yaw` every update (`draft_site.rs:173-176`, `horizon_frame` `:288-297`), so panning rotates the folio by the pan; `stake_yaw`/`stake_lift` are written only in `wheel` (`draft_site.rs:120-131`) and never reset on pin/cancel/toggle (`draft_site.rs:64-89,134-159`). Preview is drawn, so it is recoverable — but the dialled yaw/lift do not mean what the player set. |
| 7 | CONFIRMED | Capture requires slot *centre* within `reach::PLACING` (2.5 m, `reach.rs:65`) of the eye (`draft_snap.rs:104`), so a 6 m slot never captures at its near end; the engaged path (`draft_snap.rs:75-95`) has no reach term and holds via the ray term (`draft_snap.rs:85-86`). Server consequence confirmed: position clamped to placing reach, turn returned untouched (`hands.rs:290-294`). |
| 8 | CONFIRMED | `guide_shape` returns only centre/long-axis/length, discarding the other half-extents (`held_load.rs:120-126`); capture checks only axis alignment and distances (`draft_snap.rs:102-126`); `WorldSlot.half`/`part_name` (`draft.rs:114-119`) are never read in `draft_snap.rs`. Any aligned part, e.g. a 150×150 sill, captures a 150×75 stringer slot. |
| 9 | CONFIRMED | Parallel branch returns `s=0, t` clamped (`draft_snap.rs:248-252`), so `by_ray` (`ray_t > 0.15`, `draft_snap.rs:111-113`) misses a dead-on collinear aim (exact-parallel only: `denom < 1e-12`); `snap_hold` never calls `connection.aim` (`aim.rs:114-116`) — geometry-only capture through a wall/crate is reachable. The occlusion half is the practical path; the collinear half needs a near-perfect aim. |
| 10 | CONFIRMED | Near-plane fallback places the tick at the projected midpoint (`draft.rs:323-325`); halves assign thickness→`half_u`, width→`half_v` unconditionally (`draft.rs:328-329`). Starter post is width 0.10 in X / thickness 0.075 in Z on Side sheets (`draft_starters.rs:26-33`) crossing the Top Deck Plan (`draft_starters.rs:64`), so ticks are reversed (0.0375/0.05 vs correct 0.05/0.0375). Correction: Front↔Top pairs come out right — the swap bites Side↔Top pairs, which includes the shipped starter. `cross_references` also has no zero-length skip (`draft.rs:302-334`). |
| 11 | CONFIRMED (perf, unmeasured) | `segment_intersections` is O(n²) with allocations (`tools.rs:244-264`), called from `snap_point` (`tools.rs:150-152`) on every hover frame (`canvas.rs:93-104`, endpoints snap on by default); `cross_references` recomputed per frame (`canvas.rs:46`); `world_slots` rebuilt per frame by `draw_world`/`snap_hold` cloning every `part_name` (`draft.rs:242`, `draft_site.rs:204-208`, `draft_snap.rs:61`); no size cap in `from_ron` (`draft.rs:280-282`) or creation (`canvas.rs:165-215`). |
| 12 | CONFIRMED (perf, unmeasured) | `guide_shape` runs every walking frame while carrying unbraced, before `snap_hold` checks anything is staked (`holding.rs:357-363` vs `draft_snap.rs:57`); for `Kind::Solid` it decodes the spec and replays all cuts via `SolidBody::from_spec` with no cache (`held_load.rs:101-107`), unlike the hull `shared_points` fingerprint cache (`held_load.rs:48-71`). |
| 13 | CONFIRMED | Page slip mutates `sheet.name`/`plane`/`offset` directly in the widgets (`bars.rs:234-253`; folio name at `bars.rs:286`); every other mutator snapshots via `push_undo` (`mod.rs:95-101`, which also clears redo). Plane change reinterprets all `(u,v)` with no snapshot, so undo jumps to an older snapshot and redo survives a rename. |
| 14 | CONFIRMED | `save_folio` writes `drawings/{sanitise(name)}.ron` in place with `std::fs::write` (`mod.rs:150-170`); `sanitise_name` maps both `!` and `?` to `_` (`mod.rs:270-281`), so "Bridge!"/"Bridge?" collide and the second save silently overwrites. In-place truncation on crash is real but a brief window; the collision is the routine path. |
| 15 | CONFIRMED | Symmetry stepper sets only `carve_pattern.symmetry` (`bars.rs:89-96`); `sector_points` are stored canonical for the old fold (`carve_pattern.rs:125-144`, doc `:40-41`) and `full_contour` replicates them as-is (`carve_pattern.rs:163-180`), so changing fold overlaps/gaps the contour; dedup at `:136-144` is not wrap-aware. The corrupted contour is what is drawn (`carve_draw.rs:49-71`). |

### CONFIRMED, ranked by what a player notices first

1. **#2 Occupancy** — seated Solid/Tree parts never count as filled and overhang parts never read as built: the jig keeps guiding the next part into an occupied slot, every build session.
2. **#8 Cross-section ignored** — the wrong-sized timber you are carrying gets engaged and driven into any slot you aim at; noticed the first time a sill is pulled into a stringer seat.
3. **#1 Overhang flip** — the intended saw-flush job: the guided target jumps the full overhang (e.g. 0.6 m) as the aim centre crosses the slot midpoint.
4. **#4 Stale engaged indices** — edit the folio while staked/engaged and the jig silently adopts the neighbouring member (deck boards are 0.25 m apart).
5. **#7 Reach asymmetry** — long slots never capture from their near end, and once engaged the part keeps twisting toward a slot you have walked away from.
6. **#5 Stale stake pin** — staking in fly mode pins a frozen/absent preview and swallows the click; scroll-then-click in one batch pins the pre-scroll pose.
7. **#3 Non-finite drafting values** — rarer trigger (typing `inf`, loading a bad shared RON), but then a member that cannot be erased by hand and NaN slots drawn every frame until Clear Page.
8. **#6 Stake yaw/lift leak** — panning rotates the preview by the pan and yesterday's lift/yaw survive into the next stake; visible before clicking, so recoverable.
9. **#10 Cross-ref ticks** — swapped tick boxes on the shipped starter Deck Plan and midpoint ticks for near-miss diagonals; visible on the pad from the first session, but cosmetic-to-snap-target impact.
10. **#13 Page-slip undo bypass** — changing a sheet plane reinterprets the whole sheet with no undo step and redo left armed.
11. **#9 Collinear/occluded ray capture** — captures through walls; misses only a near-perfect along-the-slot aim.
12. **#14 Save filename collision** — silent overwrite of a differently-named folio; data loss when it happens.
13. **#11 Pad O(n²)** — only bites on folios of thousands of members (loading a shared file is the fast route).
14. **#12 Solid replay per frame** — wasted full spec decode/replay while carrying any solid, staked or not; cost scales with cut count.
15. **#15 Carve symmetry** — drawn contour goes nonsense when the fold is changed after drawing, in a tool with no consumer yet.

## Fixes (agent/fix-drafting)

FIXED cb10a24 — #1 Overhang flush-end choice flips: the guided centre is not a fixed point
FIXED b05464c (+ test ported to the merged g3 solid spec in 8cd5986) — #2 slot_filled_in ignores Solid/Tree bodies and judges loose bodies by centre distance only
FIXED 3baf860 — #3 Non-finite and absurd drafting values are accepted everywhere
FIXED 9504b81 — #4 Engaged slot IDs are raw sheet/member indices and go stale on folio edits
FIXED 2c5b420 — #5 Pinning a stake uses last frame's preview, which is only refreshed while walking
FIXED 19ce93f — #6 Stake yaw is relative to the live camera forward, and yaw/lift leak across stakes
FIXED d62de43 — #7 Reach is gated on the slot centre at capture but not at all while engaged
FIXED ebe4934 — #8 The jig never compares cross-sections: any aligned part captures any slot
FIXED e8192b7 — #9 Ray capture misses collinear slots and ignores occlusion
FIXED 6a14048 — #10 Cross-reference ticks: near-plane tips land at the segment midpoint, and half-extents are swapped
FIXED 4fe7f46 — #11 Pad hover is O(n²) per frame and nothing caps folio size
FIXED a5c5000 — #12 Guide-shape decoding replays the whole solid spec every frame while carrying it
FIXED 6248171 — #13 Page-slip edits (name, plane, offset) bypass undo and don't clear redo
FIXED f4c8936 — #14 Sanitised save filenames collide silently; saves are non-atomic
FIXED a8fda82 — #15 Changing Carve symmetry corrupts the drawn sector points

Re-applied and re-verified on merged g3 after the pen landed (merge 6f16abd1,
clippy cleanup ac7827a2): the pen rewrite had already fixed #5, #6, #12's
decode-once half and #15 upstream (now in `radial_pattern.rs`); the other
findings still reproduced on g3 and were re-applied onto the new path
(load-time folio `validate()` for #3/#11 caps, `draft_cross.rs` for #10,
revision counter + setters + atomic save for #4/#13/#14, 4-tuple
`guide_shape` for #8, slot caches for #11). `cargo xtask fast` green.

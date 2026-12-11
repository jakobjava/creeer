# Bug hunt — client-hud-input

Read-only review (nothing compiled, per brief) of `crates/creeer_client` except tree drawing:
the app shell and main loop (`main.rs`, `app/mod.rs`, `app/planet.rs`, `app/system.rs`,
`app/content_reload.rs`), input routing (`app/input.rs`, `app/planet_act.rs`, `bindings.rs`,
`bindings_keys.rs`), cameras (`fly_camera.rs`, `planet_camera.rs`, app/system camera paths),
HUD and prompts (`hud.rs`, `hud_seen.rs`, `hud_feedback.rs`, `hud_hands.rs`,
`hud_crosshair.rs`, `prompts.rs`, `planet_ui.rs`, `inventory_ui.rs`, `kit_ui.rs`,
`action_wheel.rs`), menus and settings (`menu.rs`, `menu_controls.rs`, `settings.rs`,
`app/menu.rs`, `app/sandbox_ui.rs`), frame timing (`planet_net.rs` `frame_ticks`/`update`,
the F6 bench advances in `app/mod.rs`), plus callers in `creeer_server` where the trace
required it. The drafting pad/staking files are covered by `docs/audits/bug-hunt/drafting.md`
(same batch) and are not re-reported here; `mech_aim` segment maths and the tree aim are
deleted by wave 3 (ARCHITECTURE §5, W3-12) and tree drawing is out of scope.

Already known, excluded after checking `docs/audits/*`, `docs/future-improvements.md` and
LAWS.md's known breaches: interaction-audit F2/F6/F7/F11/F14 (silent misses, pickup round
trip, blow sound target, loose/tree eye-occlusion, repeated aim) — parts landed in
ADR-0055, the rest are tracked; held solids reporting wrong `hands_part`/`hands_pocketable`
(review L4, `review-7571bdc-a5c339e.md:702-705`); "Take apart" offered on any part and the
kit/container known-by-size-and-weight (future-improvements "The HUD, closer");
`kit_ui`/`fastening` catalogues built from `Data::base()` instead of the shared packs
(quality-map:172); first-person torso in the near plane and other-players'-look replication
(future-improvements); drawn feet skipping Hull/Solid surfaces (review L4 / body-movement
finding 6).

Checked and found sound (no finding): zero-size window resize is guarded downstream
(`creeer_render/src/renderer/mod.rs:235-238`); settings clamps send NaN to the low end
(`settings.rs:123-130`); rebinding steals clashing keys and names what was lost
(`bindings.rs:285-302`, `bindings_tests.rs`); fly pitch clamp and boom pull-in/back-out
(`fly_camera.rs:86-90`, `planet_camera.rs:145-168` with tests); the frame-tick splitter
itself (`planet_net.rs:356-369` with `frame_tests`); rock/province/deposit indices in the
debug probe are indexes into the same geology table that produced them
(`planet_ui.rs:203-215`, `creeer_terrain/src/terrain.rs:206-221`).

---

## 1. Clicking an action-wheel sector also uses the tool at the crosshair — wrong physics, confidence: medium

- Where: the wheel is plain egui paint, no interactive area (`crates/creeer_client/src/action_wheel.rs:106-110`, click read at `:89-91`, applied at `:178-181`); the same press is forwarded to the game because `on_ui` is false over painted shapes (`crates/creeer_client/src/app/mod.rs:126-134`) and nothing in the Use path checks the wheel is open (`crates/creeer_client/src/app/input.rs:101`, `:108-125` → `planet_view.rs:325` `use_tool`, or `mech_ui.rs:149` `click`).
- Failure scenario: walking, press Tab, click the "Build Kit" sector. The press event is dispatched to `use_tool` immediately (a strike or dig at the centre crosshair, or a mech brake-toggle/`MeasureTape` pin if those happen to be aimed at), and the egui frame then also applies the wheel choice. What should happen: a sector click only chooses; Tab-confirm already behaves that way.
- Fix sketch: treat an open wheel like the menu in input routing (block `Use`/`Look` presses while `mech.wheel.open`, and make the wheel an egui `Area` with pointer sense so its clicks are consumed). Test: `clicking_a_wheel_sector_does_not_use_the_tool` — open wheel over a `PlanetView`, feed a primary click on a sector through the app's mouse path, assert the wheel choice is returned once and no strike/dig command was queued.

## 2. A wield the server refuses (survival) sticks on the client forever — desync, confidence: high

- Where: the client sets its local `wielding` from the key alone and never reconciles it (`crates/creeer_client/src/app/planet_act.rs:75-86`); the server refuses catalogue tools in survival (`crates/creeer_server/src/world/looks.rs:137-139`); the HUD and prompts read only the local value (`hud_seen.rs:128`, `hud.rs:84`), and `use_tool` arms strikes from it (`planet_view.rs:326`).
- Failure scenario: in a survival game (the default singleplayer/`--connect` mode) press 1. The server refuses ("no such tool to hand: make one", shown for 4 s), but the hands panel keeps showing the tool, prompts keep offering "Strike", clicks send strikes the server treats as bare hands — and pressing 1 again toggles the *local* value off, inverting the player's intent. The mirror case also desyncs: a grab the server refuses clears `wielding` locally (`planet_aim.rs:178,189`) while the server keeps the wield.
- Fix sketch: reconcile `wielding` from the server's own `Kind::Character.wields` once the snapshot word passes an optimistic intent (the `Holding` intent pattern in `held_load.rs:150-184`), clearing it on a Wield refusal. Test: `a_refused_wield_in_survival_does_not_stick_on_the_client` — survival server refuses `Wield{Some(0)}`; after the refusal is delivered assert `view.wielding == None`, and that pressing Tool1 again sets it (toggle not inverted).

## 3. Focus loss never releases the crank button or Shift: the crank drives itself — wrong physics, confidence: high

- Where: `left_held` and `shift` are set only in `act` (`app/input.rs:33-37`, `:59-63`); `release_keys` clears only the fly keys and Holding's Turn/Fine (`app/menu.rs:53-59`), and `focus_lost` relies on it (`app/menu.rs:63-70`). While `left_held` is stuck, `update_crank` keeps queueing `Crank` (`mech_ui.rs:128-144`), drained every walking frame (`app/planet.rs:126-131`).
- Failure scenario: hold Left Mouse on a hand crank (cranking), Alt-Tab away. The release happens in the other app and is never delivered; the window keeps running (`ControlFlow::Poll`), so the crank keeps turning a machine nobody is holding, indefinitely, until the next click cycle. Stuck Shift likewise leaves the staking wheel in "lift" mode (`draft_site.rs:120-131`) after refocus.
- Fix sketch: `release_keys` also clears `planet.mech.left_held` and `planet.shift` (the next `update_crank` then queues the stop transition). Test: `focus_loss_releases_the_crank_and_shift` — set both flags with a planet present, call the focus-lost path, assert both are false and a `Crank{0,0}` stop is queued.

## 4. A closed connection is never surfaced: the player keeps walking a ghost world — desync, confidence: high

- Where: status is polled only during the pre-join handshake (`planet_net.rs:88-105`); after joining, `planet_frame` never reads `connection.status()` (grep: no other client caller), while `Connection::update` advances playback, steered loads and the predicted avatar even after `close()` (`crates/creeer_server/src/client.rs:248-316`), and `PlanetSession::update` keeps feeding inputs (`planet_net.rs:127-141`).
- Failure scenario: the dedicated server dies (or the hosted server thread panics, closing the memory link). The world freezes mid-pose, but the predicted avatar keeps walking on local input, commands keep being queued into the dead link, and the HUD says nothing — the player can only guess why nothing reacts.
- Fix sketch: in `planet_frame` (or `PlanetSession::update`), when `status()` becomes `Closed(why)`, show a standing note and stop sending input ticks. Test: `a_closed_connection_is_told_and_stops_sending_inputs` — close the server end of a memory connection, step the session with a walk input, assert a disconnect is surfaced to the HUD state and no further `Inputs` are sent.

## 5. Mouse motion over the open inventory rotates the held part (Q held) — wrong physics, confidence: high

- Where: `mouse_moved` asks `Holding::mouse` before anything else (`app/input.rs:143-150`); `Holding::mouse` accumulates yaw/pitch whenever Q is held, with no captured/UI condition (`holding.rs:197-211`); opening the inventory does not release keys (`app/planet_act.rs:28-31`, unlike Kit/DraftPad/Menu in `app/input.rs:76-96` and `app/menu.rs:33`), even though capture is dropped while it is open (`app/menu.rs:147-150`); the pending rotation is applied and sent every walking frame regardless (`app/planet.rs:132-136`, `holding.rs:322-346`).
- Failure scenario: hold a part, hold Q, press I, then move the (now free) cursor across the inventory window to a Take button: the held part rotates by the cursor's travel (hundreds of pixels × 0.006 rad/px) behind the window. What should happen: mouse-turn only while the mouse is captured for looking.
- Fix sketch: gate `Holding::mouse` on captured (pass `self.captured` through `mouse_moved`), and/or `release_keys()` on the inventory toggle like the other overlays. Test: `mouse_motion_over_the_inventory_does_not_turn_the_held_part` — holding + turning, inventory open: feed mouse motion, assert no pending yaw/pitch accumulates.

## 6. The wheel bypasses the menu-open input guard — minor, confidence: high

- Where: key/button presses are filtered while the menu is open (`app/input.rs:18-26`), but wheel events go straight to `wheel()` whenever egui did not consume them (`app/mod.rs:135-140`), and `wheel()` itself has no menu check (`app/input.rs:129-139`).
- Failure scenario: open the menu (Esc), scroll over the dimmed world outside the menu window: the held part slides closer/farther (applied to the server next frame), the staking yaw/lift turns, the mech axis mode cycles, or the fly speed changes — all while the player is in the settings menu. egui scroll areas still work (consumed events never reach `wheel()`).
- Fix sketch: return early from `Running::wheel` when `screen.menu.is_some()` (one guard, mirroring `input()`). Test: `wheel_input_is_ignored_while_the_menu_is_open` — with a held part and the menu open, call `wheel(1.0)` and assert distance/pending roll and fly speed are unchanged.

## 7. Catch-up cap drops whole client ticks and reanchors the tick phase — desync, confidence: medium

- Where: `PlanetSession::update` breaks out of the due-tick loop after 33 ms of wall time and zeroes `behind` (`planet_net.rs:126-141`); the dropped ticks' `input()` calls (each of which steps the predicted avatar, `crates/creeer_server/src/predicted.rs:194-204`) never happen, and only the final `after` remainder is applied to the connection clock.
- Failure scenario: after a hitch frame (a 100 ms prediction step at the bridge site), several due ticks are silently discarded and the next tick is reanchored to the frame boundary instead of the original 60 Hz phase. The predicted avatar lags the server by the dropped ticks until the next snapshot rewind slides it back. What should happen: the cap bounds work per frame by deferring the remainder, not deleting it.
- Fix sketch: carry the unprocessed remainder in `behind` (bounded total debt, e.g. the existing 0.25 s clamp in `frame_ticks`) instead of zeroing it. Test: `catch_up_cap_defers_ticks_instead_of_dropping_them` — drive the update loop with a forced over-budget elapsed and assert the remaining tick is emitted by the next `update` (needs the elapsed check injected for determinism).

## 8. Clicking a menu button while rebinding both binds the click and presses the button — minor, confidence: medium

- Where: while a rebind waits, mouse presses are never treated as UI (`app/mod.rs:128-133`, `rebinding.is_none()` in `on_ui`) and `input()` binds any press immediately (`app/input.rs:12-17`, `app/menu.rs:83-100`); the press is still queued to egui by `egui_state.on_window_event` (`app/mod.rs:107`), so the button under the cursor also fires on release (e.g. Back, `menu.rs:136-138`).
- Failure scenario: in Controls, click a key to rebind Forward, then click "Back" to abandon it: Left Mouse is bound to Forward (stealing Strike's Left Mouse via the clash rule, `bindings.rs:293-299`) *and* the page goes back. Esc cancels cleanly; mouse "cancel" is a trap that silently reconfigures the controls.
- Fix sketch: while rebinding, take a mouse press only when egui did not consume it (click on the world, not on a widget); a consumed click cancels the rebind instead. Test: `clicking_a_menu_button_cancels_rebinding_instead_of_binding_it` — start a rebind, deliver a press+release on the Back button, assert bindings are unchanged and the page returned to Main.

## 9. Five F6 benches step every frame in planet/system modes, unseen — perf, confidence: high

- Where: `frame()` advances circuit, drive, lab, water, controls and powerhouse before the mode branch returns (`app/mod.rs:298-312`); their windows are drawn only in the demo branch (`app/mod.rs:361-366`). Lab gates itself on its window being open (`lab.rs:153-156`); the other five do not, and the powerhouse multiplies by its warp (up to 60×, `powerhouse_panel.rs:53-58`, `:92-93`).
- Failure scenario: play the planet game (hosted server thread + prediction already competing for cores): five invisible simulations tick at 60 Hz on the client main thread — at warp 60 the powerhouse alone steps 60 ticks per frame — stealing frame budget exactly in the heavy building scenes LAWS 11 cares about.
- Fix sketch: move the advances below the planet/system returns (demo branch only), or gate each bench on its window being open like the lab. Test: `planet_frames_do_not_step_the_demo_benches` — run a planet-mode frame and assert each bench's sim time is unchanged; run a demo frame and assert they advance.

## 10. `Poll` plus an unconditional redraw spins the CPU when the window is hidden or vsync is off — perf, confidence: medium

- Where: `ControlFlow::Poll` (`main.rs:293-294`) and `about_to_wait` always `request_redraw` (`app/mod.rs:152-159`); `frame()` builds the whole scene/HUD before `render()` discovers the surface is occluded and skips encoding (`creeer_render/src/renderer/mod.rs:306-322`; build at `app/planet.rs:154-232`). With VSync unchecked in the demo sandbox (`app/sandbox_ui.rs:28-30`, present mode Immediate), nothing paces the loop even when visible.
- Failure scenario: minimise the game (or leave it behind another window): the client keeps rebuilding frames at unbounded rate for a surface that is never presented, burning a core alongside the hosted server thread. What should happen: no frame work while occluded, and a paced loop when vsync is off.
- Fix sketch: track `WindowEvent::Occluded` and skip the frame body while occluded (egui still needs its textures; `render` already applies them first), and cap the loop by waiting for the next tick/vsync rather than `Poll`+redraw. Test: `an_occluded_window_does_not_build_frames` — with the occluded flag set, a frame call returns without incrementing the scene-build counter.

## 11. Closing the window discards settings changed in the still-open menu — minor, confidence: high

- Where: changes are only saved when the menu closes or Quit is pressed (`app/menu.rs:44-50`, `:119-124`; the Screen contract says so at `menu.rs:39-40`), but `CloseRequested` exits directly (`app/mod.rs:109`).
- Failure scenario: change FOV/volume/keys in the menu, then click the window's X (or Alt-F4) instead of Resume/Esc: the edit session's file is never written and the changes are gone next launch. Same for the one-time `controls_seen` flag (`app/menu.rs:126-129`).
- Fix sketch: in the `CloseRequested` arm, flush `save_settings()` when `screen.dirty` before exiting. Test: `closing_the_window_saves_dirty_settings` — mark settings dirty, run the close path, assert the settings file contains the change.

## 12. The profiler's GPU times are never fed in planet mode — minor, confidence: high

- Where: `ProfilerWindow::set_gpu` is called only in the demo (`app/mod.rs:367`) and system (`app/system.rs:145`) branches; the planet UI draws the profiler window (`hud.rs:102`) but `planet_frame` never calls it.
- Failure scenario: press F9 in the planet game: the GPU passes section says "This GPU has no timestamp queries" on hardware that has them (started via `--bridge`/`--connect`, the list is empty forever; started via the demo, the numbers are frozen at their demo-mode values).
- Fix sketch: call `self.profiler.set_gpu(self.renderer.gpu_times())` in the planet frame's UI closure too (or pass the times into `ProfilerWindow::window`). Test: `the_profiler_shows_gpu_times_on_the_planet` — after a planet frame with renderer times present, assert the profiler's GPU list is non-empty and updates.

## 13. Map and follow-camera wheel zoom are unclamped (0 and ∞ reachable) — minor, confidence: medium

- Where: `system_scroll` multiplies map distance and follow offset by a power of the wheel with no bounds (`app/system.rs:195-208`), unlike `FlyCamera::scroll` which clamps (`fly_camera.rs:73-75`); the map camera then sits at `direction * distance` (`system_map.rs:44-54`).
- Failure scenario: zoom the solar-system map in past the centred body's radius (a few notches from the 3e7 m start): the camera ends up inside the planet, and sustained scrolling drives distance/offset to 0 or ∞ (camera at the origin, or at infinity with NaN projections). Recovery is scrolling blindly back the same way.
- Fix sketch: clamp `distance` to a sane true-scale range (e.g. 1e2..=1e13 m) and the follow offset's length likewise, mirroring `FlyCamera::scroll`. Test: `map_zoom_stays_finite_and_in_range` — apply extreme scroll in both directions, assert distance and offset length remain finite and inside the clamp.

## Verification

Independently re-traced against the code (no compiling, per brief): every finding's caller
chain, upstream guards and existing tests were re-read. None was already in
`docs/audits/*`, `docs/future-improvements.md` or LAWS.md's known breaches as written —
finding 2 is distinct from interaction-audit F6 (that was the creative-mode round-trip lag;
this is the permanent survival-refusal desync), finding 3 is distinct from `mech.md` #7
(server-side crank persistence after a *disconnect*; this is the client-side trigger), and
finding 12 is distinct from future-improvements' one-profile-clock item.

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | CONFIRMED (typical case) | The wheel is `layer_painter` shapes with no interactive area (`action_wheel.rs:106-110`), so a sector click is not `on_ui` (`app/mod.rs:128-133`) and the press reaches `use_tool`/`mech.click` (`app/input.rs:108-125`) before the egui frame applies the choice (`action_wheel.rs:178-181`); no `wheel.open` guard exists in the Use/Look paths. Caveat: if a real egui window covers the clicked sector the press is blocked, but the choice still fires — the click is never exclusive either way. |
| 2 | CONFIRMED | Local `wielding` is written only by key actions and grab (`app/planet_act.rs:83-84`, `planet_aim.rs:178,189`), never reconciled from the server's `Kind::Character.wields`; survival refusal at `crates/creeer_server/src/world/looks.rs:137-139` leaves it set, and toggle-inversion follows from `planet_act.rs:83`. |
| 3 | CONFIRMED | `left_held`/`shift` are set only at `app/input.rs:36,62`; `release_keys` (`app/menu.rs:53-59`) and `focus_lost` (`:63-70`) never clear them (grep: no other writer); `update_crank` queues the start transition once and the server keeps cranking until a stop (`mech_ui.rs:128-144`, drained at `app/planet.rs:126-131` every walking frame, menu or not). |
| 4 | CONFIRMED | `status()` is polled only pre-join (`planet_net.rs:96-104`); no planet-frame/HUD caller re-reads it, while `Connection::update` advances playback/prediction unconditionally after `close()` (`crates/creeer_server/src/client.rs:265-310`). |
| 5 | CONFIRMED | Inventory toggle does not release keys (`app/planet_act.rs:28-31`); `Holding::mouse` (`holding.rs:197-211`) has no captured/UI condition, is consulted first in `mouse_moved` (`app/input.rs:143-150`), and pending rotation is applied/sent in the walking branch regardless of inventory (`app/planet.rs:132-136`). |
| 6 | CONFIRMED | Wheel events reach `wheel()` with only `!response.consumed` checked (`app/mod.rs:135-140`); `wheel()` (`app/input.rs:129-139`) lacks the menu guard that `input()` has (`:18-26`). Reachable over the dimmed world outside the centred menu window. |
| 7 | CONFIRMED (minor) | The 33 ms cap itself is documented intent, but `behind = 0.0` at `planet_net.rs:132` discards the unprocessed remainder instead of deferring it; dropped ticks never call `input()` (the per-tick prediction step, `crates/creeer_server/src/predicted.rs:194-204`), so prediction lags until the next reconcile. Reachable when one prediction step exceeds the cap (builders-class scenes). |
| 8 | CONFIRMED | While rebinding, `on_ui` is forced false (`app/mod.rs:128-133`), so the press binds (`app/input.rs:12-17`; clash-stealing at `bindings.rs:293-299`) while the same press+release queued via `egui_state.on_window_event` (`app/mod.rs:107`) still clicks the button (Back at `menu.rs:136-138`). |
| 9 | CONFIRMED (perf, unmeasured) | Advances at `app/mod.rs:298-303` run before the planet/system returns (`:305-312`); bench windows exist only in the demo UI (`:361-366`); lab alone gates on open (`lab.rs:153-156`). Powerhouse warp ≤60× (`powerhouse_panel.rs:53-58,92-93`) bounds the worst case at 60 ticks/frame. |
| 10 | CONFIRMED (perf, unmeasured) | `ControlFlow::Poll` (`main.rs:294`) + unconditional `request_redraw` (`app/mod.rs:152-159`); the frame body (scene build at `app/planet.rs:154-232`) runs before `render()` skips an occluded surface (`creeer_render/src/renderer/mod.rs:315-321`). Scoped to occluded/minimised windows and to vsync-off (visible + vsync on is present-paced). |
| 11 | CONFIRMED (minor) | Saves happen only in `close_menu`/Quit-button paths (`app/menu.rs:44-50,119-124`); `CloseRequested` exits directly (`app/mod.rs:109`), so dirty settings (contract at `menu.rs:39-40`) are lost on X/Alt-F4. |
| 12 | CONFIRMED (minor) | `set_gpu` call sites are only `app/mod.rs:367` (demo) and `app/system.rs:145`; the planet path draws the profiler (`hud.rs:102`) without ever feeding it, so the list is empty from a `--bridge`/`--connect` start and frozen from a demo start. |
| 13 | CONFIRMED (minor) | No clamp anywhere on `map_camera.distance` or follow offset (assignments: default `system_view.rs:99-103`, scroll `app/system.rs:201,206`); camera-inside-planet is ~8 notches away, 0/∞ needs sustained scrolling. `FlyCamera::scroll` (`fly_camera.rs:73-75`) shows the intended pattern. |

### CONFIRMED findings, ranked by what a player notices first

1. **2 — Wield refused in survival sticks on the client.** Press 1–4 in the default survival game: the refusal flashes, then the HUD keeps claiming a tool in hand and every "Strike" prompt lies — and the next press of the same key toggles the local state the wrong way.
2. **1 — Wheel sector click also strikes/digs.** Every mouse click on the Tab wheel in walking mode is also a tool use at the crosshair (an unintended blow, dig, brake toggle or measure pin alongside the choice).
3. **4 — Disconnect never surfaced.** Server dies: the world freezes but your avatar keeps walking locally in a ghost world with no explanation.
4. **3 — Crank stuck on Alt-Tab.** A hand crank keeps driving itself while you are in another app; stuck Shift also inverts the staking wheel after refocus.
5. **5 — Q-turn rotates the held part over the inventory.** Hold Q, open I, move the cursor to a pocket item: the part spins behind the window by the cursor's travel.
6. **7 — Tick-drop after a hitch.** In heavy scenes the catch-up cap silently deletes client ticks; the avatar lags and slides back at the next snapshot.
7. **6 — Wheel works through the open menu.** Scrolling over the dimmed world while in Settings slides/rolls the held part and changes fly speed behind the menu.
8. **8 — Rebind click trap.** Clicking Back to abandon a rebind binds Left Mouse to the action (stealing Strike) and goes back anyway.
9. **10 — Busy-spin when minimised / vsync off.** The client rebuilds frames nobody sees at unbounded rate, competing with the hosted server thread.
10. **9 — Invisible F6 benches in planet mode.** Five demo simulations tick every frame during play (powerhouse up to 60 ticks/frame at warp 60), taxing the frame budget for unseen work.
11. **11 — Settings lost on window close.** Changes made in a still-open menu vanish if the window is closed with X/Alt-F4 instead of Resume/Esc.
12. **13 — Unclamped map zoom.** A few wheel notches put the system map camera inside the centred planet; sustained scrolling reaches 0/∞.
13. **12 — Profiler GPU section empty in planet mode.** F9 on the planet says the GPU has no timestamp queries (or shows demo-mode values frozen forever).

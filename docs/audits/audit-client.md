# Audit — client (`crates/creeer_client`), base g3 `cbde6ae7`

Read-only audit. No code was changed for this report. Scope read in full:
`crates/creeer_client/**` (app shell `app/{mod,input,menu,planet,planet_act,system,
content_reload,sandbox_ui}.rs`, `main.rs`, `planet_net.rs` + `frame_ticks`, `bindings*.rs`,
`holding.rs`/`held_load.rs`, `hud*.rs`/`prompts.rs`/`action_wheel.rs`, `bench_camera.rs` +
`planet_camera.rs`/`fly_camera.rs`, `planet_view.rs`/`planet_aim.rs`, `settings.rs`/`menu*.rs`,
`mech_ui.rs`, `stress_view.rs`, `kit_ui.rs`/`inventory_ui.rs`, the snapshot/draw paths in
`planet_net.rs`, `loose_view.rs`, `solid_view.rs`, `ground_cover.rs`, `tree_view.rs`,
`crossings.rs`, `people_ground.rs`, and the play/headless benches). Callers outside the crate
were read only where a client finding's cause/effect crosses into them and are named in the
finding: `creeer_server`'s `Connection` (`client.rs`, `client/draw.rs` poses memo,
`client/aim.rs`, `world/bench_stance.rs`) and `creeer_render` only where noted. Save/protocol
internals belong to the parallel `audit-save-net` (not covered, §5).
Laws applied: LAWS 4 (seen = simulated, no pops), 6 (act only through the body), 8 (no hidden
knowledge), 10 (responds next frame, corrections invisible), 11 (worst-case frame budget),
12 (one path). The earlier audit `docs/audits/bug-hunt/client-hud-input.md` is reconciled in
§4; its 13 findings were re-verified against this base rather than trusted. The render-core
parts of `docs/audits/bug-hunt/render-core.md` were not re-audited; the one place a client
finding's effect crosses into rendering is named in m12 (joint balls are client-drawn debug
geometry, not a render-core bug).

Counts: **1 blocker, 4 major, 15 minor**, plus 6 suspected/unverified (§3). Findings are
ranked blocker > major > minor. Of the earlier audit's 13 findings: **1 fixed** (#2 wield
desync), **12 still present** (§4).

Verification (existing paths only; full log `target/agent-tmp/verification.log`):
`--play-bench fell --seconds 6 --gate` **passed** (exit 0): own work worst 4.96 ms
against the 6.0 ms gate after warmup; phase p50s acts 0.09 / session 0.09 / terrain
1.15 / snapshot 1.08 / scene 1.01 / aim 0.20 ms (render p50 12.16 ms dominates on
this shared machine). `--play-bench bridge --seconds 6` (no gate) exceeded the same
gate hugely (own work worst 22.79 ms; session p99 16.70 ms, snapshot worst 18.72 ms,
scene worst 21.30 ms), but its server ticks were also extreme (p99 50.16 ms) under
parallel-agent contention on this PC, so that run does not isolate M3's share.
`cargo test -p creeer_client --release`: **242 passed, 1 failed, 15 ignored**. The
failure is pre-existing on this base (this branch changes no code):
`tree_view::member::tests::a_point_on_a_standing_stem_names_its_wood_and_radius`
(radius 0.439 against 0.331, `tree_view_member.rs:79`) — tree drawing, outside
this audit's scope and in the W3 rewrite area.

---

## 1. Blocker

### B1. Clicking an action-wheel sector also uses the tool at the crosshair (old #1, still present)

1. **Player sees:** every mouse click on the Tab wheel in walking mode is
   also a tool use at the centre crosshair — an unintended strike, dig, mech brake
   toggle or measure pin alongside the choice actually made. In fly mode the same
   click digs/fills terrain at the crosshair (the sandbox tool).
2. **Root cause:** the wheel is plain `egui` paint with no interactive area
   (`crates/creeer_client/src/action_wheel.rs:106-110`; click read at `:90`, applied
   at `:178-181` from `hud.rs:69-71`); the same press is forwarded to the game because
   `on_ui` is false over painted shapes (`app/mod.rs:128-133`; capture is dropped
   while the wheel is open, `app/menu.rs:147-150`) and nothing in the Use path checks
   `wheel.open` (`app/input.rs:76-83`, `:128-137` → `planet_view.rs:329` `use_tool`,
   or `mech_ui.rs:149` `click`).
3. **Failing scenario:** walking, press Tab, click the "Build Kit" sector over a
   tree within reach. *Expected (LAWS 6, 9, 10):* a sector click only chooses, as
   Tab-confirm already does; no strike is sent. *Actual:* the press is dispatched to
   `use_tool`/`mech.click` immediately in `window_event`, and the egui frame then also
   applies the wheel choice. Reachable on every wheel mouse-click in play.
4. **Severity/**Severity/frequency/confidence:** blocker (wrong physics on a core action, every
   occurrence); frequency: every wheel sector click with a reachable crosshair
   target; confidence: high (code-traced; the caveat from the earlier audit stands —
   if a real egui window covers the sector the press is blocked but the choice still
   fires, so the click is never exclusive either way).
5. **Failing-first test:** `clicking_a_wheel_sector_does_not_use_the_tool` — open the
   wheel over a `PlanetView` with a strikeable target in reach, feed a primary click
   on a sector through the app's mouse path, assert the wheel choice is returned once
   and no strike/dig command was queued.
6. **Perf/save/protocol impact:** none (one stray command per click; the stray strike
   costs one ordinary server swing, well inside the 5 ms worst-tick budget).

## 2. Major findings

### M1. A closed connection is never surfaced: the player keeps walking a ghost world (old #4, still present)

1. **Player sees:** the dedicated server dies (or the hosted server thread dies,
   closing the memory link): the world freezes mid-pose, but the predicted avatar
   keeps walking on local input, commands keep being queued into the dead link, and
   the HUD says nothing.
2. **Root cause:** connection status is polled only during the pre-join handshake
   (`planet_net.rs:88-105`); after joining, `planet_frame` never reads
   `connection.status()` (no client caller of `status()` outside the handshake and
   tests), while `Connection::update` advances playback, steered loads and the
   predicted avatar even after `close()` (`creeer_server/src/client.rs:250-313`,
   caller named) and `PlanetSession::update` keeps feeding inputs
   (`planet_net.rs:127-141`).
3. **Failing scenario:** close the server end of a memory connection under a walking
   player, then step the session with a walk input. *Expected (LAWS 10):* a standing
   disconnect note and no further `Inputs` sent. *Actual:* the predicted avatar steps
   on, `input()` still steps the prediction server-side
   (`creeer_server/src/client.rs:322-344`), and nothing on screen changes.
4. **Severity/**Severity/frequency/confidence:** major (silent desync of the whole session);
   frequency: any server death/restart/network drop after joining; confidence: high.
5. **Failing-first test:** `a_closed_connection_is_told_and_stops_sending_inputs` —
   close the server end, step `PlanetSession::update` with a walk input, assert a
   disconnect is surfaced to HUD state and no further `Inputs` are sent.
6. **Perf/save/protocol impact:** negligible traffic into a dead link; the input
   ticks are wasted prediction steps on the client thread (one per tick until the
   player quits).

### M2. Focus loss never releases the crank button, the swing or Shift (old #3, still present, swing case new)

1. **Player sees:** three stuck-input behaviours after Alt-Tab (or any focus loss)
   while holding the mouse/keyboard: a hand crank keeps driving itself in another
   app; a held swing repeats blow after blow unattended; Shift stays "held", leaving
   the staking wheel in lift mode after refocus.
2. **Root cause:** `left_held`, `swing_held` and `shift` are set only in `act`
   (`app/input.rs:33-37` Shift, `:76-83` Use release clears `swing_held`);
   `release_keys` clears only the fly keys and Holding's Turn/Fine
   (`app/menu.rs:53-59`), and `focus_lost` relies on it (`app/menu.rs:63-70`).
   While `left_held` is stuck, `update_crank` keeps queueing `Crank`
   (`mech_ui.rs:128-145`, drained every walking frame at `app/planet.rs:129-141`);
   while `swing_held` is stuck, `planet_frame` re-fires `use_tool` as each swing
   ends (`app/planet.rs:133-138`, set at `planet_view.rs:348`).
3. **Failing scenario:** hold Left Mouse on a hand crank (cranking), Alt-Tab away.
   The release happens in the other app and is never delivered; the window keeps
   running (`ControlFlow::Poll`, `main.rs:301`), so the crank keeps turning a
   machine nobody is holding, indefinitely, until the next click cycle. Same setup
   mid-swing against a tree: blows keep landing unattended.
   *Expected (LAWS 6, 9):* focus loss releases every held input; the next
   `update_crank` queues the stop transition.
4. **Severity/**Severity/frequency/confidence:** major (the world changes with nobody acting);
   frequency: any focus loss mid-hold; confidence: high.
5. **Failing-first test:** `focus_loss_releases_the_crank_the_swing_and_shift` — set
   `left_held`/`swing_held`/`shift` with a planet present, call the focus-lost path,
   assert all three are false and a `Crank{0,0}` stop is queued.
6. **Perf/save/protocol impact:** one queued command per transition; an unattended
   crank costs ordinary server mech ticks (inside the 5 ms budget). No protocol
   change needed: the fix is client-side state hygiene.

### M3. Per-frame poses clones and aim rays multiply with replicated entity count (new)

1. **Player sees:** in a dense scene (a big build, many loose bodies about), frame
   time grows roughly linearly with the number of replicated entities in view —
   twice-taught work (the same pose map cloned and ray-tested many times a frame)
   eats the frame budget exactly in the heavy scenes LAWS 11 cares about.
2. **Root cause:** `Connection::poses()` returns an owned clone of the whole sampled
   map on every call (`creeer_server/src/client/draw.rs:98-122`, memoized sampling
   but cloned per caller — caller named). The client asks many times per walking
   frame, each time discarding the clone after one subsystem: snapshot
   (`planet_net.rs:185`), per fallen character again (`planet_net.rs:333`), crossings
   (`crossings.rs:76`), people ground rebuilt per frame (`people_ground.rs:120`,
   constructed at `app/planet.rs:218-221`), mech view (`mech_view.rs:121`), solids
   (`solid_view.rs:64`), trees (`tree_view.rs:160`), ground cover
   (`ground_cover.rs:249`), HUD seen (`hud_seen.rs:176`), stress view when on
   (`stress_view.rs:55`). On top of the clones, every `Connection::aim` re-clones and
   ray-tests every entity (`creeer_server/src/client/aim.rs:183-191`, caller named),
   and the client fires it ~7× per frame before drawing anything: third-person boom
   (5 rays, `planet_camera.rs:67-72` called from `follow` every frame) plus the
   crosshair aim's camera and eye rays (`planet_aim.rs:71`, `:128`).
3. **Failing scenario:** stand in third person beside a build with N replicated
   bodies in view. *Expected (LAWS 11; play-bench gate `OWN_GATE = 6.0 ms` worst
   own-work per frame, `play_bench.rs:50-53`):* own work stays inside 6 ms worst-case
   independent of subsystem count. *Actual:* own work carries ~15 full-map clones
   (~15·N pose copies) plus ~7 full-map ray sweeps (~7·N shape tests, structures
   per-member) per frame; at a few thousand entities this is milliseconds of pure
   repetition before any drawing. (The multiplicity is exact from the code; magnitudes are not isolated by
   measurement — the bridge play-bench exceeded the 6 ms own-work gate (worst
   22.79 ms) but under shared-PC contention its session/server phases were equally
   extreme, while the smaller fell scene passed the gate at 4.96 ms worst. See the
   header verification note.)
4. **Severity/**Severity/frequency/confidence:** major (worst-case frame budget, LAWS 11);
   frequency: every walking frame, cost scales with scene density; confidence: high
   that the work is multiplied, medium that it breaks 6 ms at attainable densities.
5. **Failing-first test:** `a_walking_frame_samples_poses_once` (or a bench assert):
   drive one `planet_frame` tick over a scene with a counted number of replicated
   entities and assert the poses map is cloned O(1) times per frame (needs a
   counting seam in the fix), plus `--play-bench bridge --gate` in a dense build
   staying under `OWN_GATE`.
6. **Perf/save/protocol impact:** pure client CPU; no save/protocol cost. The hosted
   server thread competes for cores with this work (singleplayer), compounding M1's
   ghost case. Measure with `--play-bench fell|bridge --gate` phase timings
   (`snapshot`/`aim`/`scene` phases) and scene-build time in the perf window.

### M4. Mouse motion over the open inventory rotates the held part (old #5, still present)

1. **Player sees:** hold a part, hold Q, press I, then move the (now free) cursor
   across the inventory window to a Take button: the held part rotates by the
   cursor's travel behind the window.
2. **Root cause:** `mouse_moved` asks `Holding::mouse` before anything else
   (`app/input.rs:169-173`); `Holding::mouse` accumulates yaw/pitch whenever Q is
   held, with no captured/UI condition (`holding.rs:197-211`); opening the inventory
   does not release keys (`app/planet_act.rs:35-38`, unlike Kit/DraftPad/Menu paths
   in `app/input.rs:96-116` and `app/menu.rs:33`), even though capture is dropped
   while it is open (`app/menu.rs:147-150`); the pending rotation is applied and sent
   every walking frame regardless (`app/planet.rs:142-146`).
3. **Failing scenario:** as above. *Expected (LAWS 6):* mouse-turn only while the
   mouse is captured for looking. *Actual:* hundreds of pixels × 0.006 rad/px
   (`holding.rs:29`) of unintended rotation, sent to the server next frame.
4. **Severity/**Severity/frequency/confidence:** major (wrong physics through a mouse path the
   player did not intend as a game input); frequency: every inventory open while
   Q-turning a held part; confidence: high.
5. **Failing-first test:** `mouse_motion_over_the_inventory_does_not_turn_the_held_part`
   — holding + turning, inventory open: feed mouse motion, assert no pending
   yaw/pitch accumulates.
6. **Perf/save/protocol impact:** none beyond the spurious hold updates.

## 3. Minor findings

### m1. Catch-up cap drops whole client ticks and reanchors the tick phase (old #7, still present)

1. **Player sees:** after a hitch frame in a heavy scene, the predicted avatar lags
   the server by the dropped ticks and slides back at the next snapshot.
2. **Root cause:** `PlanetSession::update` breaks out of the due-tick loop after
   33 ms of wall time and zeroes `behind` (`planet_net.rs:127-141`); the dropped
   ticks' `input()` calls (each stepping the predicted avatar) never happen, and only
   the final remainder is applied to the connection clock.
3. **Scenario:** one prediction step exceeds the cap (builders-class scenes);
   several due ticks are silently discarded and the next tick reanchors to the frame
   boundary instead of the 60 Hz phase. *Expected:* the cap bounds work per frame by
   deferring the remainder (bounded debt, as `frame_ticks` already clamps), not
   deleting it.
4. **Severity/**Severity/frequency/confidence:** minor; frequency: hitch frames in heavy
   scenes; confidence: high.
5. **Test:** `catch_up_cap_defers_ticks_instead_of_dropping_them` — drive the update
   loop with a forced over-budget elapsed (inject the elapsed check) and assert the
   remaining tick is emitted by the next `update`.
6. **Impact:** client prediction only; no protocol cost.

### m2. The wheel bypasses the menu-open input guard (old #6, still present)

1. **Player sees:** with the menu open (Esc), scrolling over the dimmed world
   outside the menu window slides/rolls the held part, turns the staking yaw/lift,
   cycles the mech axis mode, or changes fly speed — behind the settings menu.
2. **Root cause:** key/button presses are filtered while the menu is open
   (`app/input.rs:18-26`), but wheel events go straight to `wheel()` whenever egui
   did not consume them (`app/mod.rs:135-140`), and `wheel()` itself has no menu
   check (`app/input.rs:149-165`).
3. **Scenario:** Esc → scroll over dimmed world. *Expected:* no game input while the
   menu is open (egui scroll areas still work; consumed events never reach `wheel()`).
4. **Severity/**Severity/frequency/confidence:** minor; confidence: high.
5. **Test:** `wheel_input_is_ignored_while_the_menu_is_open` — held part + menu open,
   `wheel(1.0)`, assert distance/pending roll and fly speed unchanged.
6. **Impact:** none (local input hygiene).

### m3. Clicking a menu button while rebinding both binds the click and presses the button (old #8, still present)

1. **Player sees:** in Controls, click a key to rebind Forward, then click "Back"
   to abandon it: Left Mouse is bound to Forward (stealing Strike's Left Mouse via
   the clash rule) *and* the page goes back.
2. **Root cause:** while a rebind waits, mouse presses are never treated as UI
   (`app/mod.rs:126-134`, `rebinding.is_none()` in `on_ui`) and `input()` binds any
   press immediately (`app/input.rs:10-17`); the press is still queued to egui by
   `egui_state.on_window_event` (`app/mod.rs:107`), so the button under the cursor
   also fires on release.
3. **Scenario:** as above. *Expected:* a consumed click cancels the rebind instead of
   binding; Esc already cancels cleanly.
4. **Severity/**Severity/frequency/confidence:** minor; confidence: high.
5. **Test:** `clicking_a_menu_button_cancels_rebinding_instead_of_binding_it` —
   start a rebind, deliver press+release on Back, assert bindings unchanged and page
   returned to Main.
6. **Impact:** persists a wrong binding if the settings are later saved (m6 path).

### m4. Five F6 benches step every frame in planet/system modes, unseen (old #9, still present)

1. **Player sees:** nothing — that is the bug: five invisible simulations tick at
   60 Hz on the client main thread during play (the powerhouse up to 60 ticks/frame
   at warp 60), stealing frame budget in exactly the heavy scenes LAWS 11 cares
   about, competing with the hosted server thread.
2. **Root cause:** `frame()` advances circuit, drive, lab, water, controls and
   powerhouse before the mode branch returns (`app/mod.rs:298-303`); their windows
   are drawn only in the demo branch (`app/mod.rs:361-366`). The lab gates itself on
   its window being open; the other five do not.
3. **Scenario:** play the planet game at powerhouse warp 60. *Expected:* no demo
   work outside the demo. *Actual:* up to ~65 invisible ticks/frame.
4. **Severity/**Severity/frequency/confidence:** minor (perf, unmeasured); confidence: high.
5. **Test:** `planet_frames_do_not_step_the_demo_benches` — run a planet-mode frame,
   assert each bench's sim time unchanged; run a demo frame, assert they advance.
6. **Impact:** client CPU only; see M3 for the budget it eats.

### m5. `Poll` plus unconditional redraw spins the CPU when hidden or vsync is off (old #10, still present)

1. **Player sees:** minimise the game (or leave it behind another window): the
   client keeps rebuilding frames at unbounded rate for a surface that is never
   presented, burning a core alongside the hosted server thread.
2. **Root cause:** `ControlFlow::Poll` (`main.rs:301`) and `about_to_wait` always
   `request_redraw` (`app/mod.rs:152-159`); `frame()` builds the whole scene/HUD
   before `render()` discovers the surface is occluded and skips encoding (build at
   `app/planet.rs:169-248` before the render call; the occluded skip itself is in
   `creeer_render`, caller named). With VSync unchecked in the demo sandbox
   (present mode Immediate), nothing paces the loop even when visible.
3. **Scenario:** minimise during a hosted singleplayer game. *Expected:* no frame
   work while occluded, and a paced loop when vsync is off.
4. **Severity/**Severity/frequency/confidence:** minor (perf, unmeasured); confidence: high
   for occluded, medium for the vsync-off pace.
5. **Test:** `an_occluded_window_does_not_build_frames` — occluded flag set, a frame
   call returns without incrementing the scene-build counter.
6. **Impact:** client CPU/battery; compounds M3/M4 in hosted play.

### m6. Closing the window discards settings changed in the still-open menu (old #11, still present)

1. **Player sees:** change FOV/volume/keys in the menu, then click the window's X
   (or Alt-F4) instead of Resume/Esc: the edits are gone next launch.
2. **Root cause:** changes are saved only when the menu closes or Quit is pressed
   (`app/menu.rs:44-50`, `:119-124`), but `CloseRequested` exits directly
   (`app/mod.rs:109`).
3. **Scenario:** as above, including the one-time `controls_seen` flag
   (`app/menu.rs:126-129`).
4. **Severity/**Severity/frequency/confidence:** minor; confidence: high.
5. **Test:** `closing_the_window_saves_dirty_settings` — mark dirty, run the close
   path, assert the settings file contains the change.
6. **Impact:** local settings file only.

### m7. The profiler's GPU times are never fed in planet mode (old #12, still present)

1. **Player sees:** press F9 in the planet game: the GPU section says "This GPU has
   no timestamp queries" on hardware that has them (empty forever from a
   `--bridge`/`--connect` start; frozen at demo-mode values from a demo start).
2. **Root cause:** `ProfilerWindow::set_gpu` is called only in the demo
   (`app/mod.rs:367`) and system (`app/system.rs:145`) branches; the planet UI draws
   the profiler window (`hud.rs:103`) but `planet_frame` never calls it.
3. **Scenario:** F9 on the planet (otherwise F3 debug is on).
4. **Severity/**Severity/frequency/confidence:** minor (developer-facing); confidence: high.
5. **Test:** `the_profiler_shows_gpu_times_on_the_planet` — after a planet frame with
   renderer times present, assert the profiler's GPU list is non-empty and updates.
6. **Impact:** none on play.

### m8. Map and follow-camera wheel zoom are unclamped (old #13, still present)

1. **Player sees:** zooming the solar-system map in past the centred body's radius
   (a few notches from the 3e7 m start) puts the camera inside the planet; sustained
   scrolling drives distance/offset to 0 or ∞ (camera at the origin, or at infinity
   with NaN projections). Recovery is scrolling blindly back.
2. **Root cause:** `system_scroll` multiplies map distance and follow offset by a
   power of the wheel with no bounds (`app/system.rs:195-208`), unlike
   `FlyCamera::scroll` which clamps (`fly_camera.rs:73-75`).
3. **Scenario:** extreme scroll both ways. *Expected:* finite, in-range distance and
   offset length (mirror `FlyCamera::scroll`).
4. **Severity/**Severity/frequency/confidence:** minor; confidence: high (∞ needs sustained
   scrolling; inside-planet is ~8 notches).
5. **Test:** `map_zoom_stays_finite_and_in_range` — extreme scroll both directions,
   assert distance and offset length finite and inside the clamp.
6. **Impact:** none beyond the system sandbox view.

### m9. The bench view leaks across the walk/fly toggle (new)

1. **Player sees:** take the bench view, press V (fly), fly the camera away, press V
   again: if the avatar never moved, the bench camera snaps straight back at full
   fade (no settle blend) and the server-side stance is still held the whole time
   the camera flew off.
2. **Root cause:** toggling walk/fly never leaves the bench
   (`app/planet_act.rs:12-15` flips `walking` only; `leave_bench` is called only
   from Take and movement keys, `app/input.rs:57-71`, `app/planet_act.rs:20-21`),
   and `follow_bench` runs only on the walking path (`planet_camera.rs:74` via
   `follow`), so in fly mode the stance, the fade and the server anchor all freeze.
   The server stance itself changes no physics (`creeer_server/src/world/
   bench_stance.rs:1-8`, caller named) — the pop and the stale anchor are the cost.
3. **Scenario:** enter bench (fade settles to 1), V to fly, V to walk without moving
   the avatar. *Expected (LAWS 4/10, no pops):* leaving walk mode leaves the bench
   (Stance off sent, fade reset), re-entry blends in over `FADE`. *Actual:* instant
   bench pose on return.
4. **Severity/frequency/confidence:** minor; frequency: every bench session that
   toggles fly; confidence: high.
5. **Test:** `toggling_to_fly_leaves_the_bench_view` — enter bench, toggle fly,
   assert no `Stance{on:true}` is held and fade/anchor reset; toggle back, assert
   the camera blends (fade < 1) rather than sitting at the bench pose.
6. **Impact:** one stance command on toggle; no physics change.

### m10. The bench view ignores the fallen state (new)

1. **Player sees:** (a) press Take at a bench top while down (ragdolled): the bench
   camera rises for a round trip, then falls back as the server's refusal lands;
   (b) get knocked down while at the bench: the camera stays posed at the leaning
   bench view looking at the top instead of going down with the player.
2. **Root cause:** `try_enter_bench` never checks `fallen`
   (`bench_camera.rs:166-230`; the server refuses "down",
   `creeer_server/src/world/bench_stance.rs:70-72`, caller named, and re-tells
   `None`, which the client only consumes in `follow_bench`), and nothing leaves the
   bench when the avatar falls (`follow_bench`, `bench_camera.rs:268-324`, has no
   fallen exit; the drift check at `:300` measures the pelvis centre, which barely
   moves when a standing player is knocked down in place).
3. **Scenario:** (a) down + Take at a qualifying top; (b) struck/fallen at the bench.
   *Expected:* no predicted entry while down; falling leaves the bench (server
   clears on its side too). *Actual:* predicted rise-and-fallback (a), bench pose
   held while down (b).
4. **Severity/**Severity/frequency/confidence:** minor; confidence: high.
5. **Test:** `a_fallen_player_never_enters_or_stays_in_the_bench_view` — fallen
   avatar + qualifying top → `try_enter_bench` false and no Stance sent; bench
   active + avatar becomes fallen → bench exits (Stance off queued).
6. **Impact:** camera only; one refused stance round trip in case (a).

### m11. Toggling walk→fly mid-crank never queues the crank stop (new)

1. **Player sees:** hold Left Mouse on a hand crank, press V to fly: the crank keeps
   driving on the server while the camera flies off (same stuck-actuation family as
   M2, different trigger: a deliberate mode toggle, not focus loss).
2. **Root cause:** `update_crank` runs only in the walking branch
   (`app/planet.rs:129-131`), so in fly mode the `Crank{0,0}` stop transition is
   never generated (`mech_ui.rs:139-144`); `left_held` also stays set across the
   toggle (`app/input.rs:79`).
3. **Scenario:** crank held → V. *Expected:* the toggle ends the crank (stop queued
   before the first fly frame). *Actual:* the machine drives itself until the next
   walking-frame `update_crank` with the button released.
4. **Severity/**Severity/frequency/confidence:** minor; frequency: V mid-crank; confidence: high.
5. **Test:** `toggling_to_fly_stops_the_crank` — active crank, toggle to fly, step a
   fly frame, assert a `Crank{0,0}` was queued and `active_crank` cleared.
6. **Impact:** one queued command; server mech ticks while unattended.

### m12. The stress overlay toggle leaks into survival play (new)

1. **Player sees:** in survival (including a connected game), press O or pick
   "Stress View" on the wheel: a "% share of what breaks it" legend appears, every
   fastened joint gains a 10 cm debug ball that normal drawing never shows, and
   built members are redrawn as plain rods — a debug view LAWS 8 allows only on
   creative/test servers, shown in survival with no stress data behind it.
2. **Root cause:** the client gates the *data* server-side (`inspection` returns
   nothing off a hosted creative server, `planet_net.rs:177-179`) but keys every
   *drawing* decision on the local toggle alone: legend (`hud.rs:38-41` via
   `stress_view.rs:48-50` `heatmap()`), member removal from the normal snapshot
   (`stress_view.rs:88-94`, called unconditionally at `app/planet.rs:179`) and the
   overlay redraw including joint balls (`stress_view.rs:54-83`). With no shares,
   heat is `None`, so survival gets the balls and legend without any colours.
3. **Scenario:** survival game, press O beside a built frame. *Expected (LAWS 8;
   `stress_view.rs:1-13`'s own contract):* nothing changes in survival. *Actual:*
   legend + joint balls + rod redraw.
4. **Severity/**Severity/frequency/confidence:** minor (visual/debug leak, no hidden numbers
   beyond the legend scale); confidence: high.
5. **Test:** `the_stress_overlay_does_not_draw_in_survival` — survival `PlanetView`,
   `stress.on = true`: assert `heatmap()` is `None` (or the legend is not drawn),
   snapshot members survive `leave_out`, and no joint balls are emitted.
6. **Impact:** none on physics; the redraw also costs the M3 poses clone in
   `stress_view.rs:55` whenever toggled on anywhere.

### m13. Wheel-choice paths bypass `release_keys` (new, LAWS 12 duplication)

1. **Player sees:** hold W (walking), Tab, click "White Paper": the drafting pad
   opens and the avatar keeps walking behind it, because the wheel path never
   released the held keys — the N-key path to the same pad does. The same gap lets
   Q-turn rotate the held part over a wheel-opened inventory (M4 by a second door),
   and pad/mech mutual exclusion exists only on the wheel path
   (`hud.rs:132-145` closes the other; the key toggles at `app/input.rs:101-116` do
   not, so N then Tab→Mechanical sequences differ by door).
2. **Root cause:** two entry paths to the same overlays with different guards: key
   actions call `release_keys()` (`app/input.rs:96-116`); `apply_wheel`
   (`hud.rs:125-162`) opens pad/mech/kit/inventory/stress with no release and no
   shared helper with the key paths.
3. **Scenario:** W held → Tab → click DraftPaper. *Expected (LAWS 12, one path):*
   identical guards however the pad was opened. *Actual:* fly keys stay down, the
   avatar walks with the pad open.
4. **Severity/**Severity/frequency/confidence:** minor; frequency: overlay opens via wheel
   while keys/mouse held; confidence: high.
5. **Test:** `wheel_opened_overlays_release_held_keys_like_the_key_paths` — W held,
   wheel-pick DraftPaper/Inventory/BuildKit, assert `walk_axes()` is (0,0) and
   `turning`/`left_held` cleared, matching the key paths.
6. **Impact:** none beyond the unintended walking/rotation.

### m14. Loose things, fresh snapshot vectors, solid hashing and a doubled draft update per fly frame (new, perf)

1. **Player sees:** nothing directly; these are per-frame rebuilds that scale with
   loose-item and cut-solid counts and compound M3 in exactly the scenes that are
   already heavy.
2. **Root cause:** (a) `LooseView::things` rebuilds a `Vec<Thing>` over every drawn
   cell on each call (`loose_view.rs:62-120`) and is called ~3× per walking frame:
   snapshot draw (`loose_view.rs:260` via `planet_view.rs:190`), crosshair aim
   (`planet_aim.rs:77`, once per frame thanks to the aim cache), ground cover
   (`ground_cover.rs:241`); (b) `PlanetSession::snapshot` builds a fresh
   `PhysicsSnapshot` (fresh Vecs) every frame (`planet_net.rs:182-184`) and clones
   per-character `look`/`parts` (`:248-251`); (c) every solid's full spec bytes are
   FNV-hashed every frame to test staleness (`solid_view.rs:74`, `:123` — spec size
   grows with cut history); (d) `draft.update` runs twice per fly frame
   (`app/planet.rs:119-121` before the branch and `:160-162` inside it), re-aiming
   the stake preview and the tape with the pre-move camera the first time.
3. **Scenario:** a much-cut solid (long spec) lying about with many loose stones,
   camera flying. *Expected (LAWS 11):* per-frame work independent of cut history
   and loose count beyond the drawn set. *Actual:* hashing O(spec bytes × solids),
   things rebuilt 3×, draft aimed 2× in fly mode.
4. **Severity/**Severity/frequency/confidence:** minor (perf, unmeasured); confidence: high
   that the work repeats, medium on its share of frame time.
5. **Test:** bench-gated rather than unit: `fell`/`bridge` play-bench phase timings
   (`snapshot`/`scene`/`aim`) before/after a fix that caches `things()` per frame,
   keys solids by (id, spec len/version) instead of rehashing, and updates draft
   once. A unit seam: assert `things()` is built once per frame (counting wrapper).
6. **Impact:** client CPU only.

### m15. Always-on vitals and pocket fills show exact numbers by default (new, LAWS 8 — judgement call)

1. **Player sees:** in ordinary play (inventory closed), "Health 70 % · torso −25 %
   · arms −5 %" and jetpack-gas kilograms at bottom left (`inventory_ui.rs:196-210`,
   drawn unconditionally at `hud.rs:99`), pocket fill bars with exact litre sums
   when the inventory is opened (`inventory_ui.rs:134-143`, `hud_hands.rs:90-107`),
   and exact kilograms in lift refusals ("Too heavy to move (200 kg)",
   `hud_feedback.rs:80-82`, asserted at `:229-232`).
2. **Root cause:** the vitals plate is drawn every frame regardless of inventory
   state (`hud.rs:99`); ADR-0053 kept "own-pocket fill bars and own-body vitals in
   the inventory the player opens (their own pockets and body, felt and inspected by
   deliberate action)" (`docs/adr/0053-no-hidden-knowledge-hud.md:73-75`) — the
   deliberate-action rationale, but the implementation shows vitals without any
   deliberate opening. A person feels a hurt torso, not "−25 %", and cannot sight
   200 kg to the kilogram after a failed lift.
3. **Scenario:** take damage, keep the inventory closed. *Expected (LAWS 8):* felt
   injury in words/pain, numbers only when deliberately inspected (or dropped).
   *Actual:* exact percentages always on screen.
4. **Severity/**Severity/frequency/confidence:** minor; frequency: always; confidence: medium —
   this is a laws/ADR judgement for the lead (ADR-0053 kept these items knowingly);
   flagged because the always-on draw contradicts the ADR's stated rationale.
5. **Test:** `vitals_are_shown_only_when_inspected` (if the lead upholds the ADR
   rationale literally): inventory closed → no vitals plate in the drawn HUD;
   opened → plate present. The refusal-kg case: `plain("200 kg: too heavy to move")`
   carries no kilogram.
6. **Impact:** none (display only). No save/protocol change.

## 4. Suspected, unverified (not findings)

1. **Non-finite/huge poses reach the draw path unsanitised.** `planet_net.rs:195-196`
   passes every pose to the scene with no finite filter; the eyes code documents a
   real 280,000 km drawn-head glitch reaching the client
   (`planet_camera.rs:107-120`, which does guard the own head). Whether a corrupt
   pose can poison siblings (NaN bounds/culling) is render-core's question; the
   client-side fact is only that nothing filters. Frequency unknown.
2. **Cursor grab dropped by the OS while `looking` stays true.** Grab mode is set
   only on the looking toggle (`app/mod.rs:275-290` early-return); per frame only
   visibility is reasserted (`app/planet.rs:299-301`). If Windows drops the grab
   (Alt-Tab, resize), raw device motion still rotates the view while the cursor is
   free — behaviour not verifiable headless here.
3. **Hands word vs. carries transient disagreement.** The hands panel/prompts read
   the server's `Inventory` message (`hud_seen.rs:122`) while `carrying()` reads
   snapshot `Kind::Character.carries` (`planet_aim.rs:255-266`); the two arrive by
   different messages, so a frame or two of disagreement after a grab is possible.
   Unverified end-to-end.
4. **Lighting recompute steps.** Planet lighting recomputes only past 2 % height /
   0.2° elevation changes (`app/planet.rs:253-259`), so hemisphere colours step
   discontinuously at thresholds. Whether the step is visible is unverified
   (screenshot judgement needed).
5. **Bench wheel vs. draft wheel priority.** `Running::wheel` offers the wheel to
   mech-axle and draft before the bench slide (`app/input.rs:149-160`); with staking
   active at the bench, the bench anchor cannot be slid. Intent unverified.
6. **Aim cache key omits braced/bench/walking state** (`planet_aim.rs:229-249`:
   position + forward + drawn tick only). In normal play `drawn_at` advances every
   `update`, so the entry dies next frame; on a frozen clock (M1's closed
   connection) a state toggle at an identical pose could reuse a stale target.
   Folded into M1's scenario rather than a separate finding.

## 5. Scope covered / not covered

Covered: all of `crates/creeer_client/**` listed in the header, the client-side
consumption of `creeer_net` snapshot/interp/predict shapes via `creeer_server`'s
`Connection` (poses memo, aim, prediction advance, stance messages), and the bench
view's full enter/exit surface (Take, movement keys, wheel, mouse look, server
stance replies, walk/fly toggle, fallen transitions). The dedicated bench view and
bench content are merged on this base and were audited as-is.

Not covered (by brief): `creeer_render` internals (render-core owns them; client
effects named only), save/protocol codecs and versioning (parallel `audit-save-net`),
server simulation correctness beyond the consumed shapes (stance refusal/re-tell in
`bench_stance.rs` was read only to judge the client's prediction handling), tree
drawing internals beyond their per-frame call cost, `geom`/`draft_snap` geometry
correctness, and multiplayer behaviour beyond what the client's own code paths do
with `Status`. Interactive modes (`--creative`/`--mech`) were audited by reading;
no finding depends on playing them.

## 6. Old-audit reconciliation (`docs/audits/bug-hunt/client-hud-input.md`)

| # | Verdict on base `cbde6ae7` | Evidence |
|---|---|---|
| 1 wheel sector click also strikes | **Still present** (B1) | `action_wheel.rs:106-110` still layer-painter only; no `wheel.open` guard in `app/input.rs:128-137` |
| 2 refused wield sticks | **Fixed** | Tool keys now read the server's word: `app/planet_act.rs:94-99` sends `HandTool` iff `inventory.hands` is empty, `Drop` iff held; no local `wielding` state remains (grep: no `wielding` field); HUD reads `inventory` (`hud.rs:85-90`). A refusal therefore leaves hands empty and the next press retries instead of inverting. Residual: no predicted hand-tool spawn (hands panel lags one round trip) — the previously tracked round-trip item, not this desync |
| 3 focus loss sticks crank/Shift | **Still present** (M2) | `release_keys` unchanged (`app/menu.rs:53-59`); `swing_held` added to the stuck set |
| 4 closed connection silent | **Still present** (M1) | `status()` still only polled pre-join (`planet_net.rs:96-99`) |
| 5 Q-turn over inventory | **Still present** (M4) | `holding.rs:197-211`, `app/input.rs:170`, `app/planet_act.rs:35-38` unchanged in substance |
| 6 wheel through menu | **Still present** (m2) | `app/mod.rs:135-140`, `app/input.rs:149-165` |
| 7 catch-up cap drops ticks | **Still present** (m1) | `planet_net.rs:131-134` (`behind = 0.0`) |
| 8 rebind click trap | **Still present** (m3) | `app/mod.rs:126-134` (`rebinding.is_none()` in `on_ui`) |
| 9 F6 benches step in planet/system | **Still present** (m4) | `app/mod.rs:298-303` still advances all six before the mode branch |
| 10 Poll spin when hidden/vsync-off | **Still present** (m5) | `main.rs:301` `ControlFlow::Poll`; no `Occluded` arm anywhere in the client |
| 11 settings lost on window close | **Still present** (m6) | `app/mod.rs:109` exits without saving |
| 12 profiler GPU unfed on planet | **Still present** (m7) | `set_gpu` sites unchanged (`app/mod.rs:367`, `app/system.rs:145` only) |
| 13 map zoom unclamped | **Still present** (m8) | `app/system.rs:200-207` still multiplies without bounds |

The earlier audit's "checked and found sound" list was spot-re-verified where this
base touched it: zero-size resize still guarded downstream (render-core, unchanged
caller), settings NaN clamping still to the low end (`settings.rs:123-130`), fly
pitch clamp and boom pull-in unchanged (`fly_camera.rs:89`, `planet_camera.rs:155-179`),
frame-tick splitter tests unchanged (`planet_net.rs:369-398`).

## 7. Open questions for the lead

1. M3/m14 magnitudes: is there a dense-scene frame budget the fix branch should gate
   on beyond `--play-bench bridge --gate`? (Bridge at 6 s in verification may be too
   small a scene to expose the multiplied poses/aim work.)
2. m15: does ADR-0053's "deliberate action" rationale still stand for vitals, given
   they draw unconditionally? If yes, is always-on intended, or should vitals move
   behind the inventory like the pocket detail?
3. m9/m10: should leaving walk mode always leave the bench (including via `--planet`
   headless toggles), and should the server also clear stance on fall (it currently
   only refuses entry while down)?
4. B1 fix shape: block Use/Look while `wheel.open` in input routing, or give the
   wheel a real egui `Area` that consumes clicks? The routing guard also fixes the
   fly-mode dig; the Area approach additionally stops the click reaching egui widgets
   beneath the backdrop.
5. M1: should a closed connection also stop `PlanetSession::update` from stepping
   the prediction (client-side), or only surface + stop sending? (Server-side
   prediction advance after `close()` is `creeer_server`'s call, named here only.)

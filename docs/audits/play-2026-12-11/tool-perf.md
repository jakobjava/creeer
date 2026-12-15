# Playtest 2026-12-11, symptom 4: bad FPS while a tool is held (area `tool-perf`)

Read-only audit at `677f3c4`. Method: end-to-end trace of the held-tool frame path, plus
release benches (`cargo build --release -p creeer_client`, then `--play-bench fell|knap|bridge`).
Temporary counters/gates were used for three runs and reverted (`git status` clean apart from
this file); no production code is changed. All bench numbers are this machine, 1600x900
headless, frames paced at 60 Hz (`play_bench.rs:102-110`), so phase times are the work itself,
not a vsync wait. Run-to-run variance is real (see the two `fell --seconds 8` runs below).

## Root cause in one paragraph

Holding the axe itself is nearly free; the frame is already spent before the tool matters, and
the costs that grow while the player chops are O(history), not O(tool). The GPU render is
~11 ms wall p50 at bench resolution with and without the tool (4 shadow cascades ~5.5 ms of the
~7.7 ms GPU total), so a first-person view filled with a close tree starts near the 16.7 ms
budget. The CPU aim/poses/steered machinery that runs every frame is repeated, uncached work
whose size grows with entities and solid spec bytes: `planet_aim::target` is recomputed
independently by the HUD, the blow sounds and a held swing; every `poses()` call re-samples
all entities and re-steps the aimed-hold prediction; every `Kind::Solid` is fully decoded on
every aim with no distance cull or cache; and each notched tree's drawn solid is rebuilt on
the GPU per blow while the server tick spikes on the cut and then costs ~13 ms every tick for
the felled crown resting on the ground. That is why it feels like "holding the tool is slow":
the axe is the thing that creates notches, solids and felled bodies, and the work they create
is paid per frame and per blow, forever, instead of once.

Known before this playtest: the uncached solid decode, mesh-arena leak and double target
computation were recorded as H9/M12 in `docs/audits/review-7571bdc-a5c339e.md:357-382,571-591`
and are still present in the lines cited below. The felled-trunk tick cost is the recorded
curved-ground face cost (`docs/future-improvements.md`, "A slender face over curved ground":
in `lumberjack` the faces' laws are half the slow ticks). LAWS 11 requires worst-case frame
and tick budgets, and these benches breach the tick side after a tree goes over (below).

## What holding a tool adds per frame, measured

Benches (release, this machine; phases from `play_bench.rs:37-39`):

| Run | Frame p50 / p99 | Own work worst* | aim p50 | render p50 | Server tick p50/p99 |
|---|---|---|---|---|---|
| `fell --seconds 8`, steel axe in hand from t=0 (`play_scripts.rs:87`) | 13.6 / 17.7 ms | 3.9 ms | 0.35 ms | 10.9 ms | 0.35 / 6.1 ms |
| `fell --seconds 8`, no tool ever taken (temporary env gate, reverted) | 13.6 / 21.2 ms | 3.9 ms | 0.33 ms | 10.8 ms | 0.09 / 2.5 ms |
| `knap --seconds 8` (stone picked up at 2.5 s) | 12.4 / (outlier) | 3.6 ms | 0.22 ms | 10.1 ms | 0.10 / 0.8 ms |
| `fell --seconds 45` (tree felled ~22 s, then striking its parts) | 13.9 / 17.6 ms | 4.6 ms | 0.31 ms | 11.0 ms | 9.1 / 14.0 ms, worst 38.6 ms |

\* Worst sum of the six non-render phases after the 3 s warm-up, the bench's own gate metric
(`play_bench.rs:215-217,238`); the gate is 6.0 ms.

GPU passes, `fell` p50: shadow 0-3 = 1.13 + 1.67 + 1.83 + 0.94 = 5.6 ms; scene 1.19 ms;
prepass 0.52-0.87 ms; all passes 7.0-8.0 ms. The windowed game adds present, egui
tessellation and the HUD on top of this, none of which the bench measures.

With-vs-without the axe is indistinguishable in every client phase (frame p50 13.76 vs
13.63 ms; aim 0.35 vs 0.33 ms). The only delta is the server tick (0.35 vs 0.09 ms p50),
the held axe body being stepped by the hosted server. **Idle held-tool CPU cost on the
client is <= 0.1 ms/frame in bench conditions.**

### Per-frame work that holding a tool switches on (real game, not bench)

1. **Aimed-hold prediction.** `Holding::update_with_draft` (`holding.rs:221-380`, called every
   walking frame at `app/planet.rs:139-143`) sends a `Hold` each frame; the connection then
   steps the shared carry law per input (`steered.rs:230-279`, with a prediction-world
   `touching_at` probe per step at `steered.rs:220-228`) and, inside every `poses()` call,
   steps it again sub-tick and clamps the drawn load out of overlaps
   (`steered/drawn.rs:14-56`, `push_out` at `steered.rs:166-184`). `poses()` itself re-samples
   every entity (`client/draw.rs:27-29` -> `interp/clock.rs:347-356`) and is called many
   times per frame (snapshot, trees, solids, aims, HUD). Measured on the `bridge` bench,
   the one bench that sets an aimed hold (`bridge_bench.rs:167`): `steered_drawn` total
   10.0 ms over 4,870 `poses()` calls in 12 s (2.1 us average including inactive calls),
   its `lead_supports` touching probe 5.8 ms over 2,978 calls (1.9 us), `poses()` 61 ms over
   4,969 calls (12 us, bridge entity count). Small here; it is O(poses calls x prediction
   world), and the bench scenes have few predicted bodies. The `fell`/`knap` scripts never
   set an aimed hold (they send `HandTool`/`Pick` and strike directly), so for them this
   path early-returns: 0.10 ms total steered time over 8 s. **The benches under-measure the
   real held-tool path.**
2. **Aim, recomputed per consumer.** One `planet_aim::target` (`planet_aim.rs:39-119`) costs
   two `aim_skipping` raycasts (camera and eye, `:49,103`), a loose-things Vec rebuild
   (`:52-56` -> `loose_view.rs:62-123`, an allocation over every scattered+laid thing within
   40 m), a standing-tree scan (`:76-81` -> `tree_view.rs:219-276`, every tree in the loaded
   cells gets a distance test, near ones segment tests), and a terrain ray march. In the
   real frame it is computed at least twice: HUD every frame (`hud.rs:78`), plus blow sounds
   per blow (`sounds_blows.rs:95,267` via the lazy closures in `sounds.rs:164-166`), plus
   `use_tool` on each held-swing cycle (`planet_view.rs:327-347`). Third person adds five
   more body+tree aims for the camera boom (`planet_camera.rs:61-66,157-160`). Bench aim
   phase (one `target`/frame) is 0.2-0.35 ms p50 with no solids present. `hud_seen::seen`
   then calls `poses()` again (`hud_seen.rs:176`) and `kit_ui::by_shape` (`:171,217`).
   `prompts()` itself is string-building only (`prompts.rs:104-160`), microseconds.
3. **Uncached solid decode on every aim (latent, code-proven, known H9).**
   `aim_skipping` branches on `Kind::Solid` before any reach/along cull
   (`client/aim.rs:184-196`) and `solid_ray` decodes the whole `SolidSpec` bytes and replays
   `SolidBody::from_spec` per call (`client/aim_rays.rs:33-50`, decode at `:40-42`).
   `reach_of(Kind::Solid) = 4.0` exists (`aim.rs:89`) but is dead code for solids, and the
   `AimShapes` cache that exists for bodies (`aim.rs:45,200-210`) is bypassed. Cost is
   O(solids x spec bytes) per aim, x2 aims per `target`, x consumers above, for solids at
   any distance. Instrumented benches saw **zero** `solid_ray` calls (no `Kind::Solid`
   entities in `fell`/`knap`/`bridge` aims, even after felling: the bench's limbing strikes
   hit `Kind::Tree` parts), so this is unmeasured in-scene; it bites once bucked logs become
   replicated solids in a creative world. The same uncached decode is in
   `held_load.rs:101-107` (`bounds()` for a carried solid, called per snapshot person at
   `planet_net.rs:265-266` and per frame via `guide_shape` at `holding.rs:359-362` even with
   no folio staked) and `sounds_things.rs:177-181` (per sound event).
4. **Held-item drawing is not a rebuild.** A made tool in hand is drawn as its pieces'
   boxes (`people.rs:229-242`, added at `app/planet.rs:215-227`): 2-3 box instances, no mesh
   work. `SolidView` rebuilds GPU meshes only on a spec-hash change
   (`solid_view.rs:74-82,109-115`), correctly; but the hash is O(spec bytes) every frame per
   solid (`solid_view.rs:310-314`), the old `MeshId`s are orphaned in the append-only arena on
   every rebuild (`solid_view.rs:151-167`, H9), and each rebuild after a blow is a full
   decode + meshing + upload spike. First-person arms are the same skinned draw as third
   person plus finger posing for the grip (`people.rs:234-245,276`); the skin GPU pass is
   0.008 ms p50. No icon path exists for held items beyond the HUD word.
5. **Held swing repeat.** `ready_to_swing` is O(1) map lookups (`aim_strike.rs:146-158`),
   polled per frame only while the button is held (`app/planet.rs:129-135`): not a cost.
   Its effect is: on ready, a full `target()` plus a strike command
   (`planet_view.rs:331-343`). So while holding the click, the player pays one extra aim and
   one server strike per swing cycle, indefinitely. Each strike on a standing tree promotes/
   clips a solid, replicates the new spec, and rebuilds the client's solid mesh (item 4):
   a per-blow spike train, not a steady per-frame cost.
6. **A wasted whole-tree clone per notched tree per frame (known M12 remainder).**
   `SolidView::emit_standing_notches` calls `trees.find_standing(tree_id)` and discards the
   tree (`solid_view.rs:105`), but `find_standing` returns a cloned `Tree` or grows a fresh
   one past 16 m (`tree_view.rs:127-140`). One notched tree being chopped = one full tree
   clone (or `grow()`) per frame, 60x/s, for a value nobody reads. Grows with every tree the
   player has ever notched and not felled.

### The server tick after felling (the sustained half of the complaint)

In `fell --seconds 45`, before the tree goes over (~22 s) the hosted server's worst tick per
second is 1.7-2.4 ms. From the second it falls it is 13-19 ms **every second, sustained**,
and the run's server stats are p50 9.1 ms, p99 14.0 ms, worst 38.6 ms over 2,700 ticks
(LAWS 11 breach). The client consequences in the same run: prediction set back on 1,296 of
2,707 frames, 500 rewinds replaying 3,857 inputs. This is the felled crown/stem body being
stepped against curved ground every tick (the recorded `lumberjack` face cost above), not
the held axe: it persists after the tool is put away, and it is what a player feels as
"FPS collapsed since I started chopping that tree". Blow ticks add spikes on top (worst
tick 34.6 ms in the felling second in the `--each-second` run).

## Proposed fix (one generic path, no tool special case; LAWS 11, Principle 14)

1. **One aim per frame.** Compute `Target` once per walking frame (keyed by camera/avatar
   pose tick) in `PlanetView` and let HUD (`hud.rs:78`), sounds (`sounds.rs:164`) and
   `use_tool` (`planet_view.rs:331`) read it. Deletes the duplicate computations; also fixes
   the one-frame verb flicker noted in M12.
2. **One decoded-shape cache for solids.** Extend `AimShapes` (`client/aim.rs:45`) to
   `Kind::Solid`, keyed by (entity, spec hash/revision): decode once, raycast the cached
   body, and apply the existing bounding-radius cull (`aim.rs:89,200-213`) before touching
   geometry. Delete the per-call decode in `aim_rays.rs:40-42`. Route `held_load::bounds`
   (`held_load.rs:101-107`) and `sounds_things.rs:177-181` through the same cache (the
   steered probe already caches this way, `steered.rs:248-251`, with the reason in its
   comment). Solids are matter like any body; the cache is per shape, never per activity.
3. **One `poses()` sample per frame.** Memoize `shown_poses` per frame (shared map) so
   snapshot/aims/HUD share one interpolation sample and one `steered_drawn` step, instead of
   re-sampling and re-clamping the held load per caller.
4. **Stop cloning trees for a discarded value.** Give `SolidView` a `standing(id) -> Option<&Standing>`
   lookup; delete the `Tree` return from `find_standing`'s only caller path
   (`solid_view.rs:105`, `tree_view.rs:127-140`).
5. **Free solid meshes on rebuild.** Remove/reuse the old `MeshId`s in `build_cached`
   (`solid_view.rs:151-167`) instead of orphaning them in the arena per blow (H9).
6. **Make the bench measure the real path.** `play_bench` `fell`/`knap` should drive
   `holding.update_with_draft` (aimed hold), the HUD `target`, and a first-person camera --
   or the gate should be renamed for what it measures. As-is it passes (own work worst
   3.9-4.6 ms < 6.0 ms gate) while the real frame's render alone is ~11 ms wall.
   Items 1-3 are what the gate is blind to.

Not part of this fix, already recorded elsewhere: the felled-body tick cost (curved-ground
faces; `docs/future-improvements.md`) and the GPU shadow budget. Crediting an aim cache
with fixing a 13 ms physics tick would be dishonest; LAWS 11 wants both, separately.

Regression test (fails today, code-proven): `aim_decodes_each_solid_once` in the client
aim tests (`creeer_server/src/client/aim_tests.rs`): build a `Connection` with three distant
`Kind::Solid` entities (small `SolidBody` specs encoded as `Kind::Solid`), call `aim()` 120
times, assert the decode/build counter (`aim_shapes_built`, `aim.rs:52-54`, extended to
solids) equals 3 and total aim time is bounded. Today it equals 360 (120 x 3) by
construction at `aim_rays.rs:40`. A second bench-level assertion: `--play-bench fell` with
an aimed hold and a bucked solid in view, aim phase p99 stays under 1 ms after 60 s of cuts
(history-independent); today it grows with cuts/solids by the same lines.

Risk: cache invalidation on spec change (hash/revision keying, as `SolidView` already does);
decode under the existing `AimShapes` mutex (`aim.rs:141`) briefly blocks other aims, as
body-shape builds already do. The per-frame aim memo must key on the camera the HUD draws
with, not a stale one (M12's flicker), or prompts will name last frame's object.

## What I could not verify

- Windowed creative-planet FPS (resolution, present, egui, first-person tree close-up
  overdraw): no interactive run here; all numbers are the headless proxy the brief allows.
- `solid_ray` magnitude in a world with many bucked solids: zero calls in every bench, so
  the cost is proven by construction and prior audit H9, not measured in-scene.
- Whether the user's machine is core-limited (hosted server thread vs render thread):
  bench server timings are per-thread and do not model contention.

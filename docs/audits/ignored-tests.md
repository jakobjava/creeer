# Ignored tests audit — every `#[ignore]` accounted for
Date: 2026-12-10. Base commit: `54b279a` (branch `agent/ignored-tests`).
## Method
- Inventory: every `#[ignore]` in `crates/**/*.rs` — **85 tests** (45 in `creeer_server`, 15 in `creeer_client`, 15 in `creeer_sim`, 4 in `creeer_physics`, 3 in `creeer_terrain`, 2 in `creeer_logic`, 1 in `creeer_fluids`). Lines cited are where the attribute stood at the base commit.
- Each test was run individually in release with its full path from `--list`:
  `cargo test -p <crate> --release -- --ignored --exact <full::path> --nocapture`
  (A first pass with `--exact <fn-name>` matched 0 tests and was discarded as vacuous; the table uses only runs that executed exactly 1 test.)
- Timing is wall time of that `cargo test` on this machine under parallel-agent load, so treat seconds as an upper-bound flavour, not a benchmark (the benches among these tests print their own numbers).
- Classification (per the brief): **(a)** passes now and is a real gate test → un-ignored; **(b)** bench / probe / long scene / by-hand tool → kept ignored with a `slow:` reason; **(c)** fails → kept ignored with a `broken:` reason naming the measured cause. No test body was changed (`LAWS.md` §12); only `#[ignore]` attributes and two stale comments above un-ignored tests changed.
- `cargo xtask fast` / `ci` deliberately do **not** run `--ignored` (`xtask/src/main.rs`: `fast` runs `test --workspace --release --lib`, `ci` runs `test --workspace`, neither passes `--ignored`), and `cargo xtask perf` runs the `creeer_tools`/`creeer_client` bench binaries, not these test bodies. The documented runner for category (b) is therefore the per-test command above (plus the pairs/tools notes below), not the gate — running all of them in the gate would take hours and would fail on (c).
### Running the kept tests by hand
- One test: `cargo test -p <crate> --release -- --ignored --exact <full::path> --nocapture` (full paths in the table).
- Bench pairs (fail without the env var, pass with it — both halves measured 2026-12-10):
  `PHYSICS_STATES=<absolute path to the repo root>/target/agent-tmp/physics_states.bin` for `physics_states::states_written` then `physics_states::states_stepped` (`creeer_client`); `RAGDOLL_STATES=<absolute path to the repo root>/target/agent-tmp/ragdoll_states.bin` for `character::ragdoll_bench::ragdoll_states_written` then `ragdoll_states_stepped` (`creeer_sim`). Absolute paths are required: a test binary runs with its crate directory as the working directory, so a relative path fails `NotFound`.
- Pile/rest-stick pairs write a state file next to the crate (`pile.bin`, `lumberjack-after.bin` by default, `STATE=` overrides) — point `STATE=` somewhere scratchy or delete the file after.
- Fixture writers (`write_v*_fixture`, `write_decoded_references`) **overwrite committed fixture bytes**: run only on an intended format change, then review the diff. Measured 2026-12-10: v5, v6, v7, v8, v9, v10, v11 and the v9 decoded reference all differ from the committed bytes (committed copies were restored with `git checkout` after this audit; the fixture-reading tests still pass against the committed bytes — see `cargo xtask fast`).
- Long ensembles: `play::bridge_demo::tests::the_bridge_is_loaded_and_broken` is broken, not slow — run to completion (178 s, reviewer-verified in `REVIEW.md`) it breaks at tick 1018, before the test weights at tick 2820, so it is kept with a `broken:` reason below. `play::tests::measure_the_work_ceilings` (`creeer_server`, all scenes x 8 headings) did not finish within 420 s on this loaded machine (first run; a rerun was still running after ~11 min and was stopped); it is a bounded loop (fixed scene ticks x fixed heading count), so (b) by design, not a hang (reviewer-verified pass in 663 s).
## Summary
- (a) passes now, un-ignored: **2** — `a_pole_leaning_20_degrees_on_a_narrow_holes_rim_is_still`, `holding_a_post_through_its_backfilling_its_holder_stays_put`.
- (c) fails, kept with `broken:`: **4** — `logs_and_a_sill_are_stepped_over_not_climbed`, `lumberjack_s_trunks_sleep_within_5_s_of_the_last_blow`, `walked_up_its_foot_in_a_hole_a_pole_comes_up_to_stand`, `the_bridge_is_loaded_and_broken`.
- (b) slow / bench / probe / by-hand tool, kept with `slow:`: **79**.
- The two bare `#[ignore]`s at the base commit were both timing benches (`creeer_logic::tests::tmp_timing`, `::tmp_timing2`, added in `f80a629` "F6: simulation domains"); they now carry `slow:` reasons and stay ignored.
## The broken four (measured causes)
- `logs_and_a_sill_are_stepped_over_not_climbed` (`crates/creeer_server/src/play/stepping_gates.rs`): eye within 2 cm and slowest 1.37 m/s pass, but the 30 cm log rises the body at 0.23 m/s against the 0.15 m/s gate — still climbed, not stepped over (ADR-0042 decision 2; `docs/future-improvements.md` "One leg").
- `lumberjack_s_trunks_sleep_within_5_s_of_the_last_blow` (`crates/creeer_server/src/play/rest_tests.rs:112`): trunk 7 (231 kg) still awake 15.0 s after the last blow at 1.4 mm/s, 0.2 mrad/s; gate is all parts asleep within 5 s. (Also a full-length scene, ~23 s.)
- `walked_up_its_foot_in_a_hole_a_pole_comes_up_to_stand` (`crates/creeer_server/src/world/raising_tests.rs`): superseded by first-person placing (G2.10) and failing when run — the pole came up to 54° only against its 30° gate. Its replacement is `build_flow_tests::a_heavy_pole_stood_up_and_set_in_its_hole`.
- `the_bridge_is_loaded_and_broken` (`crates/creeer_server/src/play/bridge_demo_tests.rs:82`): run to completion (178 s, reviewer-verified) the bridge breaks at tick 1018, before the test weights at tick 2820, against its gate that it breaks only under the weights (`bridge_demo_tests.rs:128`).
## Notes for the lead
- `docs/future-improvements.md` still describes the 20° rim pole rolling ("Friction anchors loaded beyond sticking") and the post holder sliding back 0.3 m ("Sliding back while holding through work"); both behaviours now pass their gates (rows below), so those entries want re-checking rather than repeating here.
- The env-pair benches fail with a bare `#[ignore]` run (`<VAR>=<file>: NotPresent`); their `slow:` reasons now name the variable, and the pair order above is the working recipe.

## Full table (85)
| # | Test (full path) | Location (base) | Run outcome | Class / action |
|---|---|---|---|---|
| 1 | `animate::probe_tests::measure_the_motion` | `crates/creeer_client/src/animate/probe_tests.rs:290` | PASS (wall 6.7 s) | (b) slow/by-hand → kept, slow: |
| 2 | `play::tests::measure_the_work_ceilings` | `crates/creeer_client/src/physics_bench_tests.rs:12` | PASS (wall 2.7 s, test 1.87 s) | (b) slow/by-hand → kept, slow: |
| 3 | `physics_profile::profile_bridge` | `crates/creeer_client/src/physics_profile.rs:55` | PASS (wall 14.7 s) | (b) slow/by-hand → kept, slow: |
| 4 | `physics_profile::profile_rocks` | `crates/creeer_client/src/physics_profile.rs:61` | PASS (wall 3.1 s, test 1.31 s) | (b) slow/by-hand → kept, slow: |
| 5 | `physics_profile::profile_stacks` | `crates/creeer_client/src/physics_profile.rs:67` | PASS (wall 1.0 s, test 0.16 s) | (b) slow/by-hand → kept, slow: |
| 6 | `physics_profile::profile_rocks_counts` | `crates/creeer_client/src/physics_profile.rs:74` | PASS (wall 6.1 s, test 5.26 s) | (b) slow/by-hand → kept, slow: |
| 7 | `physics_profile::profile_rock_turns` | `crates/creeer_client/src/physics_profile.rs:96` | PASS (wall 4.0 s, test 3.02 s) | (b) slow/by-hand → kept, slow: |
| 8 | `physics_profile::profile_crash` | `crates/creeer_client/src/physics_profile.rs:153` | PASS (wall 1.2 s, test 0.23 s) | (b) slow/by-hand → kept, slow: |
| 9 | `physics_states::states_written` | `crates/creeer_client/src/physics_states.rs:24` | PASS (wall 1.8 s, test 1.01 s) | (b) slow/by-hand → kept, slow: |
| 10 | `physics_states::states_stepped` | `crates/creeer_client/src/physics_states.rs:45` | PASS (wall 2.1 s, test 1.22 s) | (b) slow/by-hand → kept, slow: |
| 11 | `physics_states::work_ensemble` | `crates/creeer_client/src/physics_states.rs:118` | PASS (wall 24.5 s, test 23.40 s) | (b) slow/by-hand → kept, slow: |
| 12 | `play_bench_tests::frame_work_beside_felled_trees` | `crates/creeer_client/src/play_bench_tests.rs:22` | PASS (wall 20.4 s, test 19.31 s) | (b) slow/by-hand → kept, slow: |
| 13 | `struck_bench_tests::struck_bridge` | `crates/creeer_client/src/struck_bench_tests.rs:54` | PASS (wall 20.4 s, test 17.99 s) | (b) slow/by-hand → kept, slow: |
| 14 | `struck_bench_tests::struck_crash` | `crates/creeer_client/src/struck_bench_tests.rs:60` | PASS (wall 2.2 s, test 1.18 s) | (b) slow/by-hand → kept, slow: |
| 15 | `terrain_mesh::tests::bands_cost` | `crates/creeer_client/src/terrain_mesh.rs:100` | PASS (wall 2.2 s, test 1.36 s) | (b) slow/by-hand → kept, slow: |
| 16 | `pipes::schedule_tests::calibrate` | `crates/creeer_fluids/src/pipes/schedule_tests.rs:182` | PASS (wall 0.8 s, test 0.31 s) | (b) slow/by-hand → kept, slow: |
| 17 | `tests::tmp_timing` | `crates/creeer_logic/src/tests.rs:223` | PASS (wall 0.5 s, test 0.08 s) | (b) slow/by-hand → kept, slow: |
| 18 | `tests::tmp_timing2` | `crates/creeer_logic/src/tests.rs:273` | PASS (wall 0.7 s, test 0.21 s) | (b) slow/by-hand → kept, slow: |
| 19 | `rayon_bound_tests::a_parallel_region_in_a_newton_iterations_rhythm` | `crates/creeer_physics/src/rayon_bound_tests.rs:21` | PASS (wall 2.1 s, test 1.42 s) | (b) slow/by-hand → kept, slow: |
| 20 | `world::ground::rim_probe::trace_a_pole_on_the_rim` | `crates/creeer_physics/src/world/ground/rim_probe.rs:52` | PASS (wall 1.1 s, test 0.30 s) | (b) slow/by-hand → kept, slow: |
| 21 | `world::hessian_probe_tests::probe_hessian_scenes` | `crates/creeer_physics/src/world/hessian_probe_tests.rs:27` | PASS (wall 0.9 s, test 0.03 s) | (b) slow/by-hand → kept, slow: |
| 22 | `world::hessian_probe_tests::probe_hessian_pile` | `crates/creeer_physics/src/world/hessian_probe_tests.rs:115` | PASS (wall 1.5 s, test 0.69 s) | (b) slow/by-hand → kept, slow: |
| 23 | `client::bridge_bench::tests::measure_the_bridge_site` | `crates/creeer_server/src/client/bridge_bench_tests.rs:139` | PASS (wall 23.5 s, test 21.28 s) | (b) slow/by-hand → kept, slow: |
| 24 | `play::break_probe::break_probe` | `crates/creeer_server/src/play/break_probe.rs:43` | PASS (wall 9.1 s, test 5.60 s) | (b) slow/by-hand → kept, slow: |
| 25 | `play::bridge_demo::tests::the_bridge_is_loaded_and_broken` | `crates/creeer_server/src/play/bridge_demo_tests.rs:82` | FAIL (178 s, reviewer-verified: broke at tick 1018, before the weights at 2820) | (c) fails → kept, broken: |
| 26 | `play::bridge_demo::tests::what_the_bridge_costs` | `crates/creeer_server/src/play/bridge_demo_tests.rs:137` | PASS (wall 41.9 s, test 35.81 s) | (b) slow/by-hand → kept, slow: |
| 27 | `play::client_probe::client_work` | `crates/creeer_server/src/play/client_probe.rs:16` | PASS (wall 4.4 s, test 2.99 s) | (b) slow/by-hand → kept, slow: |
| 28 | `play::client_probe::knapping_one_player` | `crates/creeer_server/src/play/client_probe.rs:76` | PASS (wall 1.5 s, test 0.54 s) | (b) slow/by-hand → kept, slow: |
| 29 | `play::deck_probe::deck_probe` | `crates/creeer_server/src/play/deck_probe.rs:22` | PASS (wall 4.9 s, test 3.81 s) | (b) slow/by-hand → kept, slow: |
| 30 | `play::log_bridge::tests::the_log_bridge_is_built_and_fails_under_its_crates` | `crates/creeer_server/src/play/log_bridge.rs:162` | PASS (wall 34.1 s, test 32.48 s) | (b) slow/by-hand → kept, slow: |
| 31 | `play::lumberjack::probe::felled_parts_rest` | `crates/creeer_server/src/play/lumberjack.rs:222` | PASS (wall 68.6 s, test 66.47 s) | (b) slow/by-hand → kept, slow: |
| 32 | `play::pile_probe::pile_write` | `crates/creeer_server/src/play/pile_probe.rs:28` | PASS (wall 11.9 s, test 10.43 s) | (b) slow/by-hand → kept, slow: |
| 33 | `play::pile_probe::pile_step` | `crates/creeer_server/src/play/pile_probe.rs:45` | PASS (wall 7.6 s, test 6.40 s) | (b) slow/by-hand → kept, slow: |
| 34 | `play::poles_probe::poles_settling` | `crates/creeer_server/src/play/poles_probe.rs:17` | PASS (wall 4.4 s, test 3.34 s) | (b) slow/by-hand → kept, slow: |
| 35 | `play::poles_probe::a_pole_settling` | `crates/creeer_server/src/play/poles_probe.rs:135` | PASS (wall 1.4 s, test 0.43 s) | (b) slow/by-hand → kept, slow: |
| 36 | `play::poles_probe::builders_heavy_ticks` | `crates/creeer_server/src/play/poles_probe.rs:185` | PASS (wall 7.7 s, test 6.59 s) | (b) slow/by-hand → kept, slow: |
| 37 | `play::poles_probe::builders_first_ticks` | `crates/creeer_server/src/play/poles_probe.rs:305` | PASS (wall 7.6 s, test 6.13 s) | (b) slow/by-hand → kept, slow: |
| 38 | `play::rest_probe::rest_probe` | `crates/creeer_server/src/play/rest_probe.rs:12` | PASS (wall 66.3 s, test 64.50 s) | (b) slow/by-hand → kept, slow: |
| 39 | `play::rest_probe::rest_probe_ticks` | `crates/creeer_server/src/play/rest_probe.rs:59` | PASS (wall 21.0 s, test 19.85 s) | (b) slow/by-hand → kept, slow: |
| 40 | `play::rest_probe::rest_probe_paths` | `crates/creeer_server/src/play/rest_probe.rs:106` | PASS (wall 31.5 s, test 30.23 s) | (b) slow/by-hand → kept, slow: |
| 41 | `play::rest_probe::rest_probe_alone` | `crates/creeer_server/src/play/rest_probe.rs:153` | PASS (wall 22.9 s, test 21.64 s) | (b) slow/by-hand → kept, slow: |
| 42 | `play::rest_probe::rest_probe_trace` | `crates/creeer_server/src/play/rest_probe.rs:199` | PASS (wall 24.9 s, test 23.62 s) | (b) slow/by-hand → kept, slow: |
| 43 | `play::rest_stick_probe::rest_stick_write` | `crates/creeer_server/src/play/rest_stick_probe.rs:21` | PASS (wall 15.7 s, test 14.67 s) | (b) slow/by-hand → kept, slow: |
| 44 | `play::rest_stick_probe::rest_stick_step` | `crates/creeer_server/src/play/rest_stick_probe.rs:39` | PASS (wall 6.4 s, test 4.55 s) | (b) slow/by-hand → kept, slow: |
| 45 | `play::rest_stick_probe::rest_stick_scene` | `crates/creeer_server/src/play/rest_stick_probe.rs:191` | PASS (wall 21.1 s, test 19.58 s) | (b) slow/by-hand → kept, slow: |
| 46 | `play::rest_tests::lumberjack_s_trunks_sleep_within_5_s_of_the_last_blow` | `crates/creeer_server/src/play/rest_tests.rs:51` | FAIL (wall 24.2 s) | (c) fails → kept, broken: |
| 47 | `play::stepping_gates::logs_and_a_sill_are_stepped_over_not_climbed` | `crates/creeer_server/src/play/stepping_gates.rs:60` | FAIL (wall 1.4 s) | (c) fails → kept, broken: |
| 48 | `play::tests::measure_the_work_ceilings` | `crates/creeer_server/src/play/tests.rs:187` | TIMEOUT (wall 420.0 s; rerun still running at ~11 min, stopped) | (b) slow/by-hand → kept, slow: |
| 49 | `play::toolmaking::probe::slow_ticks` | `crates/creeer_server/src/play/toolmaking.rs:195` | PASS (wall 8.5 s, test 3.03 s) | (b) slow/by-hand → kept, slow: |
| 50 | `play::walking_loads::measure_the_legs_push_on_a_deck` | `crates/creeer_server/src/play/walking_loads.rs:49` | PASS (wall 3.4 s, test 2.08 s) | (b) slow/by-hand → kept, slow: |
| 51 | `play::walking_loads::measure_a_scenes_work` | `crates/creeer_server/src/play/walking_loads.rs:104` | PASS (wall 4.6 s, test 3.76 s) | (b) slow/by-hand → kept, slow: |
| 52 | `play::walking_loads::measure_what_a_person_costs_a_deck` | `crates/creeer_server/src/play/walking_loads.rs:133` | PASS (wall 1.4 s, test 0.65 s) | (b) slow/by-hand → kept, slow: |
| 53 | `play::walking_loads::measure_bridges` | `crates/creeer_server/src/play/walking_loads.rs:267` | PASS (wall 2.9 s, test 2.24 s) | (b) slow/by-hand → kept, slow: |
| 54 | `play::walking_loads::measure_the_footbridges_nails` | `crates/creeer_server/src/play/walking_loads.rs:281` | PASS (wall 7.0 s, test 7.00 s) | (b) slow/by-hand → kept, slow: |
| 55 | `play::walking_tests::measure_moving_on_level_ground` | `crates/creeer_server/src/play/walking_tests.rs:180` | PASS (wall 1.5 s) | (b) slow/by-hand → kept, slow: |
| 56 | `play::walking_tests::measure_slopes` | `crates/creeer_server/src/play/walking_tests.rs:304` | PASS (wall 3.4 s, test 2.52 s) | (b) slow/by-hand → kept, slow: |
| 57 | `play::walking_tests::measure_stepping` | `crates/creeer_server/src/play/walking_tests.rs:336` | PASS (wall 2.6 s) | (b) slow/by-hand → kept, slow: |
| 58 | `predicted::probe_tests::a_lone_avatar` | `crates/creeer_server/src/predicted/probe_tests.rs:25` | PASS (wall 0.9 s, test 0.23 s) | (b) slow/by-hand → kept, slow: |
| 59 | `predicted::probe_tests::client_frames` | `crates/creeer_server/src/predicted/probe_tests.rs:77` | PASS (wall 11.1 s, test 9.55 s) | (b) slow/by-hand → kept, slow: |
| 60 | `predicted::tests::measure_walking_into_crates` | `crates/creeer_server/src/predicted/tests.rs:162` | PASS (wall 83.6 s, test 5.82 s) | (b) slow/by-hand → kept, slow: |
| 61 | `server::tests::carry_walk::holding_a_post_through_its_backfilling_its_holder_stays_put` | `crates/creeer_server/src/server/carry_walk_tests.rs:50` | PASS (wall 8.2 s, test 6.57 s) | (a) pass → un-ignored |
| 62 | `server::tests::carry_walk::measure_walking_and_stopping_with_a_heavy_pole` | `crates/creeer_server/src/server/carry_walk_tests.rs:77` | PASS (wall 2.1 s, test 1.20 s) | (b) slow/by-hand → kept, slow: |
| 63 | `world::digging::tests::probe_blow_times` | `crates/creeer_server/src/world/digging_tests.rs:308` | PASS (wall 9.6 s) | (b) slow/by-hand → kept, slow: |
| 64 | `world::placing_tests::probe_unnailed_stacked_planks_walk` | `crates/creeer_server/src/world/placing_tests.rs:237` | PASS (wall 2.0 s, test 1.11 s) | (b) slow/by-hand → kept, slow: |
| 65 | `world::raising_tests::walked_up_its_foot_in_a_hole_a_pole_comes_up_to_stand` | `crates/creeer_server/src/world/raising_tests.rs:199` | FAIL (wall 5.9 s) | (c) fails → kept, broken: |
| 66 | `world::raising_tests::probe_a_pole_leaning_in_a_hole` | `crates/creeer_server/src/world/raising_tests.rs:311` | PASS (wall 6.4 s, test 5.51 s) | (b) slow/by-hand → kept, slow: |
| 67 | `world::rim_tests::a_pole_leaning_20_degrees_on_a_narrow_holes_rim_is_still` | `crates/creeer_server/src/world/rim_tests.rs:118` | PASS (wall 3.4 s, test 2.38 s) | (a) pass → un-ignored |
| 68 | `abstraction_tests::abstract_the_full_size_powerhouse_makes_what_it_makes_in_full` | `crates/creeer_sim/src/abstraction_tests.rs:106` | PASS (wall 63.3 s, test 60.69 s) | (b) slow/by-hand → kept, slow: |
| 69 | `abstraction_tests::errors_along_the_way` | `crates/creeer_sim/src/abstraction_tests.rs:216` | PASS (wall 8.6 s, test 7.46 s) | (b) slow/by-hand → kept, slow: |
| 70 | `abstraction_tests::when_is_it_steady` | `crates/creeer_sim/src/abstraction_tests.rs:242` | PASS (wall 1.4 s, test 0.47 s) | (b) slow/by-hand → kept, slow: |
| 71 | `character::ragdoll_bench::ragdoll_bench` | `crates/creeer_sim/src/character/ragdoll_bench.rs:96` | PASS (wall 9.3 s, test 8.18 s) | (b) slow/by-hand → kept, slow: |
| 72 | `character::ragdoll_bench::ragdoll_rest_bench` | `crates/creeer_sim/src/character/ragdoll_bench.rs:115` | PASS (wall 42.3 s, test 41.33 s) | (b) slow/by-hand → kept, slow: |
| 73 | `character::ragdoll_bench::ragdoll_states_written` | `crates/creeer_sim/src/character/ragdoll_bench.rs:140` | PASS (wall 23.8 s, test 10.15 s) | (b) slow/by-hand → kept, slow: |
| 74 | `character::ragdoll_bench::ragdoll_states_stepped` | `crates/creeer_sim/src/character/ragdoll_bench.rs:161` | PASS (wall 13.9 s, test 11.57 s) | (b) slow/by-hand → kept, slow: |
| 75 | `save::ages_tests::write_v9_fixture` | `crates/creeer_sim/src/save/ages_tests.rs:47` | PASS (wall 1.1 s, test 0.03 s) | (b) slow/by-hand → kept, slow: |
| 76 | `save::decoded::write_decoded_references` | `crates/creeer_sim/src/save/decoded.rs:51` | PASS (wall 15.0 s, test 0.01 s) | (b) slow/by-hand → kept, slow: |
| 77 | `save::items::tests::write_v10_fixture` | `crates/creeer_sim/src/save/items_tests.rs:61` | PASS (wall 1.0 s, test 0.03 s) | (b) slow/by-hand → kept, slow: |
| 78 | `save::joint_tests::write_v8_fixture` | `crates/creeer_sim/src/save/joint_tests.rs:51` | PASS (wall 14.9 s, test 0.09 s) | (b) slow/by-hand → kept, slow: |
| 79 | `save::machine_tests::write_v7_fixture` | `crates/creeer_sim/src/save/machine_tests.rs:62` | PASS (wall 19.7 s, test 0.08 s) | (b) slow/by-hand → kept, slow: |
| 80 | `save::tests::write_v6_fixture` | `crates/creeer_sim/src/save/tests.rs:115` | PASS (wall 1.1 s, test 0.03 s) | (b) slow/by-hand → kept, slow: |
| 81 | `save::tests::write_v5_fixture` | `crates/creeer_sim/src/save/tests.rs:142` | PASS (wall 1.1 s, test 0.04 s) | (b) slow/by-hand → kept, slow: |
| 82 | `save::trees::tests::write_v11_fixture` | `crates/creeer_sim/src/save/trees_tests.rs:44` | PASS (wall 0.9 s, test 0.04 s) | (b) slow/by-hand → kept, slow: |
| 83 | `chunk_tests::print_chunk_costs` | `crates/creeer_terrain/src/chunk_tests.rs:142` | PASS (wall 1.7 s, test 1.14 s) | (b) slow/by-hand → kept, slow: |
| 84 | `tests::print_elevation_distribution` | `crates/creeer_terrain/src/tests.rs:47` | PASS (wall 0.6 s, test 0.04 s) | (b) slow/by-hand → kept, slow: |
| 85 | `tiles_tests::print_tile_costs` | `crates/creeer_terrain/src/tiles_tests.rs:157` | PASS (wall 0.7 s, test 0.04 s) | (b) slow/by-hand → kept, slow: |

Outcome key: PASS/FAIL is the exit of the single-test run (env pairs show their with-env rerun; without the env var they fail — see above). The TIMEOUT row is the bounded long ensemble `play::tests::measure_the_work_ceilings` (`creeer_server`, reviewer-verified pass in 663 s); the bridge row is the reviewer's completed 178 s run.

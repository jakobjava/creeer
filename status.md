# Status (2026-12-10)

Current truth only. Vision and roadmap: `plan.md`. Milestones: `docs/milestones/`. Decisions: `docs/adr/README.md`.

## Branches

- `main` (`6543bd4`, 2026-12-06): F0–F7, G1, and G2 with G2.11 playability and G2P, merged as "G2: building system, playability & G2P".
- `g2` (`105a1cc`, 2026-12-02): pre-squash tip. Its content is in `main` (squash-merged, so not an ancestor). Retained for reference; `g2p-p1-ground` is superseded.
- `g3` (`4f9ca80`, 2026-12-10): current work, a descendant of `main` (includes `LAWS.md`). Agent branches (`agent/*`: arch-audit, axe-calibration, bark-look, failing-tests, felling-physics, jank-audit, docs-cleanup) run in parallel worktrees. Older branches (`f6`, `f7`, `g1`, ...) are historical.
- Never commit saves (e.g. `planet_world.creeer` if present in a worktree root).

## Current milestone: G3, in progress on `g3`

Loop: measure a site, draft on white paper, stake guides in 3D, power it with composable mechanical primitives, smelt and cast metal (`docs/milestones/g3-plan.md`).

- G3.0 pen-and-paper drafting, staking, measuring tape: **done** (ADR-0044).
- G3.1 composable mechanical power and unified physical solids: **in progress** (ADR-0045, ADR-0046; `--mech` showcase, `--play-bench fell`).
- G3.2 physical heat, smelting and casting: outlined, detailed ADR after the G3.1 playtest.
- G3.3 play scenes and demo: pending.

## Known failing

- `cargo xtask fast`: file length, `fmt` and clippy pass; release tests fail with 16 failures, all in `creeer_server`. Proven pre-existing: the same 16 fail on the clean base commit (`7571bdc`) before any docs-cleanup change. They are being fixed on `agent/failing-tests`. Failing: `play::tests::every_scene_keeps_within_its_work_and_its_bandwidth`; `server::tests::build_deck::the_deck_is_built_by_hand_at_the_site`; `server::tests::build_flow::a_board_nailed_while_held_holds_at_its_last_blow`; `server::tests::build_flow::a_heavy_pole_stood_up_and_set_in_its_hole`; `server::tests::build_flow::a_pole_laid_across_two_logs_and_nailed_to_both`; `server::tests::build_flow::a_stringer_lying_flat_is_rolled_onto_its_edge`; `server::tests::build_flow::two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops`; `world::building::crossing_tests::a_board_nailed_to_one_stringer_is_nailed_to_the_next_and_a_crossing_takes_two_nails`; `world::lod_tests::a_resting_stack_far_away_is_parked_and_comes_back_bit_for_bit`; `world::rim_tests::a_pole_leaning_on_a_narrow_holes_rim_rests`; `world::tree_joints_tests::a_pole_nailed_to_a_tree_carries_a_load_at_its_top`; `world::tree_joints_tests::a_save_keeps_a_pole_nailed_to_a_tree`; `world::tree_joints_tests::felling_the_tree_lets_the_pole_go_and_it_falls`; `world::tree_joints_tests::in_survival_a_player_lashes_a_pole_to_a_tree_aiming_at_the_trunk`; `world::tree_joints_tests::overloaded_the_nail_lets_go_and_the_pole_falls`; `world::tree_joints_tests::unfastened_at_the_trunk_the_pole_lets_go`.
- Awaiting the user's play (not failures): holding at `--bridge` (ADR-0036), sound (ADR-0037), moving and looking (ADR-0042), G3.0/G3.1 playtests (ADR-0044, ADR-0045).
- Open gates on record: piles (ADR-0024) and P2/P3 targets (ADR-0035, not met). All known limits: `docs/future-improvements.md`.

## Next

1. User plays G3.1 (`--mech`, drafting/staking, woodworking), then G3.2 is detailed with its own ADR.
2. G3.3 play scenes and demo; squash-merge `g3` into `main`.
3. Fix the 16 failing tests above so `cargo xtask fast` is green before the merge; do not loosen tests to pass.

## Rules in brief

Full rules: `plan.md` §§1, 5, 6 and the gameplay principles. In short: realistic physics and real-time performance together, never traded; behaviour emerges from fundamental interactions (Principle 14, ADR-0046); research before building, recorded in the ADR; `cargo xtask fast` for commits, full `cargo xtask ci` before milestone merges; gate on physical invariants and frame budgets; max 400 lines per `.rs`/`.wgsl` file, zero `unsafe`, deterministic `f64`. G2P evidence: `docs/validation/g2p-validation.md`.

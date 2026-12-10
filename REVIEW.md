VERDICT: MERGE
Branch agent/law8-hud (3 commits) vs g3, base 54b279a; read full diff (16 files, +236/-335). No prior REVIEW-*.md exists in worktree/HEAD to re-verify.
Gate (rerun): `cargo xtask fast` passes file-length/fmt/clippy/banned-words, stops at release tests.
Server tests: 160 passed, 16 failed, 45 ignored — same 16 names as AGENT_REPORT and base LAWS.md:171 known breaches; diff touches no server code, so pre-existing, not this branch.
Client tests: `cargo test -p creeer_client --release` 176 passed, 0 failed, 15 ignored (matches author).
Preserved, verified untouched by diff: pen-and-paper drafting (`draft_ui/`), staked outlines (`draft_site.rs:187`), aim point/crosshair Can/Far/Plain (`hud_crosshair.rs:40-47`) and `planet_aim::target`.
Law 8 core verified deleted not hidden: `solid_preview.rs` + mod/callers/`planned`/`CachedSolid.solid` gone (grep: no `work_label`/`plan_cut`/`draw_cut_preview` left in client); prompts always "Strike" (`prompts.rs:202`); tree name % gone (`tree_view.rs:291`); work-ring fill gone (`hud_feedback.rs:144`); TurnBlade control still sent (`planet_act.rs:71-72`). No law 1-7/9-12 breach: client-display only, no sim/server change, no test weakened (kg-string expectations changed per law 8; 2 tests added).
1. [minor] ADR number clash: this branch's `docs/adr/0048-no-hidden-knowledge-hud.md:1` vs g3's `docs/adr/0048-tool-work-calibration.md`; sole `git merge-tree g3 HEAD` conflict is `docs/adr/README.md` — lead renumbers at merge.
2. [minor] Server "% through" strings still sent; client only filters at display (`hud_feedback.rs:32-34`, `:120`). Author's deletion list verified exact: `contact_work.rs:165`, `felling.rs:198`, `unbuilding.rs:118`, `made_tools_tests.rs:132`.
3. [minor] Filter applies only to the note channel: a "% through" text arriving as a refusal would still show (`hud_feedback.rs:120`, `!refusal &&`); server currently uses `note()`, so unreachable today.
4. [minor] Exact kilograms still displayed in kept spots, inconsistent with the sight-kg removal: refusal "Too heavy to move (200 kg)" (`hud_feedback.rs:80-82`) and held-name kg (`hud_seen.rs:225`); disclosed in AGENT_REPORT for lead judgement.
5. [minor] Past-tense outcome notes still displayed via `plain()` passthrough, incl. "peeled bark ({:.0} g strip)" (`contact_work.rs:277-284`); disclosed, pending lead/server branch.
6. [minor] Pocket fill bars (`hud_hands.rs:101`) and Health % (`inventory_ui.rs:194`) kept as own-pocket/own-body inspection; disclosed open question, not obviously law-8 progress bars.
7. [minor] No unit test for `tree_view::name` dropping the notch % (`tree_view.rs:291`); disclosed, covered only by compile+grep.

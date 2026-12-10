# Agent report: law8-hud (remove HUD knowledge a person could not see)

Branch `agent/law8-hud`, base `54b279a`. Client-only changes, plus ADR/docs. Server code was
not edited (per brief); the server strings to delete are listed below.

## What changed and why (the physics)

LAWS.md law 8: no progress bars/percentages, no predictions, no labels naming what is about
to happen. The feedback for cutting/felling is the notch deepening, chips flying and the
tree creaking and going over — all simulated, all seen. Everything removed below was the
interface *totalling or predicting* that physics instead of showing it.

### Deleted: the automatic chalk cut-line preview

- `crates/creeer_client/src/solid_preview.rs` deleted (218 lines). It ran the server's
  `plan_cut` under the crosshair every walking frame and drew the predicted cut (and guide)
  in chalk on the wood, and exposed `work_label` ("Notch wood", "Cleave along grain",
  "Saw kerf", "Peel bark", "Bore hole", "Chip stone").
- Callers removed: `main.rs` (mod), `solid_view.rs` (`draw_cut_preview` call in
  `draw_planet`, `planned` field, `work_label` re-export, `entity_solid`/`standing_solid`
  accessors and the now-unread `CachedSolid.solid` field — all only the preview read them),
  `app/planet.rs` (call-site arguments). `draw_planet` now only emits the solids that are.
- Kept, as honest sight: the crosshair itself (`hud_crosshair.rs`, ringed Can/Far/Plain) —
  where the edge lands. Kept untouched: pen-and-paper drafting and staked outlines
  (`draft_ui/`, `draft_site.rs`, ADR-0044) — aids the player put in the world.

### Deleted: labels naming the coming action

- `prompts.rs`: `Seen.planned_cut` and `Seen.blade_turned` removed; an armed aim at a Thing
  or Tree is always "Strike"; the `TurnBlade` prompt conditioned on the predicted kind
  ("Turn blade along grain (cleave)") is deleted.
- `hud_seen.rs`: no longer fills those fields from `view.solids`.
- `action_wheel.rs` / `bindings.rs`: the TurnBlade sector/row no longer say "Across / Along
  Grain" / "(across / along grain)" — now just "Turn the blade (Y)" / "Turn blade 90°".
  The blade-turn *control* stays (Y key, wheel sector, `Command::TurnBlade`): edge
  orientation is the player's own wrist input (law 6) that the server's one `plan_cut`
  reads at the contact. Only the predicted-outcome wording went. Open question below.
- `work_label` is gone with the preview; grep confirms no "Notch wood"/"Cleave along
  grain"/"Saw kerf"/"Peel bark"/"Chip stone"/"Bore hole" strings remain in the client.

### Deleted: percentage/progress readouts of cutting or felling (client-generated)

- `tree_view.rs::name`: dropped "· notch N % through" (and its now-unused `Connection`
  parameter). The name is "tree, N cm thick" — girth by eye, as before.
- `hud_feedback.rs`: the timed-work **ring fill is removed** (it filled by elapsed/total of
  a hidden server duration). The doing is still told in a word ("Fastening…") — the player
  began the work and watches their hands; law 10 feedback without the hidden fraction.
  `work()` still returns the fraction internally only to know when the work is done.
- Server "% through" notes are no longer displayed: `hud_feedback::answer` drops any note
  containing "% through" (`percent_through`). Refusals and other outcomes still show.
  See the server list below.

### Deleted: sight-only kilograms (obvious hidden state found in the grep)

- `hud_seen.rs` and `planet_aim.rs`: crosshair name "worked timber (12.3 kg)" → "worked
  timber". Its mass is felt when lifted, not known by sight.
- `prompts.rs`: "too heavy (200 kg)" / "heavy (70 kg)" → "too heavy" / "heavy" (qualitative
  felt heaviness kept; the lifts logic is unchanged).

### Docs

- New `docs/adr/0048-no-hidden-knowledge-hud.md` (+ index row): prior work (law 8 itself,
  plan principle 13 as amended, ADR-0038, ADR-0044 aids, diegetic-feedback practice),
  decision, measured-and-rejected (toggle-behind-setting, exact-string filter, removing the
  blade-turn control, removing the doing words), validation, limits.
- `docs/future-improvements.md` (Elsewhere): held chalk/scribe marking tool recorded.
- `LAWS.md` law-8 breach row updated: client side done, server strings pending.

## Other HUD text grepped and reviewed (kept, with reasons)

- **Stress overlay + failure readout** (`stress_view.rs`, `hud.rs` legend): KEPT. The data is
  gated server-side to creative servers (`world/site_watch.rs::inspection` returns empty
  unless `creative`); law 8 allows debug views there. Note: the wheel/O toggle can still
  show the empty legend title in survival (no shares/failures data) — flagged below.
- **Builder placement preview + span note** (`builder.rs`, `builder_draw.rs`) and **mech
  placement preview** (`mech_preview.rs`): KEPT, out of this brief's scope. They preview
  where a held/placing part lands (creative builder carry), not a strike's outcome; the
  span note is the measuring the player is doing while placing. Judging them against
  principle 13 belongs to their owners; listed as an open question.
- **Pocket fill bars** (`hud_hands.rs`) and **vitals Health %** (`inventory_ui.rs`): KEPT.
  Own pockets and own body, inspected by opening the inventory; not world-outcome knowledge.
- **Held/placing item weight** (`hud_seen::held_name`, placing branch) and the refusal
  "Too heavy to move (200 kg)" (`hud_feedback::plain`): KEPT — felt weight of what is held /
  just attempted to move.
- **Eye-judged dimensions**: tree girth in cm, felled-log length, target names
  (`hud_seen.rs`): KEPT, pre-existing ADR-0038 naming by sight.
- **Kit catalogue masses** (`kit_ui.rs`), **mech panel design numbers** (`mech_aim.rs`
  hammer kg/rpm): KEPT — creative catalogue / the player's own chosen settings.
- **Debug surfaces**: profiler, F3 planet window health % (`planet_ui.rs`), lab plots,
  sandbox/demo overlays, bench stdout (incl. the play-bench's "last note"): KEPT — debug and
  developer output, not survival HUD.
- **Sounds from notes** (`sounds_blows.rs::driving`): untouched — audio feedback, not HUD text.

## Server strings to delete (other agent's files — NOT edited here)

Client now filters "% through" at the display boundary; these still get sent until deleted:

1. `crates/creeer_server/src/world/contact_work.rs:165` —
   `self.note(by, format!("{verb}: {pct:.0} % through"))` (verb "saw kerf"/"notch";
   also delete the `pct` computation at lines 160-164).
2. `crates/creeer_server/src/world/felling.rs:198` —
   `self.note(by, format!("{:.0} % through", 100.0 * (1.0 - left / whole)))`.
3. `crates/creeer_server/src/world/unbuilding.rs:118` —
   `self.note(by, format!("a cut {:.0} % through", 100.0 * share))`.
4. `crates/creeer_server/src/world/made_tools_tests.rs:132` — test asserting a note
   contains "% through" (will need updating with the deletion).

Still displayed by the client (past-tense outcomes, not percentages — lead/server agent to
judge; listed in ADR-0048): `contact_work.rs` "peeled bark from {species}" (:142), "it goes
over" (:179), and the result messages at :276-287 ("cleaved along grain into {n} pieces",
"split deepening along grain", "sawn through into {n} pieces", "saw kerf deepened",
"peeled bark ({:.0} g strip)", "cut through into {n} pieces", "notch carved", "hole bored",
"chipped"), plus `plan_cut` error strings told verbatim via `self.note(by, why.into())`
(:106, :249).

## Tests

Changed/added (expected values changed only where the *display string* changed by law 8 —
no physics values touched; the server's strikes are untouched):

- `prompts_tests.rs`: heavy-state strings now "too heavy"/"heavy" (test renamed
  `..._named_without_its_kilograms`); new
  `an_armed_aim_is_a_strike_and_no_prompt_names_the_coming_cut` — armed Thing/Tree aim is
  "Strike", no `TurnBlade` prompt, no prompt verb contains notch/cleave/kerf/peel/chip/
  bore/grain.
- `hud_feedback.rs` tests: new `a_note_totalling_a_percentage_through_is_never_shown`
  (all four "% through" shapes dropped; a refusal still shows); ring test renamed
  `work_notes_time_the_doing_and_others_do_not` (same `work()` timing assertions).
- Not added: a unit test for `tree_view::name` dropping the percentage — constructing a
  `TreeView` needs a full forest/terrain; verified by compile + grep instead.

Results:

- `cargo test -p creeer_client --release`: **176 passed; 0 failed; 15 ignored.**
- Focused: `prompts::` + `hud_feedback::` — 14 passed.
- `cargo build --release -p creeer_client`: ok.
- `./target/release/creeer_client.exe --play-bench fell --seconds 6`: completes,
  **trees felled 1**, server p50 0.04 ms / p99 1.06 ms worst 14.63 ms (360 ticks).
  (Render-phase ms in this headless run are environment-bound; not compared to a baseline.)
- `cargo xtask fast`: file-length, fmt and clippy pass; release tests stop at the known
  pre-existing failures below.

Pre-existing failures (not mine): `creeer_server` — 16 failed, 160 passed, 45 ignored.
They are exactly the 16 listed in `status.md` ("Known failing"): `play::tests::
every_scene_keeps_within_its_work_and_its_bandwidth`; `server::tests::build_deck::
the_deck_is_built_by_hand_at_the_site`; `server::tests::build_flow::
a_board_nailed_while_held_holds_at_its_last_blow`, `a_heavy_pole_stood_up_and_set_in_its_hole`,
`a_pole_laid_across_two_logs_and_nailed_to_both`, `a_stringer_lying_flat_is_rolled_onto_its_edge`,
`two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops`;
`world::building::crossing_tests::a_board_nailed_to_one_stringer_...`;
`world::lod_tests::a_resting_stack_far_away_...`; `world::rim_tests::
a_pole_leaning_on_a_narrow_holes_rim_rests`; and six `world::tree_joints_tests::*`.
Proof they are pre-existing on this branch's base: with my changes stashed
(`git stash push`), `cargo test -p creeer_server --release --lib
a_pole_nailed_to_a_tree_carries_a_load_at_its_top` fails identically on the base
("it still leans on the trunk: its top 0.54 m up", `tree_joints_tests.rs:63`) as with my
changes applied; stash popped, tree restored intact. My diff touches no server code.

Net diff (tracked, excl. this report): 115 insertions, 335 deletions; `solid_preview.rs`
218 lines deleted outright.

## What I could not do or verify

- No interactive play (per rules, prefer tests/benches): the visual result — crosshair only,
  no chalk line — is verified by code/test/bench, not by eye in a live session.
- No unit test for the tree-name percentage removal (see Tests).
- `cargo xtask fast` cannot go fully green until the 16 pre-existing server failures are
  fixed by their owner; everything else in the gate passes.

## Open questions for the lead

1. Past-tense outcome notes from `contact_work.rs` (listed above) still display. Law 8 bans
   labels naming what is *about* to happen; these report what just happened and is visible
   (pieces, chips, strip). Keep, or delete with the "% through" strings on that branch?
2. Blade-turn wording: I kept the control and neutralised its labels ("Turn the blade").
   Confirm that is the intent vs. removing the wheel sector entirely.
3. The stress legend title can show in survival when the overlay is toggled (data itself is
   creative-gated server-side). Gate the legend/toggle to creative too?
4. Builder/mech placement previews and the span note: left as-is (placement of a held part,
   creative builder system). Worth a separate law-8/principle-13 judgement by their owner?
5. Pocket fill bars and Health % in the inventory: kept as own-body/own-pocket inspection.
   Confirm the lead agrees they are not "progress bars" in law 8's sense.

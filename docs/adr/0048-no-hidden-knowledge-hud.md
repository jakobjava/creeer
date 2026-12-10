# ADR-0048: No hidden knowledge on the client (LAWS.md law 8)

- **Status:** Accepted (2026-12-10; `LAWS.md` law 8, accepted by the user 2026-12-10).
- **Context:** The client predicted cuts before they happened. `solid_preview.rs` ran the server's
  `plan_cut` under the crosshair every frame and drew the predicted cut-line in chalk on the wood,
  and fed a label ("Notch wood", "Cleave along grain", "Saw kerf", "Peel bark", "Chip stone")
  into the crosshair prompt. Standing trees were named with the notch totalled ("notch 43 %
  through"), solids were weighed by sight ("worked timber (12.3 kg)"), a thing's heaviness was
  stated in kilograms before it was lifted, the timed-work ring filled by the fraction of a
  server-set duration, and server notes totalling a cut as a percentage through were shown
  verbatim. All of it is knowledge a person on site could not see, hear or feel (law 8): the
  notch deepening and the tree creaking are the feedback.
- **Builds on:** ADR-0038 (only what a person on site would know, G2.11 A3), ADR-0044 (aids the
  player put in the world are allowed: pen-and-paper drawings, staked outlines), ADR-0046 (one
  `plan_cut` on the server; this ADR removes only the client's prediction and display of it).
- **Evidence:** `crates/creeer_client/src/{solid_preview.rs (deleted), prompts.rs, hud_seen.rs,
  hud_feedback.rs, tree_view.rs, planet_aim.rs, action_wheel.rs}`; server strings to delete are
  listed under Decision.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| `LAWS.md` law 8 (2026-12-10) and its amendment | No progress bars or percentages, no predictions, no stress or "will it hold?" indicators outside creative/test debug views, no labels naming what is about to happen; aids the player made or placed in the world (drawings, staked outlines, jigs) are allowed precisely because they are things in the world. | **Taken as the rule.** Every removal below is an application of it; the test for any aid is "a thing in the world the player put there, or magic knowledge from the interface?" |
| `plan.md` principle 13, as amended 2026-12-10 | Precision is technology: by eye first, then measuring and marking tools, paper drawings, CAD. Snapping to in-world aids is allowed; magic HUD knowledge is not. | **Taken.** The crosshair (where the edge lands) stays as honest sight; a chalk line the player drew with a held chalk would be an aid, but the automatic predicted line was not drawn by anyone. |
| ADR-0038 (G2.11 A3) | The HUD prompts were already limited to what a person on site would know; the cut preview and its label were added later (G3.1, ADR-0046 work) outside that discipline. | **Adapted back.** The prompts return to one verb ("Strike"); the blade-turn prompt that hung on the prediction goes with it. |
| Diegetic feedback in shipped games (e.g. *Metro*'s wristwatch/clock and lighter, *Dead Space*'s suit-bound displays) | State the player needs is bound to objects in the world or to the body's own senses, not floated as interface totals. | **Taken in spirit.** Timed work is still felt as the hands' own work ("Fastening…"), but no ring fills by a hidden total duration; a cut's progress is the notch itself. |

## Decision

Client side, deleted (not hidden, law 12):

1. **The automatic chalk cut-line preview is gone**, with `solid_preview.rs`, its call in
   `SolidView::draw_planet`, the `planned` footprint it fed, and the cached solids' bodies it
   read. The client no longer runs `plan_cut`. What remains is honest sight: the crosshair
   (ringed when something can be done, per ADR-0038) shows where the edge lands, and the cut
   itself is seen as it is made. Pen-and-paper drafting, staked outlines and the builder's and
   mech placement previews are untouched: they are aids or creative-mode placement, not
   predictions of a strike's outcome.
2. **No label names the coming action.** The armed prompt is always "Strike"; the
   `TurnBlade` prompt conditioned on a predicted kind is deleted, and the action wheel's and
   controls table's grain-outcome wording ("Across / Along Grain", "along grain (cleave)")
   now says only that the blade is turned. Turning the blade itself stays: it is the player's
   own wrist (law 6), the server reads it at the contact, and a person feels which way their
   edge faces. What went is the naming of the outcome it would produce.
3. **No percentage totals a cut or a felling.** The standing tree's name drops "· notch N %
   through" (it keeps its girth, judged by eye). The timed-work ring no longer fills: the
   doing is still told in words, because the player began the work and watches their hands;
   how far along a hidden server duration it is, is not shown.
4. **No number weighs what sight has not lifted.** Crosshair names drop kilograms ("worked
   timber", not "worked timber (12.3 kg)"); "too heavy"/"heavy" stay as felt heaviness with
   no kilograms. What is held keeps its felt weight where it already had it (the placing
   panel).
5. **Server percentage notes are not displayed**, until the server stops sending them. The
   display boundary (`hud_feedback::answer`) drops any note containing "% through".
   Refusals and outcomes still show. The server strings for the server's owner to delete
   (another agent's branch, `contact_work.rs` and neighbours):
   - `world/contact_work.rs`: `"{verb}: {pct:.0} % through"` (verb "saw kerf"/"notch"), and
     the `pct` it computes;
   - `world/felling.rs`: `"{:.0} % through"`;
   - `world/unbuilding.rs`: `"a cut {:.0} % through"`;
   - `world/made_tools_tests.rs`: the test expecting a "% through" note.
   Still displayed, for the lead to judge with that branch (past-tense outcomes, seen as they
   happen, not percentages): `contact_work.rs`'s "notch carved", "saw kerf deepened",
   "cleaved along grain into {n} pieces", "split deepening along grain", "sawn through into
   {n} pieces", "cut through into {n} pieces", "peeled bark ({mass:.0} g strip)", "peeled bark
   from {species}", "hole bored", "chipped", "it goes over", and `plan_cut` errors told
   verbatim (e.g. hardness refusals naming numbers).

Reviewed and kept, as not hidden knowledge in the law-8 sense: the stress overlay and failure
readout (creative servers only, by the server's own gate — `world/site_watch.rs::inspection`
returns nothing elsewhere; law 8 allows debug views there); the debug/profiler/lab windows
(F3 debug view and sandbox benches, not survival play); own-pocket fill bars and own-body
vitals in the inventory the player opens (their own pockets and body, felt and inspected by
deliberate action); the kit catalogue's masses (creative free materials); a held thing's
weight; the eye-judged girth of a tree, length of a log, and span lengths while placing (the
placing note is the tape the player is using); and the mech panel's chosen design numbers
(the player's own settings).

## Measured and rejected

- **Keeping the preview behind a setting**: rejected — a toggle keeps the predictive code path
  (law 12: one path, deleted in the same branch) and a setting cannot make predicted knowledge
  into sight.
- **Filtering the server's "% through" notes by an exact string list on the client**: rejected
  — brittle and it hides code instead of naming it. One pattern at the display boundary
  ("% through"), with the exact server strings listed above for deletion by their owner.
- **Removing the blade-turn control with its prompt**: rejected — edge orientation is a real
  held-tool input the server's one `plan_cut` reads; only its predicted-outcome display was
  magic.
- **Removing the timed-work words with the ring**: rejected — law 10 requires feedback on the
  next frame, and the doing ("Fastening…") is the player's own initiated work, watched as it
  happens. Only the hidden fraction went.

## Validation

- `prompts::tests::an_armed_aim_is_a_strike_and_no_prompt_names_the_coming_cut`: an armed aim
  at a thing or a tree is "Strike", offers no `TurnBlade` prompt, and no prompt verb contains
  a cut word (notch, cleave, kerf, peel, chip, bore, grain).
- `prompts::tests::a_thing_too_heavy_...`: heaviness is named without kilograms.
- `hud_feedback::tests::a_note_totalling_a_percentage_through_is_never_shown`: every server
  "% through" shape is dropped by `answer`; a refusal still shows.
- The whole client test suite and `cargo xtask fast` (file length, fmt, clippy, release tests)
  on the branch; `--play-bench fell` still fells its tree (the server's physics is untouched).

## Cost

Net deletion: `solid_preview.rs` (218 lines) and its callers' preview plumbing, against a few
lines of filter and test. The client also stops running a `plan_cut` and two raycasts per
walking frame.

## Limits

- The server still sends "% through" notes until its owner deletes the strings above; the
  client filters them at the display boundary meanwhile. Past-tense outcome notes (above) are
  still displayed pending the lead's judgement on that branch.
- A cut line the player draws themselves — chalk or a scribe as a held tool, law 8's allowed
  aid — does not exist yet; recorded in `docs/future-improvements.md`.
- The builder's and mech placement previews (ghost placements of a held/placing part) were
  reviewed and left: they place what the hands hold in creative/builder carry, and are another
  branch's system to judge against principle 13, not a strike prediction.

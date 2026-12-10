# W3-4 `tools-items` — implementation plan (ARCHITECTURE.md §5 row)

## 1. Goal

A catalogue tool stops being a parallel kind of matter: creative keys 1–4 spawn the recipe's real
`Item::Made` into the hands, after which it is cut, worn, broken and drawn like any made axe.
One source decides what a blow strikes with — the held entity's head piece — and one function,
`apply_contact`, turns contact + material law into a cut. Player-visible change: creative tools
can now be dropped, worn, come apart and be pocketed; nothing else should feel different.

## 2. Current code map (grep-verified on this tip)

Catalogue (`crates/creeer_sim/src/tools.rs`, 248 lines): `Tool` struct `:28-57` (name, model,
`Kind`, mass/head/length/grip/radius/carry/giration/strike/edge?/teeth?/hardness/tip),
`Tool::all :147-151`, `contact_profile :61-80`, `to_item :83-141` (zero production callers; sole
caller `solid/tests.rs:320`), `problems :157-203` (caller `sim/src/content.rs:163`).
`to_item` bugs: hard-coded densities 700/7850 (`:87,100`); material ids `"birch"`/`"steel_a36"`
(`:93,104`) absent from `data/materials/engineering.ron` (real: `birch_green`, `steel_s235`);
haft radius from clamp formula not recipe `radius` (`:89-91`); blunt heads lose recipe `tip`
(pick 3 mm vs block face).

Surviving held-item path: `Item::head` (`items/assembly.rs:144-150`), `Item::swinging`
(`:135-141` → `Assembly::swinging :102-129`), `Piece::contact` (`items.rs:98-100` →
`items/contact.rs:profile_of :45-66`), `Densities` (`items/kit.rs:66-123`: `of`, `hardness`,
`across`; no `law()` yet — W3-1, §7).

Catalogue branches (the disease):

- `work_tool_of` (`world/contact_work.rs:27-57`): catalogue tool first, else held head (magic
  hardness fallback 3.5e7 `:45`), else fist (1.0e7, tip 0.03). Callers `:83`, `:233`,
  `world/strikes.rs:247`.
- `ready_to_swing`/`blow` (`world/strikes.rs:81-111,163-175`): reads `self.wields` (`:90`);
  `strike::swing(&Tool)` vs `swing_of(Swinging)`; `Swinging.tool: Option<u8>` (`:30`),
  `Blow.tool` (`:40`, only consumer `strike_tests.rs:77`).
- `striking_edge` (`world/felling.rs:53-65`, hard-coded `GROUND_EDGE=1e-5` `:17`): callers
  `felling.rs:168` (dies W3-7) and `world/unbuilding.rs:108` (dies W3-10) — replace the source,
  not those callers.

Other `Option<u8>` sites: state `ServerWorld.tools/wields` (`world.rs:83-84,129,154-155`),
`set_wield` (`world/looks.rs:135-158`), `Drawn::Person.wields` (`looks.rs:29,104`; cleared on
grab `world/carry.rs:127-129`); wire `Command::Wield` (`net/message/command.rs:28,155,271`),
`Kind::Character.wields` (`net/entity.rs:102`, codec `entity_codec.rs:21,28,96`,
`replicate.rs:34,41`); client `Held` (`held.rs` whole: table + model meshes `:13-53`,
`swing_progress(index)` `:61-73`), `AXE=2` + `DrawnPerson.wields` (`people.rs:34-35,49,205-210`),
threading `planet_net.rs:236-264`, keys/toggle `app/planet_act.rs:75-86`;
`digging_head/wear_head/dig` (`world/digging.rs:85,130-160` — catalogue tools never wear, `:142`).

Minimal-touch consumers outside the row's owns list: `hud.rs:107-116` (name by index),
`sounds_things.rs:24,44,308-315` (head mass for timbre via local `wielding`),
`content.rs:158-163`, and `Command::Wield` senders in play/tests (`play/lumberjack.rs:81`,
`play/work.rs:134`, `play/quarry.rs:77`, `client/play_scripts.rs:87`, `looks_tests.rs:48-61`,
`strike_tests.rs:23,137`, `made_tools_tests.rs:49,80,143`, `digging_tests.rs:26`, `carry_tests.rs:193`,
`building_tests.rs:236`, `survival_tests.rs:45`, `trees_tests.rs:100`, `reach_tests.rs:160-163`).
`strike::swing(&Tool)` (`sim/src/strike.rs:48-50`) test callers: `strike_tests.rs:74-84`,
`dig_tests.rs:28`, `making/tests.rs:145,213`, `solid/work_tests.rs:327`, `trees/tests_cut.rs:104`.

`plan_cut` (`sim/src/solid/work.rs:102-381`; file 395 lines — split before extending):
`WorkMaterial :13-44` (deleted by W3-1), `WorkTool :48-54`, `WorkPlan/WorkKind :56-82`
(`line/guide` now dead with the preview). Server pattern duplicated at `contact_work.rs:83-131`
and `:233-303`: build tool → `plan_cut` → apply → Archard wear (`:129,278`) → chips → commit.

Reused machinery: `put_in_hands` (`world/items.rs:340-352`), `Command::Kit`/`drop_kit`
(`commands.rs:147-151`), `Densities::make` (`kit.rs:151-168`).

## 3. Steps (each keeps `cargo xtask fast` green, modulo §7 baselines)

1. **Fix `to_item` in place.** `to_item(&self, &Densities) -> Result<Item,String>`: law density;
   new recipe fields `haft:`/`head:` material ids in `tools.ron`; haft radius = recipe `radius`.
   Still no production caller; update `solid/tests.rs:319-324`.
2. **Equivalence harness (tests only).** For all 4 recipes: `item().swinging()` vs catalogue row —
   mass exact by construction; carry/gyration within 3 cm/5% (current arithmetic: axe carry
   ≈0.705 vs 0.685 m, gyration ≈0.73 vs 0.711 — record actuals as baseline).
3. **Spawn-and-take.** `ServerWorld.tools: Vec<Recipe>`; handler behind the existing creative
   gate: index → `item(densities)` → `put_in_hands` ("hands full" refusal inherited). Wire:
   `Command::Wield` → `Command::HandTool { tool: u8 }` (spawn-and-take; away = existing `Drop`,
   so the tool lies in the world instead of vanishing — law 3). Move all senders (§2) together.
4. **One held-head source.** Delete `work_tool_of`; reader = `carried → head()` + hardness from
   `Densities::law` (no fallbacks; unknown material refuses). `ready_to_swing` locks the held
   `Swinging` numbers (catalogue locks its index today — same physics, and made tools stop
   changing mid-swing); delete `Swinging.tool`/`Blow.tool`; `blow` = `swing_of` for all sources.
   `striking_edge` → `held_edge(by)` (head's real edge radius). Drop `tool` params from
   `dig`/`digging_head`/`wear_head`/`broken_by` call sites.
5. **Delete catalogue state/drawing.** `wields` map, `set_wield` (gate moved to step 3),
   `Drawn::Person.wields`, `carry.rs:127`, `Kind::Character.wields` + codec + `replicate.rs`.
   Client: delete `AXE` and `DrawnPerson.wields`; spawned tools draw via existing made-parts
   path (`planet_net.rs:248-250`); swing animation takes held item's numbers. `Held` deleted or
   shrunk to numbers-only. One `PROTOCOL_VERSION` bump (lead renumbers vs solid-bugs' 39).
   `hud`/`sounds_things` read held entity mass/name by entity id instead of index.
6. **`apply_contact` extraction.** Split `work.rs` (sizing → `work/sizing.rs`) first. API per
   ARCHITECTURE §2 plus hardness (needed by the gates in `plan_cut:134,164`):
   `Contact { profile, hardness_pa, edge_dir, aim_dir, energy_j, impulse_n_s }` (Pa, J, N·s, m)
   and `apply_contact(&mut SolidBody, &MatterLaw, SolidHit, &Contact) -> Result<WorkOutcome,
   &'static str>`, `WorkOutcome { kind, removed_m3, cut, wear_m3 }` = demoted private sizing
   (same ADR-0048 integrals) + `solid.apply` + Archard wear. Both server sites collapse to
   raycast → build `Contact` → `apply_contact` → chips/commit (standing-tree legacy mirror and
   `% through` notes untouched — W3-8). Delete `WorkTool`, `WorkPlan.line/guide`; re-point
   `work_tests*`/`law2_tests` through a `Contact` helper, assertions unchanged.
7. **Delete the catalogue struct.** `Tool`, `Kind`, `Tool::all`, `contact_profile`,
   `strike::swing(&Tool)`, `tools::problems` → `Recipe` (name, model, haft/head materials,
   mass, head, length, strike, edge?, teeth?, tip, haft radius) + loader validating materials
   exist and head<mass; `content.rs:163` minimal update. All §2 test callers re-pointed.
8. **Close-out.** ADR-0046 addendum (Prior work: ADR-0027/3, 0046, audit merge 3; Measured-
   and-rejected: re-reading held tool at blow vs locking numbers — rejected, swap changes blow).
   `future-improvements.md`: `Piece` has no point-radius field, so a spawned pick digs with face
   radius ≈2.5 cm vs catalogue tip 3 mm (quantified by T6).

## 4. Deletion list

| Item | Location |
|---|---|
| `wields` map, `set_wield`, `Drawn::Person.wields` | `world.rs:84`, `looks.rs:29,104,135-158` |
| `Kind::Character.wields` + codec, `Command::Wield` | `net/entity{,_codec}.rs`, `replicate.rs`, `net/message/command.rs` |
| `work_tool_of` + magic fallbacks (3.5e7, 1.0e7, fist 0.03) | `contact_work.rs:27-57` |
| `striking_edge`, `GROUND_EDGE` | `felling.rs:17,53-65` (callers stay till W3-7/W3-10) |
| `Swinging.tool`, `Blow.tool`; `digging_head/wear_head` tool params + "catalogue unworn" | `strikes.rs:30,40`, `digging.rs:85,130-160` |
| `Tool`/`Kind`/`all`/`contact_profile`/`problems`, `strike::swing(&Tool)` | `tools.rs`, `sim/src/strike.rs:48-50` |
| `Held` table+meshes, `AXE`, `DrawnPerson.wields` | `held.rs:13-53`, `people.rs:34-49,205-210` |
| `WorkTool`, `WorkPlan.line/guide` | `solid/work.rs:48-54,76-82` |

Banned-words allowlist: **no entries disappear** (grep-verified: no deleted identifier contains
a banned word; entries in owned files belong to W3-7/8/10 paths). Branch must still run
`cargo xtask banned-words` and show the list unchanged. Expected Δ ≈ −200 lines (ARCHITECTURE
§5); report `cargo xtask` count before/after, justify in ADR if net-positive.

## 5. Tests (player-action driven, LAWS 12; no assertion weakened)

- T1 `a_spawned_axe_and_a_made_axe_cut_a_log_the_same`: spawned axe (step-3 path) vs bound chert
  axe (`made_tools_tests::made_axe`) on 30 cm spruce — per-blow removed volume in ADR-0048 bands:
  steel 10–20 mm/blow at 241 J (`work_tests.rs:90-121`), stone/steel ratio 2.5–7.0 (`:186-227`;
  source `tool-work-calibration.md` §3, 30 cm softwood ≈30–60 real blows).
- T2 `recipes_build_items_with_the_catalogue_swing`: step-2 harness kept; sources are the
  `tools.ron` listings (Gränsfors 2.1 kg axe; Bahco 743 g saw; pick head 2.27 kg).
- T3 `a_spawned_tool_wears_and_comes_apart_like_a_made_one`: 200 stone blows → `wear>0`, edge
  radius grows per `dig::worn_tip`; binding limit = item's own `hold` (was: catalogue unworn).
- T4 `a_spawned_tool_does_not_vanish_and_round_trips_a_save`: survival `HandTool` refused
  ("make one"); creative spawn → `Drop` leaves an item entity of recipe mass → `Grab` works;
  save/load keeps it (ordinary `ITEM` codec).
- T5 `the_held_head_is_the_only_striker`: blunt stick on chert refused by `law()` hardness gate
  (`work.rs:164`, 0.25× ratio); tool swapped after swing start → removed volume bit-identical
  to no-swap run (locking, step 4).
- T6 `a_spawned_pick_digs_in_the_catalogue_band`: `digging_tests` pick case re-pointed; volume
  within ×0.5–2 of catalogue value (band = known tip gap, §3.8; `dig` laws ADR-0032).
- T7 `apply_contact_matches_the_old_plans`: ADR-0048 suite re-pointed entry-point-only (steel/
  stone penetration, dull ratio 0.35–0.55 `work_tests.rs:248-250`, saw-through, cleave/peel/bore).
- T8 existing `a_blow_on_a_free_body_spends_less_than_the_whole_swing` still green.

Rewritten same-fact: `tools.rs` tests (4 recipes build Pick/Shovel/Axe/Saw *shapes*; invalid
recipe refused by loader), `solid/tests.rs:308-324`, `strike_tests.rs:77`, `looks_tests.rs:40-61`,
`made_tools_tests.rs` (`Wield{None}` lines gone). Before/after: `--play-bench fell --seconds 6`
and `--play-bench knap` at steps 2 and 7 — same falls, blows-to-fell inside T1 band, worst-tick noted.

## 6. Risks / early detection

- Swing drift: T2 at step 2 catches it before server changes (energy ∝ I^0.46, so 5% inertia ≈
  2% energy — inside T1; larger ⇒ geometry wrong, not tolerance).
- File limits: `work.rs` 395 lines, `people.rs` exactly 400 — split/delete before adding.
- Determinism: locking swing numbers removes a mutable re-read at blow tick; no new parallelism
  or HashMap order anywhere on the blow path; reach/strike suites re-run at step 4.
- Save/protocol: `wields` is wire-only (never saved) → one protocol bump at step 5, renumbered
  by lead against solid-bugs (39) and W3-3 (debarked). Spawned tools save as ordinary items.
- Visual: authored tool meshes lost; spawned tools draw as haft+head parts (law 4 favours it,
  but flag for lead sign-off with `fell` screenshots). Fallback (model id on `Assembly`) is a
  codec/save change — separate decision, not smuggled in.
- Minimal-touch files (`hud.rs`, `sounds_things.rs`, `planet_act.rs`, `content.rs`, play/tests):
  outside owns list; mechanical substitutions only, reported in AGENT_REPORT.
- Baseline: 16 pre-existing server failures at `7571bdc` — diff failure lists start/end; never hide.

## 7. Dependencies

- **W3-1 matter-law (hard):** delivers `Densities::law(id) -> Option<MatterLaw>` and
  `plan_cut(&MatterLaw,…)` replacing `WorkMaterial` — `apply_contact` targets that signature.
  (Today `agent/w3-matter-law` = merged solid-bugs base only, no `law()` yet; re-grep
  `fn law` at branch start and take the signature it actually lands.)
- **`agent/strike-timing` (hard, steps 4–5):** `Swing::to_blow()`/`raise_time` + per-swing due
  ticks; builds on, never redoes, timing. Its `swing(&Tool)` dies here at step 7.
- **`agent/w3-dead-delete`:** leaves `to_item` for W3-4 by design (§5) — confirm its `tools.rs`
  diff doesn't remove it; protocol bumps renumbered once by lead.
- **`agent/w3-shape-truth` (W3-0) / `agent/solid-bugs`:** only `apply`/`raycast` signatures and
  protocol/save numbers are assumed; `removed_m3` contract unaffected by fragment ownership.
- **`agent/w3-hand-feel`:** owns client `steered.rs` (not the tool table) — sequence `held.rs`
  last-writer-wins at merge.
- **Consumers:** W3-5/W3-6 plug into `Contact` (freeze fields at step 6; profile kinds only,
  never activity names — law 7); W3-7/W3-10 delete the `held_edge` callers left standing.

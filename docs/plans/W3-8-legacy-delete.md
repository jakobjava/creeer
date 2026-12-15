# W3-8 `legacy-delete` — implementation plan

Row: `ARCHITECTURE.md` §5 W3-8 (merge 5), after W3-7. Laws 1, 4, 7, 12.
Line refs at g3 tip `8aff694` (2026-12-11); re-grep at branch start (step 0).

## 1. Goal (3 lines)

The legacy cut summary dies: no `trees::Cut` shadow-record mirrors every played notch, no second
σ=M/W model (`trees::Section`) disagrees with the solid's own section, and the wire/save carry
only the solid's current shape (`SOLI`). What the player notices: nothing intended — same notch,
same fall — but a pre-v18 save's notch now replays *once, at load, into `SOLI`*, instead of being
re-derived from a parallel volume record on every strike forever.

## 2. Current code map

Sim (`crates/creeer_sim`):

| Symbol | Site | Role / callers |
|---|---|---|
| `chop::{chopped, notch_volume, depth_of, angle_between, OPENING, CHIP, FRICTION}` | `trees/chop.rs:23-130` | sizing closed forms. Prod callers: `felling.rs:166,233` (crowned — W3-7 deletes), `unbuilding.rs:108,113` (W3-10 deletes), `contact_standing.rs:131,138-139` (mirror, below). `OPENING` also `trees.rs:194` hinge release, `felled.rs:112`, `spawn.rs:181` |
| `Cut{z,notches}` + `chop()`/`notches()`/`removed()` | `trees/chop.rs:78-124` | the shadow record. `pub use` `trees.rs:40` |
| `Section`/`Notch` (96-gon disc, `CORNERS=96`) | `trees/section.rs:23-148` | second failure model. Prod callers: `felling.rs:193` (crowned buck area-left test), `trees.rs:208,228` (`Tree::load_at`/`self_weight` — check: still live after W3-7?) |
| `slice_section`/`CrossSection` (the surviving model) | `solid/section.rs:14,98` | what the solid plays; W3-8's replacement in both callers above |

Server (`crates/creeer_server/src/world`):

| Symbol | Site | Role / callers |
|---|---|---|
| `Trees.cuts: BTreeMap<u64,Cut>` | `trees.rs:28` | written `contact_standing.rs:118-142`, `spawn.rs:75-79`; read `:49-52` promotion, `trees.rs:227-239` net, `:312,330` save |
| `Trees.bucks` (if left by W3-7) | `trees.rs:41` | crowned path; W3-7 deletes, W3-8 deletes save field |
| legacy mirror block | `contact_standing.rs:110-144` | volume→`Cut::chop` sync (the duplication's heart); `fell(tree,…,cut_snap,…)` `:180` consumes the snapshot |
| `spawn::notch_tree` (pub backdoor) | `spawn.rs:64-84` | fabricates `Cut` then solid; sole prod caller `play/lumberjack.rs:35` |
| `spawn::standing_stem_solid` (runtime copy) | `spawn.rs:144-194` | replays `Cut` into wedges; callers `contact_standing.rs:51`, `spawn.rs:80`. **Distinct from** the save-migration copy |
| `trees_since`/`tree_cut` → `TreeCut{notches}` | `trees.rs:207-241` | `session.rs:278` → `ServerMessage::Trees` (`net/message/server.rs:105`) |
| `saved_trees`/`restore_trees` | `trees.rs:308-350` | `persist.rs` assembly; restore sets `t.cuts` `:330` |
| `fell(…, cut_snap, …)` | `contact_standing.rs:180`, `felling.rs:~71` | hinge/fall from legacy snapshot — after W3-9 the whole handler dies; W3-8 must leave it reading the solid instead |

Save/net:

| Symbol | Site | Role |
|---|---|---|
| `SavedTrees{cuts,bucks,limbing,…}` + `put_cut`/`get_cut` | `sim/src/save/trees.rs:13-56` | `TREE` section (v11+). `trees_from` has **no version gate** today (`save.rs:277`) — W3-8 adds one |
| `save::solids::standing_stem_solid` | `sim/src/save/solids.rs:71-124` | pinned legacy replay (straight rings, 45° wedge). **Zero callers today** (grep: none outside its file) — W3-8 makes it the load migration |
| `SOLI` restore | `server/world/persist.rs:93-103` | `solids.standing` from specs. Pre-v18: empty (no section) → today the runtime `spawn` copy replays `Cut` at first strike. That is the path W3-8 removes |
| `TreeCut{id,z,notches,felled,solid}` + codec | `net/src/message/trees.rs:9-50` | protocol 45 (`net/src/lib.rs:29`). `notches` duplicates the solid in `TreeCut.solid` |
| client consumer | `client/src/tree_view.rs:152,244,300,368-385` | `c.trees` map (`server/src/client.rs:101`); draws notch from `cut.solid` + felled height from `cut.z` |
| `"% through"` notes | — | **already deleted** server-side (comments `contact_standing.rs:166`, `felling.rs:196`, `unbuilding.rs:118`); only the client display filter remains: `client/src/hud_feedback.rs:29-30` |

Legal survivors that must NOT be deleted here: `chop::OPENING` (hinge-opening angle is physics,
used by `trees.rs:194` release until W3-9 replaces hinges with bond release) — relocate, don't
delete (step 2). `SavedTrees.felled/parts/hinged/trunks/cells` stay until W3-9.

## 3. Steps in order (each commit: `cargo xtask fast` green)

0. **Re-baseline.** Grep §2 on the tip; confirm W3-7 landed (`try_limb_or_buck_crowned`, `bucks`,
   `limbing` gone) and W3-5 merged (wood gate gone — in-flight `agent/w3-stone-chip`:
   `lay_chip_outcome`, `sim::knap` deleted). Anything W3-7 already removed moves from §4 to
   "verify absent". Record `--play-bench fell` numbers + save-fixture test list. ADR addendum to
   0046 (Prior work: ADR-0031 decision 4/5, ADR-0048 replay pin; decision: migration replays
   history *as played* — the pinned 45° wedge in `save/solids.rs:111`, never re-derived).
1. **Load migration first (no behaviour change).** In `persist.rs` restore (after
   `restore_trees`, before `solids.standing` assign): if the save predates `SOLI` (version < 18,
   or `save.solids.standing` empty while `save.trees.cuts` non-empty), grow each cut tree
   (`forest.grow(&standing)`) and insert `save::solids::standing_stem_solid(&grown, wood, cut.z,
   Some(&cut))` specs. `Save.version` is available (`sim/src/save.rs:146`). Test §5a green before
   touching anything else — this is the safety net for steps 3–5.
2. **Relocate `OPENING`.** Move the const verbatim (45°, the played notch roof angle) to its
   surviving physics home: `sim::trees::felled` (hinge geometry) or a named const in
   `solid/plastic.rs` if `trees.rs:194` reads better there — pick by grep of remaining readers
   after step 0; record the choice in the ADR. `chop.rs` keeps nothing else.
3. **Strip the runtime mirror.** `contact_standing.rs:110-144`: delete the `Cut` update block;
   `fell()` receives the solid's own section/hinge (`sec`/`prev_sec` already computed `:75,95`)
   instead of `cut_snap`. `spawn::standing_stem_solid` loses its `existing: Option<&Cut>`
   parameter and replay loop (promotion from a *spec* — after step 1, restore already inserted
   the migrated solid, so promotion only ever sees `None`). `notch_tree` re-staged as a real
   `SolidCut::Wedge` applied repeatedly (the W3-9 plan names this same staging) — no `Cut`
   fabrication. `Trees.cuts` field deleted; `trees.log`/`trees_since` now driven by felled
   changes + solid revisions only.
4. **Save format.** Bump save `VERSION` 23→24 (`save.rs:73`). `trees_from(bytes, version)`:
   v<24 decodes the old layout, **discards** `cuts`/`bucks` (already migrated in step 1) and
   keeps the rest; v≥24 layout omits them. `SavedTrees` fields `cuts`/`bucks` (and `limbing` if
   W3-7 left it) deleted; `saved_trees`/`restore_trees` updated. Add v24 fixture (generate from
   a played world; ARCH §4: never repeat the v12–15 fixture gap). All v1–v23 fixtures must still
   load (§5a).
5. **Net deletion (one protocol bump, lead renumbers from 45).** Delete `TreeCut.notches` +
   codec loop (`net/message/trees.rs:12,22-23,35-47`); `tree_cut()` stops mapping
   `cut.notches(r)` (`trees.rs:229,239`). Client `tree_view` notch draw already keys off
   `cut.solid` — verify no `notches` reader remains (grep both crates). `hud_feedback.rs:29`
   filter: delete the now-dead "% through" display filter with its comment in the same commit.
6. **Delete the mirrors.** `trees/chop.rs` (whole file minus relocated `OPENING`), `trees/section.rs`
   (after its two `trees.rs:208,228` callers move to `slice_section` on the promoted solid —
   step 0 must confirm what those callers feed after W3-7; if `load_at` still needs a disc
   section pre-promotion, slice the *recipe* solid instead), `trees.rs:40` re-export,
   `save/trees.rs` `put_cut`/`get_cut`. ADR addendum + `docs/future-improvements.md` sweep for
   mentions. Bench `fell` again; line-count must go **down** net (LAWS 12).

## 4. Deletion list (gone at the end; allowlist = `xtask/banned-words-allowlist.txt`)

| Gone | Site | Allowlist entries that die with it |
|---|---|---|
| `chop` module (`chopped`, `notch_volume`, `depth_of`, `Cut`, `angle_between`) | `sim/src/trees/chop.rs:38-130` | `trees/chop.rs:chop`, `:chopped` (103-104); `trees.rs:chop` (101) |
| `Section`, `Notch` (sim trees) | `sim/src/trees/section.rs:23-148` | — (no banned ident; `tests_cut.rs` entries below) |
| `Trees.cuts` field + mirror block | `server/world/trees.rs:28`, `contact_standing.rs:110-144` | `contact_standing.rs:chop` (43) |
| `spawn::notch_tree` Cut fabrication (fn survives, re-staged) | `server/world/spawn.rs:64-84` | `spawn.rs:chop` (70) |
| `spawn::standing_stem_solid` Cut replay param | `server/world/spawn.rs:144-194` | — |
| save `cuts`/`bucks` fields + `put_cut`/`get_cut` | `sim/src/save/trees.rs:14,19,41-56` | `save/trees.rs:bucks` (93); `save/trees_tests.rs:bucks,chop` (96-97) |
| `TreeCut.notches` + codec | `net/src/message/trees.rs:12` | — |
| tests re-pointed (not weakened): `tests_cut.rs` (whole file), `tests_hinge.rs` chop uses, `contact_work_tests.rs:278` replay test | `sim/src/trees/tests_*.rs`, `server/world/contact_work_tests.rs` | `tests_cut.rs:*` (106-113), `tests_hinge.rs:chop,chopped` (114-115), `trees.rs server: chop` (76), `felled.rs:chop` (105) |

`felling.rs` allowlist lines (49-56) die with W3-7/W3-9, **not** here — do not touch.

## 5. Tests (physical fact + numbers)

a. **Migration identity (the row's proof).** `a_saved_notch_replays_at_the_depth_it_was_played`
   (`contact_work_tests.rs:278`) re-pointed: play a notch in a v11/v16-fixture world (or stage via
   `notch_tree`), save, reload — migrated `SOLI` stem's notch depth equals played depth to 1e-9 m
   (ADR-0048 pin: ~240 mm played must not replay as the naive ~33 mm). All fixtures v1–v23 load;
   v24 round-trips byte-identical for an unchanged world.
b. **No shadow record.** Strike a standing tree 20× via player `Strike` commands; assert
   `trees.cuts` absent (type gone — compile proof) and the solid's removed volume == chips+bark
   mass laid (conservation, 1e-9), section utilisation from `slice_section` identical to
   pre-change values on the same seed (record numbers at step 0; justify any drift from first
   principles in the test comment).
c. **Fall unchanged.** `chopped_from_one_side_it_goes_over_towards_the_notch` fact re-proven
   through blows on the rooted stem (direction of fall within the notch azimuth ±OPENING);
   `--play-bench fell` worst-tick within step-0 budget.
d. **Wire.** `TreeCut` codec round-trip without `notches`; client draws the notch from
   `cut.solid` alone (existing `tree_view` test or new unit on the codec→draw path).

## 6. Risks and early detection

- **Save versioning:** TREE layout change without a version gate corrupts v23 loads silently —
  detect by running the full fixture-load suite at step 4 *before* deleting the decoder's old
  branch (keep old-decode-discarding-cuts until §5a is green, then delete `put_cut`).
- **Migration needs grown trees at restore** — `persist.rs` restore order (forest built before
  `restore_trees`?) is the step-1 risk; detect with the §5a test on a v16 fixture containing a
  cut tree (exists? if the fixture world has no notch, stage one via v16 decode + `notch_tree`
  logic in-test and say so).
- **Determinism:** deleting the mirror must not change blow outcomes — §5b utilisation equality
  on fixed seeds catches drift at step 3, before the save change compounds it.
- **Protocol bump collisions:** lead renumbers (45+); do the bump in step 5 only, once.
- **Perf:** migration replays ≤4 wedges/tree at load only — load-time budget: a 500-cut log loads
  in the same order as one cut (W3-0's shape-truth test pattern); no per-tick cost added.

## 7. Dependencies on in-flight branches

- **W3-7 `crowned-solid` (not yet landed; plan `docs/plans/W3-7-crowned-solid.md`):** assumes it
  deletes `try_limb_or_buck_crowned`, `Trees.bucks`/`limbing`, `ensure_solid`, `felling.rs`
  `chop::chopped`/`Section::cut` callers (`felling.rs:166,193,233`), and leaves
  `SavedTrees.bucks/limbing` present-but-empty. If any remain at W3-8 step 0, they fold into this
  branch's step 3 — say so in the report, don't silently absorb.
- **W3-5 `stone-chip` (in flight, `agent/w3-stone-chip`):** assumes merged — wood gate gone from
  `contact_work.rs`, `Chip` server-side (`lay_chip_outcome`), `sim::knap` deleted. W3-8 touches
  none of that; it only needs `contact_standing.rs`'s mirror to still exist as mapped.
- **W3-9 `rooted-tree` (after this):** assumes W3-8 leaves `contact_standing_tree` alive but
  mirror-free (W3-9 deletes the handler, `Aim::Tree`, `Kind::Tree`, `fell()` hinge path), and
  `OPENING` relocated (§3 step 2) for its bond-release rule to consume or delete.
- **Save/protocol numbering:** lead assigns save v24 / protocol 46+ at merge; branch uses
  next-free numbers locally.

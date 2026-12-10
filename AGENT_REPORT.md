# Agent report: architecture-draft (ARCHITECTURE.md, docs only, no compiling)

Branch `agent/architecture-draft`, base `4fd9adb`. One commit: `cdb5591` adds `ARCHITECTURE.md`
(250 lines, per brief). No code changed; no cargo/rustc run (readonly brief honoured).

## What I changed and why (the physics/design)

Wrote `ARCHITECTURE.md` in the repo root: the shared wave-3 target so parallel agents migrate one
part each onto one design.

- **§1 Matter model:** `creeer_sim::solid::SolidBody` (base + cuts + material + grain) is the truth;
  cells, bonds and the physics `Body`/hulls (≤8, `body_for_solid`) are derived and rebuilt on
  `revision` change. One pack-row `MatterLaw` (orthotropic strengths + Hankinson, `G_c` systems,
  Atkins cutting numbers, hardness, ductile set; pair friction as data) replaces `WorkMaterial`
  hard-codes and the five disagreeing friction literals. One `Bond` type covers internal cell faces
  (derived, area-weighted subdivision, `SolidCut::Sever` logged) and external attachments (roots,
  branch nodes, nails/lashings/glue/welds via the unchanged Eurocode-5 `JointLaw`, hinge bonds).
  Tree/log/plank/stone/tool head/built beam/held thing are each shown as this (§1.4). FEA is the
  solver for slender bonded solids: `assemble` derives beam elements (sections re-sliced from the
  part solid) or rigid cells by one aspect-ratio rule; cutting a member re-slices its section —
  shrink-first, no promotion branch (§1.5). Replacement table for `Standing`/`Tree`/statics/
  `trees::Part`/`Cut`/`Section`/`Item::Piece` geometry/`building::Part` geometry in §1.6.
- **§2 Interaction chain:** one `creeer_sim::apply_contact` (contact → impulse → `plan_cut` removal
  sizing → clip + bond sever → per-tick structural section check). One strike path deletes
  `contact_standing_tree`, `try_limb_or_buck_crowned`, `cut_member`, `knap`/`break_item_with_hardness`
  and raw-plane `advance_saw_cuts` (saw/cam emit contacts); tools become items (`wields` index gone);
  one `sim::aim::cast` raycaster; one carry (placing already deleted — remaining: shared `directly`
  law in client prediction, per-tool raise instead of `TO_BLOW = 0.5·CYCLE`); one joining queue.
  Client prediction = own avatar/load/hands only, shared sim code; client never plans cuts (ADR-0053).
- **§3 Shape source:** one `creeer_sim::trees::skeleton::grow` emitting stem/branch rings + generator
  version; render and client derive from it; three bow formulas and `standing_cut_stem` deleted.
- **§4 Saving/network:** save v17 `SOLI` section (specs + stored bonds; `MECH` v16 kept), truth only,
  derived rebuilt; one-place migration from v≤16 legacy `TREE` records; orphan-Hull data loss on old
  saves documented, not fabricated. Protocol deletions named per branch.
- **§5 Migration:** 15 branches W3-0…W3-14 from arch-audit merges 0a–10 + quality-map/interaction
  findings, each with owned files (non-overlapping for parallel pairs), deletions, line change,
  proving tests/benches and ordering constraints. Net ≈ −3,500 production lines.
- **§6:** clean parts that stay; caveat that the audits' 16-failure/85-ignored counts are at
  `7571bdc` and must be re-baselined (wave-1 merges since changed the ground); 5 open questions.

Key judgement calls, each decided in one sentence in the doc: Candidate A over voxel/peridynamic/tet-FEM
(research verdict); beam cutting re-slices sections from the always-cells truth (no promotion);
terrain stays SDF as the one stated continuum exception; foliage rides bonds as mass (tick budget);
clients never plan cuts (LAWS 8).

## Evidence

- Read in full: `LAWS.md`, `docs/audits/g3-architecture-audit.md`, `docs/audits/quality-map.md`,
  `docs/audits/g3-interaction-audit.md`, `docs/research/unified-matter-prior-work.md` (728 lines),
  ADR-0046/0047/0048/0049/0053, `playtest-notes.md`, `status.md` (partial).
- Verified against current code at `4fd9adb` (audits are at `7571bdc` and stale in places):
  the three pre-emptive strike silos are still live (`contact_work.rs:211,215`,
  `felling.rs:147 try_limb_or_buck_crowned`, `unbuilding.rs:84 cut_member`); wood gate still at
  `contact_work.rs:219-231`; cam magic `6.0e9` still at `mech.rs:311`; powered saw still raw-plane
  (`mech_saw.rs:73`, ADR-0049 deferred `plan_cut`); `SolidBody` still not in any save section
  (save is v16 with `MECH`, no solids section — grep zero hits); server "% through" strings still
  live (`contact_work.rs:180`, `felling.rs:198`, `unbuilding.rs:118`); `TO_BLOW = 0.5*CYCLE` still
  at `strike.rs:30`; `wields: Option<u8>` catalogue index still live; three tree generators still
  live (`sim grow/spine`, render `tree_skeleton.rs`, client `tree_draw.rs`).
- Already-landed work excluded from wave 3 and recorded in the doc header: placing deleted/one
  carry (ADR-0036 amended), `MechWorld` saved v16 (ADR-0049), client law-8 HUD deletions (ADR-0053),
  xtask law checks (ADR-0051), adaptive interpolation (ADR-0050).
- Names spot-checked by grep/read: `SolidBody`/`SolidSpec`/`physics_hulls`/`MAX_PHYSICS_HULLS`,
  `plan_cut`/`WorkMaterial::wood/stone`, `commit_solid`, `ensure_solid`, `body_for_solid`,
  `standing_stem_solid`, `Densities` (`items/kit.rs:66`), `building::Part`/`assemble`/`LONGEST`,
  `make_built`, `come_apart`, `fix_to`, `MIN_LINK_AREA`, `SawHit`/`MechKind::Saw`, `hands_plan::directly`,
  `Kind::Solid`/`SolidEntity`, save sections in `save.rs` (VERSION=16).
- `wc -l ARCHITECTURE.md` = 250 lines. `git show --stat`: 1 file, 250 insertions, commit `cdb5591`.

## What I could not verify

- No compilation or test run (readonly brief): nothing here proves current test status. The audits'
  16 failing / 85 ignored counts are from `7571bdc`; whether pickup-look/law8-hud fixed the
  fastening/placing cluster is unverified — ARCHITECTURE.md §6 requires W3-13/W3-14 to re-baseline.
- Line-change estimates per branch are the arch audit's, not measured by me.
- `docs/future-improvements.md` was not edited (docs-only brief named `ARCHITECTURE.md`); deferrals
  I found (root-plate uprooting, exact disc clip, player-drawn chalk aid) are already recorded there
  per the audits/ADRs, or appear as open questions in §6. Lead may want them cross-checked.
- This overwrites the tracked `AGENT_REPORT.md` left by the merged law8-hud agent; per rules it is
  written but deliberately **not committed**. (The previous content is in git history at `4fd9adb`.)

## Open questions for the lead

1. W3 numbering assumes branches start from a tip containing `4fd9adb` or later; if wave-3 branches
   base on `7571bdc`-era code, W3-3/W3-13 scopes grow (placing deletion, mech save, HUD) — confirm base.
2. The 5 user questions in ARCHITECTURE.md §6 (slender rule value, mean vs characteristic strengths,
   foliage collision, flint/Mode-III `G_c` placeholders, crack scatter) are routed there deliberately;
   none blocks W3-0…W3-2.
3. `Piece.edited: Option<SolidSpec>` (§1.4) is a new saved/net shape — the save/protocol owner should
   confirm it lands in W3-0's v17 rather than as a second bump in W3-4.

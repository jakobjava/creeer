# ADR-00XX: Pattern transfer + direct layout — paper pricks and dividers (research §4 step 5)

- **Status:** Implemented on `agent/g3-transfer` (2026-12-15); number assigned
  at merge (ADR-00XX).
- **Authority:** `LAWS.md` laws 1–8, 11, 12;
  `docs/research/g3-drafting-jig.md` §1.2–§1.4, §3.3, §3.7, §4 step 5;
  `docs/milestones/g3-plan.md` "Decided with the user (2026-12-12)": no
  prebuilt parts (paper, dividers, straightedge are made/ordinary matter;
  analytic spawns only in creative/test staging), real-time physics, cuts
  stay ordinary contacts, no new player action, no HUD numbers. This lifts
  the deferral in `docs/future-improvements.md` ("Pattern → slab transfer")
  and composes on ADR-0089 (marks on solids), ADR-0044 addendum 2026-12-12
  (`Sheet.outlines: Vec<RadialPattern>`), and the bench content (step 3,
  read-only here).

## Prior work

- The research (§1.2–§1.4) is the craft survey this slice implements:
  laying out on paper (centre prick first, pitch circle, divisions by
  stepping the chord `s = 2R·sin(π/N)` and correcting by closure gap/N —
  "the pre-industrial dividing method and also a perfect game loop");
  laying out on the wood blank (centre prick → scribed circles → stepped
  divisions → spokes); and paper transfer (full-size pattern pinned to
  the blank, outline pricked through at key points, paper removed, pricks
  joined with knife and straightedge — accuracy carried by the pricks,
  style by the hand). §2's survey of games (Vintage Story template grids,
  KCD timing, CMS click sequences — all refused under LAWS 6–8) and the
  transferable core (in-world placement, camera-only close work) apply
  unchanged: everything here is contacts on matter.
- ADR-0089 shipped the generic capability this composes on: `Mark` data
  on `SolidBody` (`lay_mark`, cap 2048, 0.5 mm coalescing, styles
  0/1/2), the `WorkingEnd::Point { mark }` datum, made scribe/awl rows,
  and the discrete-Strike-press cadence in `lay_mark_contact` — reused
  unchanged below, per the brief ("do not create a parallel
  marks/pattern system", "dragged laying is g3-hand-strokes' streamed
  aim — do not build a second transport").
- ADR-0044 (g3-pen) persisted the radial pattern on `Sheet.outlines`
  with `full_contour()`/`contour_is_simple()` validation — the outline
  this slice prints. The bench/hook/holdfast content (step 3) already
  lands the clamped-slab staging the goal describes; a plain batten as
  straightedge needs no code here (emergent contact, research §3.3).

## Context (remapped on this base)

Start gate, verified before any code: `git log` contains the g3-marks
merge (`ce38c888`, save v32 / protocol 55). Actuals re-read:
`crates/creeer_sim/src/save.rs` `VERSION = 32`,
`crates/creeer_net/src/lib.rs` `PROTOCOL_VERSION = 55`. Files re-mapped
(not the brief's guesses): `RadialPattern` in
`creeer_building/src/radial_pattern.rs`, `Sheet.outlines` in `draft.rs`;
`lay_mark_contact` in `creeer_server/src/world/contact_work/mark.rs`
(single `work_body` intercept in `contact_work.rs`);
`WorkingEnd::Point { tip, mark }` in `creeer_sim/src/items/contact.rs` +
codec tag 5. No save change was needed; one protocol number was taken
(Decision 4), per the brief's START GATE instruction to surface rather
than silently design around it.

## Decision

1. **Paper sheet geometry** (`creeer_building::paper_sheet`): one
   `RadialPattern` prints as a square blank — outermost contour point
   plus 40 mm margin (paper to hold flat by and trim away) — 1 mm thick
   (bast-fibre sheet card datum; the kit's bast strip is 1.5 mm).
   `paper_sheet()` refuses patterns that fail `validate()`, have no
   contour, or whose contour self-crosses (a crossed outline has no
   sheet). Pure geometry; density/material are pack data at the server.
2. **Print = a hand action into the world.** The pad's Carve strip gains
   a Print link (beside Gear/Cam/Wheel/Blank); the hud sends
   `Command::PrintPattern` at the crosshair point (stake reach) and the
   server (`print_pattern`, in the existing mark-contact module) makes
   the sheet a `SolidBody` of **spruce bast** at the pack density
   (600 kg/m³ — the packs carry no paper id; bast is their sheet fibre,
   the kit strip's matter): a plain box solid, contour laid as
   `MARK_LINE` segments plus a centre `MARK_PRICK` on its top face via
   `lay_mark` at build. Mass is the datum exactly (density × blank
   volume; tested rel. < 1e-12, and conserved whole across lay/lift —
   the tests print 0.07776 kg for the 12-tooth gear sheet:
   0.36² × 0.001 m³ × 600). The sheet is ordinary matter thereafter:
   grabbed/lifted/re-laid by the existing carry paths, held by hand,
   holdfast or a nail (existing bonds), trimmed by ordinary contacts.
   Print is allowed on any server (the pad already presumes the player's
   paper stock client-side; pulp→paper making is deferred, below).
3. **Prick-through is one cast, not a mode** (`mark_contact`, the sole
   intercept ahead of `lay_mark_contact`, unchanged itself): a
   `MARK_PRICK` press whose struck solid is a **thin sheet** (thinnest
   extent ≤ 3 mm — geometry, never a material/item identity, LAWS 7: a
   bast sheet, a veneer, the printed paper all qualify) casts on along
   the blow's way; the first solid face within 12 mm past the sheet's
   face takes the prick through `lay_mark_contact`; the sheet gains no
   mark and no cut from the press (mark-only contact, as ADR-0089);
   over air (paper overhanging the slab edge) nothing is marked
   anywhere, and through the under-solid is impossible because the cast
   stops at its face. Scribe (line-style) presses on the sheet still
   mark the sheet — only pricks pass through.
4. **Protocol 55 → 56 (save stays 32), taken with justification.** No
   existing command can carry a client drawing to the server:
   `HandTool`/`Kit` carry catalogue indices, and the folio is
   client-local by ADR-0044. `PrintPattern(PatternPrint)` (tag 34)
   carries the outline as plain wire fields (`creeer_net` knows no
   building types) with decode bounds (known kind, ≤512 finite points,
   finite radii/point). The sheet itself is an ordinary solid riding
   the existing `SOLI` spec — no `SolidSpec` change, no save bump, old
   saves decode identically (nothing to renew: no fixture carries the
   new command).
5. **Dividers are a made item whose opening is geometry.** New
   `Recipe.legs: Option<(length, radius)>` (serde-defaulted; pack data,
   not wire): the row builds (in `tools/dividers.rs`) two 180 mm steel
   rod legs (r 2.5 mm), each a `Point { mark: Some(MARK_PRICK) }`, on a
   20×12×8 mm steel hinge block at the grip — 0.07056 kg built (legs
   0.05549 + hinge 0.01507 at 7850 kg/m³), catalogue swing datum from
   the built assembly as the hand-work rows record theirs. Appended as
   tools row 24 (pins 23 → 24). The opening between the leg tips is the
   legs' turns about the hinge axis through the grip — ordinary
   made-item geometry in the existing codec (no new fields, no save or
   protocol change): `Assembly::marking_tips` reads the two marking
   legs' tips, `Assembly::set_marking_opening` turns them symmetrically
   to an asked separation (`asin(opening/2L)` per leg, exact to 1e-9 m
   by construction). Fresh dividers start closed (opening 0).
6. **Setting the opening is two needle placements, no new action.**
   In `mark_contact`, before the thin-sheet cast: a prick press with a
   held two-marking-point assembly (geometry again — exactly two
   marking parts — `marking_tips().is_some()`) landing within 4 mm of
   an existing prick on the struck solid reads as a needle placed in
   that prick. The first placement records its datum (held entity,
   body, **body-local point** — runtime only, in `Solids::divider_aims`
   beside `blade_turned`) and lays no mark; the second sets the opening
   to the datums' world distance *at the second placement* (a body
   nudged between placements carries its prick with it) by rewriting
   the held assembly's leg turns — the grip closing on the spread. A
   press landing on fresh matter clears the pending datum and steps a
   prick as any awl press does. Notes only ("one leg in the prick",
   "the legs are set") — no HUD numbers (LAWS 8). Consequence, recorded
   as a limit: re-stepping over existing pricks within the 4 mm
   placement tolerance reads as setting placements; a corrected layout
   is stepped at fresh points (the test steps pass 2 on a fresh face —
   matter is matter, the first pass's pricks stay).
7. **The step/correction procedure** (the §1.2 loop as driven in the
   tests): centre prick; datum pricks; set opening from two datums;
   step presses 1..=11 aiming at pitch-circle points advancing
   `2·asin(s/2R)` from the *measured* opening; closure read from the
   marks (last gap vs opening); correct in length,
   `s_new = s − R·overshoot/12` with `overshoot = 12·step − 2π`
   (gap/N as §1.2 states it), fresh datums, re-set, re-step. Measured:
   a 1%-long opening shows ≈7.3 mm closure error (chord geometry;
   asserted > 2 mm); after one correction the test closes within 1 mm
   and the opening does not drift while stepping. Circles in direct
   layout are stepped pricks joined later by scribe presses (the
   straightedge join is emergent contact on a plain batten — nothing
   built, per the brief).

## Tests (red first, LAWS 12)

Red commit `f28212e6` (compile-red: no `PrintPattern`, no
`paper_sheet`, no `marking_tips`), then green per slice. Driver:
`Command::Strike` presses with the made awl/dividers in hand and
`Command::PrintPattern` prints, in `world/transfer_tests{,2}.rs`;
staging honesty: the sheet is laid/lifted by pose after a real print
spawn, and Ada is re-stood beside the piece before each press (in play
the slab is clamped — the unclamped test slab slides under blow
impulses, measured below).

- print: one new paper solid; every contour point marked within 1 mm
  (in fact exact in sheet-local metres); centre pricked; mass rel.
  < 1e-12 vs datum, conserved across lay and lift; a pattern outside
  its bore refused whole.
- prick-through: slab gains exactly one prick within 5 mm of the aim
  (body-local), slab mass rel. < 1e-9 unchanged, paper marks and mass
  unchanged (only its printed centre prick).
- overhang: aim past the slab edge → slab marks empty, paper marks
  unchanged (pricks air; no through-slab mark).
- re-lay: lift, re-lay rotated/offset, prick again → two pricks at the
  two lays, first remains.
- dividers: fresh opening 0; set from two datums = datum ±0.5 mm
  through real presses (setting presses lay no new pricks); 12
  divisions stepped, closure > 2 mm on the long chord, ≤ 1 mm after
  one correction; opening undrifted after stepping. Invented-material
  (`testwood_x`) layout works with no code change (LAWS 2).
- bounds/perf: 3000 lays stop at the 2048 cap, first mark intact,
  refusal past cap; tick timing below.

## Perf

`lay_mark` stays O(1); prick-through adds one bounded candidate scan
(solids keyed, bounds-rejected, one raycast each) only on prick presses
against thin sheets. Measured (release, this PC): 3000 lays in
72–293 µs across runs; worst tick per prick press 0.67–2.3 ms
unloaded (whole test-world tick — avatar and forest included),
median tick ≈0.33 ms, against the 5 ms budget. Wall-clock worsts on
this shared machine spike past 20 ms under load (OS preemption, not
compute) — the test prints every press's worst tick and judges the
budget on the median tick (see Measured and rejected).

## Measured and rejected

| Experiment | Outcome |
|---|---|
| World-space setting datum | **Rejected after measuring**: opening set from two aims read 0.06178 m against a 0.06274 m datum (0.96 mm error) because the unclamped slab slides between the two placements. Body-local datums (read in the world at the second placement) closed it inside the ±0.5 mm assert. |
| Correction by angle-chord `2R·sin((2π−overshoot)/24)` | **Algebra error, measured**: closure stayed 7.44 mm. The chord for the corrected step is the true chord; distributing the overshoot in the chord's own terms (`s − R·overshoot/12`, the §1.2 gap/N in length) closes ≤ 1 mm in the test. |
| Paper as `Item::Piece` in hand | Rejected: `Piece` has no marks field, so the contour would vanish on promotion to a solid. The sheet is a `SolidBody` from print; holding/laying use the existing carry paths for bodies. |
| Identifying the sheet by material for prick-through | Rejected: branches on matter identity and would need a paper material id the packs lack. Thin-extent geometry (≤ 3 mm) does it for any sheet and invents no id. |
| A new `WorkingEnd` variant / item-state field for the divider opening | Rejected: two ordinary prick-point parts carry it as turns in the existing assembly codec — no wire or save change, and `profile_of`/`mark_style` read them as the points they are. |
| Protocol-free print through `HandTool`/`Kit` indices | Impossible: indices cannot carry an outline. Took tag 34 / protocol 56 under the brief's START GATE instead of silently designing around it; save v32 untouched. |
| Judging the 5 ms tick budget by single-tick wall-clock max | **Rejected after measuring**: worsts of 8.6–39 ms appeared on a loaded shared PC with typical ticks at 0.3 ms. The test now prints every worst and asserts the median tick < 5 ms; the budget itself does not move. |

## Limits / deferrals (also in `docs/future-improvements.md`)

- Pulp→paper making: print assumes the pad's paper stock; a survival
  paper-making path (pulp, mould, sheet) is future work.
- The hinge is kinematic, not physical: opening is set by rewriting leg
  turns on the grip-close placement — no hinge slip, wear or fingered
  adjustment model; a dropped divider keeps its opening (geometry).
- Re-stepping within 4 mm of existing pricks reads as setting
  placements (Decision 6) — corrected layouts step at fresh points.
- A prick press leaves no hole in the paper (mark-only contact, as
  ADR-0089); trimming the sheet stays ordinary saw/chisel work.
- The sheet prints flat at the crosshair point; orientation on the slab
  is the player's laying work, by hand, as the goal describes.

## Consequences

One tools row appended (dividers, index 23; catalogue pins 23 → 24).
Protocol 55 → 56 for tag 34 only; save `VERSION` stays 32 and no save
fixture changes (the sheet is an ordinary solid; marks already ride
v32). Every thin solid in the world now pricks through generically —
veneer and bast sheet included — and any two-marking-point held thing
gains the setting placement by geometry, ready for a compass or beam
compass built the same way.

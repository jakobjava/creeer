# ADR-00XX: Marks on solids — scribe/awl as made items (research §4 step 1)

- **Status:** Implemented on `agent/g3-marks` (2026-12-15). The lead assigns
  the number at merge (parallel ADRs use the literal `00XX` name).
- **Authority:** `LAWS.md` laws 2, 3, 4, 5, 6, 7, 8, 11, 12;
  `docs/research/g3-drafting-jig.md` §1.3–§1.4, §3.1, §3.3, §3.7, §4 step 1;
  `docs/milestones/g3-plan.md` "Decided with the user (2026-12-12)": no
  prebuilt parts (scribe/awl/chalk are made items through the existing
  making path), real-time physics, cuts stay ordinary contacts, no new
  player action, no HUD numbers from marks. This lifts the deferral in
  `docs/future-improvements.md` ("Marks the player makes") for scribe/awl.

## Prior work

- The research (§2, §3.1–§3.3) surveys how real layout is done (awl pricks
  the centre, dividers/stepping prick the divisions, knife joins them on
  the waste side; paper patterns are pricked through, §1.3–§1.4) and how
  games that handle close work either replace the world with a template
  minigame (refused: LAWS 6–8) or move the camera (Creëer's path). What
  transfers here is only the generic capability: **marks stored on a
  solid**, laid by a held point tool through the one contact path.
- `docs/research/g3-drafting-jig.md` §0 (verified in-tree survey): the
  contact profiles already carry a scribe/awl as `WorkingEnd::Point` →
  `Blunt` data with no new profile needed; the only missing pieces were
  marks on solids, a mark datum on the point, and the made tools.
- Knife-scribed lines in wood are ~0.2–0.5 mm wide and sever surface
  fibres (§1.3) — the coalescing tolerance and ribbon widths below take
  their numbers from that band, not from appearance tuning.

## Context (remapped on this base)

Start gate: the w3-crowned-solid merge (`c588349a` plus its seam commits)
is an ancestor of this branch, verified before any code. The codec files
on this base (re-mapped, not the brief's guesses): `SolidSpec` +
`SolidBody::spec/from_spec` in `crates/creeer_sim/src/solid/spec_codec.rs`,
`SolidBase`/`SolidCut`/`Shape` codec in `solid/codec.rs` (re-exports
`SolidSpec`), `SOLI` section in `save/solids.rs` (specs ride it unchanged;
no parallel codec was made). Save `VERSION` was 31, protocol 54 at branch
start; both are bumped by one here (32 / 55).

## Decision

1. **Mark data.** `Mark { a, b, style }` (body-local metres; `a == b` is a
   prick dot) in `solid/marks.rs`, styles `MARK_LINE` 0 (scribe),
   `MARK_PRICK` 1 (awl), `MARK_CHALK` 2 — sim constants carried as
   tool-piece data, never branched on by item/tool id (LAWS 7).
   `SolidBody.marks: Vec<Mark>` (+ `PartialEq`) and `SolidSpec.marks` as
   the trailing field after `heat`, exactly how heat/pith landed:
   standalone/network bytes always carry it (protocol 55; network readers
   decode `u32::MAX` version = latest), versioned save readers below 32
   decode missing = empty. Decode bounds the count (49 bytes/mark against
   the bytes left, then the lay cap) and refuses unknown styles.
2. **`lay_mark(a, b, style) -> bool`** (the one laying entry; the future
   streamed-aim transport feeds it unchanged): refuses non-finite points
   and unknown styles; coalesces a consecutive collinear same-style
   segment into the previous mark when the start is within 0.5 mm of the
   previous end, the joint deviates ≤0.5 mm laterally from the joined
   line, and travel continues in the same direction; a first-press dot is
   grown into by its successor segment; an exact repeat (dot or segment)
   is refused. Hard cap `MAX_MARKS = 2048` per solid (refuse beyond;
   extension of the last mark at the cap is still allowed since it appends
   nothing). 2048 ≈ 100 kB of spec worst case — generous against the few
   hundred purposeful marks a reachable face takes, bounded like the cell
   caps. O(1) amortised (last mark only).
3. **Marker datum.** `WorkingEnd::Point { tip, mark: Option<u8> }`
   (`items/contact.rs`): `mark: Some(style)` is the smallest generic hook
   — the point's profile of contact stays `Blunt { tip_radius }`, and the
   style rides as data. A pick's point is `mark: None` and lays nothing.
   Item codec: plain points keep tag 4 byte-for-byte; marking points are
   tag 5 (`tip` f64 + style u8, validated ≤ chalk). `Recipe.mark:
   Option<u8>` (serde-defaulted, so old packs parse) builds the datum;
   `problems()` refuses a style > chalk or one on an edged/toothed/bored
   head.
4. **Laying (server-judged, one contact path).** Cadence mapped first:
   today's only held-tool contact is the discrete Strike swing — client
   `Action::Use` (left click) sends one `Command::Strike`, the server
   locks the head (`LockedHead`, now carrying `mark_style` from the held
   piece's datum), and the blow lands through
   `world/contact_work.rs::work_body` → `apply_contact`. There is no
   held-Use streamed aim today, and none is built here (brief: continuous
   streamed-aim drag is g3-hand-strokes' transport, built once there).
   Wired cadence: **discrete Strike presses**. In `work_body`, after the
   solid/hit resolve and before the workpiece law (a mark needs a
   surface, not a fracture law — LAWS 2), a locked head with
   `mark_style` takes `lay_mark_contact` (`contact_work/mark.rs`):
   - style prick (1): a dot per press;
   - line styles (0, 2): a segment from the previous same-style point on
     that solid to this press's hit, else a dot a successor grows.
   Mark-only contacts call no `apply_contact`: no volume moves, no cut
   energy or wear is charged (mass ledger exact, tested to rel. 1e-9), and
   the binding bears the same force an unworked blow bears. The commit is
   whole-spec (marks ride the spec; no cut message, no revision bump).
   A knife-scribe bearing down to a ≤0.1 mm Peel scratch is deferred to
   g3-hand-strokes (below): today's Blunt sizing cannot make a bounded
   sub-mm peel from a press, and inventing one here would be the second
   aim transport the brief forbids.
5. **Made tools (append-only rows 22–23 in `data/tools.ron`).** Scribe:
   steel point (style 0, tip 0.2 mm — inside the brief's 0.1–0.3 mm datum
   band) in a birch haft, 0.20 m, exactly 0.08081829546217331 kg built
   (rod haft r = 11 mm + 60×6×6 mm steel block at pack densities 840/7850).
   Awl: short haft, style 1, tip 0.5 mm, 0.22 m, 0.0898815504232087 kg.
   Both `Recipe::item`-built like every row (mass exact by construction;
   `carry`/`gyration`/`strike` are the built items' actuals, computed
   from the same rod+block geometry `Recipe::item` spawns, as the
   hand-work rows record theirs). Nearest existing `model` datum per row
   ("axe", the shipped hand-tool rows' precedent). **No chalk row:** the
   pack has no chalk material id and new materials are out of scope here
   (existing ids only); `charcoal` is a fuel lump, not chalk. Style 2
   exists in the spec/render so a future chalk material needs no format
   change.
6. **Cut pruning.** `SolidBody::apply` prunes after every cell-changing
   cut: a mark survives iff its midpoint is inside a remaining cell
   (all face planes, 1 µm drift tolerance). `translate_cells` (recenter
   included) shifts marks with the cells, like the pith axis.
   `components_with_law` fragments **inherit contained marks** — this
   transfer was a small addition on this base (fragments already copy
   pith/heat and are recentred through `translate_cells`), so it ships:
   each fragment gets the marks whose midpoint lies in its own cells
   (parent frame), the kerf-crossing mark goes to neither, and no mark
   can render floating off its solid. Built-member re-slicing
   (`building_cut.rs` `from_cells`) does not carry marks — see Limits.
7. **Client render.** `solid_marks::marks_to_mesh` (new file): ribbons on
   the simulated surface, lifted 0.3 mm along the nearest containing
   cell-face normal, in the same canonical frame `solid_to_meshes`
   builds. Batched per class — dark scribe/prick mesh, pale chalk mesh —
   one quad per mark (dot = square), rebuilt only when the spec-hash
   changes (marks are in the spec bytes, so the existing cache invalidates
   itself). Widths from the wood: line ribbon 0.5 mm, prick square 1 mm,
   chalk ribbon 3 mm. No per-mark allocation in the frame path (meshes
   are built once per spec change, like every solid mesh).

## Save / protocol

Save `VERSION` 31 → 32 ("marks on solids" header entry; this file's
`save.rs` stayed at 399/400 lines by condensing the v31 entry — see the
commit). `SOLI` specs trail marks; the v32 fixture (`v32_g3_world`, a
marked slab with all three styles) proves round-trip, the v26 fixture
proves empty-marks migration, and all 18 older decoded references were
renewed by the module's own writer (deltas: version stamp only, or +1
byte where a fixture carried one spec). Protocol 54 → 55 (spec marks +
item tag 5). No other wire changes; no new actions or commands.

## Tests (red first, LAWS 12)

Red commit `bf1ec403` (71 compile errors: no `Mark`/`lay_mark`/`marks`
anywhere), then green per slice. Player-action tests drive
`Command::Strike` with the made scribe/awl/pick in hand:

- spec round-trip bit-identical incl. all three styles; hand-built v31
  bytes decode empty at 31 and refuse at 32 (gate proof).
- save: v32 fixture keeps marks; v26 fixture reads empty; solids
  round-trip at v32.
- player: scribe press → mark within 5 mm of aim, successor joins the
  segment, mass unchanged (rel. < 1e-9); awl → two unjoined pricks;
  pick → no mark; invented material `testwood_x` marks with no code
  change (LAWS 2), sim- and server-level.
- pruning: axe blow through `apply_contact` removes the dotted centre's
  mark, far marks stay exact; plane sever + `components` gives each
  fragment only its own dot.
- bounds: 38 collinear presses → 1 mark; 3000 zigzag lays stop at 2048;
  non-finite refused. Measured: 3000 lays in 97 µs (printed by the test).
- tools: scribe/awl heads are `Point{tip, mark: Some(_)}` with `Blunt`
  contact at the row tip; catalogue count pins moved 21 → 23 (rows
  appended; first four indices unchanged).

## Perf

`lay_mark` is O(1) amortised; marking adds no per-tick contacts (one
press = one swing blow, as any strike). Scribble loop measured above
(97 µs for 3000 lays, worst tick unchanged in kind — a press costs a
raycast already paid by `work_body` plus an append). Pruning runs only
on cell-changing cuts, over ≤2048 midpoints × ≤48 cells — bounded, and
only when the solid carries marks. Render: one quad per mark per rebuild
(2 dark + 1 chalk segments in the test fixture), batched, no frame-path
allocation.

## Measured and rejected

| Experiment | Outcome |
|---|---|
| Extend `WorkingEnd::Point { tip }` with `mark: Option<u8>` (tag 5) vs a new `WorkingEnd::Marker` variant | Chose the field: the profile path (`profile_of` → `Blunt`) is untouched, plain points keep their exact old bytes (tag 4), and no match site grows a case. A new variant would have duplicated the point semantics in `profile_of`, the codec, and every pattern match. |
| New `Piece.mark_style` field beside `working` | Rejected: it would cut across every `Piece` literal and the codec's (edge, working) tag match for a datum that only a point carries. On the point it is one field where the reader already looks. |
| Server-side "previous point" state map keyed by (player, tool, solid) | Rejected: body-local points go stale at every recenter between presses. The solid's own last same-style mark is the previous point in the current frame (pruning/recentering already maintain it), and a swapped-for-identical-style tool continuing a line is physically indistinguishable. No new server state. |
| Joining awl pricks into segments between successive presses | Rejected: research §1.3–1.4 — pricks are stepped points; the knife/scribe joins them later. Style semantics (0 line / 1 prick / 2 chalk) are the sim constants the brief fixes; the server asks the datum, not the tool. |
| Chalk row on the existing `charcoal` material | Rejected/deferred: charcoal is a fuel lump (black, friable fuel), not a chalk stick; shipping it as "chalk" would mislabel matter and colour. No suitable existing chalk id → deferred per brief, style 2 reserved in spec + render. |
| Bearing-down knife-scribe Peel scratch (≤0.1 mm) in this slice | Deferred to g3-hand-strokes: today's discrete Strike/Blunt sizing has no bounded sub-mm peel; the mark half ships, the scratch half arrives with the streamed-aim transport that can pace it. Recorded in future-improvements. |
| Marks on built FEA members | Deferred: `strike_built_member` pre-empts the generic path before the marker intercept, and part-solid re-slicing (`building_cut.rs`) owns those bodies. A scribe blow on a built member keeps today's behaviour. Recorded in future-improvements. |

## Limits / deferrals (also in `docs/future-improvements.md`)

- Continuous press-drag laying (streamed aim while Use is held) — g3-hand-strokes; feeds `lay_mark` unchanged.
- Scratch-on-bearing-down (knife scribe through the Peel sizing) — same transport.
- Chalk tool row — needs a chalk material id in a pack.
- Marks on built members and on standing trees (the `StrikeTree` path is separate from `work_body`); re-sliced part solids in `building_cut.rs` are born mark-free.
- Pattern transfer (paper pricking-through, dividers) is step 5; it composes on these marks.

## Consequences

Two tool rows appended (indices 21–22; catalogue count pins updated where
they count rows). Spec bytes grow by ≤ ~100 kB only on solids a player
has actually marked (empty vec = 1 byte). Every solid gains the trailing
marks field in save v32/protocol 55; older saves read marks-empty.

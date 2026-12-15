# ADR-0090: UI audit minors — dead progress ring deleted, plates capped to the screen, finite perf overlay

- **Status:** Proposed (fix-audit-ui-minors branch; renumber at merge). Fixes three
  CONFIRMED minors of `docs/audits/audit-render-audio-ui.md` — m28's dead `ring()`
  deletion only, m29 and m30 — at base `5713d4e1`. Everything else in that audit is
  owned elsewhere. `creeer_ui` only; no save/protocol change (g3 save 30 /
  protocol 53 untouched), no new constants beyond the existing margins/widths
  being clamped, no test weakened or deleted.
- **Builds on:** ADR-0053 (LAWS-8 client deletions, including the work ring's fill),
  ADR-0038 (HUD look), and the audit findings m28–m30.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| LAWS law 8 and its known-breaches table (ADR-0053, 2026-12-10) | The work ring's fill was already recorded as deleted on the client | **Taken (m28).** The last copy of that widget, exported but uncalled in `creeer_ui`, is deleted so the surface cannot come back by accident (law 12: delete the old path). |
| egui's own layout discipline: a `Painter` carries the clip rect it may draw in (`clip_rect()`), and `Rect::anchor_size` placements are caller-checked against the screen (`ctx.content_rect()` in the HUD callers) | Drawing is bounded by the clip/screen rect the toolkit already hands to every draw call | **Taken (m29).** `paint` caps and shifts its plates/strips into the painter's clip rect (inset by the plates' own `PAD`), and the legend sizes its bar from `ctx.content_rect()`. No caller signature changes. |
| Fail-silent finite guards in the same audit's audio fixes (ADR-0080, M6) and `TimingStats`'s existing `None`-for-empty convention | Degenerate statistics degrade to a dash/zero, never to amplified garbage | **Taken (m30).** The guards sit at the two division sites in `perf.rs`: a missing/zero mean reads 0 FPS, a 0 Hz tick rate reads no budget and draws no budget line. |

## Decision

- **m28 (dead ring only — lead decision 1).** `paint::ring` is deleted, with its
  module-doc mention. Re-verified before deleting: scanning every
  `crates/**/*.rs` for `paint::ring`, `pub fn ring(` or `::ring(` found only the
  definition at `paint.rs:229` (plus the unrelated `creeer_physics` `Hull::ring`
  face accessors); zero callers workspace-wide. **Excluded, deliberately:**
  m28's live pocket fill bars (`paint::bar` at `hud_hands.rs:101`) and exact-litre
  store readouts (`inventory_ui.rs:139-143`). The audit itself flags those as
  needing a maintainer ruling (its open question 2: LAWS-8 breach, or "the
  player's own possessions" exempt?), so this slice does not touch
  `hud_hands.rs`, `inventory_ui.rs`, or `paint::bar`. The slice boundary is
  recorded here so the exclusion is auditable.
- **m29 (layout overflow — lead decision 2, shrink-to-fit).** In `paint.rs`:
  `plate_at` and `strip_sized` cap the plate size to the painter's clip rect
  inset by `PAD` (8 pt) per side and shift the anchored rect the least amount
  that puts it inside that inset; `strips` additionally caps the caller's
  `most` to the same rect before planning lines, so multi-row strips wrap
  earlier on a narrow window instead of planning off-screen. A single row wider
  than the screen still draws its words past the (now on-screen) plate — egui
  clips them at the screen edge — but the returned/drawn plate `Rect` never
  exceeds the screen. At normal (≥800 pt) sizes every cap and shift is the
  identity, so shipped geometry is bit-for-bit unchanged (pinned by
  `short_plate_at_normal_size_keeps_its_corner`). In `legend.rs` the bar width
  is `min(260, screen_width − 2·22)`, where 22 pt per side is the anchor's
  corner inset (12) plus the window margin (10, `theme.rs`); the existing
  anchor and height are unchanged, so at ≥304 pt wide the bar keeps its
  shipped 260 pt exactly. Complexity: O(1) rect arithmetic per plate/strip,
  one `content_rect()` read per legend; no new per-frame allocation
  (law 11).
- **m30 (perf overlay infinities — lead decision 3).** `frames_per_second`
  returns 0 for a missing, zero, negative or non-finite mean frame time, and
  for a non-finite rate; `tick_budget_ms` returns `None` at 0 Hz. The budget
  label then reads `budget -`, and the plot omits both the
  `include_y(budget·1.2)` and the budget `HLine`. With real samples and the
  shipped `TICK_RATE_HZ` the label, range and line are exactly as before.
  Guards live in `perf.rs` only; `creeer_core::stats` is untouched.

## Measured and rejected

| Experiment | Result |
|---|---|
| Red tests on base `5713d4e1` (commit `3c15520a`) | `strips` on one long row at 320 pt returned `[[-87.5, 193] − [407.5, 232]]`; `plate_at` returned `[[-88.5, 193] − [408.5, 232]]`; the legend's painted rects reached x = −33 at 240 pt wide; perf text read `inf FPS` and `budget inf ms` for all-zero frame samples at `tick_rate_hz = 0`. 4 failed, 1 passed (the normal-size guard, by design). |
| After fixes (same tests) | All 5 pass; `cargo test -p creeer_ui --release`: 7 passed (2 pre-existing + 5 new). |
| Word-wrapping a single over-long prompt row inside `paint` | **Rejected.** The plate/strip rows are single-line prompts measured with `layout_no_wrap`; wrapping needs a new text-layout path and changes shipped prompt geometry at normal sizes. The audit's backstop ask ("wrap or shrink", clamp inside the ui crate) is met by capping the plate and wrapping *between* rows via the capped `most`. |
| Guarding m30 inside `creeer_core::stats` (e.g. `mean_ms` returning `None` for an all-zero mean) | **Rejected.** That crate is outside this slice's whitelist, and a zero mean is a true statistic other callers may legitimately read; the display-layer guard is the smaller, local fix. |
| Clamping the legend window with egui `Window` positioning instead of sizing the bar | **Rejected.** The audit names the fixed 260 pt bar as the cause; sizing the bar to the screen fixes the cause at every anchor, with the shipped anchor otherwise unchanged. |

## Residual / follow-ups

- m28's live fill bars / exact-litre readouts await the maintainer ruling in
  the audit's open question 2. If ruled a breach, the fix belongs in
  `creeer_client` (`hud_hands.rs`, `inventory_ui.rs`) — deliberately not
  touched here.
- A single prompt row longer than the whole screen still loses its tail to
  egui's screen clip (the plate itself stays on-screen). Wrapping within a
  row, if ever wanted, is new layout work, not a clamp.

## Validation

- Red-first commit `3c15520a` on base `5713d4e1`: 4 of 5 new tests fail for the
  audited reasons above (grep evidence for m28 in that commit's message).
- After fixes: `cargo test -p creeer_ui --release` 7 passed;
  `cargo clippy -p creeer_ui --all-targets -- -D warnings` clean.
- `cargo xtask fast`: **all steps passed** on this branch (file length, banned
  words, dependency direction, fmt, clippy −D warnings, release workspace
  tests: 1618 passed, 0 failed, including the 5 new tests above). An earlier
  gate run on the same tree stopped on the wall-clock
  `tick_rate_matches_real_time_roughly` flake in `creeer_core` under full
  machine load (44.4 measured ticks/s); that test passes alone and in the
  final gate run, and this slice does not touch `creeer_core`.

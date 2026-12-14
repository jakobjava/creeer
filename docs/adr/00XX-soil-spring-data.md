# ADR-00XX: A post's soil springs come from its ground's pack row (T08)

- **Status:** Implemented on `agent/mat-soil-data` (2026-12-14). The lead
  assigns the number at merge (parallel ADRs use the literal `00XX` name).
- **Authority:** `LAWS.md` law 2 (behaviour comes only from material data; a
  missing property is a data gap, never a code constant) and law 11 (fast and
  real together); audit row 39 (`docs/audits/audit-special-cases.md`);
  `docs/plans/material-data-tasks.md` Row 39, task T08. Sequenced after T05a
  (ADR-0076), whose required `surface_modulus`/`surface_poisson` rows this
  extends; T05a's stamp is unchanged here.
- **Evidence (pre-change):** `crates/creeer_building/src/soil.rs` —
  `ULTIMATE_SLIP = 0.1` (:41), `withdrawal: f64::MAX` (:67),
  `slip_at_failure: 100.0 * slip` (:72), `interaction: 2.0` (:75),
  `damping: 0.02` (:76), all in `Soil::spring()` (:46-78);
  `crates/creeer_physics/src/structure/fastened.rs:165-167` — the sentinel
  consumer `self.fastened.filter(|f| f.withdrawal < f64::MAX)`;
  `crates/creeer_server/src/world/posts.rs:174-178` — `Soil` built from the
  `rocks.ron` loose row carrying only density/friction/cohesion.

## Context

A driven post springs back, slips, damps and pulls out by the soil it is in.
Those soil-spring numbers lived as literals in `Soil::spring()`, so no pack
could state a soil that slips sooner, damps harder or interacts differently
without a code edit (LAWS law 2). Worse, "soil never pulls out" was encoded
as `f64::MAX` withdrawal, and the structure solver had to detect that
sentinel on this path forever (`fastened.rs` row 30 of the same audit).

## Decision

1. **Schema.** Loose-ground rock rows (`Strength::Loose` entries in
   `data/geology/rocks.ron`, schema in
   `crates/creeer_terrain/src/geology/rocks.rs`) gain three required fields:
   - `ultimate_slip_share` (dimensionless): slip at the ultimate pressure as
     a share of the post's diameter (p–y curves reach their ultimate at
     about 3–10 % of d; Reese & Van Impe),
   - `soil_damping` (s): stiffness-proportional damping c,
   - `soil_interaction` (dimensionless): the interaction exponent e of
     EN 1995-1-1 §8.3.3's `(F_ax/R_ax)^e + (F_la/R_la)^e ≤ 1` form.

   The terrain schema carries them as `Option<f64>` on `Rock` (`Some`
   exactly on loose rows) and validates at load in the T05a style: a loose
   row missing any of the three, or stating a non-positive/non-finite value,
   is refused with an error naming the rock row and the field; a solid row
   stating any of them is refused as dead data. No `#[serde(default)]`
   supplies a value — missing is an error, never a silent default. (In RON
   an `Option` field is stated `Some(…)` on the row, as `cohesion` already
   is.) `geology/data.rs` needed no change: the schema plumbing lives in
   `rocks.rs`.

2. **Plumbing.** `Soil` (`creeer_building/src/soil.rs`) gains the three
   fields; `Soil::spring()` reads them (`slip = ultimate_slip_share · d`,
   `interaction`, `damping`), so the per-tick arithmetic is unchanged except
   literals become struct fields — no allocation, no new tick work.
   Construction in `posts.rs::soil_at` passes them from the rock row.
   Shipped loose rows (soil, gravel, mud, gold placer gravel, regolith)
   state today's constants exactly (0.1 / 0.02 / 2.0), so shipped behaviour
   is unchanged (the parity test below pins it). The law-2 invented pack
   restates its soil with invented springs (0.03 / 0.09 / 1.0); the example
   pack states no loose row, so nothing changes there.

3. **Finite withdrawal, no sentinel.** The withdrawal capacity is derived
   from skin friction, symmetric both ways:
   - withdrawal (N) = bearing (N) = skin (N), where skin is the node's
     Fellenius β-method shaft friction already computed in `spring()`:
     `skin = (β·σ′_v + 0.5·c)·π·d·span`, β = (1 − sin φ)·tan(⅔φ),
     σ′_v = ρ·g·z (N). Pressed, a node's foot bears on the same skin
     friction (plus `Soil::tip` at the deepest node); pulled along its
     axis, a post slides out against that same friction (t–z behaviour).
   - drawn-out distance (m) = `slip_at_failure` = 100 × (slip at peak),
     the joint's existing last-slip distance, carried through
     `JointLaw::equivalent`'s elongation (drawn out at that draw, the
     spring lets go — soil flowing past its peak, not a fastener's snap).

   With withdrawal finite, soil springs take the one generic joint path, so
   the `fastened.rs` sentinel filter is deleted in the same commit:
   `pulls_out()` is now just `self.fastened`. No `f64::MAX` remains on the
   soil/withdrawal path (grep gate in the tests below).

No save or protocol bump: soil/spring values are build-time pack data
stamped into `Soil` when a post is set, not saved state (g3 save 30 /
protocol 53 unchanged).

## Prior work

- Audit row 39 and Row 39/T08 of `docs/plans/material-data-tasks.md`
  (the sentinel, the three literals, the `fastened.rs:166` consumer).
- ADR-0033 (G2.4, fastened joints): the soil spring *is* a joint
  (`JointLaw`), Broms' 1964 ultimate pressures and the Winkler/p–y model
  (Reese & Van Impe 2011), Terzaghi's n_h (1955), Davisson's 67·c/d,
  Fellenius' β-method for shaft friction — all already in `soil.rs`;
  this ADR changes where three of its numbers live, not the model.
- EN 1995-1-1 §8.3.3 transferred axial/lateral interaction form (already
  the fastened joints' law; the soil row now states its own exponent —
  shipped 2.0, the value it silently carried).
- ADR-0076 (T05a): the required-field schema pattern on the same rock
  rows (bare `f64` for dimensionless shares, load-time refusal naming the
  row, shipped values copied from today's constants, law-2 pack restating
  its row with invented values) — followed exactly.

## Measured and rejected

| Option | Why rejected |
|---|---|
| Withdrawal = lateral ultimate × a stated factor | Axial pull-out is shaft (skin) friction, an along-the-post (t–z) resistance; the lateral (Broms/p–y) ultimate acts across the post. A factor between them would be an invented ratio with no soil mechanics behind it. |
| Withdrawal = skin / SLIDING (0.2), so the drawn hold (≈ skin) is sustained | The undrawn peak would be 5× the skin friction — a post would first have to mobilise five times its shaft friction before sliding. The generic joint law has one sliding share for drawn joints (`fastened.rs::SLIDING`, ADR-0033); soil now takes that same path, peak = skin. |
| Keep the `f64::MAX` sentinel behind the new fields | That is the breach row 39 names: physics special-casing a soil sentinel forever. Finite symmetric skin needs no detection. |
| Defaults for missing fields (serde defaults, spruce-style fallbacks) | LAWS law 2: a missing property is a gap in the data. A loose row missing a spring number fails to load, naming the row. |
| Per-row differentiated shipped values (mud slips more than gravel, …) | Behaviour change beyond the task: shipped rows state today's constants so parity is exact; differentiation is now pack data any pack may state (the law-2 invented soil does), ready for researched per-soil values as researched work, not fitted here. |

## Known limitation

The drawn-out distance is `slip_at_failure` (100 × the peak slip) for every
node regardless of its depth, and after first draw the hold follows the
generic joint sliding share — both inherited conventions of the static
per-node spring model (ADR-0033), unchanged in kind by this task. A
depth-aware residual t–z law (hold staying near peak skin friction as a
post extracts, embedment shortening as it moves) is future work; it would
land as a per-node spring update, not a sentinel. (Recorded here because
`docs/future-improvements.md` is owned by parallel branches in this wave.)

## Tests

- Parity (unchanged criteria): `a_short_post_in_sand_fails_at_its_limit`
  (building) — at 0.9·H_u (H_u = 547.7 N for the fixture) the shipped sand
  holds at 0.151 m lean, settled (< 1e-3 m in the last second); at
  1.1·H_u it is pushed over (> 1 m). Server post tests unchanged and green
  (`a_pole_set_in_a_hole_stands_and_one_let_go_falls`,
  `a_set_post_keeps_every_element_on_its_part_solid`,
  `two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops`).
- `spring_numbers_come_from_the_soil_row` (building): shipped values give
  slip 0.1·d, failure at 100×, damping 0.02, interaction 2, withdrawal
  finite and equal to the independently computed Fellenius skin (60.57 N
  at d = 0.15 m, z = 0.4 m, span = 0.1 m in the fixture sand) and to
  bearing; the invented row (0.03 / 0.09 / 1.0) moves exactly those
  numbers, skin unchanged.
- `an_invented_soil_changes_how_a_post_answers` (building): at 492.9 N
  (0.9·H_u) the invented soil (share 0.03) leans 0.064 m against the
  shipped sand's 0.151 m — both hold, the invented row answers ~2.4×
  stiffer, with zero code change.
- `loose_soil_spring_fields_are_required_and_checked` (terrain): values
  carried on parse; missing any field, or a zero/negative one, is refused
  naming the row and field; a solid row stating spring data is refused.
- Grep gate: no `ULTIMATE_SLIP`, no `withdrawal: f64::MAX`, and no
  `f64::MAX` at all in `soil.rs`/`fastened.rs`; the sentinel filter is
  deleted.

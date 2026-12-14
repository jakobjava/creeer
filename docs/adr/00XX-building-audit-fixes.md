# ADR-00XX: Degenerate building inputs are refused, not panics or phantom physics

- **Status:** Implemented on `agent/fix-audit-building` (base g3 `5713d4e1`,
  save 30 / protocol 53 unchanged). The lead assigns the number at merge
  (parallel ADRs use the literal `00XX` name).
- **Authority:** `LAWS.md` laws 9 (the core works, no bugs), 10 (determinism),
  11 (worst-tick budget) and 12 (one path, tests play the game);
  `docs/audits/audit-building-terrain.md` findings M2, M3, M4, M7 and m5.
  Lead decisions for this slice are recorded in the brief
  (`orch/briefs/fix-audit-building.md`); where implementation adapted a literal
  prescription, the adaptation and its reason are stated under Decision.

## Prior work

- The audit (`docs/audits/audit-building-terrain.md`, base `42f80b47`) traced
  each mechanism end to end on that base; every mechanism was re-verified on
  this slice's base before fixing (line refs shifted by T08/ADR-0079, which
  moved the three soil-spring fields to pack data).
- Existing precedents followed, not reinvented: the draft load boundary's
  named caps (`MAX_SHEETS`/`MAX_MEMBERS_PER_SHEET`/`MAX_MEMBER_LENGTH` in
  `crates/creeer_building/src/draft.rs`) for m5 and M2's length bound; the
  fasteners load filter (`crates/creeer_server/src/world/building.rs`, drops
  `problems()`-condemned entries with a named `eprintln`) for M7; the
  named-message boundary asserts of the mech API for M4; and
  `JointLaw::physical`'s refusal style inside the building crate for what a
  sane law looks like.
- Soil mechanics: Meyerhof's bearing factors `Nq = e^{π·tan φ}·Kp`,
  `Nc = (Nq−1)·cot φ` with Rankine `Kp = tan²(45°+φ/2)` (already in
  `soil.rs`) are singular as φ → 90°. Real soils and rock-fill keep
  φ below ~50° (dense gravels and rockfill reach the low 40s; the shipped
  packs reach 42°), so a 55° refusal bound loses no real ground.

## Decision

1. **M2 — `assemble()` refuses degenerate parts and joints.** Per part, before
   any station work: start/end finite; length finite, `>= SAME_NODE` (0.01 m)
   and `<= MAX_MEMBER_LENGTH` (1000 m, the draft precedent — this also bounds
   the station loop against a huge-but-finite length); profile dimensions
   finite and `> 0`; material scalars finite with `density > 0`. Messages name
   the part index and the offending value. Adaptation: two material scalars
   may be `+inf` by design, never NaN/`-inf` — `hardening_start` (a perfectly
   plastic material never hardens, `Material::perfectly_plastic`) and
   `rate.d` (rate-insensitive materials carry `RateSensitivity::NONE` with
   `d = ∞`; the materials database produces these routinely, so a literal
   all-finite rule would refuse every such part). After nearest-node
   resolution, a fastening whose two station positions are closer than
   `SAME_NODE` is refused as coincident, naming both parts — distinct node ids
   at one point previously reached `law.equivalent(0.0)` and panicked.
   Not covered here (outside the slice's prescription, recorded for the lead):
   `Part.up` and `Part.motion` finiteness.
2. **M3 — the geology loader refuses friction at or past 55°.** The loose-row
   range `(0.0..90.0)` in `crates/creeer_terrain/src/geology/rocks.rs` becomes
   `(0.0..55.0)` (NaN fails the range and is refused with the same named-row
   error, now stating the 0–55° range). Verified first: shipped rows reach
   42° (`data/geology/rocks.ron`) and the law-2 test pack 30° — no row at or
   past 55° exists to break.
3. **M4 — `Soil::spring`/`tip` assert their boundary.** Named-message asserts:
   `d` finite `> 0`; `span` finite `> 0` (spring only); `z` finite `>= 0`;
   `g` finite `> 0`; density/cohesion finite `>= 0`; friction finite,
   `>= 0` and `< 55°` (`MAX_FRICTION_RAD` in `soil.rs`; the terrain loader
   states the same 55° bound with a cross-reference, as the terrain crate has
   no building dependency). The T08 spring fields are asserted in `spring`
   where they are used (`ultimate_slip_share > 0`, `soil_interaction > 0`,
   `soil_damping >= 0`, all finite; the loader already validates them).
   No spring law, floor or shipped number changes: the `.max(1.0)` floors
   stand, and the parity tests pass unweakened. Consequence recorded: a
   cohesionless soil at exactly `z = 0` still yields the 1 N floor spring —
   the prescribed bound is `z >= 0` and the only server caller clamps depth
   to `>= 0.01` m (`posts.rs:188`), so this is unreachable in play.
4. **M7 — hammering entries are filtered at load, timings are total.**
   The server mirrors the fasteners filter: `hammering::first_usable` drops
   entries failing `problems()` (each named on stderr) and takes the first
   survivor (`None` if all fail — the existing no-table path). As a backstop
   `blows()` returns the 1000 ceiling when the work or `blow*share` is
   non-finite or the denominator is not positive, and `seconds()` returns
   `blows/rate` when that quotient is finite under a finite positive rate,
   else one day (`3600*24` s) — fail-slow and finite, never the audited
   instant zero or endless wait. The load-half test debuts with the helper in
   the fix commit (the helper did not exist on base to fail against); the
   red commit carries the runtime half, which failed on base as 0 blows
   (NaN share) and infinite seconds (rate 0).
5. **m5 — folio caps beside the existing ones.** `MAX_OUTLINES_PER_SHEET`
   (4096, matching members/guides) and `MAX_NAME_LEN` (128 bytes) in
   `draft.rs`, enforced in `Folio::validate` per sheet: outline count,
   sheet-name length and member (`part_name`) lengths, each `Err` naming the
   sheet and the count/length. Verified first: shipped starters and the test
   suite's folios are far inside both caps (the suite passes unedited).

## Measured and rejected

| Experiment / alternative | Measured | Verdict |
|---|---|---|
| Clamp friction instead of refusing (M3) | A clamped 89.9° soil would silently bear like a 55° soil — invented physics, and the pack author would never learn the row is nonsense | Rejected: refuse at load and at the API, as prescribed |
| `seconds()` returning `f64::MAX` for a bad rate (M7) | Finite but absurd; the server casts seconds×60 to ticks and saturates, reopening the never-finished nail | Rejected: one day, a stated fail-slow bound |
| All-finite material scalars, no sentinels (M2) | Materials-database parts routinely carry `rate.d = ∞` (`RateSensitivity::NONE`); refusing them would break ordinary building | Rejected: `+inf` admitted in exactly the two sentinel slots, documented in code |
| Raising the folio caps to fit a fixture (m5) | No shipped starter or test fixture exceeds either cap (suite green unedited) | Not needed; caps stand as prescribed |

## Parity and budgets

- Red first: the nine new tests failed on base for the audited reasons
  (builder panic on the 5 mm part; zero-length equivalent panic on coincident
  fastening; silent NaN/inf/phantom laws from `Soil`; 89.9°/55° rows loading;
  0 blows and infinite seconds from hammering; endless outlines and overlong
  names loading), recorded in the red commit. The infinite-length M2 case is
  last in its table and is never reached on base, where the old code would
  allocate stations until killed.
- Green: `cargo test -p creeer_building --release --lib` — 60 passed
  (51 pre-existing + 9 new incl. the hammering load half), including the
  unweakened parity tests `a_short_post_in_sand_fails_at_its_limit` and
  `spring_numbers_come_from_the_soil_row`. Terrain geology tests pass.
- Cost: all validation is load/assembly-time — O(parts) per `assemble()`
  (the server's live caller assembles one part at a time), O(1) per soil
  spring (posts only, at set time), O(table) at server load, O(sheet) at
  folio load. No tick or frame work is added; LAWS 11's worst-tick budget is
  unaffected by construction. No save or protocol change (save 30 /
  protocol 53 stand): the friction bound and folio caps are load-time only.

## Held remainder (explicitly not this slice)

M8's remaining soil constants (`n_h` table, `67·c/d`, `9·c·d` step,
`α = 0.5`, `δ = ⅔φ`) and `fasteners::side()` inventions need their own
data-move brief (T08 moved only the three spring fields). Minors m1–m4, m6
of the audit are likewise held. `Part.up`/`Part.motion` finiteness (Decision
1) is recorded above for the lead.

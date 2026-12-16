# ADR-0116 — Bark peel: work-driven entry, law-sized laid strips (T02 remainders)

Addendum to ADR-0046 (round 1: bounded strips, energy-metered peel) and
ADR-0071. Scope: `docs/plans/material-data-tasks.md` row 32 remainders
1–3 only. The landed peel mechanism (depth = law `bark_thickness` scaled
by tangential work over `bark_separation`; patch radius
`(width * 1.6).clamp(0.10, 0.28)`) is unchanged.

## Prior work

- ADR-0046 addendum round 1 (2026-12-13): energy-metered peel depth,
  zero-aim guard, bounded strips (≤ patch diameter, mass whole), and the
  never-drop fallback (no bast row ⇒ bulk chips of the wood, mass
  verbatim). Its validation pinned spruce 8 mm / oak 20 mm depths,
  tangential blunt peels, square blunt bruises, and the law2
  invented-bark assert — all still green unedited here.
- `docs/research/g3-hand-lumber.md` §1.1: cambium shear as the
  separation mechanism, species bark 6–20 mm, separation 1–20 J/m²
  slipping band.
- The grazing seam `|aim · normal| < 0.42` is ADR-0048's; this ADR
  removes it as a constant (remainder 1 below).

## Remainder 1 — the 0.42 seam becomes a consequence of the work

Before (`crates/creeer_sim/src/solid/work/sizing.rs` step 5): the peel
branch admitted only `|aim · normal| < 0.42`, then computed the work
fraction inside. A graze one degree past the seam fell through to the
wedge rules however much tangential work it carried.

After (round-1 B1, lead decision): the fraction is computed first from
the EXCESS tangential work over the normal share:
`fraction = clamp((W_tang − W_norm) / (bark_separation·πr²), 0, 1)`,
`W_tang = E·(1−cos²θ)`, `W_norm = E − W_tang`, `cosθ = aim·normal`
(unstated-separation fallback: `clamp(2·share−1, 0, 1)`). Peel iff
`fraction > 0`; depth = `bark_thickness × fraction`, shrinking
continuously to 0 at the equal-work boundary and square-on. The patch
radius bound is unchanged. A law stating no separation (unreachable
for validated packs — the validator pairs thickness with separation)
prices the excess share itself. The zero-aim guard stays: no travel
direction, no tangential work to price (pinned test). There is no
fitted angle constant anywhere (the equal-work point is the energy
partition's own, not a material number).

Measured against the literal `fraction > 0` reading first (branch
report has the run): it failed 14 sim tests and 1 server test,
including brief-pinned behaviour — square blunt bruises and square
wedge notches on barked stems peeled instead, because a stem facet's
normal sits ~15° off the square aim (tangential share ≈0.07) while
separation over the patch costs only ~0.3 J against 50–241 J blows, so
the fraction saturates at 1. The round-0 competition gate
(`W_tang ≥ W_norm` as a separate condition, raw-share fraction) kept
those tests green but jumped 0→full thickness at the boundary at high
energy; pricing from the excess (round-1 B1) keeps every pinned test
green and is continuous. The landed tangential-pat test's expected
value was re-derived to the excess formula (its assertions/bands
unchanged); square-blunt, notch-depth and law2 pins are unedited.

Evidence: `a_work_paying_graze_beyond_the_old_seam_peels_partially_by_its_work`
(work_tests6): 1 J wide-patch oak graze past the boundary peels to
exactly the excess formula's partial depth, tangential graze deeper in
exact excess ratio. `peel_depth_shrinks_continuously_to_zero_at_the_equal_work_boundary`:
241 J sweep 44–46° off the normal matches the excess formula at every
0.1° step (max step change 5.7 mm by formula, no 0→20 mm jump; at
45.02° depth is a 1.1 mm whisker). On base the 0.42 gate refused the
steep case outright; on round-0 code the sweep read full thickness
from 45.0° up.

## Remainder 2 — laid strips are the size the stem law says

Before (`contact_work::lay_bark_strips`): every species' strips laid
0.07 m wide × `making::BARK` (1.5 mm) thick, whatever thickness sized
the peel (spruce removes 8 mm, strips lie 1.5 mm); the no-bast fallback
density was `.unwrap_or(450.0)`.

After: width is a torn ribbon, a quarter of the patch radius at the
call site — sizing's patch radius is 1.6× the face width floored at
0.10 m, so at the floor the face that tore the sheet was narrower than
radius/1.6, and the sheet tears into ribbons along the grain — and
thickness is the stem law's `bark_thickness`, passed by the caller that
sized the peel from its law (`lay_removed_matter`'s `law`, the
standing-tree handler's resolved law). Length is still solved from the
removed mass (bounded by the patch diameter, mass whole to float
rounding), so strip mass still equals removed mass. Wider derivations
were measured and rejected (below): patch-diameter width (0.20 m)
refuses every pocket (packs' largest is 0.18 m); patch-radius width
(0.10 m) winds only ~0.21 m per stick peel, under the 0.29–0.30 m two
turns take.

The fallback density is gone: no bast row ⇒ bulk chips at the caller's
density — the struck solid's own density (always carried by the solid;
real peel callers pass it), else the packs' density for the wood. No
density anywhere returns a named error naming the wood ("missing
densities is a load bug, not a density") and lays nothing; the hand
path surfaces it as the blow's note. The landed never-drop behaviour is
kept where a density honestly exists: the ghost-wood test still lays
its 0.25 kg whole as chips, now at the caller-supplied solid density
(fixture argument added at that one call site; its assertion is
unchanged).

Evidence: `laid_strip_size_follows_the_stem_law_for_spruce_and_oak`
(spruce strips 8 mm thick, oak 20 mm, both 0.025 m wide at the floor
patch, lengths ≤ patch diameter, Σmass drift ≤ 1e-9 kg) and
`a_bastless_peel_with_no_density_anywhere_errors_by_name` (unknown wood
with no supplied density, and no densities loaded at all, both error by
name and lay nothing). Red on base (1.5 mm global thickness), green
after.

Downstream hand-toolmaking (measured): at law thickness a stick peel
must wind 0.29–0.30 m for two turns; ribbon width (above) plus peeling
successive stations along the stick (test/play loops) supply it —
`made_tools_tests2` and play toolmaking pass (play: 4 tools made).
Two play-side findings along the way: bast is now found by material
(a law-thick sheet is no longer "strip"-thin by the <4 mm shape word),
and graze stations must walk the branch (one patch strips every facet
there; the promoted solid's stem axis is local z, not the rod's x).

## Remainder 3 — `making::BARK` deleted; where the hand strip lives at HEAD

Re-baseline finding: at HEAD there is no sim `strip()` — peeling and
strip laying are entirely the server's (`contact_work::lay_bark_strips`
for loose solids, the standing handler's wrapper for standing stems).
`making::BARK` (1.5 mm) survived only as (a) the laid-strip thickness in
remainder 2 above and (b) fixture sizes in sim tests. Both are gone:
the hand strip's thickness now comes from the branch/stem material's
law through the laying signature (`lay_bark_strips` gains the value;
callers pass `law.bark_thickness` from `Densities::law` /
`law_for_solid`), and `making::BARK` is deleted. Sim fixtures that used
it as a literal bast-strip size now state the spruce law value
(0.008 m, packs) at those sites: `making/tests.rs` (3), `making/tests2.rs`
(1), `trees/tests_cut.rs` (1 — outside the brief's whitelist by one
fixture line; deleting the constant leaves no other way to keep that
file compiling, and its assertions are unchanged). Literal 0.0015
fixture pieces elsewhere in `making/tests.rs` are untouched: they are
sized pieces of bast strip (a piece may be split thinner than the bark
it came from), not claims about the law thickness.

## Measured and rejected

| Proposal | Verdict | Reason |
|---|---|---|
| Keep 0.42 gate, meter depth only inside it | Rejected (this ADR) | The cliff is the brief's remainder 1: a work-paying graze just past the seam bruised/notched instead of peeling partially. |
| Literal `fraction > 0` entry (no competition condition) | Measured and rejected | Sim lib: 549 passed, 14 failed — square wedge/blunt on bark peeled (facet normal ~15° off square aim; ~0.3 J separation cost saturates at ordinary blow energies), breaking brief-pinned square-blunt-bruise and notch/cleave/felling pins. Server: 1 J square tap peeled 1.9e-4 m³ instead of the pinned whisker notch. Round-0 shipped a separate competition gate; round-1 B1 (lead decision) prices the excess instead — see Round 1 addendum. |
| Strip width = patch diameter (0.20 m) | Measured and rejected | Refuses every pocket (largest pack pocket 0.18 m): `made_tools_tests2` ("fits no pocket (20 × 7 × 1 cm)") failed. |
| Strip width = patch radius (0.10 m) | Measured and rejected | Pocketable, but winds ~0.21 m per stick peel at law thickness vs 0.29–0.30 m for two turns: hand toolmaking failed on binding length. Ribbon width (radius/4) shipped; length bound stays the diameter. |
| Keep 450 kg/m³ fallback for unknown woods | Rejected | An invented density in production code (LAWS 2). Density-less laying now errors by name; density-full callers (every real peel) still never drop mass. |

## Cost, save, protocol

Entry-condition change only: the fraction was already computed; no new
per-tick work (LAWS 11, worst server tick unchanged — no bench needed
per the brief). No save or protocol change and no new pack fields
(base save 37 / protocol 62): `SolidCut::Peel` is unchanged on the
wire/save, and every number consumed (`bark_thickness`,
`bark_separation`, bast ids/densities) already landed.

## Round 1 addendum (review FIX FIRST — lead decisions binding)

Lead decisions (recorded, not re-litigated): literal `fraction > 0`
stays rejected; competition ratified with excess pricing (B1 below);
standing peels take the outcome radius (B2); strip width re-measured
with shipped station-walking, widest derived width that passes, else
the measured fallback stays documented (B3 — outcome below).

**B1 — excess pricing.** Remainder 1 above is amended in place: depth
now prices excess tangential work over the normal share, continuous
at the boundary (evidence there). The landed tangential-pat test's
expected value moved to the excess formula (0.92× raw at its aim;
bands unchanged); square-blunt, notch-depth and law2 pins unedited
and green.

**B2 — standing radius.** `contact_standing.rs` peel call now passes
`SolidCut::Peel.radius` from the outcome to `lay_bark_strips` (was the
wrapper's fixed 0.10 m floor), thickness/density as before; the
wrapper itself was deleted (its only remaining caller was a test,
which now calls `lay_bark_strips` at the floor patch directly). Test:
`laid_strip_size_follows_the_outcome_patch_radius` (width scales
2.8× from floor to cap, lengths ≤ patch diameter).

**B3 — width re-measurement** (targeted: peel suite, made-tools, play;
play windows extended once for the /1.6 trial, then reverted):

| Width derivation | Peel suite | Made-tools | Play toolmaking |
|---|---|---|---|
| `radius` (0.10 m) | 4/5 (width pin only) | FAIL winds 0.21 m < 0.30 m | FAIL 0 tools |
| `radius / 1.6` (0.0625 m, face-derived; at the clamp floor an upper bound on face width) | 4/5 (width pin only) | PASS | FAIL 2/4 tools (also at extended window) |
| `radius / 4.0` (shipped fallback) | 5/5 | PASS | PASS 4 tools |

Neither derived width passes all three, so per the brief's step 3 the
shipped width stays `radius / 4.0`, documented here as a measured
binding-economy fallback (round-0 single-station numbers for diameter
and radius widths are superseded by this table; the pocket refusal at
diameter width stands). No new divisor was invented in round 1.

**Minor 4.** Scope ratified by the lead (below). `graze_strike_at`
returns bool only for the station-walking caller; the fixed-station
`graze_strike` now asserts success loudly.

**Minor 5.** Play bast recognition by pack law: the set of ids some
row states as `bark_material` (cached from the base packs the play
world is built from — hosted densities are not reachable from the
client-view side, so the set is built from `Densities::materials()`
of the same base data). Pin:
`bast_is_recognised_by_pack_law_not_by_name_suffix` (invented id
"sallow" stated as `bark_material` counts; shipped packs: it does not).

**Minor 6.** Stale seam comments updated (`calibration.rs`, both
`tangential()` helpers). Layability guard: `check_peel_layable`
(associated fn over the densities, in `contact_work.rs`) runs BEFORE
`apply_contact_hot` at both peel-capable call sites (loose handler in
`contact_work/entity.rs` — one hunk outside the round-1 whitelist,
the clean seam; standing handler) — a refusal notes by name and
leaves the mass in place. Test:
`a_peel_that_cannot_be_laid_refuses_and_keeps_the_mass` (pre-check
names; density-less strike removes 0 m³, volume unchanged).

**Cost/save/protocol (round 1).** Entry-condition and call-site
arithmetic only; no new per-tick work (LAWS 11). No save/protocol
bump, no new pack fields (base 37/62); `SolidCut::Peel` shape
unchanged.

# Bark peel: work-driven entry, law-sized laid strips (T02 remainders)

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

After: the fraction is computed first. `fraction = clamp(E·(1−cos²θ) /
(bark_separation·πr²), 0, 1)` with `cosθ = aim·normal`; depth =
`bark_thickness × fraction` as before. The peel takes the contact when
the tangential work pays some separation (`fraction > 0`) **and** at
least matches the normal share pressing/biting the surface
(`W_tangential ≥ E − W_tangential` — the stroke's two shares compete;
a press-dominated blow bruises blunt-side or bites wedge-side, the
bark going with the wood). The patch radius bound is unchanged. A law
stating no separation (unreachable for validated packs — the validator
pairs thickness with separation) prices the tangential share itself.
The zero-aim guard stays: no travel direction, no tangential work to
price (pinned test). Depth shrinks continuously to 0 as the tangential
work or its fraction does; there is no fitted angle constant anywhere
(the equal-work point is the energy partition's own, not a material
number).

Measured against the literal `fraction > 0` reading first (branch
report has the run): it failed 14 sim tests and 1 server test,
including brief-pinned behaviour — square blunt bruises and square
wedge notches on barked stems peeled instead, because a stem facet's
normal sits ~15° off the square aim (tangential share ≈0.07) while
separation over the patch costs only ~0.3 J against 50–241 J blows, so
the fraction saturates at 1. The work-competition condition above is
what keeps every pinned test green while still removing 0.42.

Evidence: `a_work_paying_graze_beyond_the_old_seam_peels_partially_by_its_work`
(work_tests6): 1 J wide-patch oak graze beyond the old seam
(`|aim·normal| > 0.42`, shear-dominated) peels to exactly the formula's
partial depth (fraction < 1), and the tangential graze at the same
energy peels deeper in exact ratio of tangential shares — no jump at
the old seam. On base the 0.42 gate refused the steep case outright.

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
| Literal `fraction > 0` entry (no competition condition) | Measured and rejected | Sim lib: 549 passed, 14 failed — square wedge/blunt on bark peeled (facet normal ~15° off square aim; ~0.3 J separation cost saturates at ordinary blow energies), breaking brief-pinned square-blunt-bruise and notch/cleave/felling pins. Server: 1 J square tap peeled 1.9e-4 m³ instead of the pinned whisker notch. The shipped rule adds the equal-work competition (`W_tang ≥ W_norm`), which keeps all pinned tests and the new below-seam test. |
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

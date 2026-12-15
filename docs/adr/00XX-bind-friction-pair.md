# ADR-00XX — The bind lashing's friction comes from the pack pair (T01, row 31)

Status: accepted (Group C Wave A slice; the lead renumbers this file at merge
and adds the README row).
Design source: `docs/plans/material-data-tasks.md` row 31, task T01.

## Prior work

- Row 31's literals on base `3959c96b`: `crates/creeer_sim/src/making.rs:95`
  held `const FRICTION: f64 = 0.5`, used as
  `lashed = 2.0 * wraps * tension * FRICTION` in `bind_split` — the hand-bound
  lashing's whole friction term was a code constant (LAWS 2 breach).
- The same physical pair was already stated elsewhere: `data/fasteners.ron:47`
  `bast_lashing` carries `friction: 0.4` (sourced there: wood on wood 0.4,
  Wood Handbook band 0.3–0.5) for the catalogue lashing joint. Hand-bound and
  catalogue-bound lashings of the same bast on the same wood therefore
  disagreed by 25% — the 0.5-vs-0.4 contradiction of the material-data audit.
- `data/friction.ron` stated no bast-on-wood pair at all: bast self pairs and
  wood self pairs both sit at μ 0.5, so `FrictionTable::friction`
  (`crates/creeer_materials/src/friction.rs:122`) resolved bast on wood by its
  documented geometric-mean fallback to 0.5 — agreeing with the hardcoded
  constant, not with the lashing clamp.
- Plan row 31 decides the correction: explicit `(bast, wood)` pairs at μ 0.4 in
  `data/friction.ron`, `bind_split` taking the resolved pair as a parameter,
  the server sites resolving it, and a missing pair an error at bind setup.
  The other three disagreeing literals of row 31 are separate slices (`chop.rs`
  is deleted by W3-8; character/ragdoll are T01b) and are untouched here.

## Decision 1: μ = 0.4 for every shipped bast-on-wood pair

`data/friction.ron` now states explicitly, at μ 0.4 (the `bast_lashing` clamp's
value and source: fresh bast on wood, Wood Handbook dry band 0.3–0.5):

| binding \ haft | spruce_c24 | spruce_green | pine_green | birch_green | oak_green |
|---|---|---|---|---|---|
| spruce_bast | 0.4 | 0.4 | 0.4 | 0.4 | 0.4 |
| pine_bast | 0.4 | 0.4 | 0.4 | 0.4 | 0.4 |
| birch_bast | 0.4 | 0.4 | 0.4 | 0.4 | 0.4 |
| oak_bast | 0.4 | 0.4 | 0.4 | 0.4 | 0.4 |

Enumeration: bindings reachable at the two server bind sites are the kit's
`bast strip` and the hand-stripped strip (both `spruce_bast`, `data/kit.ron:68`,
`world/making.rs` `BAST`) plus the peel strips laid by species
(`contact_work/lay.rs` reads the stem row's `bark_material`: `pine_bast`,
`birch_bast`, `oak_bast`); hafts are the kit rods (`spruce_c24` stick,
`spruce_green` post/rail/pole/axe haft) and the four flora species' woods
(`spruce_green`, `pine_green`, `birch_green`, `oak_green`,
`data/flora/trees.ron`). All four bast self rows and all five wood self rows
already existed (`data/friction.ron` self pairs, μ 0.5), so no self value was
invented. Any other strip a player puts in a pocket still resolves through the
table's geometric-mean fallback, as the table's law states; only a `None`
resolution errors (Decision 2).

Effect on hold: the lashed term `2 * wraps * tension * μ` drops 20% for shipped
pairs (0.5 → 0.4). The wedged term (a head in the split haft, bearing across
the grain) is untouched, so split-hafted tools — where the wedged term
dominates — barely move; a purely lashed joint loses the full fifth. Example
from the shipped tests, re-derived in place: the digging test's strip
(2 wraps × 20 MPa × 0.047 m × 0.0015 m × 2) held 2.8 kN at the hardcoded 0.5
and holds 2.3 kN at the pack pair 0.4.

## Decision 2: resolution and refusals, no silent defaults

- `bind`/`bind_split` (`crates/creeer_sim/src/making.rs`) take `friction: f64`
  (after `across` in `bind_split`, last in `bind`); the constant is deleted.
- Both server sites resolve it before the call and refuse a `None` resolution
  naming both materials: `world/making.rs` (player hand binding) and
  `world/items/creative.rs` (the creative stone axe, resolved before `bast`
  moves into the call).
- Boundary guard in `bind_split`, before any use: a non-finite or negative
  `friction` is refused naming the value (`friction {value} is no friction
  coefficient: finite and at least 0`). μ = 0 is lawful: a frictionless
  lashing holds nothing by friction, and a wedged head can still be held by
  the split walls.
- No save or protocol change (base save 34 / protocol 58 unchanged): pair data
  is read at startup and `Assembly.hold` is runtime-only.

## Tests

Written failing-first (red commit before the fix; on base the new tests do not
compile — no such parameter — E0061):

- `bind_hold_follows_the_friction_parameter` (sim making tests): same pieces,
  `across = None`, μ 0.4 vs 0.8 → hold ratio exactly 2.0; `bind` agrees with
  `bind_split(…, None, …)`.
- `bind_hold_follows_the_packs_friction_pair`: seam is the sim making tests
  through `Densities`/`FrictionTable` — the shipped pack's `pair()` is
  `Some(0.4)` for all 20 rows above, and the law2 invented pack
  (`tests/packs/law2/invented/friction.ron`, restating spruce_bast/spruce_green
  at 0.8) resolves 0.8 through `Densities::friction`, doubling a hand-bound
  hold. The same test pins that an unknown pair resolves to `None` — the
  resolution the server sites turn into a named error.
- `bind_rejects_a_nonfinite_or_negative_friction`: NaN and −0.1 refused naming
  the value; 0.0 binds with zero lashed hold.
- The missing-pair refusal at a server site is not exercised end-to-end: with
  the shipped packs it is unreachable (the validator requires a self pair for
  every material, and both sites check the binding's strength — itself a pack
  row — first), and a custom-pack server world is not cheap harness. The
  tested seam is therefore the sim-level guard plus `Densities::friction`
  returning `None` (above) feeding each site's `ok_or_else` naming both
  materials, which is plain error propagation at the two call sites.
- Shipped hold-pinning tests ran at μ 0.4 with assertions unchanged (no band
  moved, so no LAWS-12 re-derivation was needed beyond the digging comment):
  sim making (incl. the split-hafted matrix), trees cut, server made-tools
  (standing, felled stem, by-hand), making, digging, items. One pre-existing
  observation, not a flip: `a_heavy_core_lashed_on_a_long_stick…` asserts the
  borne force against the old game's 6593 N rather than against `made.hold`;
  its borne 1.7 kN already exceeded its hold at the old 0.5 (1.2 kN) and
  exceeds the new 0.96 kN likewise — the assertion and its outcome are
  unchanged by this slice, and tightening it is the lead's call.

## Measured and rejected

| Experiment | Outcome |
|---|---|
| Keep resolving bast-on-wood as the geometric mean of the 0.5 self values | Rejected: it reproduces the hardcoded 0.5 and keeps the contradiction with `bast_lashing`'s stated 0.4 unfixed. |
| Passing the old 0.5 at the mechanical test call sites to leave every hold untouched | Rejected: those tests build shipped spruce_bast-on-wood pairs; 0.5 would pin a value no shipped pack states. They pass the pack pair 0.4 and still pass. |

## Sequel

T01b (row 31, Wave B) takes the character boot and ragdoll garment literals
the same way — new sole/garment material rows and pairs, threaded through the
server character construct sites. `trees/chop.rs`'s FRICTION is deleted by
W3-8, not here. Merge seam: g3-transfer also touches `data/friction.ron`
(a paper self row) and `crates/creeer_server/src/world/making.rs:235` —
disjoint from this slice's hunks; the merger keeps both.

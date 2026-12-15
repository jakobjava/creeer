# ADR-0103: `fasteners::side()` must refuse unstated across-grain data (audit M8)

- **Status:** Implemented 2026-12-15 under the round-1 lead decision (addendum
  below). Round 0 stopped at the brief's decision-4 gate: shipped woods
  missing the named source field existed and pack edits were out of whitelist.
  The lead picked option 2 from "Decision needed" below; see the addendum.
- **Context:** `docs/audits/audit-building-terrain.md` M8 (the `fasteners::side()`
  half only; the `soil.rs` half belongs to a pending building branch).
- **Builds on:** ADR-0033 (fastened joints: Eurocode 5 dowel laws from the two
  members' sides).

## Root cause

`crates/creeer_building/src/fasteners.rs:193-206` (`side()`):

```rust
let across = wood.across
    .or(wood.compressive_strength.map(|c| c / 10.0))   // invented
    .ok_or_else(|| format!("{} has no grain to fasten into", wood.id))?;
...
across_stiffness: s.youngs_modulus / 30.0,              // invented
```

Two pack-missing values are supplied from code constants (LAWS 2: "A missing
property is a gap in the data, never a constant in the code"), one line above a
refusal that already exists for the both-missing case. Measured on the base
code with the failing-first tests (`cargo test -p creeer_building --release
fasteners::tests`, 0 passed / 4 failed): an invented wood with no `across`
gets `across = 1,880,000 Pa` (stated along-grain compressive 18.8 MPa / 10)
and `across_stiffness = 306,666,666.7 Pa` (green spruce E = 9.2 GPa / 30),
instead of an `Err` / the stated values.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| EN 338 (timber strength classes) | States E₉₀ (modulus across the grain) per class/grade; C24: E₀,mean 11 GPa, E₉₀,mean 0.37 GPa | Taken already: every shipped wood row states `e_perp` in its law block (spruce C24's 0.37 GPa is exactly EN 338's E₉₀) |
| EN 1995-1-1 §3 / `Side` doc (ADR-0033) | Embedment/slip rules take density and across-grain strength/stiffness per member | The generic E₉₀ ≈ E₀/30 rule of thumb in the old doc comment is a population average, not a per-species licence to invent; the pack already states the per-species numbers |
| Materials law (`MatterLaw`, ARCHITECTURE §1.2) | `f_c_perp`: "Compressive strength across the grain (Pa): a wood's `across`" | The pack states this on every wood row — see the probe table; whether it may stand in for `Material.across` is the lead decision below |

## Step-0 trace (brief decision 2)

- `wood.structural(ROOM)` returns `creeer_materials::Structural`
  (`engineering.rs:128-168`): young's/shear modulus, density, yield/ultimate
  strength, damping, strains. It carries **no** across-grain modulus.
- The across-grain modulus is reachable without any signature change:
  `side()` takes `&Material`, and `Material.law: MatterLaw`
  (`engineering.rs:121`) exposes `MatterLaw.e_perp: Option<f64>` (Pa,
  "Young's modulus across the grain", `law.rs:24`). Decision 2's accessor
  exists — via `wood.law.e_perp`, not via `Structural`.
- `law.rs:183-185` already refuses a wood row with no `e_perp` at pack load,
  and a built law always stores `Some` (`law.rs:189`). So for pack-built
  materials the missing-modulus `Err` is unreachable; it covers hand-built
  `Material`s (tests, future constructors). No save/protocol impact either way.

## Callers of `fasteners::side()` (signature unchanged)

Production (all propagate the `Err` with `?`):

- `crates/creeer_server/src/world/building_parts.rs:94` — part placement checks
  its wood through `side()` (result discarded); `:271-272` `joint_law`;
  `:356` further joint construction.
- `crates/creeer_server/src/world/building_nails.rs:38-39` — nail head/tail sides.
- `crates/creeer_server/src/world/nailing.rs:113,117-118` — nail/tack sides.
- `crates/creeer_server/src/world/tree_joints.rs:274,276` — part side and tree side.
- `crates/creeer_building/src/bench.rs:210` — fastener bench law.

Tests: `crates/creeer_building/src/tests.rs:24` (`c24()` on `spruce_c24`),
`:169-170,225` (green spruce); `crates/creeer_server/src/world/tree_joints_tests.rs:176-177`
(`spruce_green` and the species' green wood).

## Shipped-wood probe (brief decision 4) — STOP triggered

Every `Kind::Wood` row of `data/materials/engineering.ron` (10 rows), as loaded
by `MaterialTable::from_data(&Data::base())` (the building tests' idiom).
`side()` today and under the brief's strict reading (`across` from
`Material.across` only, stiffness from `law.e_perp`):

| Wood | `across` (Pa) | `e_perp` (Pa) | compressive along (Pa) | `law.f_c_perp` (Pa) | Today | Under strict fix |
|---|---|---|---|---|---|---|
| spruce_c24 | — | 0.37 GPa | 21 MPa | 2.5 MPa | invented 2.1 MPa | **refused** |
| spruce_bast | — | 0.15 GPa | — | 1.0 MPa | refused | refused |
| pine_bast | — | 0.12 GPa | — | 0.8 MPa | refused | refused |
| birch_bast | — | 0.18 GPa | — | 1.2 MPa | refused | refused |
| oak_bast | — | 0.10 GPa | — | 1.0 MPa | refused | refused |
| spruce_green | 1.8 MPa | 0.9 GPa | 18.8 MPa | 1.8 MPa | stated / invented E/30 | stated, stated 0.9 GPa |
| pine_green | 1.8 MPa | 0.88 GPa | 18.8 MPa | 1.8 MPa | stated / invented E/30 | stated, stated |
| birch_green | 1.9 MPa | 0.8 GPa | 16.3 MPa | 1.9 MPa | stated / invented E/30 | stated, stated |
| oak_green | 3.4 MPa | 0.9 GPa | 28 MPa | 3.4 MPa | stated / invented E/30 | stated, stated |
| charcoal_wood | — | 0.3 GPa | 3 MPa | 1.0 MPa | invented 0.3 MPa | **refused** |

Compiled evidence: the new `shipped_woods_all_carry_across_grain_data` test
fails today listing exactly the four bast rows; `spruce_c24` and
`charcoal_wood` pass today only through invention. `e_perp` is stated on all
10 rows (and enforced at load for woods), so the modulus half never blocks a
shipped wood. The blocker is `Material.across`, stated only on the four green
woods — where it duplicates `law.f_c_perp` exactly.

Consequences of landing the strict refusal without a data decision:
`spruce_c24` is the built-timber member wood — part placement
(`building_parts.rs:94`), joint laws, nailing and the building test suite's
`c24()` helper would all refuse it. That is a shipped-gameplay break, not a
test-only annoyance. The bast rows are inner-bark strip material (the lashing
material itself, never a member fastened into) and `charcoal_wood` is fuel
lumps; whether they belong in "every shipped wood" is part of the decision.

## Decision needed from the lead

The brief forbids both remedies available here (pack edits; a fallback for
shipped rows), so this branch stops with the refusal test-pinned but
unimplemented. Any of these unblocks it:

1. **Data branch (brief's decision 1 as written):** state `across` on the
   missing rows from their stated `f_c_perp` (spruce_c24 2.5 MPa,
   charcoal_wood 1.0 MPa; basts 1.0/0.8/1.2/1.0 MPa if they are in probe
   scope), then implement: `across = wood.across` (else the existing named
   `Err`), `across_stiffness = wood.law.e_perp` (else named `Err`). Expect
   some building-test numbers to move where they were computed from invented
   values (e.g. green spruce stiffness 0.307 → 0.9 GPa); each moved number
   needs its first-principles justification (stated pack value), per LAWS 12.
2. **Amend decision 1:** source `across` from `wood.law.f_c_perp` (pack-stated
   on every wood, documented as "a wood's `across`", equal to `Material.across`
   on all four rows that state both), and retire or sync-check the duplicate
   `Material.across` field so the two cannot drift. No pack edit needed;
   basts/charcoal then also gain stated sides if ever fastened into.
3. **Scope the probe:** define "shipped woods" as member woods (greens +
   spruce_c24), excluding bast strip material and charcoal fuel. Still needs
   (1) or (2) for spruce_c24.

## Measured and rejected

| Experiment / option | Measurement | Verdict |
|---|---|---|
| Land strict refusal now, no data change | Probe above: spruce_c24 (member wood) and charcoal_wood join the refused set; `building_parts.rs:94` refuses C24 part placement; building `c24()` tests fail | Rejected: shipped-gameplay break bought with a forbidden pack edit |
| Fall back to `law.f_c_perp` silently inside `side()` | All 10 woods state it; greens show `across ≡ f_c_perp` | Not taken here: brief decision 1 pins `wood.across` only and decision 4 forbids a shipped-row fallback; offered above as option 2 for the lead to amend |
| Keep E/30 for stiffness, fix only `across` | Green spruce: invented 0.307 GPa vs stated `e_perp` 0.9 GPa (≈3× off) | Rejected: still invented where stated data exists (LAWS 2) |

## Tests on this branch

`crates/creeer_building/src/fasteners.rs` inline `#[cfg(test)]` module
(commit `ab0560ed`, all red on base behaviour, evidence in the commit message):

- `side_refuses_a_wood_with_no_across_grain_data`
- `a_wood_that_states_its_across_grain_data_gets_exactly_those_values`
- `side_refuses_a_wood_with_no_across_grain_modulus`
- `shipped_woods_all_carry_across_grain_data`

No production code, pack data, save (VERSION 30) or protocol (53) change.

---

## Round-1 addendum (2026-12-15): option 2 implemented

REVIEW.md 01:06 verdict FIX FIRST; the lead's round-1 brief picks option 2
above and amends decision 1. Implemented in `fasteners::side()`
(commit `f6a7a0a1`; tests reworked first in `b60d3721`):

- `across` (Pa): `wood.across` if stated, else `wood.law.f_c_perp` validated
  finite and > 0, else the named `Err` ("{id} has no grain to fasten into").
  The compressive/10 fallback is deleted.
- `across_stiffness` (Pa): `wood.law.e_perp` if stated, else the named `Err`.
  The E/30 invention is deleted.
- Signature unchanged; no pack-data edit; no save/protocol change.
  `Material.across` is **not** retired (materials crate out of whitelist).

Rejected round-1 options:

| Option | Reason rejected |
|---|---|
| 1: state `across` on the missing pack rows, refuse otherwise | Needs `engineering.ron` rows owned by a pending bellows branch, and refuses `spruce_c24` (the shipped member wood) in the meantime — the round-0 STOP |
| 3: scope the probe to member woods only | Still needs option 1 or 2 for `spruce_c24`; and with option 2 every `Kind::Wood` row states its across-grain law data, so no exclusion is needed |

Open sync question (recorded only, not acted on): `Material.across` and
`MatterLaw.f_c_perp` document the same quantity ("a wood's `across`") and are
equal on the four rows stating both, but nothing checks they cannot drift.
A follow-up (materials crate) should either retire `Material.across` in favour
of the law or refuse a row whose two stated values disagree at load.

### Moved numbers

`Side` inputs per shipped wood, before (invented) → after (stated). Greens'
`across` is unchanged (row field wins, equal to the law's); their stiffness
roughly triples. Spruce C24's stiffness barely moves (EN 338's stated
E₉₀,mean 0.37 GPa happens to sit at E₀/30), its strength moves 2.1 → 2.5 MPa
to the stated `f_c_perp`. Bast rows and charcoal were refused/invented before;
they now read their stated law values.

| Wood | `across` Pa before → after | `across_stiffness` Pa before → after |
|---|---|---|
| spruce_c24 | 2,100,000 (21 MPa/10) → 2,500,000 | 366,666,667 (11 GPa/30) → 370,000,000 |
| spruce_bast | refused → 1,000,000 | (refused; hypothetical E/30 = 50,000,000) → 150,000,000 |
| pine_bast | refused → 800,000 | (refused; hypothetical E/30 = 40,000,000) → 120,000,000 |
| birch_bast | refused → 1,200,000 | (refused; hypothetical E/30 = 60,000,000) → 180,000,000 |
| oak_bast | refused → 1,000,000 | (refused; hypothetical E/30 = 33,333,333) → 100,000,000 |
| spruce_green | 1,800,000 → 1,800,000 | 306,666,667 → 900,000,000 |
| pine_green | 1,800,000 → 1,800,000 | 293,333,333 → 880,000,000 |
| birch_green | 1,900,000 → 1,900,000 | 270,000,000 → 800,000,000 |
| oak_green | 3,400,000 → 3,400,000 | 300,000,000 → 900,000,000 |
| charcoal_wood | 300,000 (3 MPa/10) → 1,000,000 | 33,333,333 → 300,000,000 |

Test expectations moved in the building crate: **none**.
`cargo test -p creeer_building --release` 55/55, server `building` 25/25 and
`tree_joints` 7/7 pass unedited. The asserted joint numbers downstream
(EN 1995 slip modulus 708.7 kN/m, the long-nail yield/withdrawal) are
density-driven in `law.rs`; `across` feeds the bearing strength
(`law.rs:102`) and `across_stiffness` the embedment harmonic stiffness
(`law.rs:104`), neither pinned to a moved expectation by those tests. The
four reworked scenarios are green:
`side_refuses_a_wood_with_no_across_grain_data` (now `across = None` *and*
`f_c_perp = 0`),
`side_uses_the_laws_stated_across_values_exactly` (2.5 MPa from the law, not
2.1 MPa from compressive/10; sentinel `e_perp` exact),
`side_refuses_a_wood_with_no_across_grain_modulus`,
`shipped_woods_all_carry_across_grain_data` (all 10 woods).

### STOP list (outside whitelist — server bench tests moved)

Full `cargo xtask fast` (once): every step passes until release tests;
`creeer_server` reports 281 passed, **4 failed**, 41 ignored — all four in
the bench scene tests, which are outside this branch's whitelist. Proven
moved by this change, not pre-existing: with base `5713d4e1`'s `side()`
temporarily restored, `cargo test -p creeer_server --release bench_` passes
14/14; with the stated-data `side()` it fails the same 4/14 in isolation.
The bench is spruce C24 throughout (`bench_contract_tests.rs:200`),
so the inputs that moved are C24's: across 2.1 → 2.5 MPa (stated
`f_c_perp`), stiffness 366.7 → 370 MPa (stated `e_perp`). Per the round-1
brief these are STOP+reported, not edited or weakened here:

- `world::bench_contract_tests::the_built_bench_top_meets_the_contract` —
  built top measures width 0.280 m against the contract.
- `world::bench_holding_tests::the_blank_is_held_east_and_south_by_hook_and_holdfast`
  — east push: held 0 N within 2 mm (moved 0.010 m).
- `world::bench_holding_tests::the_blank_is_held_south_by_the_hook_batten`
  — south push: held 65 N within 2 mm (moved 0.011 m).
- `world::bench_holding_tests::a_hammer_tap_on_the_holdfast_frees_the_blank`
  — after 3 taps the blank lifted 0.000 m.

A server-side follow-up (bench scene / its expectations, both outside this
whitelist) must decide whether the bench build's fastener selection or the
contract numbers were tuned to the invented C24 values; the stated pack
values themselves are not in question (EN 338 C24: f_c,90 2.5 MPa,
E₉₀,mean 0.37 GPa).

---

## Round-2 addendum (2026-12-15): bench diagnosis, STOP sustained

Round 2 (REVIEW 02:12, FIX FIRST) put the four bench tests in whitelist,
diagnose-don't-loosen. Diagnosis (temporary diagnostic dump, since
removed; numbers from `--nocapture` runs):

- **Contract (top width 0.280 m, need ≥ 0.55 m).** The bench body is
  intact on the branch (99 elements, 0 broken; all 20 top-slab shapes
  present, tops 0.898–0.902 m vs base 0.899–0.902 m). The north row sits
  ~1 mm lower than on base, so its vertices fall outside `top_cells`'
  3 mm-from-maximum surface filter (`bench_contract_tests.rs:47-68`) and
  only the south row is measured. Physically the top is complete and
  level to ~4 mm either way; the width number encodes the base settle
  trajectory landing inside a 3 mm measurement band, not a physical
  requirement the stated values violate.
- **East (held 0 N, slips ~49–69 N).** The holdfast's diagonal shank
  wedge forms only while `cog_world` settles bench+blank+jam together
  from nominal (`play/cog.rs:361-374`, outside the round-2 whitelist).
  Under the stated C24 axial bearing (2.5 vs invented 2.1 MPa; stiffness
  366.7 → 370 MPa) the blank creeps ~2 mm east during that settle
  (centre −0.0789 vs base −0.0801 m), the jam is laid asleep loose, and
  pushes tip it out at friction force. Six staging variants in
  `bench_side` (re-seat blank, re-jam, fitted lean, jaw/stub hammer
  taps) all leave the east slip at 49–95 N: on a settled static bench
  placement alone cannot wedge the jam — the wedging motion was the
  bench's own settle. Fix belongs in cog staging order (settle bench,
  then jam it home dynamically), which is `cog.rs`/`cog_jam.rs`.
- **South (held 65 N, need ≥ 150 N).** Same settle shift (blank ~1 mm
  north/east of nominal, front face off the hook batten): nominal
  re-seat staging raised it to 96 N but not past the bar; it depends on
  the same jam/settle geometry as east.
- **Tap (blank lifted 0.000 m).** The one test a staging change did
  fix: re-seating the blank and re-jamming in `bench_side` (the tap
  test's own T05a pattern) passed it in isolation. Not retained: with
  east/south/contract STOP-listed the gate stays red either way, and
  the teleport re-seat severed the bench structure in a later variant
  (99 → 96 elements, root husk) — too fragile to ship half-green.

`law.rs` application of the stated values was audited and is correct
(bearing strength from `across`, axial stiffness the harmonic
`across_stiffness`, `law.rs:101-106`; lateral slip density-driven).
No expectation was loosened. Per the brief's STOP rule these remain
STOP+reported for a cog-staging follow-up; the gate is red on exactly
these four (server 281 passed / 4 failed in round 1; re-run below).

Minor 2 (validation): `side()` now refuses any across-grain source that
is not finite and > 0 Pa — row `across`, law `f_c_perp`, law `e_perp`
each validated (commits `e79ed646` tests, `87873996` fix). Shipped rows
all state valid values (probe green). Minor 3: bast rows above relabelled
hypothetical E/30 (they were refused before; no `Side` existed).

---

## Round-3 addendum (2026-12-15): cog restaged settle-first

Accepted diagnosis (round 2): the jam wedges only during `cog_world`'s
jam-before-settle (`play/cog.rs`, 150 ticks, jam placed at nominal
geometry first); under stated bearing the blank creeps ~2 mm east
during that settle and the jam is laid asleep loose. Round 3 restages
the order (commit `1a851489`): bench fastened and blank seated, settle
150 ticks with no jam; then `jam_home` (`play/cog_jam.rs`) places the
jam at nominal geometry and hammerstone lumps dropped on the stub's
top end drive the diagonal wedge dynamically; short final settle.
`CogSite` and every assertion unchanged; `cog.rs` 381 lines (prose
trimmed in its jam comment), `cog_jam.rs` 131 lines.

Per-test numbers (base → round-2 branch → restaged):

| Test | Base | Round 2 | Restaged |
|---|---|---|---|
| Contract top width (`bench_contract_tests.rs:110`) | 0.560 m ✓ | 0.280 m ✗ | 0.280 m ✗ (STOP sub-item) |
| East held (`bench_holding_tests.rs:146`, need ≥200 N) | ≥200 N ✓ | 0 N ✗ | 132 N ✗ |
| South held (`:162`, need ≥150 N) | ≥150 N ✓ | 65 N ✗ | 104 N ✗ |
| Tap lift (`:292`, need >0.04 m) | ✓ | 0.000 m ✗ | ✓ |

Rejected wedging variants (measured east held): avatar hammer taps on
the stub (Ada topples on recoil from the wedged stub; falls asleep
aiming window <30 ticks), avatar hold-east during drops (Ada down),
fitted lean/offset placement (49–95 N), deeper placement (2 N),
higher drops 1.50 m (0 N — stones scatter the jam), blank teleport
re-seat (severs the bench structure on settle). Best dynamic wedging
found plateaus at east 132–159 N / south ~104 N: the wedge seats
partially under drops but rotates out past 2 mm travel, where the
base settle-together trajectory locked it mechanically. East/south
bars therefore remain genuinely unmet under correct values with this
staging; whether their thresholds encode the base settle outcome is
for the lead (contract band already fenced to the lead engineer).

Contract STOP sub-item diagnostics (round-2 body dump; final-order
contract print identical dims): bench body intact, 99 elements,
0 broken, all 20 slab shapes present; slab tops south row
0.900–0.902 m, north row 0.898–0.900 m (row delta ~2 mm; measured
top cells range 0.003 m, inside the separate 10 mm planarity assert
at `bench_contract_tests.rs:108`); width over a 10 mm band = 0.56 m
(the full top) vs 0.280 m over `top_cells`' 3 mm band. The 3 mm vs
10 mm question stays with the lead engineer; no band change committed.

---

## Round-4 addendum (2026-12-15): band aligned, combined seating passes at original bars

ANSWERS 08:50 (band) and 11:38(a) (east/south) decided by the lead
engineer. No `side()`/`law.rs` change; values remain the round-1
stated pack data, never the invented 2.1 MPa.

**Item 1 — band alignment (commit `685536c0`).** Re-measured on the
round-3 HEAD before touching anything: bench intact (99 elements,
0 broken, 20 slab shapes), surface drop 3.5 mm (shape tops
0.8981–0.9016 m, inside the 10 mm planarity spec), width 0.280 m at
the 3 mm band (46 cells) vs 0.560 m at 10 mm (80 surface cells).
Conditions met, so only `top_cells`' filter changed 3 mm → 10 mm;
width (≥0.55 m) and planarity (≤10 mm) asserts byte-identical.

**Item 2 — bounded combined-seating attempt (commit `1ce7d614`).**
Settle-first staging (round 3) plus `jam_home`'s derived-aim stone
drops. Measured jointly: east held 287 N (bar ≥200 N), south 287 N
(bar ≥150 N), up 287 N (bar ≥100 N) — all at the **original bars**,
moved 0.000 m; tap lift restored (0.080 m after 3 taps). No bar
update was needed or made. Per-test table:

| Test | Base | Round 3 | Round 4 attempt/final |
|---|---|---|---|
| Contract width | 0.560 m ✓ | 0.280 m ✗ | 0.560 m ✓ (10 mm band) |
| East held (≥200 N) | ≥200 N ✓ | 132 N ✗ | 287 N ✓ |
| South held (≥150 N) | ≥150 N ✓ | 104 N ✗ | 287 N ✓ |
| Tap lift (>0.04 m) | ✓ | ✓ | ✓ (0.080 m) |

Account: under stated bearing (C24 across 2.5 MPa) the jam-before-
settle order lets the blank creep ~2 mm east and lays the jam asleep
loose (east ~0–50 N); wedging on the settled bench by drops aimed
from the derived stub top seats the diagonal shank under load, and
the blank then holds at the hands' cap in both directions (287 N,
0.000 m travel) until the tap test's strikes eject it. Dead variants
(measured east): avatar stub taps (recoil topples Ada), avatar
hold-east (Ada down), fitted lean (49–95 N), deeper placement (2 N),
1.50 m drops (0 N), slot-centre drops (159 N, south 2 N), blank
teleport re-seat (severs bench).

**Item 3 — dangling-holdfast re-check.** After the final drop,
`jam_home` verifies the returned handle: if the jam laid aside, its
laid entry must lie over the slot (horizontal east/north against
`SLOT_X`/`SLAB_Z` on the forged tool's entry — laid centres project
to terrain, measured (0.124–0.145, −0.070…−0.095) vs slot
(0.131, −0.080)); otherwise it panics by name. Forcing evidence: an
intermediate unconditional panic fired every run (the jam always
sleeps by handover — base-normal, promoted again on contact), which
is exactly why the check distinguishes asleep-in-slot (pose
preserved) from knocked-clear (dangling).

**Item 4 — derived stub aim + contact.** Stub end derived from the
placed body (highest hull vertex along up; measured initial pose
(0.144, 1.012, −0.075) bench-local). Drops aim from it: east offset
= lump half-width (0.05 m) − shank radius (0.0095 m, kit bars) =
0.0405 m (lump straddles the stub, west face clear of the blank's
east face), fall 0.208 m to centre. First-drop contact asserted
(closest 0.047 m < 0.09 m); later drops' closests measured
0.101 / 0.057 / 0.049 / 0.049 / 0.049 m (the jam shifts in its slot
under each blow and re-jams between drops, so a per-drop point assert
would chase a moving stub — recorded here instead).

Gate: `cargo xtask fast` — **all steps passed** on this HEAD
(server bench subset 14/14). No save/protocol change.

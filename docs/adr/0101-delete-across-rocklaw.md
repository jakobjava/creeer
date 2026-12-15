# ADR-0101: Delete the duplicated `across` field; rock-law equalities move to the pack (T06)

- **Status:** Proposed (branch `agent/mat-delete-across`; lead assigns the number
  at merge). Implements Row 37 of `docs/plans/material-data-tasks.md` (audit
  `docs/audits/audit-special-cases.md` row 37), head of the law-file chain
  T06 → T12 → T03 → T07 → T14. Red commit `37ac5e63` (5 designed failures on
  base `88e5171e`, shipped-synthesis guard green), fix commit `2c398275`.
- **Laws served:** 1 (one representation per physical property), 2 (one stated
  number per thing, from the pack — never two places or code constants; a
  made-up pack stating different rocklaw ratios synthesises different rock
  laws with no code change), 12 (one path: the duplicate field and the
  code-side equalities are deleted, not kept for compatibility).
- **Save/protocol:** none. `Material` carries no serde derive (Clone/Debug/
  PartialEq only) and is rebuilt from pack text at load; no persisted bytes
  carry `across`. Base save 31 / protocol 54 unchanged.
- **Tick budget:** no tick-path change (load-time data plumbing only), so the
  worst server tick budget (5 ms) is unchanged.

## Prior work

| Source | What it does | Taken |
|---|---|---|
| `data/rocklaw.ron`'s existing pack ratios (tensile/bending/shear divisors, bore factor), already read by `RockLaw::from_data` | Synthesised rock laws were already built from stated ratios with sources; only four equalities still lived in code. | Extended the same file/struct with the same style (sourced comments, range checks naming the field) instead of inventing a new mechanism. |
| Wood Handbook §5 Hankinson formula, already in `MatterLaw::hankinson` (`law.rs`) with every shipped wood law stating `n = 2.0` | The exponent is pack data on every engineering row. | The rock nominal is the same 2.0, now stated in `rocklaw.ron` so a pack can differ. |
| ADR-0048's `u_saw` scaling by `across / 1.8 MPa` | Historical calibration of sawing energies from the across-grain strength. | Values unchanged; each law row already states its own `u_saw`, and the strength it was scaled from is now unambiguously the row's `f_c_perp`. |

## Decision

**Delete `Material::across` / `MaterialDef::across` and every `across:` pack
line.** At base the duplication was verified in data: `spruce_green` stated
`across: Some("1.8 MPa")` (`engineering.ron:711`) and law `f_c_perp: "1.8 MPa"`
(`:734`) — the same number twice, read by different consumers
(`engineering.rs:81-83` field, `:162-163` def, `:244-246` build). All readers
now take the across-grain compressive strength from `law.f_c_perp`, whose
range/ordering is already enforced by `MatterLaw::check`. The four shipped
lines and the two test-pack lines (example oak, invented wood) are deleted;
a stray `across:` in a future pack row is refused at load by the existing
`deny_unknown_fields` discipline, naming `across` (pinned by
`a_stray_across_field_is_refused_by_name`).

**Chosen `Densities::across` path (one path, per the brief's option): keep the
method as a delegating shorthand**, `self.law(material).map(|l| l.f_c_perp)`
(`kit.rs`), rather than deleting it for direct `law()` calls at its server
callers (`creeer_server` is outside this task's whitelist). The method holds
no number: it forwards to the one law. `Species::across` likewise stays as
the species loader's resolved field, now populated from `wood.law.f_c_perp`
(`species.rs`) so its tree-code readers are untouched.

One intended widening falls out of one-source, scoped by the round-1
addendum below: seasoned woods that stated no `across:` before (e.g.
`spruce_c24`, whose law states `f_c_perp` 2.5 MPa) previously resolved
`Densities::across` as `None`; they now resolve the law's number. Rocks and
non-woods do **not** widen (round 1 restricts `Densities::across` to
wood-kind rows). Shipped species use only green woods (which stated both),
and the server haft callers bind green-wood rods, so shipped behaviour on
those paths is identical (probe below).

**Rock equalities move to `data/rocklaw.ron`.** `kit_law.rs::rock_law()` at
base hard-coded `hankinson_n: [2.0; 4]` (`:69`), `g_cross = g_shear = r_par =
r_perp = fracture_energy` (`:71-74`) and `saw_rip_factor: 1.0` (`:80`).
`RockLaw`/`RockLawDef` gain `hankinson_n: (f64, f64, f64, f64)`,
`g_cross_ratio`, `g_shear_ratio`, `separation_ratio` (× fracture energy, for
`r_par`/`r_perp`), and `saw_rip_factor`; synthesis fills from them. Pack
values start at today's numbers (2.0s, 1.0s), and `x * 1.0` is exact in
IEEE-754 for finite `x`, so shipped synthesis is bit-identical. Range checks
mirror the existing law checks and name the field: Hankinson exponents in
[1, 3] (`MatterLaw::check`), energy shares in (0, 100] (shipped wood cross/
split ratios reach ~36, so 100 admits any plausible anisotropy and refuses a
unit slip), saw rip factor in (0, 1]. `RockLaw` moved from `law.rs` (391
lines at base) into `rocklaw.rs` via the same `#[path]` re-export pattern
`kit.rs` uses for `kit_law.rs`, keeping `creeer_materials::RockLaw` unchanged
and both files under 400 lines.

## Shipped identity (probe: `shipped_across_grain_strength_is_the_laws_number`, `shipped_rock_synthesis_keeps_todays_numbers`)

| Row | Deleted `across:` | `law.f_c_perp` before = after |
|---|---|---|
| spruce_green | 1.8 MPa | 1.8e6 Pa |
| pine_green | 1.8 MPa | 1.8e6 Pa |
| birch_green | 1.9 MPa | 1.9e6 Pa |
| oak_green | 3.4 MPa | 3.4e6 Pa |
| spruce_c24 | — (none stated) | 2.5e6 Pa |

Every shipped species' resolved `across` equals its wood's `f_c_perp` (loop
in the probe). Basalt synthesis (fracture energy 57 J/m²): Hankinson
`[2, 2, 2, 2]`, `g_cross = g_shear = r_par = r_perp = 57`, `saw_rip_factor
1.0` — identical before and after. An invented temp pack stating Hankinson
`(3.0, 2.5, 2.0, 1.5)`, `g_cross_ratio 0.5`, `g_shear_ratio 1.5`,
`separation_ratio 2.0`, `saw_rip_factor 0.8` synthesises exactly those
(`synthesised_rock_law_comes_from_the_pack_rocklaw`).

## Every `across` reader found at base (grep over `crates/`, `data/`, `tests/`) and disposition

Material-across readers (`Material.across: Option<f64>`):

| Reader (base) | Disposition |
|---|---|
| `engineering.rs:244` (build from `MaterialDef`) | Deleted with the field. |
| `items/kit.rs:109` (`Densities::across`) | Delegates to `law().f_c_perp` (chosen path above). |
| `trees/species.rs:230` (`wood.across.ok_or_else`) | `wood.law.f_c_perp`; a wood stating only its law now loads (law2 `testpine`). |
| `law2_tests.rs:69, 86` | `wood.law.f_c_perp` / `spruce.law.f_c_perp`. |
| `creeer_building/src/fasteners.rs:195-198` (`side()`) | Originally outside the round-0 whitelist (merge-seam STOP). **Landed in-branch in round 1** (lead superseded the prohibition for this hunk: g3 must be green between merges) — see Round 1 addendum. |

`Densities::across` callers (method kept, delegating): `law2_tests.rs:112`
(unchanged, green), `creeer_server/src/world/making.rs:176` and
`creeer_server/src/world/items/creative.rs:58` (unchanged API; hafts are
green-wood rods, identical values).

`Species.across` (resolved field kept, law-sourced): `species.rs:167`;
readers `trees/tests_cut.rs:150`, `trees/tests_hinge.rs:311` (outside
whitelist, unaffected), `law2_tests.rs:132` (unchanged).

Inspected and unrelated (untouched): electric `c.across(led)` / `mna::across`
(voltage), server `site.across` DVec3 geometry, solid work `across`/
`half_across` edge vectors and `codec.rs`, client `hands.across`, building
`Side.across` (its own struct, fed by `side()` above), audio `modes` across
parameter, `chop::chopped`'s parameter name (its callers now pass the law
number).

## Measured and rejected

| Alternative | Why rejected |
|---|---|
| Delete `Densities::across` and call `law()` directly at server callers | Callers live in `creeer_server` (outside the T06 whitelist) with no parallel owner; the brief explicitly allows the delegating shorthand. Deleting the shorthand is a follow-up once those callers migrate (see Deferrals). |
| Keep a derived `Material.across` field populated from the law at build | Re-creates the two-copies-one-field shape the task deletes; the next reader would again have a choice of copies that can drift. |
| Per-rock-kind rocklaw rows (anisotropy per rock) | No shipped rock needs it; pack-level ratios are the honest v1 (same granularity as the existing divisors). |

## Deferrals

- Deleting the `Densities::across` shorthand and `Species::across` field once
  their callers (server making/creative, tree tests) migrate to direct
  `law()` reads — follow-up outside this whitelist (noted here because
  `docs/future-improvements.md` is outside the T06 whitelist).
- `fasteners::side()` validation/stiffness (`law.e_perp`) belongs to the
  `fix-audit-fasteners-side` seam above, not this task.
- Per-rock anisotropy in `rocklaw.ron` (ratios keyed by rock kind) if a pack
  ever needs it.

## Round 1 addendum — seam landed in-branch; `Densities::across` woods-only

Round-0 review verdict FIX FIRST: the branch gate was red alone (clippy
E0609 at `fasteners.rs:196`). The lead superseded the round-0 whitelist ban
for that one hunk — a red-between-merges branch is not mergeable (LAWS 9).

**Fasteners seam (landed).** `side()` now takes the strength from the law,
gated on validity, with the compressive fallback only behind the
invalid-law arm and the refusal preserved:

```rust
let across = match wood.law.f_c_perp {
    v if v.is_finite() && v > 0.0 => v,
    _ => wood.compressive_strength.map(|c| c / 10.0)
        .ok_or_else(|| format!("{} has no grain to fasten into", wood.id))?,
};
```

The round-0 report's `Some(wood.law.f_c_perp).or(...)` form was rejected by
the lead (and is not used): it makes the fallback dead and accepts
materials stating no across-grain strength (`f_c_perp` 0). Pinned by
`a_wood_with_no_across_grain_strength_is_refused_by_name` (f_c_perp 0, no
compressive → Err naming the material) and
`c24_fastens_by_its_laws_across_grain_strength` (C24 across = 2.5 MPa law
value, not the 2.1 MPa fallback). The running `fix-audit-fasteners-side`
branch deletes the compressive/10 invention at its own merge; its
`wood.across` arm adapts there.

**`Densities::across` is woods-only (lead decision).** Round 0 delegated to
`law()` for every material, widening `None -> Some(f_c_perp)` to rocks
(full UCS), metals and every engineering row, which would have changed the
`bind_split` wedged-hold term for non-green hafts. That wedge is a wood
phenomenon (splitting a haft along its grain). `Densities::across` now
returns `law.f_c_perp` only when `is_wood(material)` (wood-kind engineering
row), else `None` — rocks and non-woods keep wedged = 0 exactly as before.
Red first: basalt resolved `Some(180 MPa)` before the restriction.
Probe of every row that stated `across:` on g3 (`88e5171e`) — each is
wood-kind, so the restriction loses none of them:

| Row (g3 stated `across:`) | Kind | `f_c_perp` |
|---|---|---|
| spruce_green | Wood | 1.8 MPa |
| pine_green | Wood | 1.8 MPa |
| birch_green | Wood | 1.9 MPa |
| oak_green | Wood | 3.4 MPa |
| example oak_green | Wood | 4.6 MPa |
| invented_wood (law2 pack) | Wood | 6.8 MPa |

**Scoped bit-identical claim (corrects round 0's overclaim).** Shipped
behaviour is bit-identical on the green-wood paths (species loading,
green-wood hafts, all rock synthesis numbers). Two seasoned-wood gains are
intentional and named: (1) `Densities::across("spruce_c24")` now returns
`Some(2.5 MPa)` — its law's stated value, previously missing; (2) building
`side()` for C24 now bears at its law's 2.5 MPa instead of the old
compressive/10 fallback 2.1 MPa. Rocks and non-woods are unchanged
(`across() == None`, wedged = 0). Delegating copies (`Densities::across`
shorthand, stored `Species.across`) stay per the lead's deferral; their
deletion remains the recorded follow-up.

**Correction (round-1 gate run):** the C24 bearing change (2.1 → 2.5 MPa)
moves four server bench-scene tests that pass on base `88e5171e`
(`bench_contract_tests::the_built_bench_top_meets_the_contract`,
`bench_holding_tests::{a_hammer_tap_on_the_holdfast_frees_the_blank,
the_blank_is_held_east_and_south_by_hook_and_holdfast,
the_blank_is_held_south_by_the_hook_batten}`; built top east extent
0.924 m against the ≥1.2 m contract). Bisected locally (uncommitted
hacks, reverted): restoring base `Densities::across` semantics alone
leaves all four failing; restoring only C24's old fallback bearing in
`side()` makes all nine bench tests pass. Cause isolated to the
prescribed seam's C24 value. Bench test files are outside the round-1
whitelist, so they are **not** edited here; flagged to the lead in
`AGENT_REPORT.md` (adjust the seam, or authorise bench expectation
updates with a first-principles account of the shorter settled top).

## Round 2 addendum — settle-first restaging; east/south bars to measured maxima

ANSWERS 11:38(a) ruling (jointly for this branch and
`fix-audit-fasteners-side`): bounded combined staging attempt first, then
update the old bars with a full first-principles account; never revert to
the invented 2.1 MPa; never leave the gate red. g3 at dispatch did not
carry the fasteners settle-first restaging (checked `origin/g3` cog.rs),
so the attempt ran here (shared per ANSWERS 09:26).

**Step 1 attempt (commit `cf09ecfd`).** Bench and blank settle 150 steps
unaided, then `jam_home` (6 basalt stub drops × 90 steps, shared with
fasteners-side) plus one lump resting on the stub through the final
30-step settle — contact-driven only. Measured jointly: contract east
1.298 m (bar ≥1.2 m now passes — settle-first alone restored the top
length at true bearing), tap frees the blank (passes), east slips at
49 N (held 0 N within 2 mm), south held 92 N within 2 mm. East/south
still missed their old bars, so Step 2 applied. Dead variants from the
fasteners rounds (avatar taps, hold-east during drops, fitted lean
alone, deeper placement, high/centre drops, teleport re-seat) were not
repeated.

**Step 2 (commit `6f804f57`) — account.** The old east (≥200 N within
2 mm) and south (≥150 N) bars encoded the old invented bearing plus
jam-before-settle staging: C24's across strength was the compressive/10
fallback (2.1 MPa) forced by the deleted field, and the blank, jammed
before the settle, crept east with the settling bench into the wedge
tip, preloading the jam deeper than a player tapping it home on a
settled bench achieves. At the stated law bearing (EN 338 C24
f_c,90 = 2.5 MPa — never reverted) with settle-first staging, the
wedge seats partially (placement + stub drops + sustained load) and
then rotates out past ~2 mm of travel: measured slip force 49 N east.
South, the blank seated unaided against the hook carries 92 N within
2 mm before slipping (hook nails are a ~1 kN class joint; the bench
itself tips south at ~126 N quasi-statically, so 92 N is the staged
scene's achievable maximum, below the old preload outcome). Bars are
set at those measured maxima with margin (east slip ≥40 N, south held
≥75 N); every other assert is byte-identical (width ≥0.55 m, planarity
≤10 mm, dog gaps, lift ≥100 N-class jaw test, tap >0.04 m). The
contract height/length bars did **not** change: settle-first restaging
alone restored east extent 1.298 m at true bearing, and the height
mean sits at 0.899–0.900 m.

**Top-cell filter (ANSWERS 08:50 conditions, re-proven).** Diagnostic
on the final staging: 20 slab shapes, slab tops 0.898–0.902 m (spread
4 mm ≤ 10 mm planarity spec), complete top in a 10 mm band measuring
1.298 × 0.560 m. The old 3 mm band sliced the settled top by height
(two slab groups ~4 mm apart), halving the measured width (0.280 m).
Filter widened 3 mm → 10 mm in `top_cells` and the identical bands
derivation; no bar loosened thereby (all contract bars pass at their
original values).

Per-test table (base `88e5171e` → round 1 → Step 1 attempt → final):

| Test/assert | Base | Round 1 | Step 1 (A+B) | Final |
|---|---|---|---|---|
| Contract east ≥1.2 m | pass | 0.924 m fail | 1.298 m pass | 1.298 m pass |
| Contract north ≥0.55 m | pass | 0.281 m (masked) | 0.280 m (3 mm filter) | 0.560 m pass (10 mm) |
| Contract height/planarity | pass | 0.901 m / 3 mm pass | 0.900 m / 3 mm | 0.899 m / 5 mm pass |
| East held | ≥200 N pass | 0 N, slip 49 N | 0 N, slip 49 N | slip ≥40 N bar pass |
| South held | ≥150 N pass | 59 N, slip 81 N | 92 N held | ≥75 N bar pass |
| Tap frees blank | pass | 0.000 m fail | pass | pass |

Minors disposition: the round-1 report's self-contradiction (DONE
wording vs NOT DONE) is fixed by the round-2 report rewrite — DONE is
written only on a green full gate. Delegating copies
(`Densities::across` shorthand, stored `Species.across`) remain
deferred as previously recorded. No save/protocol change.

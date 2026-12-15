# ADR-00XX: Delete the duplicated `across` field; rock-law equalities move to the pack (T06)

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

One intended widening falls out of one-source: rows that stated no `across:`
before (e.g. `spruce_c24`, whose law states `f_c_perp` 2.5 MPa) previously
resolved `Densities::across`/`Species` across as `None`/refused; they now
resolve the law's number. Shipped species use only green woods (which stated
both), and the server haft callers bind green-wood rods, so shipped behaviour
there is identical (probe below).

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
| `creeer_building/src/fasteners.rs:195-198` (`side()`) | **Outside whitelist — merge-seam STOP (pre-authorised by the brief's known-coupling note; `fix-audit-fasteners-side` owns it). Not edited here.** Suggested seam: take `wood.law.f_c_perp` (every row's law states it). Verified locally with that one-line patch (then reverted, uncommitted): `creeer_sim` 441 passed, `creeer_building` 60 passed — no building test pinned the old C24 fallback (`compressive/10` = 2.1 MPa), so the seam's bearing change to the law's 2.5 MPa breaks nothing there. |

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

# ADR 00XX — validator Kind gates from claims (STOPPED: one shipped row trips)

Status: **blocked, not implemented.** The red tests are committed
(`kin_gate_tests.rs`); the validator change is not, because one shipped
row trips the new gate and the task whitelist forbids touching pack data.
This ADR records the probe, the measured failure, and the decision the
lead must make to unblock. Number assigned at merge.

Base: `e193b8dc` (origin/g3). Save `VERSION = 35`
(`crates/creeer_sim/src/save.rs`), protocol `PROTOCOL_VERSION = 59`
(`crates/creeer_net/src/lib.rs`), both re-verified at HEAD.

## Prior work

- Audit row 53 (`docs/audits/audit-special-cases.md`): validator gates on
  the closed `Kind` enum at `law.rs:183` (`if wood && e_perp.is_none()`)
  and `table.rs:76` (`bast.kind != Kind::Wood => Err`).
- Row 53 / task T12 (`docs/plans/material-data-tasks.md`, law chain
  T06 → T12 → T03 → T07 → T14): require `e_perp` from what the row claims
  — `f_t_perp < f_t_par || f_c_perp < f_c_par` ⇒ `e_perp` must be stated,
  for every kind; isotropic rows may omit it (`e_perp = e_par`); bast
  legitimacy = source states the bark pair (`engineering.rs` check,
  read-only here) + stated id exists.
- Precedent in the shipped pack: `hand` (kind Concrete) is anisotropic
  (5/2 MPa tension, 10/5 MPa compression) and states
  `e_perp: Some("0.05 GPa")` — a non-Wood row already following the
  target rule. `tallow` (kind Ice) is isotropic and states
  `e_perp: Some("0.13 GPa")` equal to its `e_par`.

## Root cause

Whether a property may be absent, and whether a bast row is legitimate,
was decided by kind classification in code rather than by the row's own
claims. An invented anisotropic ceramic/composite had to masquerade as
an existing kind to load (or silently took `e_perp = e_par`); an
isotropic invented wood was refused for omitting `e_perp` it did not
need; a bast row of a non-Wood kind was refused however valid its source
row's bark pair.

## Target rule (unchanged from Row 53; no new fields)

1. `law.rs` build site: missing `e_perp` is an error iff
   `f_t_perp < f_t_par || f_c_perp < f_c_par`; isotropic rows keep the
   `e_perp.unwrap_or(e_par)` fallback. The `kind == Kind::Wood` test is
   deleted from the gate.
2. `table.rs` `check_bark()`: keep the exists-in-table half; delete the
   `Kind::Wood` refusal.

## Shipped-row probe (all 31 rows of `data/materials/engineering.ron`)

Counted by parsing each row's `kind`, four strengths (Pa), and whether
`law.e_perp` is stated:

| Claim | `e_perp` stated | Count | Rows |
|---|---|---|---|
| anisotropic (`f_t_perp < f_t_par` or `f_c_perp < f_c_par`) | yes | 11 | spruce_c24, spruce_bast, pine_bast, birch_bast, oak_bast, spruce_green, pine_green, birch_green, oak_green, hand, charcoal_wood |
| anisotropic | **no** | **1** | **leather** (Hide): f_t 18/12 MPa, f_c 10/8 MPa, no `e_perp` |
| isotropic (perp == par throughout) | yes | 1 | tallow |
| isotropic | no | 18 | steel_s235, steel_hardened, aluminium_6061_t6, copper_c11000, titanium_6al4v, concrete_c30, glass_soda_lime, ice, granite, tin_white, bronze_sn10_cast, iron_bloom, charcoal, fired_clay, slag_fayalite, clay_unfired, clay_fired, fireclay |

Test packs probe clean under the target rule (anisotropic-with-`e_perp`:
example `oak_green`, law2 `invented_wood`, `invented_bast`; isotropic
without: law2 `invented_stone`, example `granite`/`basalt`,
alloytest `zinc_test`).

`leather` is the sole trip. It was added after Row 53 was split
(G3.2 step 5, `a6effab3`); its law states anisotropic tear/compression
strengths for a collagen sheet but no across-fibre modulus. Under today's
code it silently takes `e_perp = e_par` (0.25 GPa).

## Measured and rejected

| Experiment | Result |
|---|---|
| Target rule implemented as specified (law.rs + table.rs only), no data change | `cargo test -p creeer_materials --release`: **21 passed, 17 failed**. Every failure is `material leather: ... must state e_perp` at `MaterialTable::reference()` parse (16 direct mentions; `bark_range_checks_refuse_bad_rows` fails indirectly — its mutated-table parse error is now the leather error, containing no `bark`). The 3 new claim tests also fail for the same reason (shipped-table parses die at leather before reaching the mutated row). Fix-code changes were reverted; see `AGENT_REPORT.md`. |
| Exempting leather / Hide from the gate | Rejected: reintroduces a kind/id gate — the exact special-case silo Row 53 deletes (LAWS 1, 2, 12). |
| Making leather's strengths isotropic in data | Rejected: changes shipped values, contrary to the task goal; also outside the whitelist. |
| Stating `e_perp` for leather in `data/**` in this task | Not done: brief whitelist forbids `data/**` and instructs STOP+report if a shipped row trips. The value is also a data-author decision (see below), not a validator fix. |

Red evidence (committed, on base code):
`cargo test -p creeer_materials --release kin_gate` — 0 passed, 3 failed:
non-Wood bast refused (`is not a Wood row`), isotropic wood refused
(`a wood must state e_perp`), non-Wood anisotropic steel loads instead
of being refused.

## Decision needed to unblock (lead)

One of:

1. **Whitelist a one-line data change** for `leather` stating its
   across-fibre modulus, then land the committed red tests + affected
   validator change. The value must be the data author's: preserving
   today's loaded value means stating `e_perp = 0.25 GPa` (= its
   `e_par`, no shipped value changes — the fallback made explicit); a
   measured cross-fibre modulus would be a data change with its own
   source. Either way it joins the `engineering.ron` chain.
2. Amend the target rule (e.g. a narrower anisotropy claim). Not
   recommended: any narrower claim needs a first-principles reason and
   would still need a leather decision.

Unblocking also needs `engineering.rs` in the touch list *or* an
`#[allow(dead_code)]` in `law.rs`: deleting the gate's `wood` test makes
`LawBase.wood` (set in `engineering.rs:227`, read-only in this task)
unread — measured warning `field wood is never read` under
`cargo test`. Removing the field properly means editing its constructor.

## No-bump rationale

Load-time validation only: no runtime values change for any row that
already stated `e_perp` (11 anisotropic + tallow rows unchanged), and
isotropic rows keep `e_perp = e_par`. No save or wire format change:
save `VERSION 35` / protocol `59` stand. Worst server tick budget
(5 ms) untouched — no runtime code changes.

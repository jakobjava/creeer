# W3-2 `bond-graph` — implementation plan

Row: ARCHITECTURE.md §5 W3-2 (after W3-0 `shape-truth`, W3-1 `matter-law`; +200 lines expected).
Owns: `crates/creeer_sim/src/solid/{mod,ops,section,codec}.rs`, `solid/bonds.rs` (new);
server `world/solids.rs` commit split only. Line numbers below are the `g3` tip read for this
plan; `agent/solid-bugs` (merged into both prerequisites) already changes several of them
(`PlaneExtent`, staged promotion, `TOUCH_EPS=1e-6`, `MIN_LINK_AREA=1e-8`) — step 0 re-maps names.

## 1. Goal

- Player notices: a notched/loaded stem can let go under load alone (no blow that tick), and a
  near-severed strand holds newtons instead of a binary mm² cliff — same cuts, same look.
- Becomes one: internal cohesion is `Bond`s derived from shared cell faces; components, clip
  severance and load severance all read/write that one graph (Candidate A core, research §4.1).
- Out: server tick wiring and rooted trees (W3-9), branch/hinge-bond creation (W3-7), fastener
  bonds (W3-14). W3-2 delivers the graph, `SolidCut::Sever`, and the pure structural-tick fn.

## 2. Current code map (grep-verified, no bond code exists today)

Sim solid engine (`crates/creeer_sim/src/solid/`):

| What | Where | Callers / notes |
|---|---|---|
| `SolidBody{base,cuts,cells,material,density,grain,revision}` | `mod.rs:116` | W3-0 replaces with `Shape::{Recipe,Cells}` — re-map at step 0 |
| `SolidCut::{Wedge,Plane,Peel,Bore,KeepComponent,Translate}` | `mod.rs:64` (Keep `:100`) | built by `plan_cut`; applied by `apply` |
| `SolidBody::from_base` / `replay` / `recenter` | `mod.rs:131/:152/:286` | `recenter` = `apply(Translate)` |
| `SolidBody::apply` → `CutResult{removed_volume,bark_removed,changed}` | `ops.rs:23/:11` | server `contact_work.rs:111,268`; tests; `replay` |
| `subtract_convex` / `apply_peel` | `ops.rs:130/:180` | coalesce at `ops.rs:116` when >48 cells |
| `SolidBody::connected_components` (+`KeepComponent` push `:163`) | `section.rs:146` | only prod caller `solids.rs:278`; tests `tests.rs:123`, `work_tests.rs:172` |
| `connected_components_raw` (O(n²) BFS) | `section.rs:101` | `ops.rs:74` KeepComponent arm only |
| `cells_connected` binary test, `TOUCH_EPS:16`, `MIN_LINK_AREA:18` | `section.rs:234` | the thing bonds replace |
| `overlap_area_2d` (2D Sutherland–Hodgman) | `section.rs:268` | becomes bond-area derivation |
| `CrossSection::{area,centroid,i_*,polygons}`, `utilisation`, `hinge` | `section.rs:22/:49/:72` | server `contact_work.rs:107,117,173,185`; tests |
| `slice_section` | `section.rs:178` | reused unchanged by the tick |
| `plastic::utilisation` (ADR-0047 block) | `plastic.rs:44` | reused unchanged — no second stress rule |
| `SolidSpec{base,cuts,material,density,grain}` + codec | `codec.rs:216/:84` | `spec():226`, `from_spec:237`; wire as opaque bytes |
| `ConvexCell::{face_area:104}`, `split_cell:179` | `clip.rs` | face geometry source for bonds |
| `coalesce_cells` / `try_merge_convex` | `shapes.rs:129/:147` | merges cells; bonds must survive it |

Server (`crates/creeer_server/src/world/`): `Solids{bodies,standing,blade_turned}` `solids.rs:20`;
`body_for_solid:31` (friction 0.6 — W3-1 deletes, not W3-2); `encode_solid:51`;
`commit_solid:270` — sole split point: `connected_components()` at `:278`, holder drop `:302`,
`recenter` per fragment `:285/:314`; callers `contact_work.rs:290` only (signature stays).
Not owned, not touched: `contact_standing_tree` (`contact_work.rs:62`, util check `:173`),
`trees_after_step`/`release_hinges` (`trees.rs:186`, `step.rs:41` — W3-9 wires the tick there).

Net/save: `Kind::Solid(SolidEntity{spec,matter})` `creeer_net/src/entity.rs:119`;
`PROTOCOL_VERSION=39` `creeer_net/src/lib.rs:26`. Material facade today: `Densities::of/across`
`sim/src/items/kit.rs:86/:99` (W3-1 adds `law()`).

## 3. Steps (each commits alone, `cargo xtask fast` green — i.e. no new failures over step-0 baseline)

Frozen semantics first, so steps stay small: bonds are **derived on demand** from current cells
via `bonds(&law)`, never saved; `damage` is 0 or 1 only in W3-2 (partial cohesive softening and
`slip` stay `0` — deferred, §7); a severed bond is resolved by an immediate component split in
the same commit, so no severed set has to survive later cell renumbering (geometric `apply`
clears it, documented in code).

0. **Re-baseline.** Branch from merged W3-0+W3-1 tips. Grep-remap §2 names to the new
   `Shape`/constructors/`Densities::law`; record `cargo xtask` line count, the failing-test list
   (status.md's 16, minus whatever `agent/failing-tests` fixed), and `--play-bench fell/knap`
   numbers. If `KeepComponent`/`connected_components_raw` already died in W3-0, drop them from §4.
1. **`bonds.rs`: types + derivation.** `BondEnd{Cell(u16),Body(EntityId),Ground,Node(NodeId)}`
   and `Bond{a,b,area,normal,centroid,t_peak,g_c,damage,slip}` exactly as ARCHITECTURE §1.3;
   internal bonds only (external list stays empty in production). Adapt `cells_connected`+
   `overlap_area_2d` into `shared_face(a,b) -> Option<(area,centroid,normal)>`: opposing faces
   within seam tolerance, bond exists iff overlap area > 0 (no `MIN_LINK_AREA` cliff).
   `hankinson(par,perp,n,sin2,cos2)` via `creeer_math::det::pow:111` (never `f64::powf`);
   `t_peak` = Hankinson tension at the face-normal angle to grain (`f_t_par/f_t_perp`,
   `hankinson_n[0]`); `g_c` lerps `g_split→g_cross` by `(n·grain)²` (BK exponent 1, noted).
   Isotropic (`grain=None`): `t_peak=f_t_par`, `g_c=g_cross`. Bonds sorted by `(a,b)`.
   Tests in new `solid/bonds_tests.rs` (sibling file — `tests.rs` is 356/400 already).
2. **Codec.** `SolidCut::Sever{a:u16,b:u16}` tag 6 in `codec.rs` (tags 0–5 taken);
   `Bond`/`BondEnd` Encode/Decode; `SolidSpec` gains `external: Vec<Bond>` (trailing, so W3-0's
   SOLI writer just calls `spec()`); bump `PROTOCOL_VERSION` once (39→40, lead renumbers).
   Internal bonds are **not** encoded — derived from cells+law on both sides.
3. **Components read bonds.** `SolidBody::bonds(&MatterLaw) -> Vec<Bond>` and
   `components(&MatterLaw) -> Vec<SolidBody>` (BFS over bonds with `damage<1`, id-sorted);
   add derived-only `severed: BTreeSet<(u16,u16)>` field (not in spec/save).
   `apply(Sever)` marks that pair `damage=1` (no geometry change); every geometric arm clears
   `severed` after clipping. Switch `commit_solid` (`solids.rs:278`) to `components(law)`
   (law from `items.densities` — if `None`, skip commit-split change for that call and say so
   in the report; no literal fallback, LAWS 2). Update `tests.rs:123`, `work_tests.rs:172`.
   Delete the binary path (§4) in this same commit.
4. **Structural tick (pure fn in `sim`).**
   `structural_severances(solid, law, weight_n, load_at_body: DVec3, axis: DVec3) -> Vec<Severance>`
   with `Severance{bond:(u16,u16), hinge:(DVec3,DVec3)}`: slice at each bond-row station along
   `axis` (unique axial bond centroids, sorted), `utilisation≥1` via existing
   `CrossSection`+`plastic` (tension plateau = `f_m_par`, compression = `f_c_par`, ADR-0047);
   sever crossing bonds tension-side first (grad direction as `hinge()` `section.rs:72`,
   order: traction desc, then bond key), stopping as soon as components split; hinge point/way
   from the failing section. Body-local load point only — caller converts wind/lean (today
   `contact_work.rs:164` does) so the ADR-0047 frame bug cannot recur.
5. **Server commit of severances (split only).** Small helper in `solids.rs`:
   apply severances → `commit_solid`, returning fragment count; used by one server test (§5).
   No `step.rs` wiring, no `contact_work.rs` edit (W3-9). If `solids.rs` nears 400 lines
   (329 today, +solid-bugs staged promotion), keep the helper ≤30 lines in place.
6. **Save + docs.** SOLI gains external bonds via the W3-0 `save/solids.rs` writer (minimal
   edit outside owns — flag in report); new save fixture (lead renumbers version); migration:
   absent external field = empty. ADR addendum to ADR-0046 (`docs/adr/00XX-bond-graph.md`:
   Prior work = Blast support graph, BeamNG two-threshold bonds, Anderson cohesive zone,
   Wood Handbook Hankinson; Measured-and-rejected = partial-damage persistence, §7).
   Deferrals to `docs/future-improvements.md`. Final: banned-words check, line-count delta.

## 4. Deletion list (gone at branch end; re-check at step 0)

- `section.rs:234 cells_connected`, `:18 MIN_LINK_AREA`, `:16 TOUCH_EPS` (seam tolerance moves
  into `bonds.rs` as the derivation's plane-matching tolerance, named for seams not kerfs).
- `section.rs:268 overlap_area_2d` as a standalone — logic moves into `bonds.rs::shared_face`
  (area + centroid), called once per cell pair instead of per component query.
- `section.rs:101 connected_components_raw`, `:146 connected_components` binary form.
- `ops.rs:73` `SolidCut::KeepComponent` arm; `mod.rs:100` variant; `codec.rs:152/:207`
  encode/decode (tag 4 retired — old bytes handled only in the one save-migration site, LAWS 12).
- Test helper form: `tests.rs:123` `connected_components()` call rewritten (§5), not deleted.
- Banned-words allowlist: **no entries removed by W3-2** — `solid/**` identifiers deleted here
  contain no banned word; `solids.rs:79-81` (`bucks/debarked/limbing`) belong to
  `ensure_solid`/`finish_promotion`, owned by W3-0/W3-3/W3-7, untouched by the commit split.

## 5. Tests (physical fact + numbers + source; update, never weaken, §2 callers)

New (`solid/bonds_tests.rs`, all via player-action-free sim API as today):

- `derived_bond_on_a_two_cell_stem_has_the_shared_face_area`: 3-ring 12-sided stem r=0.15 m →
  exactly 1 bond, area `(12/2)·0.15²·sin(2π/12)=0.0675 m²` (±1e-9), normal ∥ grain,
  `t_peak == law.f_t_par`, `g_c == law.g_cross` for spruce law from packs.
- `hankinson_at_45_degrees_matches_wood_handbook_formula`: grain diagonal to a box face;
  expected `P·Q/(P·sinⁿ45°+Q·cosⁿ45°)` computed in-test from law fields (Wood Handbook §5,
  research §3.1: `n≈1.5–2` tension); spruce MOR 41 MPa / `f_c` 18.8 MPa (FPL-GTR-282 T5-3a, ADR-0047).
- `made_up_material_doubles_bond_strength`: invented law (spruce strengths ×2, test-local pack
  row) → `t_peak` ×2 and a load that severs spruce does not sever it (LAWS 2 made-up-material test).
- `partial_plane_cut_leaves_an_area_weighted_bond`: box 0.20×0.20×2.0 m (`tests.rs:100` geometry),
  bounded `Plane` over half the section → 1 bond, area ≈0.020 m² (±1e-9), `components==1`;
  full plane (existing test, rewritten to `components(law)`) → 2, mass to 1e-10 as today.
- `sever_by_load_splits_a_notched_stem_with_no_blow`: stem from `tests.rs:30` notched to a
  D/10 hinge (Foderi et al. 2026 via ADR-0047: hinge ≈0.1·D), load 5.93 kN at ecc 0.252 m
  (ADR-0047 validation: 30 cm spruce, face ⅓, 2° lean → crosses at 8.3 % hinge) →
  `structural_severances` non-empty, first bond on the tension side, `components==2`,
  volume unchanged (±0: no cut applied). Negative twin: same stem, centred load → no severs.
- `same_messages_give_bit_identical_cells`: two bodies replay `[Wedge,Plane,Peel,Bore,Sever]`
  (one via `spec()` codec round-trip) → `assert_eq!(cells_a, cells_b)` exact (LAWS 10).
- `sever_and_external_bond_codec_round_trip`: tag-6 Sever and a hand-built external
  `Ground` bond survive Encode/Decode field-exact; unknown tag still errors.

Server: `sever_by_load_commit_splits_the_entity_and_drops_holders` in `world/` tests —
drive step 4+5 on a committed solid, expect 2 entities, mass sum = original to 1e-9,
holder released (existing `commit_solid` holder rule `solids.rs:302`).
Rewritten-not-weakened: `tests.rs:99 plane_cut_splits_…` and `work_tests.rs:172` (same facts
through `components(&law)`); ADR-0047 hinge tests keep passing on untouched `plastic.rs`.
Benches before/after (step 0 vs step 6): `--play-bench fell --seconds 6`, `--play-bench knap`
(regression only — felled-tree paths unchanged), plus `cargo xtask` production line count.

## 6. Risks and early detection

- **Perf:** derivation is O(cells²·faces) per `apply`/`components`/tick, ≤48 cells
  (`mod.rs:37`) ≈ research estimate 10²–10³ ops — detect at step 3 with the `fell` bench
  worst-tick and a 48-cell micro-timing in the test run; if hot, cache derived bonds on the
  body (derived field, rebuilt in `apply`) before optimizing traversal.
- **Determinism:** sort keys everywhere (`(a,b)`, traction-then-key), `BTreeSet` severed set,
  `det::pow` only; detect via the bit-identical test + save-reload replay (`fell` bench twice).
- **Save/protocol:** tag 6 + trailing spec field break old bytes → one protocol bump, SOLI
  migration in one place; detect with v5–v17 fixture suite (must stay green) + new fixture.
- **Behaviour drift:** area>0 bonds keep sub-`MIN_LINK_AREA` strands connected where today
  they split — intended (strand carries `t_peak·area` newtons, tick severs it under load);
  detect via `work_tests`/`tests.rs` splits above and `--play-bench fell` blow counts unchanged.
- **Law absence:** `densities=None` worlds (some tests) have no `MatterLaw` — never invent a
  fallback constant; detect at step 3 by running the server suite against the step-0 baseline.
- **Cell renumbering:** `severed` keys are cell-index pairs, cleared on any geometric apply —
  a sever followed by an unrelated cut resurrects the bond; acceptable only because the tick's
  caller commits immediately (step 5). Assert that contract in a debug check in the helper.

## 7. Dependencies (assumed deliverables — verify by grep at step 0; both tips were empty of
## implementation beyond the `agent/solid-bugs` merge when this plan was written)

- **W3-0:** `Shape::{Recipe,Cells}` + cells accessor on `SolidBody`; fragments own their cells
  (no parent `base`/replay reference); `spec()`/`from_spec()` current signatures; SOLI save
  section + `save/solids.rs` migration site; `KeepComponent` deleted; sliver rule interplay
  (tiny cells merged/dust before bond derivation sees them).
- **W3-1:** `MatterLaw{density,e_par,e_perp,g_par,f_t_par,f_t_perp,f_c_par,f_c_perp,f_m_par,f_v,
  hankinson_n[4],g_split,g_cross,g_shear,…}` per ARCHITECTURE §1.2 and
  `Densities::law(id) -> Option<MatterLaw>` as the only lookup; spruce values from packs
  (MOR 41 MPa, `f_c` 18.8 MPa green, FPL-GTR-282) so §5 numbers hold.
- **solid-bugs (already merged):** `PlaneExtent` cuts, `subtract::{subtract_k}`, staged
  `ensure_solid` (`solids.rs` pending + `finish_promotion`) — W3-2 must not edit those lines.
- **Parallel, not dependencies:** `agent/strike-timing` (`Swing::to_blow`, touches
  `contact_work` neighbours only), `agent/w3-dead-delete` (owns the `debarked` lines in
  `solids.rs:146,171`), `agent/failing-tests` (re-baseline its fixed list at step 0),
  `agent/one-tree-look` (ring source only — bonds derive from cells regardless).
- **Frozen for downstream:** `Bond`, `BondEnd`, `SolidCut::Sever{a,b}`, `SolidBody::bonds(&law)`,
  `components(&law)`, `structural_severances`/`Severance{hinge}`, `SolidSpec.external`.
  W3-7 creates branch `Node` bonds, W3-9 `Ground` root bonds + hinge bond + `step.rs` wiring,
  W3-14 fastener external bonds — all consume exactly these names. Deferred in this branch
  (future-improvements): persistent partial damage/`slip` inheritance across clips
  (geometric bond matching), per-bond strength scatter (ARCHITECTURE §6 Q5, CoV 16–34 %
  Wood Handbook — needs playtest before it moves ADR-0047 thresholds), BK exponent ≠ 1.

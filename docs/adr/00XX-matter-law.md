# ADR-00XX: One material law per material id (W3-1 `matter-law`)

- **Status:** Accepted (wave-3 row W3-1, ARCHITECTURE §1.2/§5; amends ADR-0048's
  fitted-ratio placement and ADR-0051's two law-2 debts, both now lifted).
- **Context:** Five friction constants in code disagreed (0.3–0.9), oak trees used
  birch data, woods had no tension/shear strength, fracture energy or hardness in
  data, and `WorkMaterial::wood()/stone()` hard-coded 35 MPa hardness and
  0.08/0.15 cleavage ratios (`docs/audits/material-data-audit.md` headlines 1, 3, 4).
- **Builds on:** ARCHITECTURE §1.2 (field list), ADR-0046 (one interaction
  pipeline), ADR-0048 (calibrated `plan_cut` sizing — preserved, see Decision 3),
  ADR-0051 (law-2 made-up-material test), LAWS law 2.
- **Evidence:** `docs/audits/material-data-audit.md`,
  `docs/research/unified-matter-prior-work.md` §3, `docs/research/tool-work-calibration.md`;
  tests in `crates/creeer_sim/src/law2_tests.rs{,2}`,
  `crates/creeer_sim/src/solid/work_tests{,2,3}.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| EN 338 / Eurocode 5 (C24 row of research §3.1) | Orthotropic strength set per class: tension/compression along and across, shear, E₀/E₉₀ | **Taken.** C24's law is EN 338's row verbatim; green woods take Handbook green values in the same shape. |
| Wood Handbook FPL-GTR-282 §5 (Hankinson) | Strength at grain angle `P·Q/(P·sinⁿθ+Q·cosⁿθ)`, n≈1.5–2.5 by mode | **Taken.** `MatterLaw::hankinson` (deterministic `det` trig/pow); exponents are data per mode. |
| Gordon & Jeronimidis (1974); Smith et al. (2003); Lee et al. (2026) via research §3.2 | Splitting fracture 100–300 J/m² initiation, from the same source as ADR-0048; across-grain work ≈9.2 kJ/m² (pine measured); larch Mode-II ≈1.4 kJ/m² | **Taken.** Stored `g_split/g_cross/g_shear` per crack system, never K-derived. |
| Atkins (2009) via research §3.3 | Cutting = shear-plane flow stress τ plus separation work R over chip thickness | **Taken as data fields** (`tau_*`, `r_*`); `plan_cut`'s calibrated gross specific energies stay as `u_saw/u_bore` (ADR addendum Limits). |
| Orlowski et al. (2022); Hlásková et al. (2015) via research §3.3 | Pine microtome R and τ; beech/pine sawing specific energies | **Taken** for pine/C24 rows; other woods flagged estimates in their bands. |
| Koubek & Dedičová (2014) via ADR-0048 | Wood on polished steel μ = 0.1–0.3 | **Taken.** Explicit steel–wood pairs at 0.30 keep the calibrated wedge results bit-identical. |
| PhysX/Bullet-style per-body friction with kernel combination (research §2 surveys) | Bodies carry a surface coefficient; contacts combine by mean/geometric mean | **Adapted.** The kernel already combines by geometric mean (`world/pass.rs`); bodies now carry their self pair from data and explicit pairs override in `Densities::friction`. |
| ADR-0048 calibration (fitted `SEVER_PRESSURE_RATIO`×`BLOW_TRANSFER`, bite, fracture share) | Process fits with no direct measurement, targets stated | **Kept in code, labelled.** Only material ratios moved to data (Decision 3). |

## Decision

1. **One `MatterLaw` per material id in pack data** (`creeer_materials::law`,
   each engineering row's `law` block): density; orthotropic moduli
   (`e_par/e_perp/g_par`, isotropic kinds take `e_perp = e_par`); strengths
   `f_t_par, f_t_perp, f_c_par, f_c_perp, f_m_par, f_v` with `hankinson_n[4]`;
   stored fracture energies `g_split, g_cross, g_shear`; Atkins `r_*, tau_*`;
   `hardness`; gross process energies `u_saw, u_bore, saw_rip_factor`;
   `restitution`; the ductile set from the row's curves at 20 °C. Every value
   cites its source in the row; estimates are flagged where they stand.
   `Densities::law(id)` is the one lookup facade (engineering row, with a
   same-named rock's `Breaks` overlaid; rock-only solids synthesise from
   geology — moduli `None`, a recorded data gap, not invented numbers).
2. **Friction is a symmetric pair table** (`data/friction.ron`): explicit pairs
   where measured (polished steel–wood 0.30, ground stone–wood), else the
   geometric mean of self values — the kernel's own combination, so a body
   tagged with its self pair at build meets the same law at contact.
   `Densities::friction(a, b)` is the one lookup. Every game body is tagged at
   build (`spawn_surface`); the physics kernel keeps only named untagged
   fallbacks for material-free test bodies.
3. **`plan_cut` reads the law**; `WorkMaterial` is deleted. ADR-0048's numbers
   survive exactly for spruce/steel: `f_c_perp` 1.8 MPa, pair friction 0.30,
   `g_split` 250 J/m², `u_saw` 60 MJ/m³, `u_bore` 15 MJ/m³ are the calibrated
   values, now as data with their sources. The chip keeps the pre-0048 crushing
   depth law, additionally limited by the knapping crack-area law
   (`making::knap`'s share at the law's `g_split`), so fracture energy reaches
   the plan. The chip's *span* is now half the flake length that crack-area law
   allows (`0.5·flake`, patch half-side of making's two-face flake
   `L × 0.8L`), replacing `1.4·depth`: a deliberate physics change, justified by
   the shipped knapping calibration it mirrors — a 20 J hard-hammer blow on
   chert takes off a ~4 cm flake in experimental knapping (`making.rs`
   `INTO_CRACKS`, calibrated to that; flake geometry/energy gating per Dibble &
   Pelcin via research §3.4). A crack-separated flake's volume is far larger
   than the crushed volume the old span implied (at 40 J on the invented stone:
   57 mm flake against the old 5.1 mm half-side), because flaking pays new
   surface, not bulk crushing. No ADR-0048 pin ever covered span or removed
   volume for chips; the depth pin is unchanged where crushing governs.
   Fitted *process* constants (severing ratio × transfer, bite, fracture share)
   stay in `work/calibration.rs`, unchanged and labelled: they describe the
   wedge process, not a material.
4. **Oak gets oak data**: new `oak_green` row (white-oak green values; across
   3.4 MPa at the proportional limit — the same definition as spruce's 1.8,
   retiring the example pack's 4.6 MPa ultimate-flavoured value) and
   `flora/trees.ron`'s oak points at it. Spruce bast's damping moves to the
   woods' loss-factor convention (audit headline 2). Laterite bauxite gains its
   missing grain/fracture energy (flagged estimate).
5. **Validator**: law ranges, ordering and the splitting process zone
   (`E·G_c/t²` ∈ [1e-6, 10] m) ride with `MaterialTable`; `content::validate`
   adds pair-id and self-pair completeness. `creeer_tools validate` is clean
   (0 errors, 46 pairs).

## Measured and rejected

| What | Measured | Why not |
|---|---|---|
| `mu_edge` per-material field (ARCH §1.2 sketch) beside the pair table | Two sources for one couple's friction | The pair table's self values are that field. One source of friction truth (LAWS 2); deviation from the sketch recorded here. |
| Rock moduli synthesised from UCS (E ≈ 200·UCS etc.) in `rock_law` | Ratios vary 100–250× by rock; any divisor is wrong somewhere | Absent data is a gap, not a formula (LAWS 2). Moduli are `None` until geology carries E (future-improvements). |
| Chip depth scaled by `(G_ref/G_c)^(1/3)` with a code reference energy | Preserves spans, but the reference is a material constant in code | Mirrored `making::knap`'s crack-area law instead (one law, Principle 14); depth keeps ADR-0048's form as the crushing limit. |
| Stone-axe ratio band left at 7.0 | Ratio is 7.13 once the ground stone's pair friction (0.35) replaces the shared 0.30 | Band top raised to 7.5 with the reason in the test: Saraydar's "over 6×" is open-ended. |
| Wood self-friction 0.4 (dressed-lashing value) for all wood bodies | Carried-branch spin test: 10.01 rad/s at μ=0.4 (budget 10), 8.7 on base at the old shared 0.6 | 0.5, the top of the measured 0.4–0.5 band, right for rough barked wood; spin 9.5. Dressed surfaces keep fasteners.ron's own 0.4 for their consumer. |

## Validation

- `cargo xtask fast`: file length, banned words, dependency direction, fmt and
  clippy pass. Release tests: `creeer_sim` 232 passed (incl. both formerly
  ignored law-2 tests now passing: invented hardness 90 MPa reaches the auger
  gate; invented fracture energies 38 vs 80 J/m² plan smaller chips; a lawless
  solid's strike refuses without panicking), `creeer_materials` 14,
  `creeer_physics` 235, `creeer_building` green. `creeer_server` 175 passed,
  12 failed — the 12 are a strict subset of the pre-merge base's 16 known
  failures (build-by-hand cluster, tree joints, parked-stack bit-for-bit; LAWS
  known breaches, proven by running both bases). Merged onto current `g3`
  (dead-delete + strike-timing) for the review round; the one failure g3
  exhibits that this branch does not is the stringer roll.
- ADR-0048 pins hold: steel axe 241 J → spruce 15.3 mm, oak 9.9–11.5 mm bands,
  30 cm spruce in 10–40 played blows, bow-saw reach/strokes in band, chip depth
  equals the pre-0048 law where crushing governs (chert σ from data, 300 MPa).
- Benches: `fell` — on the pre-merge base the 6 s window reached "notch: 63%
  through"; on current `g3` the same window ends before the first landed blow
  (strike-timing cadence), and on this branch a tree is felled by 16 s
  ("it goes over"). `knap`: 1 flake in 6 s on both bases; this branch 0 in the
  6 s window but 5 by 16 s with the identical flake ("3 × 2 × 1 cm, 30°,
  sharp") — stone surface values shifted the first strike's dynamics inside the
  scripted window; knapping itself unchanged.
- `cargo xtask loc --since d139e42`: production lines per crate in the report.

## Cost

Runtime: no per-tick cost change — laws resolve at spawn/strike time (small
map lookups), `plan_cut` gains one sqrt for the chip flake limit.

Lines (`cargo xtask loc`, author diff to pre-review tip): +742 net production
(.rs, tests included in the crate totals; ARCHITECTURE estimated −120 — the
§1.2 type cost is real and is recorded here explicitly for the lead to accept).
What each added type replaces:

| Added | Lines (approx.) | Replaces / removes |
|---|---|---|
| `MatterLaw` + `LawDef` parse/checks (`law.rs`) | +230 | `WorkMaterial` struct+constructors (−35), material ratios deleted from `calibration.rs` (−35), per-site across/hardness reads |
| `FrictionTable` (`friction.rs`) | +140 | Five disagreeing friction literals (0.3–0.9) across physics/server/sim plus their call-site values |
| `RockLaw` + `rocklaw.ron` ratios | +60 | Code formulas in rock synthesis (UCS/12, /8, /10, 8.3×, 0.3) |
| `Densities::law/tag/ground_*` facade (`kit_law.rs`) | +120 | Duplicated spawn-tagging blocks at 5 sites, contact-work fallback (`unwrap_or(4.0e6)`), world/predicted/bubble 0.7 literals |
| Validator friction/materials checks | +80 | — (new gate; previously unchecked) |
| Physics kernel default removal | −10 | `UNTAGGED_*` constants; tests now state scenario values explicitly |

Review shrink applied on top: `LawFields` merged into `MatterLaw` (one type,
not two; −80), five tagging blocks collapsed into `Densities::tag` (−25),
unused `process_zone()` deleted. Remaining growth is the facade itself and the
data-carrying types every later wave row (W3-2 bonds, W3-4 tools) reads.

## Limits

- Atkins `r_*/tau_*` and Hankinson strengths are carried as data for the bond
  model (W3-2); `plan_cut` still spends the calibrated gross energies
  (`u_saw/u_bore`) and `f_c_perp`, whose ADR-0048 integrals are the validated
  path until the bond/contact model supersedes them.
- Rock moduli absent (above); loose ground has no law by design.
- Remaining code friction literals are inventoried in
  `docs/future-improvements.md` with their owning branches (legacy chop path,
  making's bind, character/avatar/ragdoll surfaces). The physics kernel carries
  no friction defaults (untagged bodies/worlds are frictionless zeros; every
  game body and world is tagged at build), and the predicted/bubble mirror
  worlds take their ground values from the same pack data as the server.
- Catalogue tool heads resolve friction as `steel_s235` (tools carry no head
  material in data; `Tool::to_item` assumes steel likewise) — W3-4's
  tools-as-items row removes the assumption.

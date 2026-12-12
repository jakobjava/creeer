# ADR-0063: Stone chips through the generic contact path (W3-5 `stone-chip`)

- **Status:** Accepted (wave-3 row W3-5, ARCHITECTURE §2/§5 merge 1; builds on
  ADR-0030 making by hand, ADR-0046 unified solids, ADR-0048 contact-work
  calibration, ADR-0056 matter law, ADR-0057 shape-is-the-truth, ADR-0059
  bond graph). Number assigned by the lead at merge.
- **Context:** Brittle stone took its own server path: a wood-only gate in
  `contact_body` made the sim's Chip branch unreachable server-side, and a
  fallback (`broken_by` → `break_item_with_hardness` → `sim::knap`) shrank
  the whole piece uniformly, duplicated the hardness ratio in server code,
  and laid the core/flake as analytic pieces. Stone now goes through the
  one `apply_contact → SolidBody::apply → commit_solid` path as wood does:
  the struck material's `law()` sizes the chip, the removed component is
  spawned as its own solid (the flake) or as `Bulk` grit, and the server
  hardness branch is deleted.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0030 (this engine) | Crack-share calibration: 0.5 % of a blow's energy into new surface at `G_c`; flake two faces of L × 0.8 L, a fifth as thick; edge radius at least half a grain; crumble when grains exceed a tenth of the flake thickness | **Taken (calibration).** The share (`CRACK_SHARE`), the L × 0.8 L × 0.2 L proportions and the crumble rule move into the Chip sizing unchanged; the shrink-the-piece outcome does not (the core keeps its worked face). |
| Dibble & Pelcin 1995 (experimental knapping) | Flake mass is governed by geometry (platform, core shape) far more than hammer mass/velocity above threshold | **Taken (direction).** Supports sizing from crack area at the law's fracture energy rather than striker momentum; platform-thickness geometry itself is deferred (Limits). |
| ADR-0048 (this engine) | Calibrated contact-work integrals; chip depth `0.6·(E/σ_c)^⅓` | **Replaced for Chip.** That depth gave a 2.4 mm, ~0.1 g chip at 20 J on chert against measured ~4 cm flakes; the sizing now plans the crack-area flake (kerf = flake thickness, patch fitted once, below). Wedge/saw/cleave calibrations are unchanged. |
| Bond-graph components (ADR-0059) | Severed fragments are their own solids with inherited velocity/spin | **Taken (fragment law).** The spawned flake inherits the struck body's velocity and spin at the hit point, as `commit_solid` fragments do. |

## Decision

1. **One gate, in the sizing.** Workable matter in `work_body` is any solid
   entity, felled part or loose solid piece (containers stay unworked);
   the workpiece law comes from `Densities::law`. The Chip branch refuses
   iff `Contact.hardness_pa < CHIP_HARDNESS_RATIO · law.hardness`
   (0.25, `work/calibration.rs`): basalt (≈7 GPa) on chert (≈11 GPa,
   ratio 0.64) chips it, a spruce stick (≈0.035 GPa) only bruises it —
   the refusal emerges from the law comparison in the one sizing, with
   no server ratio branch.
2. **Sizing from fracture energy.** `L = √(CRACK_SHARE·E/(1.6·G_c))`
   (`G_c` = law `g_split`), capped by 0.6× the solid's longest extent, its
   span along the edge, and a swept box of at most a third of its volume;
   thickness `0.2·L`; cut `Plane{kerf: t, point: hit + into·0.4t,
   surface: Flaked}` with patch half-side `CHIP_EXTENT_FACTOR·L/2`.
   `CHIP_EXTENT_FACTOR = 0.79`, fitted once: at 1.0 the clip removed
   1.15e-5 m³ at 20 J on chert against the flake ellipsoid's
   0.0838·L³ = 7.2e-6 m³, and removed volume scales with patch area
   (factor²), giving √(7.2/11.5) ≈ 0.79; measured at 0.79: 7.65e-6 m³.
3. **Removed mass whole.** Server-side on a Chip outcome: grains coarser
   than a tenth of the flake thickness (or a chip under one lump cell,
   `MIN_CELL_VOL`) lay as grit `Bulk` (60 % packed, as before); otherwise
   a flake solid — a unit lump scaled by `det::cbrt(removed/unit_volume)`
   so its measured cell volume is the removed volume exactly — spawned
   at the hit in the `(edge, across, normal)` frame with the struck
   body's velocity/spin. Mass is conserved to fp rounding (tests assert
   flake/grit + core = the struck stone's piece mass to <1e-9 kg; see the
   finish-pass section below). Grain comes from the
   law where carried, else `Densities::breaks` (the shipped granite
   engineering law carries no `grain_size`; the tables agree where both
   speak).
4. **Edges derived, never stored.** No edge field exists on `SolidBody`
   or `Piece.edited` on this tip (the plan's gate). `making::edge_of`
   derives a grainless solid's edge from its shape: a `Flaked` scar
   leaves the steep core edge (length from the scar's area, capped at
   the rim) unless its grains crumble it; a thin stone (under a third
   as thick as long) carries the keen flake margin; radius at least
   half a grain. `piece_of` gives the same-mass piece a solid is when
   bound or swung (`solid_piece` server-side), so a chipped core/flake
   binds and strikes as any stone does.
5. **Deleted:** the wood gate and server `HARDNESS_RATIO`,
   `broken_by`/`break_item_with_hardness`, `sim::knap`/`Broken`/`scaled`
   and their constants, the Chip crushing-depth law, and the strikes
   fallback arm (binding now bears on every blow path). The cam calls
   the same `work_body` with its strike's at/energy (one-site swap in
   `mech.rs`; W3-6 re-parameterises the head). No save/protocol change:
   flakes and cores are ordinary solids (`SOLI`-saved), edges derived.

## Measured and rejected

| Experiment | Result |
|---|---|
| Flake = the clipped-away cells captured from the cut | **Rejected.** Needs a removed-cells field the `WorkOutcome` does not have (ARCHITECTURE §2) and clip internals outside this row's files; the scaled unit lump is mass-exact by construction. |
| Crushing-depth chip (`0.6·(E/σ_c)^⅓`, kerf 1 mm) | **Rejected.** 20 J on chert plans a 2.4 mm chip against measured ~4 cm flakes (ADR-0030 calibration). |
| Pure geometric weak-blow bound (<1e-9 m³ at 0.05 J) | **Rejected as stated.** Clipping a sub-mm prism shatters the lump cell into fragments under `MIN_CELL_VOL`, culled as dust inside `removed_volume`: measured 8.8e-8 m³ with the old bevel, 3.1e-6 m³ (8 mg, 0.074 % of the rock) with the ellipsoid-volume bevel whose diagonal faces the patch edges meet. The test asserts that fraction with the reason stated; server conservation is exact regardless (removed = before − after). |
| Anvil backstop restraint for loose cores (scene) | **Rejected.** A 120 kg, 0.55 m granite block square to the blow: cores tumbled over/around it and settled 47–85 m away (measured). Paired holding instead: a holder's grip held a core through three full blows (face recessed 10.9 mm, T8), which is how the toolmaking scene now knaps. |
| Stored edge carriage (`Piece.edited` / `SolidBody.edge`) | **Does not exist on this tip** (plan gate). Derivation from faces+proportions needs no storage and survives save/load with the shape; a stored field remains the cleaner long-term form if edges must accumulate history (length growth per blow is approximated by the largest scar). |

## Limits

- Loose-core knapping solo launches the core and flakes metres (impulse
  first, as for any free body; measured settle ~90 m on the reference
  planet's rubble). The working workflows are a held core (two players,
  or a future second load in hand) and fetched flakes; recorded in
  `docs/future-improvements.md`.
- Flake proportions stay ADR-0030's energy-share geometry: no platform
  depth/thickness (`EPA`) modelling (Dibble & Pelcin geometry-dominance
  is the direction, not yet the model); `G_c` values are the flagged
  estimates of ARCHITECTURE §6 Q4.
- (Resolved in the finish pass below: promotion no longer re-measures.)
- `Bulk::of` still does not exist; grit (and wood chips) remain
  hand-built literals, grit now from the law's grain/density.

## Finish pass (2026-12-12): the lump cell is the ellipsoid's volume

Review found the row proof unproven end-to-end: conservation was measured
from the *promoted* solid, and piece→lump promotion made ~1.8× the
struck mass (bevelled-box cells, bevel 0.78, against the ellipsoid
`Form::Lump`; measured 7.997e-4 m³ vs 4.398e-4 m³ on a 14×10×6 cm core).
Root cause is in `cell_lump` (`solid/shapes.rs`): a lump piece is an
ellipsoid, so its solid cells must measure the ellipsoid volume at the
same bounds. The bevel is now solved, not chosen: in half-extent units
the cell is the unit cube cut by `|u.x|+|u.y|+|u.z| ≤ s` (`s = 3·bevel`,
aspect-free), whose volume for `1 ≤ s ≤ 2` is `(4/3)(s³ − 3(s−1)³)`;
equating to the ellipsoid's `4π/3` gives `s³ − 3(s−1)³ = π`, root
s ≈ 1.5315 (bevel ≈ 0.5105, Newton in code). Bounds stay exact, the
14-face construction and its raycast/clip behaviour are unchanged, and
`piece_of`'s scale is 1 for an untouched lump. Conservation is now
asserted against the struck stone itself (<1e-9 kg, chert flake and
granite grit, plus the held-core and made-axe tests re-based likewise);
a sim shape-truth test pins lump volume = ellipsoid volume at four
aspect ratios. Rejected: scaling the lump at promotion (bounds shrink
~18 % against the piece hull, LAWS 4) and an ellipsoid-sample
polyhedron cell (bounds overshoot ~3.9 % at the item hull's sampling,
pole-vertex hit normals, ~60-vertex cells; broke the edge-length and
weak-blow tests). `cargo xtask fast` passes on the merged tree.

## Fix pass (REVIEW, 2026-12-12): production lines trimmed, −200 not met

Review measured production lines **up** (+244 by `git diff --numstat`
over non-test `.rs` files since the merge-base `57290238`) against the
row target −200. This pass deletes/simplifies to **+129** on the same
measure (`cargo xtask loc --since 57290238` total +619, of which tests
+490: the conservation,
edge, scene and shape-truth tests); the −200 target is **not met** and
needs lead acceptance or the future rows below. Deleted or folded
this pass: `contact_body` merged into the one `work_body` (the cam
takes `by = None` and skips the hand-only pre-emptions, as before);
`lay_chip_outcome` inlined at its one caller and the flake built
directly at its proportions (a lump cell measures its ellipsoid's
volume, so no unit-lump scaling); the server grain fallback deleted
— `Densities::law` completes `grain_size` from the geology entry
where an engineering row is silent; `sim::flake_edge` inlined at its
one caller (the creative stone axe); the toolmaking scene's
`solids_near`/`aim_solid` pair merged into one `flake_aim` reusing
`play::work::aim` (the fallback aim remains only for thin ground
flakes); the bench knapper's solid strike aims by ray alone (bench
verified: flakes lying 1, server p99 3.57 ms). (A solved-constant
lump bevel was tried and reverted: it differs from the Newton root
by an ulp and the loose-stone settle test's tumbling core is chaotic
at that scale.) Remaining
growth is the row's own machinery, each item removable only by a
named future row: flake spawn + generic gate (`contact_work.rs`),
paired-holding scene (a second carry), edge derivation (stored edge
carriage on `SolidBody`), bench solid chase, the cam interim head
(W3-6 powered contact), chip sizing and the lump-volume bevel fix.
Review minors 2–4 (perf budget 80 iterations, weak-blow clip dust,
`piece_of` extent scale) are recorded in
`docs/future-improvements.md`; minor 5 (cam head) there too; minor 6
(solo launches) already recorded.

## Lead acceptance (2026-12-12)

Production lines ended +129 against the row's -200 estimate. Accepted by the lead: the old knap shrink logic and the
hardness-ratio branches are deleted, mass is conserved exactly, and the rest is shared machinery (laws, flakes as bond
components) the generic path needs. The cam hammer duplicate (`cam_contact`) was dropped at merge in favour of W3-6's
`apply_cam_strikes`, which owns the mech files.

# ADR-00XX — Bite and brittle-chip geometry read from the material law (audit rows 33, 36)

Status: accepted (T03 step B). Number literal `00XX` until the lead renumbers it.

## Context

Two sets of numbers in `solid/work` described materials but lived in code:

- Directional bite, `BITE_ACROSS` 1.84 and `BITE_WITH_GRAIN` 2.45 (`calibration.rs`), fitted
  to spruce glance thresholds (≈65° across, ≈70° with grain).
- Brittle-chip shape, fitted to chert, spread over `sizing.rs` as literals (`1.6`, `0.8`, `0.55`,
  `0.2`, `0.6`) and `CHIP_EXTENT_FACTOR` 0.79 (`calibration.rs`).

The Law-2 rule (LAWS.md) forbids a shipped material's values living in code: a made-up stone or
wood must be able to differ and the outcome must follow its data. Step A added the seven fields
to `MatterLaw`/`LawDef` (required, range-checked); step B makes the planner read them.

## Prior work

- ADR-0048 (tool work calibration): the bite fit and the glance-off rule.
- ADR-0063 (stone chip): the flake plan and the `CHIP_EXTENT_FACTOR` fit.
- ADR-0071 (generic rooted solids): the continuous bite law `lerp(BITE_ACROSS, BITE_WITH_GRAIN,
  (edge·grain)²)`, GS-4, whose endpoints do not move.
- ADR-0116 (bark peel): the work-driven entry this sits beside.
- `docs/plans/material-data-tasks.md` rows 33 and 36 (the audit rows this closes).

## Decision

1. The seven fields are read from the law at the point of use:
   - bite: `bite_across`, `bite_with_grain`, lerped by `(edge·grain)²` exactly as before.
   - flake: `flake_aspect` (divisor `2 × aspect`, which is `1.6` on chert), `flake_extent_cap`
     (replaces `0.6`), `flake_thick_share` (replaces `0.2`, both for the swept box and the kerf),
     `flake_plane_tilt` (replaces `0.55`), `flake_patch_factor` (replaces `CHIP_EXTENT_FACTOR`).
2. The three constants `BITE_ACROSS`, `BITE_WITH_GRAIN`, `CHIP_EXTENT_FACTOR` are deleted. No
   fallback, no default: a law without the fields does not load.
3. The flake arithmetic moves to `solid/work/flake_geom.rs` (`flake_plane`) so `sizing.rs` stays
   under the 400-line limit. The arithmetic is unchanged in order of operations.
4. Process constants stay code: `CRACK_SHARE` (energy bookkeeping), the `thick × 0.4` offset of
   the plane's origin, and the swept-box cap at a third of the volume. They describe the
   process, not the material, and the header of `calibration.rs` already says so. They are
   labelled in `flake_geom.rs`.
5. Shipped values are the old constants, in `data/materials/engineering.ron` (spruce and the
   other woods, chert in `rocklaw.ron`, and the alloy family scalars in `alloy_curves.ron`).

## Measured and rejected

- Folding the `thick × 0.4` offset into `flake_extent_cap`: rejected. The offset places the plane,
  the cap bounds the extent; one field for both would couple them, and neither is a material
  property on its own.
- Folding the swept-box `⅓ vol` cap into a field: rejected, it is a solver bound on a volume, the
  same for every material.
- Keeping the constants as defaults beside the fields: rejected, a silent second source of truth is
  the defect this change removes.
- Bite-law change check: the shipped spruce and chert outcomes are unchanged. The arithmetic is the
  same and the stored values equal the old constants (`work_bite_flake_tests.rs` pins the values;
  `work_tests2.rs` chert chip and `work_tests3.rs` spruce glance pin the outcomes).

## Consequences

- A made-up wood's across-grain bite moves its glance threshold (test:
  `a_made_up_bite_law_moves_the_glance_threshold`).
- A made-up stone's flake thickness, span and tilt follow its own fields (test:
  `a_made_up_flake_law_moves_the_chip_geometry`).
- Any new material must state all seven fields; the data header in `engineering.ron` says what each
  one means and how to set it.
- Save format and protocol are unchanged (law fields are not stored in saves).

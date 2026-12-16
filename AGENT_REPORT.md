# T03 (audit rows 33 + 36): bite and flake law fields. Report

## Status
- STEP A DONE (d536195d): the 7 required fields exist on the law types (`MatterLaw`, `RockLaw`,
  `AlloyFamily`) with data rows filled from today's values.
- STEP B DONE (this commit): the planner reads the 7 fields from the law. The constants
  `BITE_ACROSS`, `BITE_WITH_GRAIN` and `CHIP_EXTENT_FACTOR` are deleted from `calibration.rs`.
  No fallback. The flake arithmetic moved to `solid/work/flake_geom.rs` (keeps `sizing.rs` at 391).
- ADR: `docs/adr/00XX-bite-flake-law-fields.md` (literal 00XX, lead to renumber).

## Behaviour
- Shipped values equal the old constants, so outcomes are unchanged. Existing pins: spruce glance
  (`work_tests3.rs`), chert chip sizing (`work_tests2.rs`), law2 invented stone chips.
- New tests (`solid/work_bite_flake_tests.rs`): shipped values pinned; a made-up wood whose
  `bite_across` is 50 bites a 70° blow that glances on shipped spruce; a made-up stone whose
  `flake_thick_share`, `flake_patch_factor`, `flake_plane_tilt` move the kerf, span and normal.
- Not covered by a new before/after test: alloy chip outcomes (alloy family scalars are the same
  values as before; no alloy chip pin was added).

## Constants still in code (process, labelled in flake_geom.rs)
- `CRACK_SHARE`, the `thick x 0.4` plane offset, the swept-box `vol/3` cap.

## Doubts
- Provenance text of the old bite fit moved out of `calibration.rs`; it lives in the ADR and the
  `engineering.ron` header now points to the ADR.
- The alloy path had no direct pin for flake outcomes.

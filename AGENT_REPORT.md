# T03 (audit rows 33 + 36): bite and flake law fields. Handoff report

## Status
Not started in code. This worker stopped early on the lead's context rule (under 100k).
The branch is g3 at b54ff17e, with no code edits. The only commit is this report.

## Gate
`cargo xtask fast` FAILED on the untouched baseline. The one failure is timing-sensitive:
`world::heat_live_tests2::tests5::hosted_tick_stays_in_budget_with_live_heat_bookkeeping`
(creeer_server, release, heat_live_tests5.rs:135, 559 s run under machine load).
Investigate whether it is load-flaky before T03 work relies on the gate.

## What T03 must do (plan: docs/plans/material-data-tasks.md, row 33 + row 36, T03)
Move per-material numbers out of code into `MatterLaw`/`LawDef` fields (required, no serde default).
Behaviour must stay bit-identical for shipped rows.

Code to move (current line numbers at b54ff17e):
- `solid/work/calibration.rs`: `BITE_ACROSS=1.84`, `BITE_WITH_GRAIN=2.45` (delete).
  `CHIP_EXTENT_FACTOR=0.79` (delete; not in plan's field list, but it is chert-fitted, so
  move it too: `flake_patch_factor`).
- `solid/work/sizing.rs` line ~271 bite lerp: `law.bite_across + (law.bite_with_grain - law.bite_across) * grain_align²`.
- `sizing.rs` lines ~135-147 chip: `1.6` becomes `2.0 * flake_aspect` (exact in f64);
  `0.2*flake` becomes `flake_thick_share` (2 places: swept volume and thick);
  `across_edge * 0.55` becomes `flake_plane_tilt`; `0.6*ext` becomes `flake_extent_cap`;
  `CHIP_EXTENT_FACTOR` becomes `flake_patch_factor`.
- Keep as named process constants in calibration.rs: the offset `thick*0.4` and the `vol/3` cap.
  Note `sizing.rs` is exactly 400 lines: edits must not grow it (remove or merge lines).

New fields (f64, all required): `bite_across`, `bite_with_grain` (dimensionless, >=0, <=10),
`flake_thick_share` (0,1), `flake_aspect` (0,2], `flake_plane_tilt` [0,2],
`flake_extent_cap` (0,1], `flake_patch_factor` (0,2].
Chert values: 0.2, 0.8, 0.55, 0.6, 0.79. Bite: 1.84, 2.45.

Touch list (every site must carry the new fields):
- `crates/creeer_materials/src/law.rs` (327 lines): struct, `LawDef`, `build()`, `check()`.
- `data/materials/engineering.ron`: 32 `law:` blocks. Use today's constants for all rows
  (woods, metals, glass, stone, etc.), with a source note. Non-wood rows are flagged as inherited.
  Add a header comment on how to extend.
- `data/rocklaw.ron` + `crates/creeer_materials/src/rocklaw.rs` (139 lines) + `kit_law.rs` (394 lines;
  adding the 7 fields to the struct literal reaches 400+; move `rock_law` out or trim first).
- Alloys: `alloy.rs:351` builds MatterLaw from the family (391 lines, near limit), and
  `alloy_def.rs` `FamilyDef`/`AlloyFamily` need the 7 scalars, with data in
  `data/materials/alloy_curves.ron` and `tests/packs/alloytest/invented/materials/alloy_curves.ron`.
  `kit_alloy.rs:171` builds a mean law from constituents: use `mean(&|l| l.field)`, as saw_rip does.
  This is NOT in the plan's touch list. Add it to the touch list, or stop and ask.
- Test packs (required-field breakage): `tests/packs/law2/invented/materials/invented.ron` (3 laws),
  `tests/packs/example/materials/oak.ron` (1), `tests/packs/example/materials/rocks.ron` (2),
  `tests/packs/alloytest/invented/materials/invented.ron` (1).
- Test helper struct literals that may need fields: `solid/bonds*_tests.rs`, `work_tests*.rs` (check whether they use `law()` or literals).

Tests to add: invented wood with different bite values glances at a different angle (threshold
tan θ = μ + bite/m_r, computed in-test); two invented stones differing only in `flake_thick_share`
chip to different thicknesses at equal energy and g_split; spruce and chert unchanged (existing
work/chip tests pin it). Validator range tests, plus a made-up-material test in law2_tests.rs.

## Doubts for the next agent
- Non-wood rows inherit the spruce/chert fit values. Metals and glass do take the grainless chip
  path, so their flake values are consumed, not inert. Cite that in the source notes.
- `flake_patch_factor` is an addition to the plan's field list. Confirm it.
- The alloy path is outside the plan's touch list (see above).
- `sizing.rs` is at the 400-line cap.
- Write the ADR as docs/adr/00XX-bite-flake-law-fields.md (lead renumbers). Use the ADR-0116 shape.
  Do not add a README row.

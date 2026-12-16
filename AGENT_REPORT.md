# T03 (audit rows 33 + 36): bite and flake law fields. Handoff report

## Status
- STEP A DONE (this branch): the 7 new required fields exist on `MatterLaw`/`LawDef`,
  `RockLaw`/`RockLawDef`, `AlloyFamily`/`FamilyDef`, and the alloy and kit synthesis paths.
  Every law row is filled with today's values, so behaviour is unchanged. The code constants
  (`BITE_ACROSS`, `BITE_WITH_GRAIN`, `CHIP_EXTENT_FACTOR`, and the `sizing.rs` literals) are
  still in use and are NOT changed yet.
- STEP B LEFT: switch `sizing.rs` and `calibration.rs` to read the fields, delete the three
  constants, write the ADR (docs/adr/00XX-bite-flake-law-fields.md), and add the law2 twin-stone
  and glance-angle tests from the plan.

## Fields (all f64, required, range-checked by `law::check_bite_flake`)
- bite_across, bite_with_grain: [0, 10]. Spruce 1.84 / 2.45.
- flake_thick_share: (0, 1). Chert 0.2.
- flake_aspect: (0, 2]. Chert 0.8.
- flake_plane_tilt: [0, 2]. Chert 0.55.
- flake_extent_cap: (0, 1]. Chert 0.6.
- flake_patch_factor: (0, 2]. Chert 0.79 (was CHIP_EXTENT_FACTOR).

## Touched
- `crates/creeer_materials/src/law.rs` (struct, LawDef, build, check) and the helper moved to
  `law_flake.rs`, with tests in `law_flake_tests.rs`.
- `rocklaw.rs` + `data/rocklaw.ron`; `kit_law.rs` (tests moved to `kit_law_tests.rs` to stay under
  400 lines); `kit_alloy.rs` (mean of constituents, as saw_rip_factor).
- `alloy.rs`: `law()` moved to `alloy_law.rs` (child module, same impl) to stay under 400.
  `alloy_def.rs` and `AlloyFamily`/`FamilyDef` get the 7 scalars; `data/materials/alloy_curves.ron`
  and the alloytest pack get them. This was NOT in the lead's list: the alloy path reads a family
  curve set, not constituent laws, so the fields are family scalars like `restitution`.
- `data/materials/engineering.ron`: 32 law blocks, plus a header comment that says what each field
  means and how to set it for a new material.
- Test packs: example/oak, example/rocks, alloytest/invented, law2/invented. `membrane_tests.rs`
  inline law.

## Doubts for the next agent
- The per-field meaning comments live in the engineering.ron header and the struct docs, not on each
  of the 32 blocks (only one comment per row was judged too noisy).
- Non-wood rows and rocks inherit the spruce/chert fits, flagged as estimates in the header.
- `flake_patch_factor` is an addition to the plan's list (it replaces CHIP_EXTENT_FACTOR).
- The offset `thick*0.4` and `vol/3` cap are still code (step B decides).

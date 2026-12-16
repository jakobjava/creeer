# Agent report: trunk-top clamp moved into flora data

## What changed
- `TreeForm` gained three required fields (no serde default): `trunk_top_min` (0.45),
  `trunk_top_max` (0.88), `trunk_top_jitter` (0.05). `skeleton_grow.rs` reads them where the
  hard-coded `.clamp(0.45, 0.88)` and `signed(..) * 0.05` used to be. The RNG draw order is
  unchanged, so output is bit-identical.
- Every form block in `data/flora/trees.ron` (4 species), `tests/packs/example/flora/oak.ron`
  and `tests/packs/law2/invented/flora/invented.ron` states the three values.
- `species::load()` refuses a range with `0 <= min <= max <= 1` violated or jitter outside
  `0..=0.5`, naming `trunk_top` (a reversed range would panic in `clamp`).
- Tests: `species_load_rejects_missing_trunk_top_fields_and_bad_ranges` (missing field names
  itself; bad ranges refused). No existing test changed; no golden regenerated.

## leader_count cap (0..=4): physical or arbitrary?
Arbitrary as far as the repo shows. Neither the ADR nor the code derives 4 from anything: the
generator splits the trunk's cross-section evenly over the leaders (`area_each = r^2 / count`),
which has no upper bound in the physics. Real trees do exceed four leaders at a fork, so the cap
is a content/cost bound (leader loop work, shape stability), not a law of nature. Not changed here.

# ADR-00XX: Flora `growth`/`form` (and `leader_count`) are required pack data

Status: proposed (number assigned by the lead at merge). Source:
`docs/plans/material-data-tasks.md` Row 52 / task T13, from
`docs/audits/audit-special-cases.md` row 52. Scope: sim species loading, the
skeleton leader generator, and the flora packs. No save or protocol change
(base save 37 / protocol 62 stands): `Growth` and `TreeForm` are pack-load
structs — `Deserialize` only, on a `Species` that derives only
`Clone`/`Debug`/`PartialEq` — and a grep of the save code finds neither type
there (a standing tree stores its species index, as ADR-0109 records). If
either struct ever reaches a save or the wire, this decision must be revisited.

## Prior work

| Source | What it gives | Taken |
|---|---|---|
| Row 52 of `material-data-tasks.md` | The exact target: state `growth` and every `form` field in the shipped pack at today's values, then delete the defaults; leader counts move to a required `(u8, u8)` pack field because the count depends on girth band. | The design, followed verbatim (see Decision). |
| Flora schema pattern (plan §1.5) and T11 crown drag (ADR-0109) | `SpeciesDef`/`Crown` already use `deny_unknown_fields` with range checks in `load()`; T11 added a required field with a named range error and updated both test packs in the same slice. | The same shape here: required fields, a species-and-field-naming validator error, test packs stated in full. |
| `Branching.per_node: (u8, u8)` (`species.rs`) | The in-repo precedent for a banded/range pair stated as a tuple of counts. | `leader_count: (u8, u8)` follows it: (band 0, band >= 1). |
| The old defaults themselves (`form.rs`, `Growth::default`) | A spruce-like silent fill: any pack omitting the fields grew spruce's rings and a generic broadleaf form, untraced. | Deleted, not relocated: the shipped pack is the one home for shipped values (LAWS 2, LAWS 12 one path). |

## Decision

- `SpeciesDef.growth` and `SpeciesDef.form` lose `#[serde(default)]`; every
  `TreeForm` field loses its `#[serde(default = ...)]`. `Growth::default`,
  `TreeForm::default`, `LeafShape`'s `Default` (its `Broadleaf` default) and
  the thirteen `default_*` fns in `trees/form.rs` are deleted. A pack row
  missing any of them now fails to parse naming the field.
- `TreeForm` gains required `leader_count: (u8, u8)` — (leaders in girth band 0,
  leaders in band >= 1). The generator's split path reads
  `count = if band_of(species, dbh) >= 1 { leader_count.1 } else { leader_count.0 }`;
  the old `gnarl > 0.5` disjunct is deleted. `gnarl` itself stays: it still
  drives trunk wiggle (`gnarl_amp`) and leader lateral wander. The
  single-leader early return is unchanged and still keyed on `trunk_top_u`
  (set to 1.0 when `crown_split >= 0.94`), never on the counts.
- Validator rule, exactly as implemented in `species::load()` (error:
  `flora/trees.ron: <species>: leader_count out of its range: each count
  0..=4, (0, 0) only with crown_split >= 0.94, otherwise both counts >= 1`):
  each count is `0..=4`; `(0, 0)` if and only if `crown_split >= 0.94`
  (single-leader species, counts unused); otherwise both counts are `>= 1`.
  Mixed zero/non-zero pairs are refused: a zero on the split path would end
  the trunk at the split height with no leader to carry the crown, and
  non-zero counts at `crown_split >= 0.94` would be dead data the generator
  never reads — the same silent-gap failure this slice deletes.
- Sequencing note: the `leader_count` lines land in the code commit, not the
  pack-values commit before it, because `deny_unknown_fields` would refuse
  the pack until the field exists. The pack commit states the (already
  schema-known) `growth`/`form` values; the code commit adds the new field
  and its pack lines together.

### Shipped values: code defaults -> pack states

At the base commit the shipped `data/flora/trees.ron` already stated `growth`
and all fourteen pre-existing `form` fields for every species (verified row
by row; its header now documents the form block and `leader_count`), so those
values did not move. The deleted code defaults — what an omitting pack used
to receive silently — were:

| Deleted default | Value |
|---|---|
| `Growth` (ring width m, sapwood m, bark m) | 0.0018, 0.09, 0.008 |
| `root_flare`, `flare_height` (m) | 1.55, 1.55 |
| `buttress_roots`, `flute_depth` | 5, 0.34 |
| `trunk_curve`, `gnarl`, `crown_split` | 0.016, 0.35, 0.66 |
| `fork_spread`, `branch_droop`, `tip_lift` | 0.52, 0.10, 0.24 |
| `leaf_shape`, `leaf_card_size` (m), `leaf_density`, `color_variation` | Broadleaf, 0.95, 1.0, 0.16 |

Shipped `growth` in the pack (unchanged): spruce (0.0018, 0.09, 0.008),
pine (0.0022, 0.025, 0.018), birch (0.0028, 0.12, 0.006),
oak (0.0016, 0.015, 0.02) — metres, (ring width, sapwood, bark).

New `leader_count`, encoding the old `gnarl > 0.5 || band >= 1 -> 3 else 2`
rule exactly:

| Species | Old rule at its `gnarl`/`crown_split` | leader_count |
|---|---|---|
| spruce (gnarl 0.18, crown_split 1.0) | Early return at every size: trunk_top_u = 1.0, 3 trunk anchors, no leaders | (0, 0) — unused: single-leader early return |
| pine (gnarl 0.55, crown_split 0.72) | gnarl > 0.5: 3 in both bands | (3, 3) |
| birch (gnarl 0.35, crown_split 0.64) | 2 below the band threshold dbh 0.14 + 0.30 x (0.56 - 0.14) = 0.266 m, 3 at/above | (2, 3) |
| oak (gnarl 0.80, crown_split 0.46) | gnarl > 0.5: 3 in both bands | (3, 3) |

The two test packs (`tests/packs/example/flora/oak.ron`,
`tests/packs/law2/invented/flora/invented.ron`) stated neither `growth` nor
`form` and so received exactly the deleted defaults above; they now state
those same values in full, plus `leader_count: (2, 3)` — the old rule at the
default gnarl 0.35 — so their growth is bit-identical to before.

## Measured and rejected

| Candidate | Verdict |
|---|---|
| A single `leader_count: u8` | Rejected: cannot encode birch's band dependence (2 below 0.266 m, 3 above); bit-identical growth would be impossible. |
| Keep the `gnarl > 0.5` disjunct and take only the band >= 1 count from the pack | Rejected: two sources for one count; a pack could not state pine's 3-at-band-0 except by abusing `gnarl`, which also drives trunk wiggle. |
| Allow mixed zero/non-zero pairs (e.g. (0, 3): single leader when young, split when old) | Rejected: the generator has no young-single-leader path on the split branch — `trunk_top_u` is clamped <= 0.88 there, so a zero count ends the trunk with boughs based on the invisible spine extension. Unrepresentable shape, refused at load. |
| Allow non-zero counts with `crown_split >= 0.94` | Rejected: the early return keys on `trunk_top_u`, so the counts would never be read — dead pack data, the failure mode being deleted. |
| Give the test packs shipped-oak/pine-like form values instead of the defaults they received | Rejected: changes their grown shape for no reason in this slice; stating the received defaults keeps every existing expectation unedited. |
| `leader_count` lines in the pack commit ahead of the schema field | Rejected: `deny_unknown_fields` refuses the unknown field, breaking the behaviour-preserving commit. |

## Bit-identical evidence

Equal counts draw the identical RNG sequence in `add_leaders` (same loop
trip count, same `range`/`signed`/`unit` calls in the same order), `gnarl`
still feeds the same wiggle draws before it, and the early-return branch is
untouched — so shipped skeletons are bit-identical, proven by the existing
tests passing with expectations unedited:

- Red first (base `0ac1fadc` + new tests only): the two new rejection tests
  failed (missing `growth` loaded silently; a `(0,0)`-below-threshold row
  loaded silently), while `leader_counts_match_the_packs_band_counts`
  already passed against the old rule — the baseline the new encoding must
  reproduce.
- After the slice: `species_load_rejects_missing_growth_form_or_leader_count`,
  `species_load_rejects_leader_counts_that_break_the_split_rule` and
  `leader_counts_match_the_packs_band_counts` pass; the leader test asserts
  birch 2 leaders at dbh 0.20 m and 3 at 0.40 m (straddling 0.266 m), pine 3
  at both, oak 3 at both, and spruce 0 leaders with its 3 vertical trunk
  anchors first in `anchors` at dbh 0.16/0.40/0.72 m.
- The whole `trees::` filter (40 tests: grow, skeleton, hinge, cut, save
  round-trips) and the 6 `law2` tests pass unedited.

Perf: none needed and none taken — this is startup-parse and generation-time
data; `leader_count` is read once per skeleton in `add_leaders`, with no
hot-path change against the 5 ms worst-tick budget (LAWS 11).

## Limits left behind (for the lead)

- The fork count in `skeleton_crown.rs` (`2`/`1` by bough length) is the
  adjacent generator count Row 52 names as an optional follow-up; it stays in
  code here. Likewise the documented numeric ranges of the other `form`
  fields (e.g. gnarl 0..=1) were not range-checked at load before this slice
  and are not now, beyond the new `leader_count` rule; `growth` keeps its
  pre-existing range checks.

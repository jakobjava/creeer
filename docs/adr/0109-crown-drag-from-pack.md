# ADR-0109: Crown drag is pack data (`Crown.drag`), not a code constant

Status: accepted at merge (number assigned by the lead). Source:
`docs/plans/material-data-tasks.md` Row 41b / task T11, from
`docs/audits/audit-special-cases.md` row 41. Scope: sim species data and the one
wind consumer. No save or protocol change (save 35 / protocol 59 re-checked at
branch HEAD; at merge g3 stood at save 37 / protocol 62, and this change takes
neither): species are startup-parse data, and a standing tree stores
only its species index, so no save ever carried a crown.

## Prior work

| Source | What it gives | Taken |
|---|---|---|
| Mayhead (1973), as carried in the old `trees.rs` comment | Sitka spruce's streamlined crown drag, 0.35, on the outline area | The retired constant's origin. Retired: one species' value priced every species (LAWS 2). |
| Rudnicki, Mitchell & Novak 2004, *Can. J. For. Res.* 34(3):666–676, DOI 10.1139/x03-233 ("Wind tunnel measurements of crown streamlining and drag relationships for three conifer species") | Juvenile crowns of western redcedar, western hemlock and lodgepole pine in a wind tunnel, 4–20 m/s. Drag coefficients on the **still-air frontal area** at 20 m/s: 0.22, 0.47, 0.47 respectively. | The pine value (below): a measured pine, not a fallback. |
| Vollsinger, Mitchell, Byrne, Novak & Rudnicki 2005, *Can. J. For. Res.* 35, DOI 10.1139/x05-051 ("…for several hardwood species") | Black cottonwood, red alder and paper birch crowns, 4–20 m/s. Drag coefficients on the still-air frontal area at 20 m/s ranged 0.15–0.22 across the species. | The broadleaf band birch and oak are picked from. |
| Koizumi, Shimizu, Sasaki et al. 2016, *J. Wood Sci.* 62(4):363–369, DOI 10.1007/s10086-016-1556-5 ("In situ drag coefficient measurements for rooftop trees") | In-situ drag coefficients from stem deflection: Norway spruce 0.594 and shirakanba (a birch, *Betula platyphylla*) 0.154, both at 30 m/s. | Corroborates the spruce figure the old comment carried (0.59) with its true in-situ source, and puts a measured birch at the band's low end. |
| Peltola 1996; Gardiner, Peltola & Kellomäki 2000 (ADR-0047) | Critical wind speeds from the crown's wind turning moment against stem and root resistance. | Already the shape of `Tree::load_at`/`wind_on_crown`; only the coefficient's home changes. |

The reference area lines up: Rudnicki/Vollsinger coefficients are on the crown's
still-air frontal (silhouette) area, and `wind_on_crown`'s outline term is
exactly that silhouette for its three outlines — cone `L·R`, paraboloid
`(4/3)·L·R`, ellipsoid `(π/2)·L·R` with `R` the widest radius. So a sourced
coefficient drops onto the existing algebra with no rescaling.

## Decision

- `Crown` (`crates/creeer_sim/src/trees/species.rs`) gains a required
  `drag: f64` (dimensionless; `#[serde(deny_unknown_fields)]` was already on,
  and there is no serde default, so a pack row without it fails to load).
- `species::load()` rejects a drag outside `(0.0, 2.0]` with an error naming
  the species and the field (`flora/*.ron: <species>: crown drag out of its
  range (0.0, 2.0]`), beside the existing range conjunction rather than inside
  it, so the field is named.
- `Tree::wind_on_crown` reads `species.crown.drag`; `const CROWN_DRAG` and its
  comment are deleted in the same branch (LAWS 12: one path).
- Shipped rows state per-species values (table below), as do the two test packs
  whose flora rows load through the same loader (the law-2 invented species,
  drag 1.3 — invented on purpose, no shipped species' value — and the example
  mod's oak, 0.19).

### Shipped values

| Species row | drag | Source and honesty note |
|---|---|---|
| spruce (Norway spruce) | 0.59 | In-situ 0.594 at 30 m/s, Koizumi et al. 2016 — the figure the old code comment carried (there attributed alongside Vollsinger et al. 2005). Shipped rounded to two figures, as the comment had it. |
| pine (Scots-pine-like row; biomass is Repola's Scots pine) | 0.47 | Lodgepole pine (*Pinus contorta*) crowns at 20 m/s on still-air frontal area, Rudnicki et al. 2004. A genus-level transfer to the pine row, stated as such — not a Scots pine measurement. |
| birch | 0.15 | Low end of Vollsinger et al. 2005's hardwood band at 20 m/s (paper birch among the species measured), corroborated by a measured birch in situ: 0.154 at 30 m/s, Koizumi et al. 2016. Rounded to 0.15. |
| oak | 0.19 | Mid-band of the same Vollsinger hardwood range (unrounded mid-point 0.185). No oak-specific crown-drag measurement was found (searched *Quercus robur/petraea* wind-tunnel values), so no finer claim is made. |

### The `(0.0, 2.0]` bound

Every measured crown in the sources above sits between 0.15 and 0.59 (at
20–30 m/s, still-air area). The bound is a sanity gate, not a physics cap:
2.0 is over three times the largest measured crown value and above bluff-plate
coefficients on a frontal area (~1.2 for a disc or plate normal to the flow),
so headroom exists for stiff or invented crowns, while a tenfold typo
(59 for 0.59), a zero (a crown offering no drag) or a negative value is
rejected at load instead of silently pricing nonsense wind.

## Measured and rejected

| Candidate | Verdict |
|---|---|
| Pine at the old streamlined-conifer 0.35 (the plan's fallback if no cited pine value applied) | Rejected: a cited pine value does apply — lodgepole pine 0.47 at 20 m/s (Rudnicki et al. 2004). The fallback's condition does not hold. |
| An oak-specific coefficient from the literature | Rejected as unfindable: searches for *Quercus* crown drag coefficients returned no measurement. Oak therefore takes the hardwood band's mid-point and says so in the pack header, rather than a borrowed species' number dressed as oak's. |
| A speed-dependent drag (streamlining makes the still-air-area coefficient fall as wind rises, both 2004/2005 studies measure the fall) | Out of scope: the model's form (one coefficient per crown) predates this slice and is unchanged. The shipped values are the measurements at 20–30 m/s; modelling reconfiguration is a future-improvements item for the lead to place, not a constant smuggled in here. |

## Limits left behind (for the lead)

- `crates/creeer_sim/src/solid/bonds_load.rs` still carries
  `WIND_DRAG_COEFF = 0.35`, the ADR-0071 mirror of the deleted constant, for
  the generic `compound_load` helper. That helper prices wind on a caller's
  `drag_area` (m²); folding a species' drag into the area it hands over is the
  future server compound-tick caller's job (no production caller passes a
  non-zero drag area today). It is outside this slice's file whitelist
  (sim species/trees + flora data), so it is flagged here rather than fixed:
  one generic coefficient remains in code until that caller lands.
- The drag is constant with wind speed (see rejected table).

## Validation

Tests first (red: no `drag` field), then the slice; all in
`crates/creeer_sim/src/trees/tests.rs` unless noted:

- `species_load_rejects_a_missing_or_out_of_range_crown_drag`: missing field
  fails the parse; 0.0, −0.1 and 2.01 reject naming species and field; the
  2.0 edge loads at the stated value. Mutations run on an in-memory copy of
  the base pack through the real `species::load` (the pattern of the server's
  `trees_that_do_not_load_stop_the_world_being_made`).
- `wind_on_crown_obeys_the_species_drag`: pins the four shipped values, then
  drives the real consumer — force equals ½·ρ·C_d·A·|v|·v across the stem to
  1e-12, and a clone differing only in drag (halved) halves the force exactly
  at the same acts-at height.
- `an_invented_species_takes_wind_at_its_own_drag`: the law-2 pack's invented
  species loads with drag 1.3 from its row and takes wind at exactly that
  rate (paraboloid outline) with no code change (LAWS 2).
- Existing suites stay green under the new loads (spruce wind ×1.69, pine
  ×1.34, birch ×0.43, oak ×0.54 against the old single constant), including
  every species standing at 10 m/s wind and the hinge wind test.

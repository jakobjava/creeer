# ADR-00XX: Internal faces are never drawn; a felled crown wears the tree's material (playtest 2026-12-11, symptoms 1–2)

- **Status:** Accepted (number assigned by the lead at merge). Implements the
  root-cause audit `docs/audits/play-2026-12-11/tree-looks.md` §S1–S2 on the
  one-tree-look of ADR-0046's addendum. Symptom 3 (notch lost at the fall) is
  the separate W3-7 sever work and is not touched here.
- **Context:** At the first blow the promoted stem solid showed cut-wood rings
  (every frustum cell tags both caps `CutWood` and the mesher drew every
  face), its foot cap sat at z = 0 on the surface, and a felled crown turned
  super bright: `tree_draw::draw` instanced it with a plain white dielectric,
  which the foliage shader decodes as (tone 1, fade 1, variation 1) — a
  maximum warm shift — instead of the tree's own `Material::tree` word.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| ADR-0059 bond graph (`solid/bonds.rs`: `shared_face`, `face_overlap`, `overlap_area_centroid`) | Derives shared faces between cells (coplanar within `SEAM_EPS` = 1 µm, opposite normals dot < −0.99, overlapping) to build bonds, aggregating per cell pair | **Taken (the derivation itself, one path).** Sim now exposes the per-face pairs (`SolidBody::shared_face_pairs`, same core the bonds aggregate); the mesher applies the rendering consequence: a shared face is an internal bond face, never a surface. Severed pieces mesh in separate calls, so their cut faces stay exterior by construction. |
| Sutherland–Hodgman polygon clipping (sim `solid/bonds.rs` `overlap_area_centroid`; `clip.rs` half-space clipping for cells) | Exact convex-polygon intersection by successive half-plane clips | **Taken (method, sim's own).** Face overlap is the clipped area projected on the first face's plane; convex rings make the clip exact. Not reimplemented client-side. |
| ADR-0046 addendum Limits; `docs/future-improvements.md` | Fluted-vs-round tolerance, bark phase seam and felled-crown cluster identity recorded as standing limits | **Unchanged.** This fix removes only what read as damage (end-grain rings, the surface foot cap, the repainted crown); those recorded tolerances stand. |

## Decision

1. **Shared-face culling (`solid_shared.rs` over sim's `shared_face_pairs`,
   every solid):** overlap areas from sim's derivation (dot < −0.99, plane
   offset < `SEAM_EPS` 1 µm — a sawn kerf's 3 mm therefore never pairs) are
   accumulated per face; a face covered to ≥99% of its OWN area is not drawn.
   Judging against its own area (not the smaller partner's) keeps a
   partly-covered face's exposed remainder: the smaller neighbour culls, the
   larger face keeps the part bordering the void.
2. **`open_top` kept:** the standing stem's seam cap is exterior to the solid
   (no partner cell; the trunk above is drawn as rods), so rule 1 cannot cover
   it — `an_uncut_stem_meshes_no_cut_wood` pins both halves (with the paint:
   bottom cap only; without: both end caps, no interiors). A log's ends are
   exterior and still draw.
3. **Buried foot (`world/spawn.rs`):** a newly promoted stem starts at the
   skeleton's first ring (below ground, as the drawn trunk does), not z = 0.
   Stored specs are untouched (ADR-0057); older saves keep their z = 0 foot —
   recorded in `docs/future-improvements.md`.
4. **One crown material:** `Foliage` carries the tree's `seed` and its
   species' clamped variation from every push site in `tree_canopy.rs`;
   `tree_draw::draw` instances `Material::tree(standing_tone(seed), 1,
   variation)` — the standing tree's own word. The white dielectric literal
   is deleted.

## Measured and rejected

| Experiment | Result |
|---|---|
| Deleting `open_top` as subsumed by shared-face culling | **Rejected by test:** the seam cap has no partner cell (uncut stem meshes 16 cut triangles with `open_top = false`, 8 with it). Kept, documented in `solid_paint.rs`. |
| Culling on any overlap > 0, or against the smaller face's area | **Rejected by test:** a face only partly shared (its remainder bordering a notch void) is a real surface. `a_partly_shared_face_still_draws_its_exposed_remainder` pins it: the big face half-covered by a smaller neighbour drew nothing under the smaller-area rule (hole in a real surface); per-own-area coverage culls the small face and keeps the big one's remainder. |
| Extending old saves' stored stem rings below ground on load | **Rejected:** ADR-0057 stores the shape as truth and pins bit-for-bit round trips; recorded as a known limit instead. |

## Validation

Client: `an_uncut_stem_meshes_no_cut_wood` (40 cut triangles before, 8 after:
bottom end only), `a_cut_solid_culls_faces_shared_by_two_cells` (wedge split
at a ring leaves no axial face there), `a_felled_crown_wears_the_trees_own_tone`
every felled instance equals the standing tree's material;
`a_partly_shared_face_still_draws_its_exposed_remainder` (partial coverage keeps
its remainder); sim `shared_face_pairs_name_each_shared_face_and_its_area`
(pairs sum to the aggregated bond area). Server:
`the_standing_stem_solid_starts_below_ground` (foot at the first skeleton ring,
min z < −0.2 m; was exactly 0). Full client and server suites green.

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
| ADR-0059 bond graph (`solid/section.rs`) | Derives shared faces between cells (coplanar, opposite, overlapping) to build bonds — the same pairing, in sim | **Taken (rule).** The mesher applies the rendering consequence of the same fact: a shared face is an internal bond face, never a surface. Derived client-side from the cells (mesher-only, no new sim API); severed pieces mesh in separate calls, so their cut faces stay exterior by construction. |
| Sutherland–Hodgman polygon clipping (sim `clip.rs` half-space clipping) | Exact convex-polygon intersection by successive half-plane clips | **Taken (method).** Face overlap is the clipped area projected on the first face's plane; convex rings make the clip exact. |
| ADR-0046 addendum Limits; `docs/future-improvements.md` | Fluted-vs-round tolerance, bark phase seam and felled-crown cluster identity recorded as standing limits | **Unchanged.** This fix removes only what read as damage (end-grain rings, the surface foot cap, the repainted crown); those recorded tolerances stand. |

## Decision

1. **Shared-face culling (`solid_shared.rs`, mesher-only, every solid):** a
   face another cell shares — opposite unit normals (dot < −0.999), same plane
   (offset sum < 10⁻⁴ m, the `try_merge_convex` tolerance; a sawn kerf's 3 mm
   offset therefore still draws), overlap ≥ 99% of the smaller face — is not
   drawn. The 99% clause keeps a partially-touching face's real remainder.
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
| Culling on any overlap > 0 | **Rejected by construction:** a face only partly shared (its remainder bordering a notch void) is a real surface; the ≥99%-of-smaller rule culls only coincident faces, which is what recipe rings and global-plane splits produce. |
| Extending old saves' stored stem rings below ground on load | **Rejected:** ADR-0057 stores the shape as truth and pins bit-for-bit round trips; recorded as a known limit instead. |

## Validation

Client: `an_uncut_stem_meshes_no_cut_wood` (40 cut triangles before, 8 after:
bottom end only), `a_cut_solid_culls_faces_shared_by_two_cells` (wedge split
at a ring leaves no axial face there), `a_felled_crown_wears_the_trees_own_tone`
every felled instance equals the standing tree's material. Server:
`the_standing_stem_solid_starts_below_ground` (foot at the first skeleton ring,
min z < −0.2 m; was exactly 0). Full client and server suites green.

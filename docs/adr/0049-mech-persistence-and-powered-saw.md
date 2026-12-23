# ADR-0049: machines survive a save; the powered saw cuts by feeding

**Status:** Accepted (implemented on `agent/mech-save`).
**Asks:** the G3 architecture audit (`docs/audits/g3-architecture-audit.md` §1.9:
"`MechWorld` parts/belts/cranks/saw-cuts vanish on load") and the Gemini review
(`docs/audits/review-7571bdc-a5c339e.md` C5 and M4) against the laws: law 3 (mass
conserved — C5 deleted crown mass), law 9 (the core works as intended — M4's stale depth
halved logs on a brush), law 10 (a save loaded again gives the same world).
**Builds on:** ADR-0045 (composable mechanical primitives), ADR-0046 (unified solids),
ADR-0008 (versioned saves).

## Prior work

| Source | What it does | Taken / adapted / refused |
|---|---|---|
| This repo's save sections (`save/trees.rs`, `save/machines.rs`, fixtures + `*.decoded.bin` references) | Each version adds one optional tag section; older saves read with the section empty; fixtures pin the format byte-for-byte against stored references | **Adapted wholesale**: save v16 adds `MECH` the same way, with a v16 fixture and regenerated references (verified: the v5–v11 reference diffs are the single version byte, 15 → 16) |
| Steel circular sawblades (manufacturer data: 254 mm table-saw blades, full kerf 3.2 mm on a 2.2 mm plate, thin kerf 2.4 mm; large mill blades to ~6 mm) | Kerf = plate thickness + tooth set (~1.4× plate) | **Taken as the blade's own data**: `MechKind::Saw { radius, kerf }` carries its kerf as mounted (showcase mill blade: 0.004 m on Ø0.56 m); mounting clamps it to the physical steel range 1.5–8 mm |
| This repo's digging heaps (`world/digging.rs::heap_on`) | Removed ground merges into the heap already lying at the spot instead of a new entity per blow | **Adapted**: sawdust from the powered saw merges into the laid heap of the same matter at the blade |
| `plan_cut`'s toothed branch (`solid/work.rs`, ADR-0046) | Hand-saw kerf from tool data, reach from an energy budget per unit kerf area | **Not taken in this branch** (see Measured and rejected): the powered saw keeps its direct planar cut, now disc-bounded and kerf-from-data; routing it through `plan_cut` stays open work |

## Decision

**Persistence (save v16).** `MechWorld` gained `snapshot()`/`restore()` (parts, belts,
next-id counters, revision; drivetrain islands are derivations and rebuild on the next
step, ids are never reissued — restore raises the counters past every restored id).
`Save` writes them as the optional `MECH` section; a save without one (every earlier
version) loads with an empty mech world, exactly like `TREE`/`ITEM` before it. Player
crank engagements are input, not world state, and are not kept. The solid-body half of
the audit's persistence finding is deliberately not here: it waits for the
axe-calibration branch, which owns `SolidBody` geometry.

**The powered saw (`advance_saw_cuts`, now `world/mech_saw.rs`).**

- **C5 (crowned parts).** `is_sawable_timber` refuses a felled part that still carries
  branches, and `advance_saw_cuts` re-checks before promoting — the same guard the hand
  path applies (`try_limb_or_buck_crowned`'s kept-branches check). Limbing/bucking a
  crowned trunk still comes first; the saw can no longer promote a stem-only solid and
  delete 30–50 % of the tree with it.
- **M4 (stale depth).** The accumulated `saw_cuts` depth is gone, with its map. Each tick
  the blade's disc is applied as a planar kerf in the body's frame; what has been cut
  stays cut in the solid's geometry, so progress is made only by feeding material through
  the disc. A blade spinning against stationary wood removes nothing more, however long —
  the graze-and-return scenario of M4 now does nothing. `SawHit` no longer carries a
  `cut_depth`.
- **M4 (magic kerf/blade).** The kerf is the mounted blade's own `kerf` data (protocol
  bumped to 38 for `MechSpec::Saw`), and the cut's extent is the blade's disc box
  (`extent = (blade centre, blade radius)`), not an infinite plane past a depth threshold:
  a 10 cm blade can no longer through-cut a 1 m log it does not reach.
- **M4 (churn).** Kerf dust merges into the one laid heap of its matter at the blade
  (digging's law), instead of a new entity per changed tick; already-promoted solids are
  moved by ownership instead of cloned per hit. Hull rebuilds in `commit_solid` remain per
  changed tick, as for hand cuts.

## Measured and rejected

| Variant | Measured | Why not |
|---|---|---|
| Keep accumulated depth, but decay it when the blade disengages | Decay rate and engagement window are new magic constants, and depth still lives outside the geometry: a groove cut, withdrawn, and re-fed would have to be re-derived | Rejected: the solid's own cut geometry is the physical memory (law 4 — what you see is what is simulated); no constants needed |
| Route the powered saw through `plan_cut`'s toothed branch now (audit rank 2) | `plan_cut` wants a surface hit from a raycast and carries a 60 mm minimum reach clamp; a disc blade has neither — its contact is a disc∩solid intersection, and energy per tick would need a cutting-force model the drivetrain does not have yet | Deferred, not rejected: recorded in `docs/future-improvements.md`; this branch fixes the conservation and staleness defects with the disc geometry the blade actually has |
| Disc-exact extent (round clip instead of `plane_slab`'s box) | `SolidCut::Plane`'s bounded form is a box; a round disc needs a new cut primitive in `creeer_sim::solid`, which this branch must not touch (`solid/work.rs` excluded, solid geometry owned elsewhere this round) | Deferred: the box is bounded by the blade radius either way, so no material beyond the blade's reach is cut; the corners' overreach is at most √2× the radius in the disc plane |

## Validation

- `creeer_sim` save suite: the v16 fixture keeps its mech parts exactly (all eight kinds,
  an entity-mounted hooked winch, a slipping belt, non-default next ids), is refused when
  truncated, and v5–v11 still read as their references (diff = version byte only).
- `world::mech_saw_tests::mech_parts_survive_a_save_load`: axles, pulley, saw (with kerf)
  and belt are identical after `to_save`/`from_save`, and a post-load mount gets a fresh id.
- `world::mech_saw_tests::powered_saw_refuses_a_crowned_felled_trunk_and_keeps_every_kilogram`
  (C5): a freshly felled crowned trunk struck by the blade ten times stays a tree part,
  gains no solid, and loses no mass — body and laid dust both unchanged to 1e-9 kg.
- `world::mech_saw_tests::powered_saw_cuts_only_by_feeding_and_keeps_its_dust_in_one_heap`
  (M4): a spruce rod grooved by the disc's lower reach loses exactly its kerf dust;
  ten further stationary passes remove nothing (the stale-depth regression); feeding it
  down severs it in two, with solids + dust equalling the promoted mass to 1e-4 relative,
  all dust in one heap.
- `mech_world` sim tests: snapshot/restore round-trip (islands rebuild, ids continue,
  under-reported counters repaired) and the kerf clamp.

## Cost

No per-tick cost when no saw is engaged (the disc bounds check is one distance test
against the solid's bounds, before any clip). Chips: one laid heap per saw site instead
of one entity per changed tick (~60/s while feeding).

## Limits

- (Superseded by ADR-0126, 2026-12-21: the blade is solid, its drag is that of what presses on
  it, and that drag's work pays for the kerf. The next point no longer holds.)
- The saw still cuts through `SolidCut::Plane` directly, not through `plan_cut`: its
  cutting force stays the drivetrain's constant resisting torque per engaged body, not a
  specific-energy-per-kerf-area law. Recorded in `docs/future-improvements.md`.
- The disc extent is `plane_slab`'s box circumscribing the disc (see above).
- `SolidBody` geometry is still not saved (the audit's other half); a saw's groove in a
  promoted log therefore still evaporates on load until that branch lands. Recorded in
  `docs/future-improvements.md`.
- Crank engagements and the applied one-tick loads are transient input/output, not saved.

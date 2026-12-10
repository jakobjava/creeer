# ADR-0058: Structure-FEA bug fixes — hands, cut hulls, drawn joints, split records

- **Status:** Accepted (2026-12-10; amends ADR-0033's joint withdrawal and ADR-0036's carry
  renumbering). Number to be assigned by the lead at merge.
- **Context:** `docs/audits/bug-hunt/structure-fea.md` findings #1–#7 (verification:
  CONFIRMED), each fixed with a test that fails on the code before it. #8 and #9 were
  verified UNREACHABLE and are left alone (notes in the report).
- **Builds on:** ADR-0033 (fastened joints, withdrawal), ADR-0036 (grips/carry),
  ADR-0004 (implicit FEA), ADR-0002 (save versioning precedent).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| EN 1995-1-1 §8.2/§8.3 (already `creeer_building::law`) | Withdrawal and slip of a fastener are per-fastener curves from its own driving; a group is the sum. | **Taken further:** a joint's fasteners are kept in the batches they were driven in, each drawn from when it was driven (`Fastened::batches`). The second nail at a drawn crossing is undrawn, as a nail driven through slipped parts is. |
| `creeer_building::assembly` (already) | A member collides as two half-prisms on its end nodes, taper-exact from its part. | **Kept exact at a cut:** clipping those hulls at the cut plane (their own corners and edge crossings) instead of regenerating them from the element section, whose radius is the element's mid-value and would misstate a tapered log's ends by millimetres. |
| `structure/buckling.rs` settle/history (already) | A split joint's previous position carries its offset from the chord; old joints' previous turns carry their settle turn. | **Completed:** the new joint's previous turn carries its kink turn the same way (`Δm ·` mean of its ends'), so its BDF2 spin starts as its ends' mean spin. |
| Save versioning (thermal at v3, `save.rs`) | A new field is version-gated on decode; older saves read with the old meaning. | **Followed:** batches are save v19 (written as v17 on this branch, renumbered at each `g3` merge: solid-bugs' plane encoding took v17 there, then shape-truth took v18 for `SOLI`); older saves read as one batch drawn from the start, which is what they meant. Decoded references renewed; a v19 fixture with a refastened joint added, g3's v18 fixture kept. |

## Decision

1. **A structure coming apart reports where its nodes went** (`Apart` carries the mapping).
   The physics world renumbers grips/struts/joints to the pieces in `forget_nodes_of`; the
   server remaps `Carry { load, node }` in `come_apart` (letting go where the held node was
   dropped with its piece). A held frame that falls apart no longer panics `hands.rs`.
2. **A cut member's hulls are clipped at the cut plane** (found by a sort-and-scan of the
   nodes, O(n log n) even in a collapse tick; hulls at a node matched by nearest expected
   station, so a framed junction's other hulls are not clipped) at both places a cut is made:
   `World::fall_apart` where the pieces come apart, and `Body::recut_shapes` from
   `cut_member` where the structure holds together by other members. The segment between
   the cut and the nearer old midpoint moves to the cut node of the piece it belongs to.
3. **A split member's second half keeps its parent's record.** `split_compressed` returns
   the parent element; the server syncs `Built.woods` after each world step, giving each
   appended element its first half's wood (the element ending at its first node).
4. **Drawn joints hold by batch** (save v19, above). `pull_hold` sums the batches' holds;
   a joint is out when every batch has drawn its last slip. Lateral slip positions are
   kept as they were (the new fastener's lateral share comes through the combined law);
   see `docs/future-improvements.md`.
5. **Out-of-reason fasteners are refused, not met in the solver.** `law::dowels` and
   `law::lashing` (now a `Result`) refuse non-physical inputs and check the finished law
   against `JointLaw::equivalent`'s preconditions; the server drops catalogue entries
   `problems()` condemns at load. The `equivalent` assert stays an internal invariant.
6. **`statics::linear` carries initial strain:** `K·u = f_ext − Σ BᵀK·s_rest` with
   `s_rest` the measures at the rest shape (`−plastic −thermal`).

## Measured and rejected

| Alternative | Why rejected |
|---|---|
| #4 as parallel joint elements (one element per nail, forces sum) | Correct in isolation, but the server reads a crossing's nail count and spread from its one joint (`nails_in`, twist read-back) and taking a crossing apart severs one joint: parallel elements would need that accounting rebuilt around a group, and a nail's spread-twist share cannot be decomposed after the fact. Batches keep one element and the same accounting. |
| #4 as a weighted reset of the axial plastic draw | One draw state cannot hold between the sliding share and full: a fresh nail beside a drawn one needs hold 0.52 of the pair, which the curve (1 undrawn, ≤0.2 once drawn) reaches only at a negative draw (−32 mm on the test nail), snapping the joint's elastic stretch and overstating its travel to out by half as much again. |
| #2 regenerating cut pieces' prisms from the element section | The section is the element's mid-value; a log tapering over a metre would collide millimetres inside/outside its visible wood at its ends. Clipping the assembled hulls keeps their exact rings. |
| #3 syncing woods from the sphere-push in physics stepping | The server has no hook there; syncing after the world step from the structure itself (first half = element ending at the appended half's first node) covers every step path, including solver-only splits. |

## Consequences

- Save version 19 after the second `g3` merge (solid-bugs' plane encoding is v17 and
  shape-truth's `SOLI` is v18 there); fixtures renewed on both sides of both merges.
- Known remaining approximations recorded in `docs/future-improvements.md` (lateral batch
  offsets; cut pieces' hulls follow a bend less closely than an uncut element's halves).

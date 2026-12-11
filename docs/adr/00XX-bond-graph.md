# ADR-00XX: Cohesive bond graph derived from shared cell faces (W3-2 `bond-graph`)

- **Status:** Accepted (wave-3 row W3-2, ARCHITECTURE §1.3/§5; builds on
  ADR-0046 unified solids, ADR-0047 plastic block, ADR-0056 matter law,
  ADR-0057 shape-is-the-truth). Number assigned by the lead at merge.
- **Context:** Components were decided by a binary test (`cells_connected`
  with a 1e-8 m² `MIN_LINK_AREA` cliff in `solid/section.rs`): a shared face
  either linked its cells fully or not at all, nothing carried a strength,
  and the only way matter separated was a clip removing the face. ARCHITECTURE
  §1.3 requires one bond type for internal faces and external attachments,
  `SolidCut::Sever` as a change message, components reading bonds, and a pure
  structural-tick function in sim that severs a failing ring's tension bonds
  under load alone (W3-9 wires it into the server tick; W3-7/14 create the
  external bonds).
- **User decision applied:** mean strengths with deterministic per-bond
  scatter seeded by bond id (Wood Handbook CoV band 16–34 %; ARCHITECTURE §6
  question 5, answered 2026-12-10).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| NVIDIA Blast ExtStress (`docs/research/unified-matter-prior-work.md` §2.1, §4.1) | Pre-fractured chunks joined by a support graph (bond = centroid/normal/area between chunks); ExtStress spreads forces over the bond graph with independent tension/compression/shear limits, cost pinned by an iteration parameter | **Taken (shape).** Our bonds are the same graph derived at runtime from CSG cell faces instead of pre-fracture; cost is pinned by fixed cell caps and id-sorted traversal, which is also the determinism condition research §3.9 derives from it. |
| BeamNG.drive JBeam (`beamDeform`/`beamStrength`) | Separate permanent-set and break thresholds per beam | **Taken (semantics).** Two thresholds in physics dress: reversible traction to `t_peak`, then cohesive softening to `g_c` (research §3.2). W3-2 ships the break end (`damage` 0/1); the softening branch is deferred (Limits). |
| Anderson, *Fracture Mechanics* (cohesive zone, research §3.2) | Traction–separation law: peak traction `t⁰`, area under the curve = fracture energy `G_c`, process-zone length from `E·G_c/t²` | **Taken.** `Bond{t_peak, g_c}` is exactly that pair per face; the law validator already bounds the process zone to cell scale (ADR-0056). |
| Wood Handbook FPL-GTR-282 §5 (Hankinson) | Strength at grain angle `P·Q/(P·sinⁿθ+Q·cosⁿθ)` | **Taken via `MatterLaw::tensile_at`** (ADR-0056): `t_peak` is the tensile Hankinson value at the face-normal angle to the grain; `g_c` lerps `g_split→g_cross` by `(n·g)²` (BK exponent 1, research §3.2). |
| Valheim support scalar (research §2) | Graph-propagated fake support, no per-bond load limit | **Rejected** as a load model (already rejected in research): heights are tuned, not computed. Our tick prices loads through the ADR-0047 plastic block instead. |

## Decision

1. **Internal bonds are derived, never stored.** `SolidBody::bonds(&law)`
   walks cell pairs once, finds opposing faces on a common plane (seam
   tolerance 1e-6 m, the old `TOUCH_EPS` renamed for seams), intersects their
   2D polygons (the old `overlap_area_2d`, now also returning the centroid),
   and aggregates per cell pair: area (m²), area-weighted centroid and
   normal (body-local), `t_peak = law.tensile_at(θ(normal, grain))` with
   per-bond scatter (below), `g_c` as above, `damage` from the body's
   transient severed set, `slip = 0`. A bond exists iff the overlap area is
   positive — the `MIN_LINK_AREA` cliff is deleted; a sub-mm² strand is a
   bond of area 0.8 mm² carrying `t_peak·area` newtons, and the tick severs
   it under load (the M3 strand test now passes through bonds).
2. **Scatter.** `t_peak` is multiplied by `1 + (u−½)·2·0.25·√3`, `u` the
   splitmix64 hash of the sorted bond id `(cell_a, cell_b)` mapped to
   [0,1): a uniform factor in [0.567, 1.433] whose coefficient of variation
   is exactly 25 % (uniform width `W` has CoV `W/√12`), the middle of the
   Wood Handbook 16–34 % band. Mean law values are untouched, so section
   utilisation (ADR-0047) still prices the mean; scatter orders and prices
   individual bonds. Seeded by bond id only — the same cells on client and
   server derive bit-identical factors.
3. **`SolidCut::Sever{a, b}` (tag 6) is a change message.** Applying it
   marks the sorted cell pair severed (`damage = 1`), removes no matter,
   and bumps revision like every change, so the rule-(e) message chain
   (ADR-0057) stays consecutive on both sides. Any geometric cut clears the
   severed set (cell indices are renumbered by clipping): the contract,
   asserted by the server helper, is *sever then commit immediately*.
   Tags 4/5 stay retired; unknown tags still error.
4. **Components read bonds.** `components(&law)` BFS-traverses bonds with
   `damage < 1`, id-sorted, and returns fragments that own their cells
   (rule b). The binary `cells_connected`/`connected_components_raw` path
   is deleted in the same commit. `bonds_with_law(None)` /
   `components_with_law(None)` are the same derivation with `t_peak = g_c =
   0`: topology (which faces share area) never needed a law, and no
   fallback strength is invented when a world has no densities (LAWS 2) —
   the structural tick simply refuses without a law.
5. **Structural tick (pure fn in sim).**
   `SolidBody::structural_severances(law, weight_n, load_at, axis)` slices
   the solid at each bond-row station along `axis` (stations from bond
   centroids, crossing bonds = cell pairs straddling the plane), prices each
   section with the ADR-0047 plastic block (`f_m_par` tension plateau,
   `f_c_par` compression) under `weight_n` acting at body-local `load_at`,
   and at utilisation ≥ 1 severs that station's bonds tension-side first
   (elastic traction at the bond centroid over its scattered `t_peak`,
   descending, then bond id), stopping the moment the graph splits. The
   hinge (point, way) comes from the failing section's `hinge()`. Loads are
   body-local only: the caller (W3-9) converts own weight through lean/bow,
   wind into the stem frame, and carried/bonded loads, so the ADR-0047
   frame bug cannot recur. No severance is returned for an already-split
   solid or without a law.
6. **External bonds are stored truth, empty in production.** `Bond`/
   `BondEnd{Cell(u16), Body(BodyId(u32)), Ground, Node(NodeId(u32))}` (sim-
   local id wrappers; the server maps its `EntityId`/physics `NodeId` at the
   boundary) with codec; `SolidSpec` gains a trailing `external: Vec<Bond>`,
   written by `spec()` and restored by `from_spec()`. Internal bonds are
   never encoded — derived from cells + law on both sides. Save v20 carries
   the field (migration in the one SOLI site: pre-20 specs decode with
   `external` empty), protocol 43 carries tag 6.

## Measured and rejected

| What | Measured / reasoned | Why not |
|---|---|---|
| Persistent partial damage (`damage` between 0 and 1) and `slip` across clips | Reasoned — cell renumbering after a clip has no identity map to match bonds through | Deferred to `docs/future-improvements.md`; W3-2 ships damage 0/1 with immediate commit (plan §3 frozen semantics). |
| Gaussian scatter (sum-of-uniforms, CoV 25 %) | Reasoned — unbounded tails put ~1 % of bonds below 0.4× mean | Uniform ±43 % has the same CoV with stated bounds [0.567, 1.433]; one hash replaces four. |
| CoV at the band top (34 %) moved into the tick thresholds | ADR-0047 thresholds were calibrated on mean section strength (Foderi et al. hinge ≈ 0.1·D) | Scatter prices bonds, not the section block; raising section scatter would silently move every calibrated hinge. Playtest decides (ARCHITECTURE §6 Q5). |
| A law-free fallback strength (`t_peak` default) for density-less worlds | LAWS 2: a missing property is a data gap, not a code constant | Topology-only derivation (`*_with_law(None)`); the tick refuses. |
| Keeping `MIN_LINK_AREA` as the bond-existence test | M3 strand test: 0.8 mm² at spruce tension holds newtons and must link | Area > 0 is the derivation; strength, not area, decides survival under load. |

## Validation

- `cargo xtask fast`: file length, banned words, dependency direction, fmt
  and clippy pass. Release tests: `creeer_sim` 256 passed (241 at the
  step-0 baseline after fixing three pre-existing test-compile breaks,
  +11 bond-graph tests, +1 48-cell timing test, +1 v20 fixture test,
  +2 from the g3 merge);
  `creeer_server` 178 passed, 12 failed — the identical 12 that fail on
  the base commit (build-by-hand cluster, tree joints, parked stack;
  LAWS known breaches, proven by running both). The base tip also failed
  the file-length step (`solids.rs` 413 lines) and did not compile its
  tests (3 sim + 2 server errors from the W3-0/W3-1 merges); both are
  fixed here mechanically and recorded in the agent report.
- Sever-by-load: the notched spruce stem (depth 0.26 m wedge at the bonded
  interface) severs under 5.93 kN at 0.252 m eccentricity with no blow;
  the centred twin and the twice-strength-law twin do not sever, bracketing
  section utilisation in (1, 2). Server commit splits the entity, drops
  the holder, and conserves mass to <1e-9 kg.
- Cost: a 48-cell stem's bonds + components + full tick sweep measures
  0.45 ms per call (200 repetitions, release). At forest scale, 200
  12-cell stems sweep at ~0.08–0.2 ms per stem (three runs) — ticking
  every stem every tick would take 16–39 ms and break the budget, so
  W3-9 must gate by wake/near/loaded (rule d); recorded in
  `docs/future-improvements.md`. `--play-bench fell` server
  tick p50 0.12 ms before and after (worst-tick varies 1–11 ms run to run
  on this machine; no regression signal); `knap` still takes its flake.
- Lines: ARCHITECTURE estimated +200 for this row; the branch is +529 net
  production lines in the owned sim/server files (new `bonds.rs` 327,
  `bonds_tick.rs` 173, `spec_codec.rs` 148 incl. the 36-line `SolidSpec`
  codec moved out of `codec.rs`, server helper 51; deleted binary path
  −160 in `section.rs`). The overage is the §1.3 type + codec + tick the
  row asked for, recorded here for the lead to accept.

## Limits

- `damage` is 0 or 1 and `slip` is 0 in W3-2; cohesive softening between
  peak traction and full severance (BeamNG's deform branch) is future work.
- Bond scatter is seeded by the *current* cell-index pair, so a geometric
  cut that renumbers cells re-rolls surviving bonds' factors.
- The tick prices sections at bond-row stations only: a thin ligament
  inside one cell (a bounded kerf that removes no shared face) is priced
  when a caller slices there, not by this fn.
- External bonds partition at a split is not implemented: fragments carry
  no external bonds yet (none exist in production until W3-7/9/14).
- Server tick wiring (every-tick rooted/loaded solids, hinge bond) is W3-9;
  this branch delivers the pure fn plus the commit helper and its test.

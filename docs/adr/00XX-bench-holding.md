# ADR-00XX: The bench, the hook and the holdfast as made things

- **Status:** Accepted (G3.1 phase 2 step 3, 2026-12-12; research
  `docs/research/g3-drafting-jig.md` §1.5, §3.4, §4 step 3). The number is
  assigned at merge (parallel branches).
- **Context:** Phase 2's cog work needs a slab held on a bench by ordinary
  matter — a nailed bench, a hook batten, a holdfast jammed in a dog hole —
  with no bench mode, glue or new system (LAWS 1, 5, 7; user decision
  2026-12-12: no prebuilt parts in play, analytic staging only in
  creative/test scenes). If friction and geometry cannot hold the slab,
  that is a physics finding to record, never a special case.
- **Builds on:** ADR-0033 (fastened joints from `data/fasteners.ron`),
  ADR-0046 (one contact path), ADR-0028/0030 (items and making).

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Bench practice (research §1.5): bench hook batten nailed at the top's front edge; steel holdfast, shank jammed at 10–15° in a dog hole, hooked jaw over the work, releasing with a tap; holding power in the hundreds of newtons | The stop takes sawing/pairing pushes in compression; the angled shank wedges tighter under load | **Taken as the design.** Bench = nailed timbers (`JointLaw` from the fastener catalogue), hook = nailed batten, holdfast = forged hooked bar. No new system: bodies, bonds, friction, geometry |
| The bridge demo's staging (`play/bridge_demo.rs`, ADR-0039) | A structure assembled in a scene by putting kit timbers in their places and nailing them with the joints a player's hands make (`fasten_now`/`nail_within`) | **Taken.** The cog scene (`play/cog.rs`) stages the bench the same way, in a creative world only; in play a player builds it from the starter folio |
| Eurocode 5 joint law (ADR-0033, `creeer_building::law`) | Nail/peg capacities, slip and withdrawal from fastener and wood data | **Taken unchanged.** Slab–bearer nails are `nail_100` through the 55 mm slab (45 mm penetration ≥ 8d); frame pegs `peg_25`; hook nails `nail_75` |

## Decision

1. **Bench dimensions are one module** (`creeer_building::bench`): top
   1.30 × 0.56 m at 0.90 m over the ground, ten slabs across the width
   (110 mm wide, 55 mm thick) with 22 mm dog-hole gaps, bearers, 150 mm
   legs, stretchers, and a 450 mm hook batten on the front edge. The
   starter folio (`Folio::starter_bench`, "Workbench") draws the same
   parts by kit name. Recognition of a bench top from its cells belongs
   to the bench-view branch; this branch adds no predicate — the contract
   (height 0.90 ± 0.005 m, ≥ 1.2 × 0.55 m, gaps ≤ 25 mm) is measured in
   tests from the built shapes only.
2. **The holdfast is one forged made item** (`creeer_sim::making::hook_bar`):
   shank (19 mm rod), jaw and tip rods of hardened steel sized from the
   packs' densities, the bend holding at the steel's shear strength
   (0.577 × tensile, von Mises) over the shank's section. No binding, no
   screw thread (out of the fastener set, research §1.5). Kit entries are
   append-only (`gear blank` 350 × 350 × 40 mm seasoned spruce, the three
   holdfast bars, and the bench timbers): existing kit indices unchanged.
3. **The cog scene** (`creeer_server::play::cog`, `--play-bench cog`)
   stages bench + blank + holdfast settled: blank against the hook, its
   east face flush the holdfast's tip, shank angled ~10° in the dog slot
   past it. A made item's body is one convex hull about its bars, so the
   hull's diagonal face (shank foot to tip) is real geometry: the bend is
   placed so the tip rests down the blank's east face to the bench top
   and the shank passes through the slot's middle at the bench top, and
   the diagonal bears on the slot's west corner — the jam. Placed with
   the shank through solid top slab instead, the hull drives through the
   bench and the settle explodes (measured below).
4. **No save or protocol change.** Bench, blank and holdfast are ordinary
   built structures, item bodies and a made item; all save already.

## Measured (release tests, `world/bench_tests.rs` +
## `world/bench_contract_tests.rs`, driven through the avatar's hands)

| Claim | Measured |
|---|---|
| East push (into the holdfast), slip ≤ 2 mm | **287 N** — the one-hand hands' cap (0.5 × 575 N); blank moved 8 mm at full steer, after the cap reading |
| South push (into the hook batten), slip ≤ 2 mm | **287 N** (hands' cap, transient); blank moved 2 mm |
| Lift off the jaw, lift ≤ 2 mm | **131 N** before the blank rose past 2 mm (requirement 100 N) |
| Release | One basalt-hammerstone tap on the jaw knocked the holdfast out of its hole (laid aside); the blank then lifted 80 mm in the hands |
| Bench proof | 102 kg (four 25.5 kg granite blocks) on the top: top 0.899 → 0.899 m, 99 → 99 elements, 0 broken |
| Top contract (from cells) | Height 0.899 m (range 0.003 m), east 1.298 m, north 0.560 m, 9 dog gaps of 21–22 mm |
| Static scene tick | Idle worst 35 ms over 60 ticks under parallel test load; `--play-bench cog` hosted server p50 3.79 ms, worst 88 ms (361 ticks, incl. joining) |
| Loaded ticks | Worst single ticks: east push 760 ms, south push 1420 ms, tap 642 ms, 102 kg proof 64 ms — all under parallel test load on a shared machine |

Findings, honestly:

- **Friction and preload alone fall short.** With the tip only pressing
  the blank's top (first geometry), the east push held 99 N within 2 mm.
  The 200 N class holding comes from geometry: the tip down the blank's
  east face, backed by the jaw, and the shank wedged across the slot.
- **The bench splits under a sustained full-strength pull.** Holding at
  the hands' cap (287 N) is recorded, but continued escalation breaks
  bench joints (east: into 26 bodies; south: 11) in ticks costing
  0.7–1.4 s. The quasi-static loads (≤ 287 N against nail/peg capacities
  of ~0.6–1.3 kN per joint) do not explain this; it is the
  structure/contact solver's cost when deep contacts fight (the bridge
  demo's known cost, ADR-0039), recorded in `docs/future-improvements.md`.
  Working forces in use (sawing 20–80 N, paring 20–50 N, research §1.5)
  are far below it.
- **South, the bench itself is the limit.** The hook holds to the hands'
  cap transiently, but a free 49.5 kg bench tips south at roughly
  W·0.245 m / 0.94 m ≈ 130 N quasi-statically — the hook's real working
  limit, recorded rather than hidden by anchoring the bench.
- **A made item is one convex hull.** The L-shaped holdfast's hull fills
  its notch, which constrains its geometry (short jaw, tip down the
  work's face) and its placement. Per-part shapes for rigid made bodies
  would need a protocol change (`Kind::Body` carries one shape);
  deferred, recorded in `docs/future-improvements.md`.

## Measured and rejected

| Experiment | Result |
|---|---|
| Long jaw (160 mm), shank through solid top slab east of the slot | Settle explosion: bench in 54 bodies, holdfast thrown clear. The hull's diagonal drives through the bench top; rejected geometry |
| Chunky wide-stance frame (legs/bearers at ±0.24 m) and 65 mm top slabs | Settle explosions (31–54 bodies) where the original stations settle intact; rejected — the stations/slab segmentation, not the dimensions' intent, destabilised the jam |
| Tip pressing the blank's top only (no face block) | Held 99 N east within 2 mm — friction/preload alone is short of the requirement; rejected as the holding geometry |
| Gentle 2 mm escalation steps | The blank creeps east with the yielding jam (held 22 N): the measured "static" holding is escalation-rate dependent through contact compliance; rejected as the measurement method (5 mm steps measure the static jam a player finds) |
| Multi-shape rigid made bodies (per-part hulls for the holdfast) | Rejected for this slice: replication tells a multi-shape rigid body as `Kind::Structure` with no members (invisible in the world), and fixing that is a protocol change, out of scope here |

## Limits

- **Forging the holdfast by hand** (bending/heating steel bars) has no
  player action yet: `hook_bar` is the making function and the kit holds
  the bars, but joining them waits for G3.2 metalwork. Staging and tests
  assemble it directly, as creative staging may.
- **The cog scene stages the workpiece ready-clamped.** Sawing/par­ing
  drag contacts (research step 6) will work it; nothing here saws.
- **Threaded clamps and a face vice** remain out of the fastener set
  (research §1.5), as are round bored dog holes (the slot between slabs
  is the hole, per the shared contract).

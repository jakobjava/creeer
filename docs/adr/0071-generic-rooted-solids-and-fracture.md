# ADR-0071: Generic rooted solids and one contact/fracture chain (audit groups A+B)

- **Status:** Proposed (design only, 2026-12-13; no code in this change).
  Builds the plan for `docs/audits/audit-special-cases.md` (branch
  `agent/audit-special-cases`, commit `29134dfb`) Groups A and B. The lead
  assigns the number at merge (parallel ADRs).
- **Authority:** `LAWS.md` laws 1, 2, 4, 5, 6, 7, 10, 11, 12; `plan.md`
  Phase B principle 14; ADR-0046 (unified solids), ADR-0047 (plastic block),
  ADR-0048 (tool-work sizing), ADR-0056 (matter law), ADR-0057 (shape is the
  truth), ADR-0059 (bond graph), ADR-0062 (powered contact), ADR-0063 (stone
  chip). ARCHITECTURE.md §§1–5 is the target these rows were already mapped
  to; this ADR settles the remaining design choices ARCHITECTURE left open
  (compound representation, root/hinge/branch bond mechanics, tick gating,
  wire/save shapes) against what the code and the unmerged W3-7 experiment
  actually measured.
- **Evidence:** code at `c24d1d54` (current `g3` tip); audit rows and Groups
  A/B in `docs/audits/audit-special-cases.md`; prior plans
  `docs/plans/W3-7-crowned-solid.md`, `W3-8-legacy-delete.md`,
  `W3-9-rooted-tree.md`, `W3-10-beam-cut.md` (superseded in sequence by
  `docs/plans/generic-solids-tasks.md`, which re-baselines them on today's
  tree); branch `agent/w3-crowned-solid` (36 commits past merge-base
  `57290238`, read-only via `git show`) and its ADR-0046 addendum there.

## Context

LAWS law 1: a tree is a wooden body bonded to the ground by its roots — one
kind of matter. Law 5: every change goes through one chain, contact →
forces → material response → bonds/gravity. Groups A+B of the audit are the
system that breaks both laws today (`LAWS.md:167` known breach, laws 1/7):

- A standing tree is scenery (`Standing` recipe, `trees.rs:81` in sim;
  `lay_trunks` static boxes), struck only through `Aim::Tree` →
  `contact_standing_tree` (`world/contact_standing.rs:18`), which lazily
  promotes the **lower stem only** to a solid (`Solids.standing`,
  `solids.rs:18`, filled at `contact_standing.rs:49`) and mirrors every blow
  into a legacy `trees::Cut` volume summary (`contact_standing.rs:148-186`)
  that saves and wire replay forever.
- The fall is decided at blow time by that handler's section check, then
  `fell()` (`world/felling.rs:80`) invents a strength-free world hinge
  released past a fixed 45° (`chop::OPENING`, `trees.rs:194`).
- A felled crown is an analytic `Part` recipe (`sim/trees/felled.rs:34`)
  with branch mass but no branch shape; hand blows pre-empt the generic
  path through `try_limb_or_buck_crowned` (`felling.rs:167`, second sizing
  law, prescribed branch order, 2 %/2 cm constants).
- Built members already went through the generic cut (W3-10, ADR-0046
  addendum) but keep a separate hand-only strike path
  (`strike_built_member`, `world/unbuilding.rs:99`) with its own raycast,
  edge choice and chip laying; machine blows skip it entirely.
- The outcome enum `WorkKind` (`sim/solid/work.rs:41`) drives chip release
  and bark laying; the per-player `blade_turned` flag
  (`world/solids.rs:20`, `Command::TurnBlade`) chooses notch-vs-cleave
  instead of the held edge's orientation; sizing flips cleave at a fixed
  grain-angle threshold (`work/sizing.rs:174`); two wear laws exist
  (`work.rs:115` vs `sim/dig.rs:119`).

### What already exists and stays (verified at `c24d1d54`)

| Piece | Where | State |
|---|---|---|
| Compound-convex `SolidBody`, `Shape::{Recipe,Cells}`, face tags, sliver rule | `sim/src/solid/mod.rs:161-193` | Truth (ADR-0057). Untouched = recipe; cells derived/droppable (rule d). |
| `SolidCut` messages incl. `Sever{a,b}` | `sim/src/solid/mod.rs:96-137` | Change messages applied identically server/client (rule e). |
| Internal cohesive bonds derived from shared faces; `Bond`/`BondEnd::{Cell,Body,Ground,Node}`; scatter CoV 0.25 seeded by bond id | `sim/src/solid/bonds.rs` (ADR-0059) | `t_peak` = `MatterLaw::tensile_at` × scatter; `g_c` lerps `g_split→g_cross` by `(n·g)²`. External bonds stored in `SolidSpec.external`, **empty in production**. |
| Structural tick (pure fn): sections at bond-row stations, ADR-0047 plastic block, tension-side-first severance, returns only a splitting set | `sim/src/solid/bonds_tick.rs:40` `structural_severances` | **Unwired**: server helper `commit_structural_severances` (`world/solids_sever.rs:18`) is `#[allow(dead_code)]`, test-only. |
| `components_with_law` (bonds with `damage<1`) | `sim/src/solid/bonds.rs:200` | Used by `commit_solid` (`world/solids.rs:310`) and built-member severance. |
| `slice_section` → exact polygons/A/I; `CrossSection::utilisation` (plastic block) and `hinge()` | `sim/src/solid/section.rs`, `plastic.rs` | The one section rule for trees, solids, beams (ADR-0047). |
| `apply_contact(solid, law, hit, contact)` sizing (ADR-0048 integrals, law data since ADR-0056) | `sim/src/solid/work.rs:102`, `work/sizing.rs` | One cut planner; hand, powered saw/cam (ADR-0062) and built members (W3-10) already call it. |
| `MatterLaw` complete pack data | `creeer_materials/src/law.rs:17` | Density, orthotropic moduli/strengths, Hankinson, `g_split/g_cross/g_shear`, Atkins `r/tau`, hardness, `u_saw/u_bore`, bark fields. |
| Skeleton generator (one shape) | `sim/src/trees/skeleton.rs`, `grow.rs`, `stem_profile.rs` | `stem_solid_rings`, `surface_radius`, `centreline_at`; branch records with allocated wood/foliage kg. |
| Built part solids + FEA re-slicing | `world/building_part_solid.rs`, `building_section.rs`, `building_cut.rs` | Member truth = part solid (W3-10); sever by `crosswise_gap`/`cut_at`. |
| Save `SOLI` (v18+, external bonds v20, pith v21, part solids v24, heat v26) | `sim/src/save/solids.rs`; `VERSION = 27` | Current shapes saved; poses in `WRLD`. |
| Net `Kind::Solid(SolidEntity{spec, revision, matter})`; `SolidCut` revisions; `WantSolid` resync | `creeer_net/src/entity.rs:115-131` | Rule-(e) replication exists for single solids. |
| Unmerged W3-7 experiment | branch `agent/w3-crowned-solid` | See "The crowned-solid experiment" below — concepts and measurements salvaged, code **not** merged wholesale (its base predates W3-10, powered contact, stone chip, bench/stances and save v25–27/protocol 45–52). |

### The crowned-solid experiment (branch `agent/w3-crowned-solid`, measured)

Read read-only at its tip `b8c82795`. What it proved and disproved:

- **Proved:** a fall can sever the *played* standing solid itself (2 µm
  plane slab at the hinge line) into stump + butt with the notch intact on
  both faces and the mass ledger exact to 1e-9 (rebuilding from the `Cut`
  summary measured +2.42 kg on a 615 kg tree — rejected).
  `Tree::stem_solid`/`branch_solid` constructors (skeleton rings ≤0.6 m;
  branch radii solved by one factor so volume·ρ = allocated wood, factor
  0.63–1.72 by species) carry analytic mass exactly. A hinge released by
  measured ligament stress `|M|/W + |F|/A` vs law `f_m_par` tears at 9.7°
  where the fixed 45° rule hung forever at 31° (measured: 5.7 MPa at the
  fall rising to 41 MPa, `M` 889 → 7 947 N·m; tip commit `b8c82795`).
- **Disproved:** one physics body + rigid ball joint per branch. A
  ~156-body locked crown ran p50 25–27 ms/tick, worst >1 s on landing, and
  never slept (phantom spin at zero cone angle root-caused in TGS, fixed,
  then the whole approach replaced). The branch's own fallback — **one
  compound body**: stem + branch pieces as solids posed in the root
  piece's frame, one physics body with summed mass/inertia and every
  piece's hulls — is the surviving shape. Severance caching took its
  `trees` scope from 212.8 → 0.2 ms/tick (commit `2614cf0b`); 2 hulls per
  branch piece + an AABB midphase cull (`e757aceb`) bounded detection.
- **Still open on that branch** (status.md): worst tick 29 ms when the
  crown lands (budget 5 ms); one piece-by-piece test staging failure
  (rolling crown leaves reach — a staging problem, assertions unchanged).
  This ADR does not claim those solved; the tasks gate on them.

## Prior work

Survey sources: `docs/research/unified-matter-prior-work.md` (fetched
source-by-source, 2026-12-10) and ADR-0047's timber survey, re-verified
against primary docs for Blast/Teardown/BeamNG on 2026-12-13.

| Source | What it does | For Creëer |
|---|---|---|
| **NVIDIA Blast ExtStress** (PhysX docs, fetched 2026-12-13) | Support graph over pre-fractured chunks; iterative force spreading over bonds with **independent tension/compression/shear limits**; needs a zero-mass (fixed) node; cost linearly ∝ `maxSolverIterationsPerFrame`; impact damage by adding impulse to nearest node — "breaking in a weak place instead of the place of contact". | **Taken (shape).** Our compound pieces + bonds are the same graph with runtime CSG cells instead of pre-fracture, cohesive `t_peak/g_c` instead of chunk health, and the implicit FEA/plastic block instead of relaxation where a section rule exists. Fixed iteration/order discipline is our determinism knob. |
| **Teardown** (modding docs, fetched 2026-12-13) | True voxels; face-adjacency connectivity ("touching only at edges/corners will fall apart"); material hardness tiers × tool table decides what breaks. | **Adapted connectivity only.** Island-split on severed bonds is the same idea at cell-face precision. Voxels and tier tables rejected (ADR-0046: 3 mm kerfs, 18 mm planks; LAWS 2/5). |
| **Noita** | 2-D falling-sand pixels + Box2D bodies; per-pixel HP consumed by explosion energy, durability gate per material; static matter has no collapse rule. | **Rejected.** HP counters are exactly the fake LAWS 5 forbids; random fire direction is non-deterministic. |
| **Besiege** | Player-built block machines; joined rigid parts break at assembly joints. | **Concept only** (research doc: thresholds unverified). "Joined rigid parts" is our compound; breakage must come from bond law data, not per-block constants. |
| **BeamNG.drive JBeam** (docs fetched 2026-12-13) | Node-beam soft body; `beamDeform` = force for permanent set, `beamStrength` = force to break; core at 2000 updates/s; vendor warns stiff beams explode; deterministic mode admitted incomplete. | **Taken semantics** (two thresholds = cohesive peak then softening, already ADR-0059's shape). Runtime rejected for server solids; Creëer's implicit FEA already covers slender members deterministically (ADR-0004). |
| **Structural-FEA bridge games** (Poly Bridge class) and **Space Engineers/KSP-class joint breaking** | Members sized/coloured by solver stress, break past a limit; Unity-style `Joint.breakForce/breakTorque` breaks on solver joint force. | **Class surveyed, nothing imported.** Confirms the shape the in-tree FEA already implements (stress → yield/break). Per-joint reaction breaking is the minimal form of our hinge/branch bond release. |
| **Peridynamics** (Silling & Askari 2005) | Nonlocal bonds in horizon δ break at critical stretch `s₀ ∝ √(G_c/(Eδ))`; bond-based form fixes ν = 1/4 in 3-D. | **Rejected as runtime** (research §3.5: wood `c≈5.1 km/s`, 5 cm points ⇒ ~1700 substeps per 16.7 ms tick `[derived]`; ν-locking fights anisotropy). Offline calibration only. |
| **Bonded-particle DEM** (Potyondy & Cundall 2004) | Parallel bonds break in tension/shear; macro {E, UCS, tensile, ν} by iterative micro-calibration. | **Rejected as runtime** (same CFL wall, µs steps at cm resolution; micro-state replication unaffordable). Calibration reference for `t_peak/g_c` data. |
| **Real-time tet-FEM fracture** (Parker & O'Brien 2009) | Corotational tet-FEM, macro-element splitting for detail. | **Rejected** (research §3.7: f32 stiffness, random-order fracture, splitting disabled, ~2400 tets on a 2009 quad-core). |
| **Cohesive-zone fracture** (Needleman 1987; Anderson, *Fracture Mechanics*; Benzeggagh–Kenane mixed-mode) | Traction rises to peak `t⁰`, softens; `G_c = ∫t dδ`; process zone `E·G_c/(t⁰)²` must span the discretisation. | **Taken.** `Bond{t_peak, g_c}` is this pair per face (ADR-0059); law validator already bounds the process zone to cell scale. |
| **Wood orthotropy** (Wood Handbook FPL-GTR-282 §5; EN 338/Eurocode 5) | Hankinson strength at grain angle; tension ⊥/∥ ≈ 1/28, E₉₀/E₀ ≈ 1/30 (C24); CoV 16–34 %. | **Taken** (ADR-0056 laws; per-bond scatter CoV 0.25 in ADR-0059). |
| **Timber hinge engineering** (Foderi et al. 2026, *Forests*; Lyons, Sessions & Wimer 2012; Gullberg; Nagao & Yamada — via ADR-0047) | Hinge width ≈ D/10 governs holding moment, back-cut height governs flexibility; hinge yields then flows, guiding the fall; asymmetric hinge deflects the fall. | **Taken as validation anchors** (ADR-0047: hinge ~D/10 at 2° lean crosses 8.3 %). Post-yield rotation/creak remains deferred (`docs/future-improvements.md`, ADR-0047 Limits). |
| **Root anchorage / windthrow** (Lundström et al. 2007; Peltola 1996; Gardiner et al., ForestGALES — via ADR-0047) | Trees fail by stem breakage *or* by rotating the root-soil plate; resistive moment of the plate vs overturning moment about the basal edge. | **Adapted viewpoint.** Base-station utilisation is the same balance with wood-law resistance at the stem foot; soil-plate resistance is **not** modelled (no soil data) — recorded as a limit below, with a test invariant that the stem section governs first for shipped species. |
| **Leonardo/Eloy area preservation; pipe model** (Eloy 2011; Shinozaki et al. 1964) | Stem section below a fork = sum above; foliage ∝ sapwood area feeding it. | **Kept** — already the skeleton generator's branch allocation (ADR-0031), now also the branch-solid mass solve basis. |
| **Sutherland–Hodgman half-space clipping** (1974; Ericson, *RTCD* §8.3) | Exact convex clip in O(V+E), deterministic f64. | **Kept** — the cell engine; severance planes are clips of the played solid (branch experiment), never rebuilds from summaries. |

## Decision

### D1. One representation: a compound of solid pieces, bonded

A physical thing that moves rigidly until a bond severs is a **compound**:
one root entity, one physics body, and N pieces. Each piece is an ordinary
`SolidBody` (own cells, material, grain, revision, heat) posed in the root
piece's frame. A single solid is a compound of one piece — every existing
solid, built part solid and loose piece is already that. No new matter
kind appears.

```rust
// server registry (persisted/replicated shapes stay sim-owned)
Solids {
    bodies: BTreeMap<EntityId, SolidBody>,        // every piece, root or not
    piece_pose: BTreeMap<EntityId, (EntityId /*root*/, DVec3, DQuat)>,
    bonds: Vec<CompoundBond>,                      // bonds between pieces / to ground
    ...
}
struct CompoundBond { bond: Bond,        // sim Bond, Body ends = piece entity ids
                      joint: Option<usize> } // physics joint mirroring it (hinge bonds)
```

- **Physics body per compound.** Mass, centre and inertia are the exact
  sum over pieces (`mass_properties` per piece + parallel axis) plus
  carried foliage point masses on bonds. Shapes are every piece's hulls
  transformed into the body frame, budgeted **per piece** (≤2 hulls/piece
  at birth — the branch's measured bound — merged by the existing
  minimum-bloat rule within a piece, never across pieces). One body means
  one sleep island: bonded pieces cannot phantom-spin apart because there
  are no joints between them (the branch's disproved design).
- **Pose truth.** A piece's pose in the root frame is stored truth
  (save/net, D6): the same relative pose on client and server, composed
  with the root body's world pose. Recentring a piece (commit) rewrites
  its pose and its cells together, as `recenter` already does for singles.
- **Bonds between pieces are sim `Bond`s** with `BondEnd::Body(piece_id)`,
  stored on the root's record (server registry in play, save section on
  disk). `Bond` gains, trailing in the codec (version-gated, save+1):
  `a_at: DVec3, b_at: DVec3` (anchor point at each end, in that end's
  solid-local frame, m — internal bonds use their centroid), `carried_kg:
  f64` (mass riding the bond, e.g. foliage on a branch bond; laid as
  `Bulk` of the bond's material at sever, split by wood mass when a piece
  severs mid-piece), `drag_area: f64` (m² of aerodynamic reference area
  carried, for wind load; foliage share from species crown data at
  materialise). Internal (cell–cell) bonds derive the new fields as
  centroid/0/0.
- **Root bonds** (`Body(stem) – Ground`): one per root-ring cell face at
  the base, area = that face's area (Σ = base disc area), normal along
  grain, `t_peak/g_c` from the law at that angle. Enforced by anchoring
  the compound body (clamped support at its node; hulls collide and are
  aimed at like any body). The base station is priced by the structural
  tick like every other station (D3); severing the root ring unanchors
  the compound (it tips as one piece — soil-plate resistance not
  modelled, Limits).
- **Node bonds** (`Body(stem cell) – Body(branch piece)`): area = branch
  base disc (π·r_base², r from the branch solid's base slice), anchors at
  the branch base centre and the stem surface point. Foliage kg and drag
  area ride the bond.
- **Hinge bond** (created at severance, D3): one bond between the stump
  piece cell above the sever plane and the upper piece's cell below it:
  area = remaining ligament area at the failing section (from
  `slice_section` polygons at the sever), centroid = hinge pivot from
  `CrossSection::hinge`, normal = grain. While intact it is mirrored by
  exactly one physics `Hinge` joint at the pivot (axis across the fall
  way); the joint *is* the bond's physics enforcement, and bond severity
  is measured on the ligament section (D3), never on joint reaction
  forces alone.
- **Internal bonds** keep deriving from shared faces (ADR-0059), now also
  across a sever plane's two faces when a compound splits: fragments own
  their cells and their slice of external bonds (the bond follows the
  fragment containing its anchor cell — the commit remap the branch
  proved for node bonds).

A tree is then: stem piece (born from skeleton rings, full height) +
one branch piece per primary branch + root bonds + node bonds, in one
compound, anchored. The stump after severance is the lower fragment of
the stem piece, still in the rooted compound. Nothing anywhere asks
whether a piece is a stem, branch or part (LAWS 7); names in code are
poses, stations and bonds.

### D2. One contact chain for every blow and every matter

`strikes::blow` ends in one server handler for every target; powered
contacts emit the same `Contact` into the same handler. Dispatch is by
**registry membership only** (which stored record the struck entity has),
never by material, tool or activity:

```
strike on entity ──► resolve piece (root/piece/part-solid/plain solid)
                 ──► Contact{profile, hardness, friction, aim_dir, edge_dir, energy, impulse}
                 ──► apply_contact(piece_solid, law, hit, contact)   // sim, one planner
                 ──► post-commit hooks, driven by the cut geometry:
                       · removed matter laid (chips/flake/grit/bark by
                         what the cut removed and its surfaces)
                       · wear charged (one Archard law, D2d)
                       · binding load from removed volume
                       · built part: re-slice FEA sections, sever spent element
                       · compound: remap bonds, drop grips on severed holders,
                         split compound at severed bonds (D1)
                       · rooted piece: mark dirty for the structural tick (D3)
```

Specific deletions folded into this chain:

- **(a) Outcome labels.** `WorkKind` is deleted from `WorkOutcome`.
  Sizing returns the `SolidCut` (a swept tool volume — geometry, not an
  activity); hooks key on the cut variant, the hit surface and the
  removed cells. Chip splitting-off (`chip_out`) runs on **any** wedge
  groove whose fracture budget (`law.g_split`) pays for the split, not
  only when sizing labelled the outcome `Notch`. Notes to the player
  describe what is seen (pieces lay, a strip came off) from the geometry.
- **(b) Edge orientation from the held thing.** `LockedHead` keeps
  identity locked at swing start (entity, profile, hardness, material —
  ADR-0055/W3-4) and gains the head piece's edge axis **in the piece
  frame**. At the blow, `edge_dir` is that axis under the locked entity's
  pose then — the same "follow the body" rule `Aim::Body` already applies
  to the aim point. Rolling the held tool (existing Roll action, Z /
  Q+wheel) therefore turns the edge physically. `blade_turned` map,
  `Command::TurnBlade`, its save field (`save/people.rs`) and the client
  toggle are deleted (protocol +1). Fallback when the head has no edge
  (blunt/point/toothed): edge across the drive, as today on groove walls.
- **(c) Continuous grain response.** Sizing no longer flips cleave at
  `grain_align > 0.72`. Bite resistance interpolates between
  across/with-grain by `(edge·grain)²`; the wedge-vs-split choice compares
  energies from the law (wedge crushing `σ(θ)` by Hankinson at the drive
  angle vs split advance `G_split` per new area) and takes the cheaper
  failure mode the energy actually pays for. A 44° and a 46° blow remove
  smoothly near-equal matter (test). ADR-0048 depth pins for spruce/steel
  are preserved where crushing governs (calibration constants stay in
  `work/calibration.rs`, labelled process fits).
- **(d) One wear law.** `apply_contact`'s inline wear and `sim::dig`'s
  wear become one function (`energy × K / hardness`, K stated once as a
  process constant, dig's abrasive factor folded in as the caller's
  documented multiplier where ground abrasion genuinely differs). One
  head striking wood or ground wears by one law.
- **(e) Built members are a hook, not a pre-emption.** `strike_built_member`
  is deleted as a strike path; its re-slice/sever work becomes the
  post-commit hook for part solids (sections from `slice_section`,
  sever at zero ligament by the existing `crosswise_gap` + `cut_at`
  machinery). Machine blows on built structures therefore work for the
  first time (today `ensure_solid` refuses anchored structures, so a saw
  on a built beam does nothing). The spent-ligament ε stays only as the
  shared sliver-volume rule (ARCH §1.1g, `MIN_CELL_VOL`-derived), not a
  strength: material failure under load is the FEA utilisation on the
  shrunk section, as W3-10 established.
- **(f) Powered = hand.** `mech_saw::powered_contact` routes through the
  same handler (no hand-only `by` gate): saw/cam emit `Contact`s from
  blade power / hammer impulse, crowned compounds included (the
  `has_kept_branches` refusal dies). Head material and tooth pitch come
  from the mech part's spec data (new `MechKind::Saw` fields; the
  `HEAD_STEEL` constant and `pitch: 0.0` die). The cam head is the hammer
  part's own solid/sections, not a spherical assumption.
- **(g) Peel and bind are contacts.** `Command::Strip` (bare, no
  geometry) dies: peeling the held piece is a `Strike` aimed at the held
  piece along its length — the existing graze-on-bark sizing peels it,
  the strip laid from the hit surface's material (`bark_material` from
  the law row, already validated at load since the packs addendum).
  `Command::Bind`/`BindLying` die as outcome commands: binding is the
  existing timed joining queue parameterised by a contact (point,
  direction, bast taken from a pocket by mass) — compatibility from the
  two solids' laws and geometry overlap, as fastening already does.
  (Queue mechanics/wait times stay W3-14's; this change removes the
  *protocol* split and the form/material-class gates in `making.rs`.)

### D3. Gravity and bonds decide: the structural tick, wired

Every tick, after blows fall, each **dirty** rooted compound runs the
structural tick. Pure pricing stays in sim (`structural_severances`,
mechanism unchanged); the server supplies loads computed from the actual
pieces — this is what replaces `Tree::load_at`'s analytic integrals:

- **Stem stations.** Weight above a station = Σ stem-piece cell masses
  above the plane + branch pieces whose anchor is above it + their
  `carried_kg`. Line of action = the same mass-weighted centre, in
  stem-piece coordinates, with gravity turned into that frame by the
  body's pose (lean/bow are in the geometry, not added terms). Wind:
  per branch bond, `F = ½·ρ_air·drag_area·|v|v` at the branch centre;
  moments about the station shift the line of action (the algebra
  `load_at` used, with piece data instead of species tables).
- **Severance.** Utilisation ≥ 1 at a station severs that ring's bonds
  tension-side first (existing order: traction/`t_peak` desc, bond id).
  The handler then severs the *played stem solid* at that station (plane
  slab through the failing section, inclined toward the fall way — the
  branch's measured mechanism, notch preserved on both faces), creates
  the hinge bond + joint (D1), splits the compound into stump compound
  (rooted) and upper compound (free, on the hinge), and re-parents each
  branch piece to the fragment containing its anchor. No blow is
  involved: a pre-cut stem severs in the tick (test), wind alone severs
  (ADR-0047 cases re-pointed), a carried/fastened load severs.
- **Hinge release by load.** Each tick a hinged pair is priced: the
  ligament section is the stump piece's slice at the sever plane
  (revision-cached); utilisation is the plastic block under the upper
  compound's weight acting at its centre of mass (plus wind on its
  bonds, plus any fastened load). ≥ 1 severs the hinge bond and removes
  the joint; the upper compound falls free from the pose the joint held.
  There is no angle constant: rotation is bounded by butt/stump contact
  geometry while the bond holds, and by the load balance when it tears.
- **Branch junctions.** A node bond's load is its piece's free-body
  balance: `m·(a − g)` less contact forces on the piece's own hulls
  (`world` supports), moment about the anchor; stress
  `σ = |F|/A + |M|/W` at the base slice (`A`, `W` from `slice_section`
  at the anchor plane) against law `f_m_par`. Because rigid pieces do
  not flex, an impact spike reads as sustained fibre load for one tick;
  severance therefore needs the overload **sustained** (damage ticker:
  ticks over stress, threshold stated in the bond record as a process
  constant with its measurement — the branch measured instant severance
  tearing 98 % of bonds on landing; sustained severance is the recorded
  compromise until branch flex exists, Limits).
- **Dirty gating (the budget).** A compound ticks only when: a blow
  landed on it, a bond severed, a fastening changed, its revision moved,
  or wind changed by more than a stated ε since its last tick. Untouched
  rooted compounds never tick. A virgin-capacity pre-check (per-station
  resisting moments computed once at materialise from the recipe slice)
  skips slicing when the applied moment cannot reach the weakest
  station's virgin resistance. Far trees windfall-deferred: recipes
  beyond materialisation range are not ticked (recorded limit, as
  ADR-0059 already notes).

### D4. Materialisation: recipes until touched, one transform everywhere

Standing trees stay recipes (cell records, paced 4/tick as today) until a
player or awake body comes within the existing neighbourhoods (12 m
player / 4 m awake, `trees.rs:20-21`). Materialising builds the compound
(D1) from the skeleton at the **`leaned_stem_turn` pose as the root pose**
— the one transform render, aim, collision and strike already share, so
the lean law-4 mismatch (audit row 13) dies by construction. Trunk
statics (`lay_trunks`, `trunk_shapes`, `world.statics` tail) are deleted;
collision is the compound body's hulls. Dematerialising an untouched
compound (revision 0, all bonds intact, nothing fastened, beyond range)
returns it to its recipe and drops caches (rule d) — the `Standing`
record survives only as generator input/cache, never as a second truth.
Terrain edits under a base re-pose untouched compounds (existing
`remake_edited_cells` timing), as statics were re-laid.

### D5. Wire and save

- **Network (protocol +1 per deleting task; lead renumbers clashes).**
  `Kind::Solid` gains the piece list: `SolidEntity{ spec, pieces:
  Vec<SolidPiece{spec, pose, revision}>, matter }` where `spec` is the
  root piece's. `SolidCut` messages gain a piece id. A revision gap on
  any piece → whole compound resend (`WantSolid(root)` already exists).
  `Target` is unchanged (root id + world point; the server resolves the
  piece by raycast — the client never addresses pieces). `Strike` gains
  `look: DVec3` for **every** target (today only the tree command carries
  it; the rooted cast needs the drive azimuth, body blows keep their
  shoulder-plane way). Deleted: `Kind::Tree`/`TreePart`, `TreeCut` +
  `ServerMessage::Trees`, `Command::StrikeTree`/`StrikeLoose` (loose
  scatter lays born solids at spawn, so a blow lands directly),
  `Command::TurnBlade`, `Command::Strip`, `Command::Bind`/`BindLying`.
  A standing tree replicates as its anchored compound; far-forest
  instancing stays a render optimisation over recipe data, suppressed
  per tree by a forest key (`key: u64` trailing on `SolidSpec`,
  version-gated; 0 = none) so client and server agree which trees are
  materialised. Materialisation payload (measured in the task bench):
  stem rings + ≤~120 branch recipes ≈ tens of KB once per tree, near a
  player only; per-cut messages ~10² B.
- **Save (save +1 per format task).** `SOLI` gains compounds: root spec
  (with `key`), piece specs + poses, compound bonds (sim `Bond` codec).
  `TREE` loses `cuts`/`bucks`/`limbing` fields at the legacy-delete task;
  `felled`/`parts`/`hinged` become migration inputs only (below).
  Built part solids (v24) and heat (v26) layouts are untouched.
- **Migration lives in one place** (LAWS 12): `sim/src/save/solids.rs`
  (+ server `persist` restore calling it). Pre-change saves load as:
  carved stems from their `SOLI` standing specs become stem pieces
  (rooted compound, branches born from the grown tree at the saved pose);
  pre-`SOLI` saves replay their `TREE` cut summary **once, at load**, into
  wedges on the skeleton stem at the played depth (the pinned replay in
  `save/solids.rs:164`, moved not rewritten — ADR-0048 pin: ~240 mm
  played must not replay as ~33 mm); felled `Part` bodies become born
  compounds from their saved pose (`kept()` branches only — branches
  already off were laid as items in their day); saved hinges recreate
  hinge bond + joint with pivot at the cut-plane centre (documented
  approximation); in-progress buck/limb counters had no geometry and are
  dropped (documented loss — their volume was never removed from any
  saved solid). Orphan `WRLD` hull bodies with no record anywhere keep
  today's documented loss; geometry is never fabricated. Every fixture
  version loads (v1–current), with a new fixture in the bump commit.

### D6. Performance budget (worst server tick 5 ms; crowns sleep)

| Path | Budget mechanism |
|---|---|
| Untouched forest | Recipes only: 0 bodies, 0 ticks. Materialisation paced (`CELLS_PER_TICK = 4`, existing neighbourhoods). |
| Compound in play | 1 physics body per compound (no joint groups between pieces); ≤2 hulls/piece; severance cache keyed by piece revisions (branch measured trees scope 212.8 → 0.2 ms/tick with cache). AABB cull in detect only if the GS-6 bench shows the need (branch added one; salvage requires its own physics tests). |
| Structural tick | Dirty-gated + virgin-capacity pre-check (D3). Reference cost (ADR-0059): full sweep 0.08–0.2 ms per stem, ×48-cell bonds+tick 0.45 ms worst measured — per dirty compound per blow, not per tree per tick. |
| Sleep | Compound = one body sleeps whole; hinged pair = 2-body joint group. Anchor: crown-rest bench (branch pattern) asleep ≤2 s after rest. |
| Gates | `--play-bench fell` worst tick ≤5 ms (dev machine, plan.md §Phase B.4), lumberjack scene green, 200-tree stand step test within budget. The branch's open 29 ms landing tick is a GS-7 gate, not a claim. |

Numbers above are budgets to measure in the tasks, not results. Any task
that misses its gate stops and records the measurement in its ADR
addendum; the gate does not move (plan.md principle 4).

### D7. Made-up-material acceptance (LAWS 2)

The law-2 test pack (`tests/packs/law2/invented`: invented wood, stone,
species) must, with **no code change**: grow a rooted compound that
stands, is struck, severs in the tick under its own eccentric load alone,
hinges and falls toward the load; lose a branch piece by a blow at its
base with foliage laid; carry a built member of the invented wood that
re-slices and fails by utilisation; peel its stated bast material; and be
cut by the powered saw. Plus one grainless invented solid bonded to the
ground severs under an eccentric carried load (no wood branch anywhere).
Existing law-2 tests (`sim/src/law2_tests{,2}.rs`) are extended, not
weakened.

### Deletion list (audit rows → symbols, all in the tasks file)

Groups A+B union rows: **1, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 17,
19 (hinge part), 21 (hand/machine split), 34, 44**, plus the enablers the
audit names (7, 8, 49). Every symbol below must be **gone**, with its
banned-words allowlist line, by the task named in
`docs/plans/generic-solids-tasks.md`:

- Standing scenery path: `Standing` as runtime truth, `lay_trunks{,_now}`,
  `trunk_shapes`, `Tree::trunk_collision`, `Solids.standing`,
  `spawn::standing_stem_solid` (runtime copy), `struck_stem_top`,
  `clear_of_trunks` (row 49), `Aim::Tree`, `strike_tree`,
  `contact_standing_tree`, `Trees.{cuts,felled,log,hinged,trunks}` ledgers.
- Fall invention: `fell()` hinge creation, `release_hinges`,
  `chop::OPENING` (migration keeps its own pinned literal in
  `save/solids.rs`), `JointKind::Hinge{range:None}` world anchor.
- Crowned silo: `try_limb_or_buck_crowned`, `crown_kerf`,
  `replace_tree_part`, `part_body`, `Trees.{parts,bucks,limbing}`,
  `sim::trees::Part` runtime, `part_hull`/`notched_hull`, `cut_order`
  prescribed order, `has_kept_branches`, saw crown refusal.
- Legacy cut model: `trees::Cut`, `trees::chop::{chopped,notch_volume,
  depth_of,angle_between}` runtime sizing, `trees::section::{Section,
  Notch}` as decision path, `Tree::{load_at,at_cut,self_weight,
  wind_on_crown,bow_factor}` as decision paths, analytic mass integrals
  as decision paths (`stem_exact`/`above` survive only as generator and
  test oracles), `spawn::notch_tree` Cut fabrication (staging re-done by
  real `SolidCut::Wedge` blows), server copy of the stem replay.
- Wire/save splits: `Kind::Tree`, `TreePart`, `TreeCut`, `ServerMessage::
  Trees`, `Command::StrikeTree`, `Command::StrikeLoose`,
  `Command::TurnBlade`, `Command::Strip`, `Command::Bind`,
  `Command::BindLying`, `blade_turned` (map, save field, client toggle).
- Contact splits: `WorkKind`, hand-only pre-emptions in `work_body`,
  `strike_built_member` as a path, `ensure_solid` promotion (born-solid
  everywhere: scatter, take-out and pieces carry solids from birth),
  grainless⇒stone sizing proxy where it classifies behaviour (audit row
  18 is Group C; only the compound/handler-facing part is in scope here —
  brittle-vs-ductile from law fields is GS-4's energy comparison), second
  wear law, `HEAD_STEEL`/`pitch: 0.0` powered inventions, `making::strip`
  form gates.
- Fastening-to-world: `Structure::fix_to` tree path in `tree_joints.rs`,
  fixed 0.3 m tree side, `let_go_of_tree` height rule (replaced by bond
  following at severance).

Out of scope (named so the deletion claim is honest): audit **row 35**
(wedge-angle clamps — Group C neighbour; the sizing task keeps ADR-0048
pins), rows 10/18/20/22–33/36–43/45–48/50–61 except where listed above
(Groups C/D/E own them; banned-word burn-down beyond the symbols above is
Group E, GS-14 only verifies this ADR's lines are gone).

## Measured and rejected

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| One physics body + rigid ball joint per branch (W3-7 original) | Branch: 156-body locked crown p50 25–27 ms/tick, worst >1 s landing, never asleep; phantom spin at zero cone angle (TGS velocity constraint degenerates), fix then reverted when compound replaced joints. | **Rejected** — compound one-body (D1) instead. |
| Sever the fall by rebuilding stump/butt from the `Cut` summary | Branch: ledger +2.42 kg on a 615 kg tree (replayed wedges ≠ played grooves). | **Rejected** — sever the played solid at the failing section (D3). |
| Branch junction strength = axial Hankinson tension πr²·t(θ) | Branch: 151 of 155 bonds tore on landing. A junction is a cantilever in bending. | **Rejected** — junction priced in bending at its base slice (D3). |
| Instantaneous junction severance on impact spike | Branch: ~98 % of bonds tore on the landing spike. | **Rejected for junctions** — sustained-overload ticker (recorded compromise, D3). Stem sections keep instantaneous plastic-block severance (ADR-0047 validated). |
| Hinge released past fixed `OPENING` (45°) | Branch: notch closing at 31° hung hinge+butt contact forever, creeping 0.011 m/s, never sleeping; load-based release tore at 9.7° (5.7→41 MPa). | **Rejected** — hinge bond priced by ligament utilisation (D3). |
| Peridynamics / bonded-particle runtime matter | CFL ~1700 substeps/tick at 5 cm wood `[derived, research §3.5]`; ν-locking; micro-state replication fatal at 256 kbit/s. | **Rejected** (offline calibration only). |
| Voxel/SDF discrete solids; tet-FEM runtime fracture | ADR-0046/research §4: Nyquist vs 3 mm kerfs; f32/random-order/disabled splitting (Parker & O'Brien). | **Rejected** (already ADR-0046; restated for completeness). |
| HP counters / tier tables / support scalars (Noita, Teardown tiers, Valheim) | Counters, not stress (research §2); Valheim's own docs disclaim realism. | **Rejected as laws.** |
| Tick every rooted solid every tick | ADR-0059: 200 stems × 0.08–0.2 ms = 16–39 ms/tick. | **Rejected** — dirty-gated + virgin pre-check (D3/D6). |
| Lowering TGS iteration caps for a heavy crown (branch experiment) | Bought speed by loosening convergence. | **Rejected** (LAWS 11; branch recorded the same). |

## Validation (acceptance gates for the tasks; this ADR claims no results)

Each task in `docs/plans/generic-solids-tasks.md` names its tests; the
row-level proofs are: mass ledgers to 1e-9 kg (solids+chips+foliage =
tree mass) at every severance; section utilisation numbers unchanged
from ADR-0047 pins on the same seeds (8.3 % hinge at 2° lean, 10 m/s wind
backwards, steel-axe blow counts in ADR-0048 bands); sever-in-tick with
no blow (pre-cut stem, wind-only, back-lean); hinge tears by load before
45°; branch severance lays exactly its `carried_kg`; built-member
utilisation failure under proof load (W3-10 test, re-pointed through the
one handler); save migration identity (played depth replays to 1e-9 m;
all fixture versions load); made-up-material suite (D7); determinism
(same inputs → identical save bytes; client/server cells bit-identical
after 200 blows); benches `fell`/`knap`/bridge + crown-rest sleep bench
within D6 budgets. `cargo xtask fast` green at each task's end (or the
identical pre-existing reds, proven on the base — never loosened).

## Cost

Design-stage estimate, to be replaced by task measurements: net deletion
of the silos above is roughly −2 500 production lines against +1 800 for
the compound registry, tick wiring, bond codec/save fields and hooks
(the branch's W3-7 alone measured +334 production with its registry —
most of which this design reuses in re-based form). Runtime cost is
budgeted in D6; the only new per-tick work is dirty-compound ticks
(≈0.1 ms each) and one body per rooted tree in place of static shapes.

## Limits

Each also lands in `docs/future-improvements.md` under its area:

- **Uprooting soil plate not modelled.** Root bonds carry wood-law
  strength at the stem foot; real windthrow often fails the root-soil
  plate first (Lundström). Shipped species keep a test invariant that
  the stem section governs before the base station; soil data is future
  work (ADR-0047 already records this).
- **Hinge post-yield life** (creak, lean-in, tear-out along the grain;
  Foderi's back-cut-height flexibility) — ADR-0047 limit, unchanged. The
  hinge bond is binary (intact/severed) as in ADR-0059; cohesive
  softening (`damage` between 0 and 1) is future work.
- **Branches are rigid.** No flex, no crown drag dynamics beyond the
  bond drag area; junction severance uses the sustained-overload ticker
  (D3) precisely because flex is absent.
- **Far windfall deferred.** Unmaterialised recipes are not ticked;
  a far tree weakened by wind stands until approached (D3/D4).
- **Foliage has no individual collision** (mass + drag on bonds only) —
  accepted ARCHITECTURE §6 Q3; branch *wood* now collides (row 14 dies).
- **Chunky/slender FEA boundary unchanged** (ARCH §1.5/§6 Q1); compounds
  are rigid-body assemblies, built structures stay FEA with part solids.
- **Audit rows outside A+B remain** (notably row 35 wedge clamps, row 18
  grainless proxy beyond GS-4's handler part, Group C/D/E items). The
  known-breach table in `LAWS.md` is updated by the lead as rows land.

## Addendum: GS-1 born-solid constructor verification (2026-12-15)

GS-1 (task in `docs/plans/generic-solids-tasks.md`) audited the constructors
the compound paths build on against the analytic oracles, on the tree as
merged (W3-7 landed in `c588349a`, after this ADR was written). Outcome:
**no constructor change** — the gaps were test coverage and stale quoted
bands, both now pinned. No tick path changed (constructors run at birth
only); no save/protocol change.

### Step-0 audit: plan vs in-tree reality

| GS-1 step | In-tree reality at audit |
|---|---|
| `stem_solid(from, to, material)` | Present, `trees/felled.rs:90`: ends + every skeleton ring height + 0.6 m grid, radii `surface_radius(z)` (floored 0.008 m), pith from `pith_points_at` aligned to those rings. Consumers: fall extension (`world/felling.rs`), save restore (`trees_save.rs`). |
| `branch_solid(species, node, branch, material) -> Option<(SolidBody, base, turn, base_radius)>` | Present, `trees/felled.rs:137`: order-2 skeleton tube (record-order flat index) scaled by `instance_scale`, branch-local frame (+z base→tip chord), one uniform radius factor solving frustum volume·ρ = `branch.wood`; chord fallback when no tube. Consumer: crown birth (`world/felling.rs`). |
| `stem_solid_rings` | Present, `trees/stem_profile.rs:44` (skeleton heights only; the 0.6 m grid lives in `stem_solid`). |
| `pith_points_at` helper | Already exists, `trees/stem_profile.rs:88`, `pub(crate)`, used by `stem_solid` — necessary: `stem_pith_points` samples skeleton heights only and cannot align pith to the 0.6 m ring grid. Kept `pub(crate)` (all consumers are sim-internal); GS-9 full-height birth goes through `stem_solid(0, H)`, whose pith alignment the tests pin. No dead code added. |
| One `STEM_SIDES` owner | Verified single owner: the only definition is `solid/mod.rs:57` (`pub const STEM_SIDES: u8 = 20`); every caller in sim and server imports it (`trees/felled.rs`, `save/solids.rs`, server `solids.rs`/`spawn.rs`/`building_part_solid.rs`). Literal `sides: 20` in two test fixtures (`trees/tests_skeleton.rs`) are values, not a second owner. No change. |
| Named stem-mass test | Was missing. Added (below). |
| Branch band pin | Was unpinned (factor quoted only in prose). Added per-species bands (below). |

Pre-existing tests covered the branch solve for 2 species × 1 tree and the
stem rings for 1 species × 1 tree. Both now sweep every shipped species ×
9 dbh sizes across each range × both archetypes (seeds 8 = archetype 0,
9 = archetype 1; variant = band × `seed & 1`), 72 trees.

### Measured bands (2026-12-15, today's skeleton)

Stem solid mass / analytic `stem_exact` mass, spans (0, H), (0.6, H),
(0.3H, 0.7H) — measured extremes, then the widened band pinned in
`born_stem_solid_carries_the_analytic_mass_within_its_stated_band`
(widening 0.02 absolute, >40× the measured ring-grid discretisation
deviation of ≤4.1e-4 relative against a 1 cm-step integral of the same
profile; rounded outward):

| Species | Measured | Pinned band |
|---|---|---|
| spruce | [0.991, 1.077] | [0.97, 1.10] |
| pine | [0.972, 1.062] | [0.95, 1.08] |
| birch | [0.968, 1.046] | [0.95, 1.07] |
| oak | [0.984, 1.210] | [0.96, 1.23] |

The ADR-0046 addendum's "0.97–1.07×" does not reproduce for full spans and
is superseded for those spans by the table above (the `felled.rs` doc
comment now says so). It was quoted in the extension-above-the-promoted-top
context; on today's skeleton, spans above the flare zone (2 m..H) read
[0.968, 1.011] for every species. The full-span excess is the drawn root
collar, which the flareless power-taper oracle omits and the solid must
carry (LAWS 4): worst case oak dbh 0.90 m reads 1.210 full-span, of which
span 0..2 m reads 2.00 (`surface_radius(0)` = 0.890 m vs analytic 0.470 m;
oak `root_flare` 1.78 over `flare_height` 1.95 m) and carries 97% of the
excess, while 2 m..H reads 1.009. Ring radii equal `surface_radius(z)`
exactly (floored at 0.008 m at the tip stub), centres on `centreline_at`.

Branch radius-solve factor (tube/allocation = 1/factor²), measured →
pinned in `born_branch_solids_carry_allocated_wood_and_drawn_taper`
(widened 3% outward for dbh between grid nodes):

| Species | Measured factor | Pinned band | Tube/allocation |
|---|---|---|---|
| spruce | [0.939, 1.813] | [0.91, 1.87] | [0.30, 1.13] |
| pine | [0.995, 1.791] | [0.96, 1.85] | [0.31, 1.01] |
| birch | [0.636, 0.983] | [0.62, 1.02] | [1.03, 2.47] |
| oak | [0.703, 0.929] | [0.68, 0.96] | [1.16, 2.02] |

Global today: factor [0.636, 1.813], tube/allocation [0.304, 2.472] —
the W3-7 quote (0.63–1.72 / 0.33–2.49) holds at the birch end; spruce and
pine archetype tubes run thinner against allocation than measured on the
branch (factor to 1.81). Exactness over the sweep: branch mass error
≤2.0e-14 relative (asserted <1e-9), per-ring taper ratio error ≤3.6e-16
(asserted <1e-9, every ring now, not only tip/base), record↔tube base
pairing ≤1.3e-14 m, solid/record/allocation ledgers ≤1.4e-15 relative
(asserted <1e-9). No `None`, no chord fallback, no dropped (folded-back)
nodes, and the smallest solved ring radius was 0.0021 m — the 1e-6 m clip
in the solve never binds on the shipped pack.

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Pin full-span stem ratio to the quoted 0.97–1.07× | Oak full span measures 1.210×; decomposition shows 97% of the excess is span 0..2 m (ratio 2.00, drawn flare collar), 2 m..H reads 1.009× | **Rejected** — per-species measured bands pinned instead; the oracle (`stem_exact`) is flareless by definition, the solid carries the drawn shape |
| `stem_solid` span beyond the tree height | Rings past H repeat the clamped centreline end at the 0.008 m floor and their cells drop at build; today's callers clamp (`to.min(height)`) | **Recorded limit** (contract documented in `felled.rs`; GS-9 must call `(0, H)`) — `docs/future-improvements.md` |

### Limits (GS-1)

- `stem_solid(from, to)` requires `from < to ≤ height`; out-of-contract
  spans degrade silently at build (see table). Callers clamp today.
- Tip floor 0.008 m: the last ring(s) stand at the floor where
  `surface_radius` falls below it; mass effect ≈0.02 kg, inside every band.
- Bands pin the shipped pack's species (a new species fails the band
  lookup until measured; the test names the method). Invented-material
  trees (law-2 pack) get no band — constructors carry no species constants,
  and their exactness asserts (mass/taper/ledger) are species-independent.
## Addendum: one outcome, one wear law (2026-12-15, GS-2; audit rows 17, 44)

D2(a) and D2(d) landed as designed, with one calibration choice the
measurements below forced.

**Outcome labels deleted.** `sizing::plan` returns `SolidCut` only;
`WorkKind` and `WorkOutcome.kind` are deleted (the outcome keeps the
cut, changed flag, removed volume, wear and chip cuts). Chip release
(`chip_out::release`) now runs after any applied `SolidCut::Wedge`
whose change moved matter; inside, it still pays for the split from
the blow's fracture share against `law.g_split` × split area — the
gate moved from the label to the geometry, the arithmetic did not
move. Server hooks key on the applied cut and the surface it leaves,
never a label, at every caller (hand on a body, hand on a standing
stem, hand on a built member, powered saw/cam):

| Applied cut | Matter laid |
|---|---|
| `SolidCut::Peel` | bark strip(s) of the hit law's `bark_material` (hand callers; a powered profile reaching Peel — the saw cannot, sizing returns its kerf first) |
| `SolidCut::Plane { surface: Flaked }` | a flake solid of the removed volume where the law's grain holds its margin, else grit bulk |
| anything else removing matter | bulk chips/sawdust of the workpiece material |

Player notes describe what is seen, from the same keying: pieces
lying apart (piece count ≥ 2 after commit), the groove deepening, a
split running along the grain, the kerf deepening, a hole running
into it, a bark strip coming off, a flake coming off, grit. The
built-member "cut through" note is unchanged (tests pin it; it
already names seen geometry). Compound piece resolution and the
`commit_solid(piece_id, …)` call in `work_body` are untouched
(W3-7/GS-2 re-baseline honoured); `strike_built_member` remains the
pre-emption GS-5 will convert, only its peel test changed key.
`mech_saw` had no kind reader; its powered path gains the peel arm
above so a powered peel would lay bark like a hand peel. Reachability
(round-1 minor 4, correcting the first draft's "any caller, powered
included"): the saw's Toothed profile returns its kerf in sizing
before the peel branch, so the arm is unreachable for the saw; only a
powered profile that does reach Peel (e.g. a blunt cam travelling
tangentially on bark) can take it — code-reviewed, not bench-proven.

**One wear law.** `solid::work::head_wear(energy_j, hardness_pa,
multiplier)` is the only wear formula: wear = K · multiplier ·
energy / hardness (m³; Archard 1953) — pure Archard on the hardness
it is given. K is stated once, `HEAD_WEAR_K = 1e-3` in
`solid/work/calibration.rs` (ratified by the trees lead 2026-12-15,
round 1) — the former inline wood coefficient
(`energy × 1e-12 / hardness_GPa`), so both paths' wear is unchanged
within floating-point reassociation (≤ a few ulp; pinned to 1e-12
relative in the tests). Digging passes its abrasive multiplier
explicit (`dig::wear`: its former calibrated coefficient 3e-3 over K,
i.e. a rate of 3.0, × fraction-weighted mineral abrasion × excavation
specific energy / 100 MPa) and its *raw* head hardness, so every
digging number — soft heads included — keeps its former rate. The
former severing path's 0.1 GPa hardness floor is not in the law: it
lives at the `apply_contact` call site only
(`SEVERING_MIN_HARDNESS_PA`), preserving the severing path's former
soft-head numbers (round-1 blocker correction, below). At multiplier
1.0 the same head and energy wear identically on wood and ground,
and at a shipped ground's multiplier the law and the former dig
formula agree (`one_wear_law_for_wood_and_ground`, incl. its granite
leg, to 1e-12 relative).

**Measured and rejected.**

| Proposal | Measurement | Verdict |
|---|---|---|
| K = digging's 3e-3 for both paths (multiplier = abrasion × excavation/REFERENCE) | Wood wear triples: the pinned built-board severance moved 5 → 6 axe blows (`an_axe_cuts_a_built_board_through_by_geometry`, 0.048 m seen) and the crowned-disc staging broke (`a_spinning_disc_does_not_promote…`) — edge dullness feeds back through `worn_tip` | **Rejected** (ratified by the trees lead 2026-12-15, round 1). That is a calibration change (ADR-0048 pins must not move in GS-2); K = 1e-3 ratified and digging's 3e-3 folded into its multiplier instead, above. |
| 0.1 GPa hardness floor inside `head_wear` (first GS-2 draft) | Soft digging heads re-rated silently: 60 MPa maul wear at 0.6×, 24 MPa at 0.24× the former raw-hardness rate (`soft_digging_heads_keep_the_former_raw_hardness_rate` failed on that draft: 4.5e-9 vs 7.5e-9 m³ at 100 J) — the old dig formula had no floor | **Rejected** (round-1 blocker). The floor is the severing path's former rule only: moved to the `apply_contact` call site (`SEVERING_MIN_HARDNESS_PA`); digging passes raw hardness, severing keeps its floor (`soft_severing_head_keeps_the_former_wear_floor`, 35 MPa: 2.41e-9 m³ = former `E·1e-12/max(H/1e9,0.1)`). |
| Keep `WorkOutcome` but drop only the enum (labelled struct) | — | Rejected: the label was the problem (LAWS 7); sizing returning the cut alone is the smaller honest API. |

**Validation.** New: `a_wedge_groove_releases_its_chip_by_its_fracture_budget`
(same groove via two edge lengths, energies scaled by engaged
length: depth 0.0102 m both, chip split 0.080 m, need 16.0 J of the
108 J fracture budget, removed volumes and final volumes equal to
1e-9 relative), `one_wear_law_for_wood_and_ground` (incl. its
shipped-granite leg: e_s 2.0e8 J/m³, abrasive 0.9094, dig wear
2.192e-10 m³ at 241 J on steel = former dig formula = `head_wear` at
the same multiplier, 1e-12 relative),
`soft_digging_heads_keep_the_former_raw_hardness_rate` (60 MPa:
7.5e-9 m³ and 24 MPa: 1.875e-8 m³ at 100 J, raw-hardness rates) and
`soft_severing_head_keeps_the_former_wear_floor`. Every existing
pin was re-pointed from `kind` to the cut variant/surface it denoted
with its numbers untouched (ADR-0048 depths: steel 241 J spruce
0.0153 m, oak 0.011 m; stone/steel ratio 7.13; chip spans; law-2
invented-material cases; no expectation edited). No save/protocol
change: `WorkKind`/`WorkOutcome` appear in no codec (grep-verified
at step 0).

**Limits.** K remains one process constant for every head/workpiece
pair (per-material Archard data is Group C's, audit row 44's open
half) and `dig`'s rate factor 3.0 remains its calibrated ground
abrasion fold — both recorded in `docs/future-improvements.md`.
Powered contacts still lay grit/sawdust bulk where a hand blow on
rock lays a flake solid (GS-13's powered finishes own that form).

## Addendum: edge direction from the held pose (2026-12-15, GS-3; audit row 11)

D2(b) landed as designed, with the step-0 audit forcing one choice the
brief left open: where a head piece's edge direction in piece frame is
owned. **It was owned nowhere.** `Edge` (`sim/src/items.rs`) carries
angle/length/radius only; `Form` carries extents; `Assembly::head()`
returns the piece without its part turn; no caller derived an edge
direction from shape data. The conventions that do exist are the
assembly frame's ("haft along +x, the head's edge towards +y",
`items/assembly.rs`), `bind_split`'s head turn (longest axis across the
haft), the catalogue recipes' head blocks (`tools.rs`: x along the
haft, y the blade's extension, z its thickness — the model bounds'
haft/extension/thickness axes in the same order), and the carry plan
turn (`facing_frame * rotY(-90°)`: entity x = facing, y = up, z =
sideways in world). Against those, the locked axis is the **haft axis**
(entity +x): a blade's cutting edge runs along its haft (the edge arc's
mid-tangent is haft-parallel, as the axe model's bounds lay out), so
the piece axis locked is the one its part turn carries onto +x, folded
back through that turn. In the at-side carry the haft points where the
body faces — across the grain of standing stems, lying logs and laid
boards alike, the notch every pin was played from. Turning the held
tool a quarter turn about up (the Turn action's yaw) lays the haft,
and with it the edge, along the grain: a cleave. Rolling about the
haft itself leaves the edge line where it was, as it should — the
brief's "Roll changes the cleave" wording does not survive this
geometry, and the deviation is flagged here and in the task report
for the lead: no new action is needed either way, since Turn (yaw)
already orients what is held. No-edge heads (Blunt/Toothed/Auger
profiles, and a locked entity whose body is gone at the blow) keep
the former across-grain fallbacks verbatim at all three callers.

**Derivation.** `LockedHead` gains `edge_axis_piece: DVec3` (unit,
entity frame; zero = no wedge edge), captured by `lock_head` from the
held item's head part (`Item::Made`: the swinging head part's form and
turn; `Item::Piece`: its form as-is, the body frame being the piece
frame). Identity stays locked exactly as W3-4 had it
(entity/profile/hardness/material at swing start); only the pose
follows, read at the blow by `locked_edge_world` under the locked
entity's node orientation — the same follow-the-body rule `Aim::Body`
applies to its aim point. `contact_work`, `contact_standing` and
`strike_built_member` convert that world vector into the workpiece
frame (the existing `turn.conjugate()` pattern, resp. the member
frame axes) and pass it to the untouched sizing projection. One
derivation per blow; no per-tick work (the brief's perf budget).

**Deletions (same branch).** `Solids.blade_turned` + `set_blade_turned`
+ `blade_turned()`; the `Command::TurnBlade` server arm;
`Command::TurnBlade` + tag 31 in `creeer_net` (refused as unknown at
the new protocol); `SavedPerson.blade_turned` and the server save-tree
funnel that carried it (`saved_people`/`restore_people`/`player_name`
blob); client `Action::TurnBlade` + its TABLE row + Y binding, the
wheel's Turn Blade sector (7 sectors now, divisor by sector count),
both toggle sites (`planet_act`, `hud`), and `SolidView.blade_turned`.
Net production change is negative in every crate touched except the
locked-head derivation itself.

**Save/protocol.** Save **31 → 32**: `PEOP` loses the trailing blade
byte; versions 18..31 read and discard it (the `hurt` gate is literal
`>= 18` as before, the byte gate `< 32`), so pre-32 saves load with
hurt exactly as saved. Decoded fixture references renewed and
byte-verified section by section: version stamp 31 → 32 only, every
section body byte-identical (the fixtures carry no `PEOP` persons, so
no blade byte existed to drop). Protocol **54 → 55**: tag 31 is an
unknown command at 55 (codec test pins it).

**LAWS 6 — player-action-list change (flagged for the lead).** No new
action; one removed: Turn Blade (Y key and the wheel sector). What is
held is thereafter oriented only by the pre-existing holding actions
(Turn with the mouse — yaw about up is what lays the haft along the
grain — Roll about its length, Slide) — the edge follows that pose
physically, which is the whole point of the change. A
settings file naming `turn_blade` loads by the existing
unknown-action path (pinned by the bindings tests, unchanged).

**Validation.** New:
`yawing_the_held_axe_a_quarter_turn_cleaves_where_the_unyawed_blow_notches` (renamed in round 1, below)
(player Strike on a side-face log point, hands steered through the
swing: haft across the grain → groove note, CutWood only,
4.646e-6 m³; haft turned onto the grain → split note, Split faces,
2.782e-4 m³ — the ~60× is the ADR-0048 integrals at this incidence:
fresh-surface energy quartered by cos²θ for the wedge's crushing
integral vs G_split-priced reach for the cleave, pinned in the test),
`a_mid_swing_swap_still_changes_no_head` (turned strike, axe swapped
for a stone during the raise: still Split faces, removed volume
inside the pinned 0.4–2.5 band of the turned control — the dropped
axe pitches about the horizontal axis across its haft during the
raise, tilting the edge toward vertical but inside the cleave
alignment; identity, not pose, is what locked), codec tag-31 refusal
at protocol 55, and the two `PEOP` version tests (pre-32 bytes load
their hurt; v32 round-trips, exactly one byte per person shorter).
Re-pointed with **every numeric assertion kept**:
`a_clean_log_cleaves_along_grain_into_two_solid_halves` (haft turned
onto the grain through every swing's waits — still ≥2 bodies) and
`a_turned_blade_splits_a_board_along_its_grain_without_severing_it`
(first notch from the natural carry, turned blows with the haft on
the grain — kerf band 1.1–1.3e-4 m³ and both clearing assertions
unchanged). The flag was also the implicit input to every natural-
carry strike pin, so where the full gate measured a moved number the
staging was re-derived from the pose with the number kept, comments
saying so: the built-board trio now steers the haft across the grain
in `axe_blow` (5-blow severance, utilisation 0.08 → 6.0 and the
save/load notch identity all reproduced), and the crown stem loop
steers haft-across at the stem through every blow (ledger still
1e-9). Unchanged and green: the W3-4 swap proof (within its 1%
band), the standing-notch replay pin (the standing handler's cast
drive is horizontal, so the haft-parallel edge projects out and the
sizing fallback the handler always had keeps the notch geometry),
made-axe, wear and lumberjack suites. Tests were written first and
watched failing on the tip (both turns notched alike under the flag;
tag 31 decoded; v32 wrote the byte).

**Measured and rejected.**

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Edge axis = the head form's thinnest axis (the wedge's opening axis; first GS-3 draft, committed and gated) | Full gate failed 7 tests: in the beside-the-log/board stances the carry's sideways (thinnest) axis *is* the grain, so natural blows cleave instead of notch — board notch depth stalled at 10.172 mm on blow 2 (`an_axe_cuts_a_built_board_through_by_geometry`), the crown stem never came in two in 200 blows, lumberjack's bucks never severed. On the log test it also measured inverted (carry 2.779e-4 m³ split, quarter-roll 4.646e-6 m³ groove) | **Rejected by measurement** — haft axis instead (above); the thinnest axis is the one carry axis across a *standing* stem's grain only |
| Edge axis = blade extension (piece y; the assembly doc's "+y towards the edge") | In the carry plan turn entity y is world up for every stance: standing stems (grain up) would cleave on every natural blow in place of the pinned notch depths — derived from `facing_frame * rotY(-90°)` against the plan turn | **Rejected** by derivation against the standing pins (not implemented) |
| Staging the turned pose as a blind quarter-yaw from the natural carry | Measured diagonal carry: haft·grain −0.769 natural, −0.640 after +90° yaw (probe in the roll test) — both cleave-side of the sizing threshold (2.779e-4 / 2.788e-4 m³, both "a split runs along the grain"), because the spawn facing sits ~40° to the grain in these stances | **Rejected as staging** — tests steer the haft onto its target direction (across for notch pins, along for cleave pins), which is the pose itself, not a counted turn |
| Lock the world edge vector at swing start (audit row 11's first wording) | A tool rolled during the raise would keep the old edge — the brief's pose-at-blow rule (and `Aim::Body`'s) is the physical one | **Rejected** — piece-frame axis locked, pose read at the blow |

**Limits.** No piece states its edge direction as data: the haft axis
is the assembly/model convention, not the margin's measured dihedral
(audit row 42's open half) — recorded in `docs/future-improvements.md`.
The server held pose at the blow is
the steered/carried pose (the swing's drawn arc remains client-side,
as it was for every W3-4 lock; the standing-cast azimuth limit is
fix-aim's row there). A locked entity gone by the blow falls back to
across-grain, so a consumed tool's last blow notches rather than
cleaves — degenerate by construction, never a wrong-gear blow.

### Round-1 fixes (2026-12-15, review VERDICT: FIX FIRST)

- **Action wheel (blocker, LAWS 4).** Deleting the eighth sector left
  the draw stepping `TAU/8` while hover divided by 7 (offset `TAU/16`):
  drawn wedges spanned 315° and labels drifted up to ~39° off hover by
  sector 6, so clicking a drawn wedge fired a different choice. One
  pure `sector_step()` (`TAU / SECTORS.len()`) now drives both paths,
  hover offset `TAU / (2·sectors)`; `drawn_wedges_match_the_hover_sectors`
  pins every drawn midpoint and both boundaries to their hover sector
  (failed on the tip: 0.7853982 vs 0.8975979 rad).
- **Standing fallback restored at the caller (minor 4).** A derived
  edge parallel to the standing cast's `drive_dir` projected to nothing
  in sizing, which substituted `any_orthonormal_vector()` — an
  azimuth-fragile arbitrary direction. `contact_standing` now takes
  its existing `horiz` across-grain fallback itself when the projected
  derived edge degenerates (length ≤ 1e-9, edge ∥ drive); sizing is
  untouched (GS-4's). Pinned by
  `a_standing_blow_with_the_haft_along_the_drive_keeps_the_across_grain_fallback`:
  haft snapped exactly onto the stem-local drive (diagonal stance —
  at the square-east azimuth glam's arbitrary pick coincides with
  `horiz`, measured) removes bit-identical matter to the zero-axis
  fallback blow (6.229419779790746e-6 m³; unfixed it removed
  1.3837224179635843e-5 m³).
- **`edge_axis_of` simplified (minor 3).** The part turn cancelled
  (`turn · turn.conjugate() · X == X`): the body is now the direct
  haft-axis return, docstring stating the convention plainly (made
  frame haft is +x; form not consulted; a Y-form piece also gets +X —
  the Limit above). Signature kept; every pin passes unchanged.
- **Test-name honesty (minor 2).** The roll test is renamed
  `yawing_the_held_axe_a_quarter_turn_cleaves_where_the_unyawed_blow_notches`
  and its staging commented as the yaw it is; no assertion changed.
- **Lead decision recorded:** the haft-axis/yaw derivation replacing
  the briefed Roll/thinnest-axis mechanism is accepted by the trees
  lead (thinnest variant failed 7 gate tests, measured above; rolling
  about the haft leaves the edge line invariant, so the Turn yaw is
  the operative rotation for the edge·grain pricing). Save 32 /
  protocol 55 renumbering against `g3` is the merge seam's, not this
  branch's.

### Round-2 fixes (2026-12-15, merge-gate interaction)

Merging `g3` (GS-4 continuous sizing `49d8f654`, fix-physics-core
ray/hull `adbb3891`) into this branch turned the merge gate red on
exactly two tests that pass on each parent alone — a three-way
interaction (GS-3 pose-derived edge × GS-4 continuous pricing ×
ray/hull settling), not a mis-merge. Conflicts resolved as unions
(both behaviours kept); VERSION/PROTOCOL_VERSION took the higher
numbers (save 33, protocol 57 — GS-3's PEOP drop collides with marks'
32; the seam renumbers to next-free, and the `PEOP` gate stays the
literal `< 32` discard). Decoded fixtures needed no renewal (no PEOP
persons in any fixture; writer's skip for the decode-refused v7
fixture restored after the auto-merge dropped it).

- `a_made_axe_cuts_a_felled_stem_through_and_holds_together`: every
  landed blow glanced (`normal_cos` 0.4286 < crit 0.4673, edge·grain
  0.187, bark — lead-measured; on both parents the same staging lands
  square, 0.9998/0.9917). GS-3's standing-edge change alters the
  felling outcome, the stem settles differently under the new
  ray/hull physics, and the test's per-blow aim (upper-outward face,
  avatar re-put only beyond 2 m) grazes. Staging only, assertions
  unchanged: haft steered across the stem's grain (the round-1
  pattern) and the aim cast squarely from her shoulder line each
  blow, held through the swing. Progress asserts, ledger and counts
  all pass unchanged.
- `a_mid_swing_swap_still_changes_no_head`: control 1.761928e-4 m³,
  swapped 6.240415e-5 m³ (ratio 0.354, band 0.4–2.5) — the dropped
  axe's pitch during the raise changed under the new hull physics,
  and GS-4's continuous pricing makes cleave volume angle-sensitive
  where the old flip was not. Staging only, band unchanged: the
  dropped axe's orientation is pinned to the staged turn (spin
  zeroed) through the raise, so the volume reflects the locked
  head's presentation as the test intends. Swapped now
  2.764081e-4 m³ (ratio 1.57; the fully-held staged cleave measures
  2.782e-4 m³ in the yaw test — agreement to 0.6%).

No production change in round 2; `sizing.rs` untouched. If the lead
judges the made-axe presentation itself wrong in production (a
relaxed diagonal carry grazing a settled stem is real), that is a
playtest question, not a staging artefact — recorded here, not fixed
here.
## Addendum: GS-4 continuous grain-angle sizing (2026-12-15; audit row 34)

D2(c) landed as designed. `sizing::plan` no longer flips cleave at a fixed
grain angle: bite interpolates with edge angle, wedge crushing resistance
is the workpiece law's Hankinson compression at the drive angle, and
wedge-vs-split is priced per blow from the workpiece law's own numbers.
No save/protocol change; the `plan()` signature (edge as a `DVec3`) is
unchanged. Deleted: `cleave_orientation` (the `grain_align > 0.72`
threshold) and the `end_grain_strike` 0.75 gate -- end grain enters
through the σ(θ)/G terms below, not a branch.

### Step 0: the tip measured (241 J steel axe, 30 cm log, square blow)

Edge turned in the plane across the drive, angle from the grain (Z):

| Case | 0° | 45° | 90° |
|---|---|---|---|
| Spruce on tip | split, half-reach 0.6592 m, removed 4.418e-4 m³ | wedge, depth 0.0153 m, removed 5.177e-6 m³ | wedge, depth 0.0153 m, removed 3.661e-6 m³ |
| Oak on tip | split, half-reach 0.5493 m, removed 4.045e-4 m³ | wedge, depth 0.0111 m, removed 1.994e-6 m³ | wedge, depth 0.0111 m, removed 1.410e-6 m³ |

The flip sits between 43° (spruce split, 4.418e-4 m³) and 44° (wedge,
5.270e-6 m³): an 84× removed-volume step at acos(0.72) = 43.95°.
**Finding:** the brief's nominal 44°/46° pair does not straddle that
threshold -- cos44° = 0.719 already wedges on the tip (44°/46° removed
5.270e-6/5.089e-6 m³, 3.5% apart). The continuity test therefore keeps
the brief's name but strikes at 43°/45°, the pair that actually
straddles the tip's threshold; its ε = 0.15 of the mean removed volume
is set from this measurement (tip step 195% of mean; wedge-side
variation across 44–46° on the tip ~2% per degree).

### The continuous law (no new constants)

- **Bite:** `bite(θ) = BITE_ACROSS + (BITE_WITH_GRAIN − BITE_ACROSS)·(edge·grain)²`
  -- the two ADR-0048 process fits stay, labelled, as the lerp endpoints
  (bit-identical at 0°/90°). The fresh-surface glance gate is unchanged
  apart from reading this bite.
- **Wedge crushing:** the existing wedge integral with
  `σ(θ) = SEVER_PRESSURE_RATIO · Hankinson(f_c_par, f_c_perp, n_c, θ_drive)`,
  θ_drive the drive angle to the grain and n_c the law's compression
  Hankinson exponent (index 1). A 90° drive reads `f_c_perp` as before;
  an end-grain drive reads `f_c_par`, which is how end grain prices the
  wedge out without a gate.
- **Split advance:** the existing cleave pricing with two law/geometry
  factors, both dimensionless and parameter-free:
  (i) the mode-I share `o²`, `o = |across_edge · cleave_normal|` -- the
  wedge faces separate along `across_edge`, the crack plane (grain +
  drive) opens along its normal, and released energy goes as that
  projection squared (G ∝ K²; `o = |edge·grain|/sin(drive, grain)` away
  from the degenerate parallel case, where the fallback plane is the
  opening plane itself so `o = 1`);
  (ii) `G_eff` lerping `g_split → g_cross` by `(across_edge·grain)²`,
  the bond law's lerp (`bonds.rs`) with the opening direction as the
  crack normal -- opening across the fibres splits between them,
  opening along them tears them. Crack area is then
  `A = FRACTURE_SHARE · E_useful · o² / G_eff`, reach `A / split_width`
  exactly as before.
- **Mode choice:** severance progress bought by this blow -- wedge depth
  over the solid's span along the drive vs split reach over its span
  along the grain (both spans from the solid's own bounds). The larger
  progress executes; the glance gate above is the "neither pays" case,
  exactly as before, and both candidates tend to zero with the energy
  (no minimum depth or reach).

### Measured after (same sweep)

Endpoints are unchanged to the printed precision -- spruce 90° depth
0.0153 m and 0° half-reach 0.6592 m, oak 0.0111 m / 0.5493 m -- and no
ADR-0048 pin moved: the 45° spruce notch test, the steel/stone/dull
ratios, penetration bands and played blow counts all pass unedited.

| Spruce, edge from grain | 0° | 20° | 30° | 35° | 40° | 43° | 45° | 90° |
|---|---|---|---|---|---|---|---|---|
| Removed (m³) | 4.418e-4 | 8.414e-5 | 3.734e-5 | 2.603e-5 | wedge 5.695e-6 | 5.367e-6 | 5.177e-6 | 3.661e-6 |

Split removed volume now declines smoothly with angle instead of
holding flat to a cliff; the priced crossover for both spruce and oak
on this geometry falls between 35° and 40°. At 43°/45° both blows wedge
and remove within 3.6% (|Δ|/mean), against the tip's 195% step across
the same pair. Angled drives price through σ(θ) as designed (e.g. a
20°-from-normal spruce blow: Hankinson compression at a 70° drive is
2.01 MPa vs the across value 1.8 MPa, depth ratio 0.889 of square --
inside the existing 0.8–0.97 band, which passes unedited).

**Invented law decides its own mode**
(`invented_wood_cleaves_by_its_own_energies`, law-2 pack): at 30° from
the grain with a 95 J blow the pack invented law splits (split progress
0.037 of grain span vs wedge 0.019 of drive span); cloning only
`g_split ×20` wedges, and cloning only `f_c_perp /9` wedges -- same
geometry, edge, friction and energy throughout, so the mode is read
from the workpiece law alone.

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Price by removed volume (more matter per blow wins) | With `G_eff` alone the spruce split at 90° still "removes" 1.44e-5 m³ (kerf × area at g_cross) against the wedge's 3.66e-6 m³, breaking the 90° endpoint pin; with the `o²` factor added it splits at 45° (1.4e-5 vs 5.2e-6 m³), breaking the ADR-0048 45° notch pin | **Rejected** -- severance-progress pricing instead (preserves every pin; the thin kerf slab's volume is not the split's effect) |
| `G_eff` from the crack-plane normal only (bond lerp on `cleave_normal`) | The split plane always contains the grain, so this is `g_split` at every angle: no pricing dependence on edge angle at all once the wedge σ(θ) is in | **Rejected** -- the opening direction is what the fibres resist |
| Keep a fixed angle threshold but move it | Any fixed cut in a continuous response recreates the step somewhere | **Rejected** (the row-34 finding itself) |

**Limits (GS-4).** The outcome is still one binary `SolidCut`, so at the
priced crossover the kind switches and removed volume steps by the
ratio of the two geometries' sizes there -- measured ~4× for spruce at
~37° on the 30 cm log (split ~2.2e-5 m³ vs wedge ~5.8e-6 m³), against
the tip's 84× at 43.95°, and the split side now reaches that point
continuously. A hybrid cut (notch with a priced split running ahead of
it, beyond today's post-commit chip release) is recorded in
`docs/future-improvements.md`. The `o²/G_eff` split pricing is a
process model built from law data and geometry, not a measured
mixed-mode fracture law (a Benzeggagh–Kenane law would need per-law
mixed-mode data that no pack states). The unchanged `sizing.rs:56`
hardness gate (`hardness_pa < 0.75·law.hardness`, auger branch) is a
different gate and was not touched.

## Addendum: GS-7 bond fields + generic pricing (2026-12-15)

Prior work adapted, nothing invented: elastic fibre stress
`σ = |F|/A + |M|/W` with `W = I/c` is the textbook bending formula
(Timoshenko, strength of materials) already carried by `CrossSection`'s
exact slice integrals (`section.rs`); the hinge price is ADR-0047's
plastic block exactly as `structural_severances` calls it
(`bonds_tick.rs`); the compound load mirrors `Tree::load_at` /
`wind_on_crown` (`trees.rs:142,160`) term for term, with piece lists in
place of species integrals. Wind constants are those files' own
(`G = 9.80665` m/s², `AIR = 1.2` kg/m³, `CROWN_DRAG = 0.35`), restated
in `bonds_load.rs` with the same values because sim modules do not
share them today; mirroring `wind_on_crown`, `drag_area` (m²) replaces
its species outline area, so `F = ½·AIR·C_d·drag_area·|wind|²` along
the wind across the axis, and the line of action shifts by
`F·h/weight` for a drag centre `h` above the station.

**Bond fields.** `Bond` trails `a_at`, `b_at` (body-local anchor points
per end, m), `carried_kg` (kg riding the bond) and `drag_area` (m²) in
the codec. Internal derivation and every hand-built site set anchors at
the centroid and masses at zero, so no derived bond changes value.
Save **33** / protocol **56**: `Bond::decode` gates the trailing fields
on `r.version() >= 33` (standalone bytes read `u32::MAX` and always
carry them); pre-33 SOLI bytes decode anchors at the centroid and zeros
— the internal-derivation defaults, never fabricated carried load.
Decoded save references were renewed by the prescribed writer and
byte-verified against the parent: every reference differs only at byte
8 (version 32 → 33), except `v20`/`v21` (the fixtures carrying one
external bond), which also grow by exactly 64 bytes — one bond's
trailing `2×DVec3 + 2×f64`. Four tests asserting `VERSION == 32` now
assert 33; that is the bump's own stamp, no expected physics moved.

**Pricing (`solid/bonds_load.rs`, all pure, no allocation).**
`junction_utilisation(law, slice, anchor, force_n, moment_nm)` prices
elastic `σ` against `law.f_m_par`. `I` transfers to the anchor by
parallel axis (`J_anchor = J_centroid + A·d·dᵀ`); a scalar moment has
no bending axis, so the weakest principal direction about the anchor
prices it (`W = I_min/c`, `c` the farthest vertex along that gradient).
For a disc this is exact at any anchor on the axis of symmetry tested:
`A = πr²`, `W = πr³/4`, pinned to 1e-9 relative at pure force and pure
moment on an analytic disc section (a faceted stem slice differs at
O(1/n²) and cannot state a circle to 1e-9). `hinge_utilisation(law,
slice, anchor, weight_n, load_at)` returns the plastic utilisation and
`(pivot, way)` body-local, the same call `structural_severances` makes
per station; the anchor is the slice reference point (translation in
the plane cancels). `compound_load(masses, carried, drags, station,
axis, wind)` returns `(weight_n, load_at)` above a station: weight
`Σm·g` over pieces plus per-bond `carried_kg` at their anchors, gravity
line through the mass centre, wind shift as above. Lean/bow/crown
asymmetry stay out — in a compound they are piece geometry.

**Plan correction (`twin_laws_bracket_the_hinge`).** The tasks file
says doubling `f_m_par` halves hinge utilisation. For the mandated
plastic wrapper that is not so: the compression plateau (`f_c_par`)
still prices its share, so doubling `f_m_par` alone only lowers the
utilisation (measured ratio 0.82 in the test's bending-dominated regime
— 1% of the crushing resultant — by direct disc-segment integration).
Doubling both plateaus the block reads does halve it there (the block
is homogeneous in `(f_t, f_c)` in the pure-bending limit; measured
ratio 0.50 within 2%). The test pins all three relations; no expected
value of any existing test changed.

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Price the junction moment about the centroidal `I`, anchor only shifting the line | An offset anchor's moment stresses fibres about the anchor; ignoring the transfer understates `I` on the far side | **Rejected** — parallel-axis transfer is one line of the same tensor |
| Mean/polar `I` for the scalar moment | No bending axis exists to average over; a disc hides the error, a blade section would not | **Rejected** — weakest principal direction is the honest scalar price |
| Collapse carried mass into piece masses at the call site | GS-6's caller would re-derive "which mass rides which bond" per piece; the bond record already states it | **Rejected** — `carried` is an explicit input, priced at the bond anchor |
| Exact resultant reduction (gravity + wind vectors, moment-solved line) | `structural_severances` prices an axial resultant along the grain axis; `Tree::load_at`'s shift algebra is the proven in-tree form and the equivalence test pins it | **Rejected** for this slice — transverse gravity is recorded below |

**Limits (GS-7).** Guards, stated: zero force and moment price 0 at any
slice; a positive load on a zero-area slice (or non-positive `f_m_par`)
prices `+∞`, mirroring the plastic block, never NaN. `compound_load`
assumes the gravity line runs parallel to `axis` (the `load_at`
algebra): a compound leaned in the world frame must be handed its
resultant in the axis frame by the GS-6/GS-10 caller, and wind along
the axis does no bending here, as in `wind_on_crown`. Both deferrals
are rows in `docs/future-improvements.md`. `Tree::load_at` is untouched
and still live paths (dies in GS-11); nothing server-side calls the new
functions yet — GS-6/GS-10 are their first callers.

## Addendum: peel and bind as contacts (2026-12-15, GS-14; audit row 12)

D2(g) landed as designed. **Prior work, adapted not invented:** the graze
peel is the existing tangential-work sizing (`solid/work/sizing.rs` step
4: a graze `|aim·normal| < 0.42` on a `Bark` face lifts `law.bark_thickness`
scaled by tangential work over `law.bark_separation`, ADR-0048's integrals
— the drawknife/spud stroke of the hand-work packs, `data/` research
g3-hand-lumber §1.1); the laid strip is the hit law row's `bark_material`
(already load-validated against a Wood row), laid by the GS-2 bark laying
with mass whole. The binding is ADR-0030/G2.3's split-haft assembly
(`bind_split`: wraps of strip strength × friction, plus across-grain
bearing of a wedged head — the Ötzi axe's forked haft) entered through
ADR-0033's timed joining queue at the catalogue lashing's own seconds
(`bast_lashing`, `data/fasteners.ron`: 8.0 s). Nothing new was modelled:
the queue, the assembly and the peel all pre-existed; only the outcome
commands and form gates around them died.

**Player-action list change (flagged for lead acceptance, GS-3 precedent).**
LAWS law 6's list shrinks: the client's `Strip` (X) and `Bind` (B) actions
are deleted with their rows and prompts. Peeling is now `Use` (Strike)
aimed along the held piece — braced, crosshair on the branch in hand,
click: the blow's shoulder-plane way grazes its bark. Binding is `Fasten`
(J) with a lashing aimed at the head while the haft is in the hands. The
effects are the same; the keys that named outcomes are gone. Countersign
requested at review, as GS-3's TurnBlade deletion was.

**Contact shapes.** Peel: `Command::Strike{target = held entity, point on
its tapped side}`; no new command, no look field — the blow's way is the
shoulder-plane way every strike carries, and a point square to that way on
the piece's surface grazes (the test computes that point from the held
pose; a player finds it by aiming at the branch's side). Removed bark
cells are laid as the species' bast beside the branch (the GS-2 laying);
the player picks strips into a pocket to wind with — nothing is pocketed
by magic, as the old Strip did. Bind: `Command::Fasten{target = head,
fastener = a lashing}` (or unnamed, where no fastening contact stands)
while a haft is in the hands enters `Work::Bind` in the one timed queue:
`UnderWay.at` is the contact point on the head, `BindContact` (keyed by
the same player, entered and removed with the queue entry) carries the
haft, the head (body or lying loose id), the contact direction (the haft's
long axis under its pose) and the bast mass reserved from the pockets.
Seam, honestly: the brief said `UnderWay` parameterised by the contact;
its point already rides there, and direction/bast ride alongside because
`world/unbuilding.rs` (GS-5's file this row must not touch) constructs
`UnderWay` literals — adding fields there is GS-5's seam to sequence, not
this row's. At due time the winding consumes whole pocket bast pieces of
the reserved material until the reserved mass is met, merges them at
their own section into one strip of exactly their mass, and calls
`bind_split`; refusals at begin and due name geometry and law only
(metres of winding against the joint's wrap, kilograms of bast gone).

**Gates re-derived, no form kinds.** `making::strip` (the Rod-form peel
with its 6 mm floor and species transmutation to spruce bast) is deleted:
peel depth is the hit law's bark thickness, strip material the hit law's
`bark_material`, and a peeled patch has no bark cells left — the
repeated-strip farming guard of the bug-hunt audit is geometry, pinned
by a second graze at the same patch removing 0 kg. `SHORTEST_HAFT`
(0.25 m) and `is_strip` (a block 10× wider than thin) are deleted:
`bind_split` reads haft length/diameter, head extents and strip
length/section from the pieces' actual extents (`wrap_around`), whatever
their forms — a rod haft's middle extent is its diameter, bit-identical
for rods, so every existing hold number is unchanged. A bast piece is
recognised by law (some row names it `bark_material`), never by name or
shape. The one discrimination left is contact geometry, stated as such:
where parts *touch* at the aimed point the generic queue fastens them to
structures (a timber head touching its neighbour is a structure joint,
not a tool binding); a binding contact stands where no fastening contact
does — the aimed head touches nothing to fasten to. Held solids read as
pieces by mass and shape (`entity_piece`), so a branch promoted by its
own peel strike stays holdable, swingable and bindable as a haft.

**Protocol 60, save unchanged (35).** Tags 20/21/23 decode-error as
unknown (pinned beside GS-3's tag-31 test pattern). The queue is
transient as it was (nothing saved; in-progress work is lost on load, as
fastenings already were). No save version bump: no serialised shape
changed — verified by the full gate below with fixtures untouched.

**Measured.** Peel of a held spruce branch (r 20 mm, 0.7 m, 800 kg/m³) by
the graze strike: 1.089×10⁻⁴ m³ removed, 0.0871 kg of `spruce_bast` laid,
ledger drift 0.0 to 4 species swept (spruce/pine/birch/oak each laying
its own bast, kept + laid = branch mass to <1×10⁻⁹ kg). Sim graze: depth
= the law's 8 mm at full tangential work; second graze at the patch
removes nothing. Bind: begun at a Fasten contact it is *not* instant —
still a haft at +30 ticks, made at the lashing's 8.0 s (480 ticks); hold
>1 kN on the test geometry and held its own blow into granite; refusals
measured in metres ("winds 0.17 m … two turns (0.29 m) would hold").
The *toolmaking* play scene (knap → peel by strike → pick bast → bind by
fastening → dig) makes 4 tools with 48 blows; its worst-tick work gate
passes unmodified at the scene's existing 151-iteration pin, and the
full server suite passes (347 tests, 42 ignored as on the base).

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Keep a Strip key re-pointed to send Strike at the held piece | The brief's goal is losing the outcome keys; `Use` aimed at the held piece already strikes it (braced), so a second key would name the outcome again | **Rejected** — Strike/Fasten are the only contacts, as D2(g) says |
| Bind only where haft physically touches head in the world | The held haft is steered by mouse in play; requiring world touch makes the step unstageable in the scene and tests without held-part steering, and the old Bind never required it. Overlap is priced where it decides the hold: head across haft end, wraps from extents | **Rejected for this row** — recorded as a limit below |
| Add contact fields to `UnderWay` | `unbuilding.rs` (GS-5-owned, off-limits here) constructs it literally; `BindContact` keyed by player carries direction/bast beside `UnderWay.at` | **Deferred to the GS-5 seam**, stated above |
| Pocket the peeled bast automatically (old Strip behaviour) | The graze laying is GS-2's, in GS-5-adjacent `contact_work` laying; auto-pocketing would magic mass past the player's hands. The player picks strips up, as with any laid thing | **Rejected** — pick up is the pocket path |

**Limits (GS-14).** (1) A timber head *touching* its haft fastens as a
structure joint, not a tool binding (the touching discrimination above);
binding a wooden mallet head onto a haft by contact is future work.
(2) The contact direction is the haft form's long axis under the held
pose — exact for rods, best-effort for lump pieces derived from promoted
solids (no datum states a lump haft's axis). (3) A held branch promoted
to a solid by peeling reads in the inventory as its `piece_of` lump
(word from shape), mass and grip exact, word imperfect. (4) Bind-queued
bodies are shielded from laying-at-rest (`bind_involves` in
`lay_resting`); the generic queue's small parts have no such shield and
may lay mid-fastening — pre-existing, not this row's to fix. Each also
lands in `docs/future-improvements.md`.
## Addendum: one strike handler; built members are a post-commit hook (2026-12-15, GS-5; audit row 9)

D2(e) and the handler half of D2(f) landed as designed. One
`work_entity(by, id, at, way, energy, impulse, locked)` in
`contact_work.rs` (implementation in `contact_work/entity.rs`, struck-
solid resolution in `contact_work/resolve.rs`) now works every solid
entity for hand and machine alike: resolve the struck solid by
**registry membership**, cast, size through `apply_contact`, lay the
removed matter, charge wear, commit, then the registry's hook. No
save/protocol change (the handler is server-internal; base save 35 /
protocol 59 untouched).

### Step 0: the three chains and their duplicated blocks

| Block | `work_body` (hand) | `strike_built_member` (hand, pre-empting) | `powered_contact` (machine) |
|---|---|---|---|
| Gate | `by.is_some()` pre-emption to the built path; loose/solid workable check | `building.built` membership | owned solid removed / `ensure_solid` (anchored refusal: built structures refused) |
| Resolve | compound per-piece search, else `ensure_solid` clone + `body*align` frame | nearest member element, part index, chain, member frame, `at_local` | the one solid by id (compound pieces unreachable) |
| Cast | 0.45 m / 1.5 m, fallback 0.8 m / 2.5 m | 0.45 m, outward 0.45 m, 0.8 m | disc feed line (reach = radius + diagonal) or past 0.45 + 0.8 |
| Edge (GS-3) | locked pose via quat inverse; fallback `grain×normal` | locked pose via frame dots; own fallback (`grain×aim` when the cross degenerates) | explicit world edge, quat inverse, normalised |
| Law / friction | `law_for_solid` / `friction_for_solid` | `law(material)` / `friction(material)` (identical values for alloy-free part solids) | `law_for_solid` + `HEAD_STEEL` law/friction |
| Size / wear | `apply_contact` on the clone; wear after changed | `apply_contact` in place on the part solid (crosswise gap read inside); wear | `apply_contact` on the owned solid; wear to no entity |
| Laying | peel strips (sizing radius), flake/grit, bulk chips at hit | `lay_bark_strip` (floor patch), `lay_wood_chips` — identical bulk to the hand path's | peel strips / sawdust heap / scattered bulk, only above 1e-4 kg (smaller removals vanished) |
| Commit | `commit_solid(piece)` + seen-geometry note | store in place (no commit call), re-slice, sever or set sections + hulls, `cut through` note | `commit_solid(id)` (promotion-style: the owned removal hid `was_solid`); sawmill notes pieces apart |
| Mark intercept | yes, before law | no (pre-empted before it) | n/a |

### The handler

Resolution (`resolve_struck`) dispatches on registry only: a built
structure with part solids resolves its struck member's part solid
(nearest element by clamped station, chain + member frame as before);
else compound pieces (cast per piece, closest hit to the anchor); else
the single solid / staged promotion. The handler stops asking
`ensure_solid` about anchored structures: built ids resolve their part
solid first, and `ensure_solid`'s anchored refusal itself is untouched
(GS-11 deletes it with born-solid completion). Each resolution carries
a `WorkFrame` (origin + basis matrix): plain/compound frames from the
body quat, built frames from the member basis (section y, section z,
chord axis), so world↔local conversions are the one transpose product
— the built path's component dots verbatim, the plain path's quat
inverse to rounding. Casts are preserved per presentation: past
0.45/0.8 m (plus the built path's outward middle cast — see Limits),
disc feed line gated to the disc radius for the saw. Edge: an explicit
machine edge where the presentation knows one (the disc-plane edge,
the cam's orthonormal), else GS-3's locked-pose derivation, else the
one fallback — unified to the built path's form (`grain×normal` unless
|grain×normal|² ≤ 0.01, then `grain×aim`): the plain pins are unchanged
(the full gate below). Law/friction read through the solid (identical
values on alloy-free part solids, verified against the deleted string
forms). Mark contacts intercept on plain/compound solids exactly as
before; on built part solids they keep the former behaviour (sized
like any contact — marks on built members stay deferred, ADR-0089).

Commit branches by registry, once: plain/compound commits through
`commit_solid` (the compound remap inside it is GS-6's hook point —
the `Commit::Solid` arm is where its post-commit remap joins); built
stores the edited solid back in `part_solids`, then
`after_part_cut(by, id, part, element, chain, hit_z, law)` (the deleted
`strike_built_member`'s body minus its cast/edge/chip code) re-slices
every element at mid-station and hit station, severs at a crosswise
gap or a spent ligament via `sever_part_at`, else sets the shrunk FEA
sections and refreshes the struck element's hulls, noting
`cut through` to a hand striker. `by == None` takes no different
physics branch anywhere: the same sizing, wear, laying (per the
presentation's dust destination) and hook run for a saw on a built
board as for an axe on it.

Two presentation fixes machine-on-built needed end-to-end, both in the
server's mech presentation (not the handler): `is_sawable_timber` now
recognises a built member's grained part solid (the sim probe's timber
gate previously read only the solids/items registries, so no saw hit
was ever presented for a built board); and the mech body probe for a
multi-node structure now rides the body's centroid instead of node 0
(an arbitrary end node put a 2 m board's centre a metre from its
probe, outside saw engagement at mid-span; the probe's only sim
consumers are saw engagement and cam target choice, both centre
semantics — the mech suites stay green).

**Deletions (same branch).** `strike_built_member`, the hand-only
pre-emption gate in `work_body`, `powered_contact` (its disc/past
casts, owned-solid handling and dust laying live in the handler's
`WorkRay`/`WorkLay` presentations), the now-dead string-form
`locked_contact`, and `work_body` itself (all callers re-pointed to
`work_entity` returning `WorkDone{removed_m3, pieces}`). Net:
production +309 lines against tests +126 — the handler plus its
resolution/laying split replaces three chains; the growth is the
frame/resolution machinery the one path needs (LAWS 12 accounting in
the task report).

**SEVER_AREA derivation (flagged deviation from the brief's wording).**
The brief says re-derive as `MIN_CELL_VOL`/0.1 m. The existing
justification names the rule-g settled sliver volume (`SLIVER_VOL`
2e-6 m³, ARCHITECTURE §1.1g), over a 0.1 m notch mouth: `SLIVER_VOL /
0.1` = 2e-5 m², the value in force (`MIN_CELL_VOL` 5e-7 m³ is the
clip dust-cull floor, a different constant; the literal brief formula
would quarter the threshold to 5e-6 m² and move severance). The
constant is now written as the derivation, value unchanged, comment
keeping the sliver-rule-not-strength justification.

**Binding (flagged deviation).** The brief's step-1 list charges
binding in the handler; it remains charged in `strikes::blow` from the
handler's returned removed volume (peak force of energy spent on
matter worked, whole impulse otherwise). The numbers are identical on
every path that charged it; direct handler callers (tests) are
unchanged in this respect, as they were under `work_body`.

**Powered finishing stays a presentation parameter (GS-13's row).**
`WorkLay` carries the dust destination (heap at the blade, scattered
bulk) because that is where the machine puts its dust; the flake-solid
finish remains hand-only per the GS-2 future row. One powered change
is deliberate: removals at or below the old 1e-4 kg powered threshold
now lay their matter like every other removal (they vanished before —
LAWS 3; the disc energy-bound pins pass unchanged).

### Validation

Written first and watched failing: `a_powered_blow_on_a_built_member_
works_the_same_matter` (real cranked blade fed a built board sideways
on the ground) severed nothing in 600 feed ticks on the base (no saw
hit presented, and a presented hit would have met the anchored
refusal). After: severed in **491 feed ticks**, dust **0.024238 kg in
1 heap**, ledger residual **0.0 kg** (printed by the test; asserted
≤ 1e-9). Re-pointed with every numeric assertion kept: the W3-10
suites (5-blow board severance at the same 100 J staging — the fabricated
energy stays, since a player swing's energy is tool-derived and cannot
stage exactly 100 J; per-blow chip ledgers to 1e-9), the utilisation
proof (virgin section holds under the 10 kN proof load, the 4-blow
notched section at ~19% area fails; FEA section shrunk with the slice),
the save round-trip (2 blows, save/load identity to 1e-9, 3 more blows
to sever), turned-blade split (kerf band 1.1–1.3e-4 m³, no crosswise
sever), set-post station landing, hull-count bound, tiny-removal chips,
hand-sawn board, appended-half fist blow (`building_tests`), and the
`work_body` direct suites (C6 promotion staging, peel strips, flake
heat, no-law refusal, hot-site cast) — all green, numbers unchanged.
`cargo xtask fast` passes in full on the committed code.

**Bench (fell, this shared PC under load).** Server tick p50 3.12 ms
then 3.10 ms on two runs; worst spikes 35–50 ms track machine
contention (render p50 47–67 ms the same runs), not isolated to this
change — the handler runs only per contact, and untouched-scene tick
work is unchanged. No gate number is claimed from a loaded machine.

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| `SEVER_AREA = MIN_CELL_VOL/0.1` = 5e-6 m² (brief literal) | The named rule-g volume in the existing justification is `SLIVER_VOL` 2e-6 m³ (post-settle floor); `MIN_CELL_VOL` 5e-7 m³ is the clip cull floor. 5e-6 m² quarters the spent-ligament threshold and moves severance off the W3-10 pins | **Rejected** — derived as `SLIVER_VOL/0.1` = the in-force 2e-5 m² (flagged above) |
| Feed the board test by pinning node positions each tick (rod-bench pattern) | The FEA board shattered into pieces within ticks (phantom strain from teleport-vs-solver-history, "broke when struck" at 1.1 kN·m) even with history resets | **Rejected as staging** — the board rests on the ground and is carried sideways by whole-node translation; no production consequence |
| Blade at mid-board with the node-0 probe | Sim engagement reads the probe at node 0 (~1 m from mid-span): no hit ever presented | **Rejected as staging** — probe rides the centroid for multi-node bodies (above); near-end staging also exposed a pre-existing apart remap loss for end pieces (recorded in the report, not this change's) |
| Generic past cast for the saw disc (drop the disc ray) | A long workpiece fed end-on stands metres behind the disc centre along the feed; a 0.45 m cast starts inside it. The disc ray (radius + diagonal reach, radius gate) presents the same entry face the pins measure | **Rejected** — `WorkRay::Disc` retained as presentation; sizing/laying/commit are the handler's |
| Lay a powered flake solid in GS-5 (full finish unification) | GS-2 already deferred powered finishes to GS-13 with its own row; the saw cannot reach a flaked plane and cam pins read bulk grit | **Rejected here** — `WorkLay` keeps the powered finish; GS-13 owns the flake form |

**Limits.** (1) The compound post-commit remap hook is GS-6's: the
handler resolves compound pieces and commits through
`commit_solid_compound` today; GS-6 adds its remap at the same arm.
(2) The built past cast keeps its outward middle cast (a swing aimed
where wood has since been cut away grazes past the remaining surface
on the drive ray alone; the outward cast at that station is the
standing-stem pattern). The brief's "raycast once (0.45/0.8 m)" is met
as one cast site per registry presentation, with this addition
flagged. (3) Anchored structures still get no saw *presentation*
(`mech_step`'s `!is_anchored` timber gate) though the handler resolves
them — row in `docs/future-improvements.md`. (4) Marks on built part
solids remain skipped by the mark intercept (former behaviour;
carriage through the re-slice is future work, ADR-0089 row updated).
(5) The edge fallback band changed for plain solids only where
|grain×normal|² ≤ 0.01 (groove walls / end grain with no wedge edge):
`grain×aim` now stands in for the normalised cross — no pin moved
(full gate green).

### Round-1 fix (2026-12-15, review VERDICT: FIX FIRST — blocker)

The centroid probe above rode the body's centre for node 0 of every
multi-node body, including when a winch rope ties at joint 0
(`mech_hook_target` picks the joint nearest the drum, which can be 0).
Tension/reaction then answered at the centroid instead of the tied
joint — wrong rope geometry and torque, and against the `BodyProbe`
contract ("the hooked joint for winches", `types.rs:288`) and the
probe's own comment. Fixed: the centroid is ridden only when
`(entity, 0)` is not winch-hooked (`hooked_nodes`, already built for
probe selection); hooked nodes — joint 0 included — keep their own
points, and the comment says so. Probe building was extracted from
`mech_before` into `mech_body_probes` (behaviour-neutral) so the
contract is directly testable.

**Validation.** `a_winch_hooked_at_node_zero_keeps_its_joint_probe`
written first: on the pre-fix code it fails at the hooked assertion
(probe reports the centroid, ~1 m from joint 0, with the joint's
distinct velocity averaged away), and pins the preserved behaviour in
the same test — unhooked, the node-0 probe still rides the centroid
(position and velocity). After the fix both phases pass (1e-12), and
the GS-5 suites stay green unchanged: mech 18/18 (incl.
`a_powered_blow_on_a_built_member_works_the_same_matter` and the winch
hoist), building_cut 10/10. Minors 2/3/4/6 accepted as documented with
no code change; minor 5 (perf) re-measured on the still-loaded PC
(server p50 3.74 ms, worst spike 62.76 ms under contention that also
puts render at 28 ms p50) — the unloaded ≤5 ms worst-tick re-measure
remains the merge seam's, per the round-1 brief. Branch re-baselined
by merging `g3` (textually clean; save 35 / protocol 59 verified
in-tree, unchanged by this fix).
## Addendum: incremental physics-hull derivation (2026-12-15, engine-incremental-hull)

Answers 2026-12-15 19:35 (trees item a): the `g3-hand-strokes` 52 ms stall
is fixed in the engine, the 5 ms worst-tick assert unweakened. No caller
signature, save or protocol change (derived cache only, rule d).

**Prior work.** Three in-tree precedents and two textbook shapes:
the server already caches compound piece hulls keyed by piece revision
(`world/solids/build.rs`, `body_for_compound`), but a single solid's
`body_for_solid` re-derived from zero every commit; the droppable
per-revision recipe-cells cache on `SolidBody` (rule d) is the pattern
followed here. Agglomerative merging by least linkage cost is standard
clustering: a binary-heap implementation is O(n² log n) pair operations,
and the nearest-neighbour-chain algorithm computes the same dendrogram
in O(n²) — but only for reducible linkages, which box-volume bloat is
not proven to be. Quickhull here is already the incremental form
(`world/hull_build.rs`); no new hull algorithm was needed.

**Measured split (base code, 162-cell bored blank, development
machine).** A failing-first bench
(`many_cell_blank_cut_ticks_stay_in_tick_budget`, 7x7 bore grid on a
0.5 m block, 162 cells rising to 207 under strokes) measured clean-window
worst 36.5 ms, overall worst 44.6 ms, p50 36.3 ms per small cut — the
same stall the hand-strokes scene measured at 52 ms. Instrumenting the
base derivation split it: at 162 cells, grouping 18.0 ms vs all eight
`Hull::new` builds 1.6 ms (~92% grouping); cut application itself stayed
<= 2.1 ms. The grouping rescan was O(n³) with a vertex scan per pair
evaluation, recomputed from zero on every cut tick.

**Decision.** Two changes in `solid/hulls.rs`, one in the hull builder:

1. **Exact greedy, best-partner scans.** The least-bloat merge sequence
   is unchanged (same groups, same point order, bit-identical hulls —
   verified against a replica of the former rescan on the bore blank
   and on a 29-cell leaning stem before this landed). Group boxes are
   cached (union box = exact min/max over the same vertices, so pair
   bloats are the former values bit for bit); each group caches its
   cheapest partner keyed by (bloat, slot pair) — the rescan's
   first-minimum order. A round takes the least cached key, recomputing
   only the merged survivor and groups whose cached partner died or
   changed version. The winner is still the global minimum: the least
   pair is always the fresh cache entry of the side that merged last,
   and every entry the scan reads has an accurate key (stale partner
   versions force recomputation). Members move as index lists during
   merges; vertex sequences materialise once, in the former append
   order.
2. **Hull cache keyed by the exact cells.** `SolidBody` gains a droppable
   `hull_cache` (rule d, excluded from equality, cleared by
   `drop_cache`): the last derivation's cell slice plus its group hulls
   with their exact input point sequences. Repeat calls on the same
   slice (the common case: probe and body build in one tick) clone and
   re-`about` — a changed `about` never rebuilds. After a cut, each
   group whose point sequence is bit-identical to a cached group's
   reuses that hull (typical small stroke: 5-6 of 8 groups hit; the
   rest rebuild). Keying by exact slice contents rather than revision
   is load-bearing: revision bumps on every cut (a revision-keyed cache
   would rebuild from zero exactly on the stalling path), and
   `translate_cells` moves every vertex without bumping revision (a
   revision-keyed cache would serve stale hulls there).
3. **Ordered maps in the hull builder.** `hull_build.rs`'s per-point
   owner/seen maps and merge maps were `HashMap`/`HashSet` rebuilt for
   every visible point; they are lookups only, so `BTreeMap`/`BTreeSet`
   give identical results (verified bit-equal by the equivalence probe)
   without SipHash cost per insert, and remove hash-iteration order
   from the determinism argument entirely. `Hull::new` phase after a
   small cut fell from ~1.3-3.4 ms to ~0.4-1.6 ms.

**Measured after.** Same bench: clean-window worst 1.62 ms (repeat run
1.64 ms), p50 ~1.5 ms, overall worst 2.4-2.7 ms — inside the 5 ms
budget with ~3x margin; grouping 0.3-0.85 ms, hull phase with reuse
0.4-1.6 ms per cut. Cold first derivation on the blank (no reuse):
~1.0 ms total. Hull cap <= 8 asserted every stroke; warm-cache hulls
bit-equal a fresh body's (many-cell and per-cell paths); a face-shaving
cut moves hull volume down (no stale service); `drop_cache` round-trips
identical hulls.

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Cache keyed by `revision` only | Revision bumps on every changing cut, so the per-cut derivation rebuilds from zero — the stalling path gets nothing; and `translate_cells` shifts cells without a bump, which would serve stale hulls | **Rejected** — keyed by exact cell slice (pointer, then contents) |
| Reuse the previous partition for unchanged cells, regroup only around changed cells | A cut can change the greedy merge sequence far from the cut, so a retained partition differs from a fresh body's groups — warm != fresh, breaking cache transparency | **Rejected** — grouping is a pure function of the cells; only bit-identical group inputs reuse hulls |
| Hash fingerprint (e.g. FNV over vertices) as group identity | A collision serves a wrong hull silently; exact sequence compare costs ~1.6k `DVec3` compares per derivation (microseconds at blank scale) | **Rejected** — exact compare |
| Heap agglomerative clustering (all pairs in a `BinaryHeap`) | Measured grouping 3.5-4.5 ms per cut on the blank (61k pushes/pops with stale entries) vs 0.3-0.85 ms best-partner; total derivation missed the budget | **Rejected** for best-partner scans (same merge sequence) |
| Nearest-neighbour chain | O(n²) only under reducibility; box-volume bloat is not proven reducible, and a wrong chain assumption changes the merge sequence silently | **Rejected** — best-partner with stale-entry recomputation needs no linkage property |
| Spatial axis-split grouping (octree/k-d slabs to 8 groups) | Near-linear and deterministic, but hulls bloat differently from the greedy blobs (slabs bridge the whole face) — a player-visible collision change to save work the exact algorithm already fits in budget | **Rejected** — unnecessary once exact greedy is O(n²) small-constant |

**Limits.** Grouping initialisation is O(n²) pair evaluations (21k at
207 cells, ~0.3 ms of the measured grouping): a hypothetical
multi-thousand-cell solid would pay a quadratic first derivation per
cut — no such solid exists in play today (visual coalescing and the
hand-stroke scale sit at ~200). `translate_cells`/`recenter` shifts
every point, so no group reuses (full eight rebuilds, ~1 ms at blank
scale, at commit time). Both recorded in `docs/future-improvements.md`.

## Addendum: GS-6 compound registry verification on staged compounds (2026-12-15)

GS-6's plan was written before W3-7 merged; at `1d60c2be` the compound
machinery already exists, tree-flavoured. Step 0 therefore inventoried
the plan steps against the merged tree and proved each one on a
*staged* compound (ordinary stick solids bonded in the registry — no
tree, no fall, no `felling.rs`) before rewriting anything. Outcome:
most of GS-6 was already generic and is now pinned by staged tests;
one hull-cap inconsistency was fixed; the remaining tree flavour is
naming and the fall-side caller, both GS-8's to delete. No
save/protocol change (the registry is derived server state; version
numbers untouched).

### Step-0 inventory: plan step → in-tree reality

| GS-6 plan step | Already exists on `1d60c2be` | Tree-specific residue | Genuinely missing |
|---|---|---|---|
| 1. `piece_pose`, bonds, severance cache | `Solids.piece_pose` (`solids.rs`:100, root id + origin + turn in the root frame); `Solids.bonds: Vec<NodeBond>` — the server's `CompoundBond` (root/branch piece ids, anchor in each piece frame, `foliage_kg` = carried kg, base radius + break stress for junction pricing); `CompoundCache` per root (total mass, centre, inertia in the root frame; per piece revision + mass incl. carried + centre + AABB), refreshed by `rebuild_compound_body` and checked by `compound_cache_fresh` on every piece revision. Pinned earlier by `trees_tests_f` cache tests (green on the base). | Field names say stem/branch/foliage; the sim `Bond.carried_kg/drag_area` (GS-7) is a parallel record for internal bonds, not the server compound bond. | Nothing structural. Renaming `NodeBond{stem,branch,foliage_kg}` → compound-bond names touches `felling.rs`, `trees_sever.rs`, `trees_save.rs` — this task's NOT-touch files — so it is deferred to GS-8 (which deletes `attach_branches`) / GS-10, per the brief's stop rule. |
| 2. `body_for_compound` summed mass/inertia + carried point masses; rebuild preserving rigid motion; ≤2 hulls/piece | `compound_mass` sums each piece's exact `mass_properties` (turned + parallel-axis) plus each bond's carried kg as a point mass at the branch centre — 1e-9-exact in the new staged test. `compound_snapshot`/`rebuild_compound_body` snapshot pose/velocity/spin and restore the rigid field at the new centre. Non-root pieces capped at `PIECE_HULLS = 2`; the root piece keeps `MAX_PHYSICS_HULLS = 8`. Cached per-piece hulls keyed by (revision, pose, cap) make rebuilds microseconds. | Carried mass rides at the branch *centre*, not the bond anchor (GS-7's sim bond carries at the anchor); for foliage hanging on a branch the centre is the honest point. Body friction/restitution are tagged from the root piece only (physics `Body` carries scalar tags) — a heterogeneous compound's other pieces share the root's surface values. | One inconsistency, fixed below (severed outer pieces). Root-piece hull cap deviation recorded under Deviations. |
| 3. Commit dispatch: carving a piece rebuilds its compound; split by components follows bonds; severed piece its own root; carried foliage by wood-mass share | `commit_solid` dispatches on registry membership (`piece_pose` or a bonded root) to `commit_solid_compound`. Branch piece: single fragment rebuilds in place (pose recentring compensated, bond anchor remapped); parted branch — stub keeps the bond and its remaining carried share, outer fragments spawn as free solids with their wood-mass share of carried laid as `Bulk`. Root piece: fragments each become a compound root, branches following the fragment holding their `stem_local` anchor; dust fragments lay chips and sever their bonds. All proved on staged compounds below. | `commit_root_pieces` also carries the tree hinge (`hinged_pivots`) remap — inert for a compound with no hinge. | Nothing for staged compounds. Cut notes: a compound piece's commit deliberately re-tells the whole root kind (`changed` push + redrawn pieces) instead of a per-piece cut message — by design (entity.rs comment), replication verified by the existing wire suites. |
| 4. Aim resolution world point → piece via piece poses | `resolve_compound` (GS-5's handler) casts every piece at its `piece_world_pose` and takes the hit nearest the aim anchor; the client names only the root id. Proved end-to-end below by player blows on a staged compound. | None found. | Nothing. Client changes: none. |

### Staged proofs added (tests first)

`crates/creeer_server/src/world/compound_registry_tests.rs` and
`compound_commit_tests.rs` stage compounds by the registry's own
writes (bodies + `piece_pose` + one bond per non-root piece +
`body_for_compound`), the same writes `felling.rs` performs, with no
tree involved:

- `a_compound_moves_collides_and_sleeps_as_one_body` — mass and
  inertia vs first-principles summed pieces (parallel axis + carried
  point mass) to 1e-9 relative; dropped 0.4 m, asleep within 2 s
  (measured tick depends on drop; the assert is the plan's ≤120
  ticks); no cell vertex below the surface beyond 0.02 m after rest.
- `cutting_one_piece_rebuilds_the_compound_without_moving_it` (plan
  name used `carving…`; renamed — see Deviations) — a wedge worked
  into the branch piece through `commit_solid`: root piece pose
  unchanged, branch *material* unmoved (its centroid's world point
  invariant to <1e-6 m; the piece frame itself recentres by design),
  spin bit-identical, rigid velocity field at the root origin
  invariant, wood ledger closes on the wedge's removed volume to
  1e-9 relative, carried load still riding, cache fresh, hull count
  ≤ root cap + per-piece cap.
- `a_severed_piece_becomes_its_own_compound_and_lays_its_carried_load`
  — a plane through the branch piece: stub keeps the bond, the outer
  fragment stands as its own compound root with its exact fragment
  mass and ≤2 hulls, its wood-mass share of carried kg laid loose
  (1e-9), stub + laid = the bond's carried kg (1e-9).
- `a_root_split_sends_each_piece_with_the_fragment_holding_its_node`
  — a plane through the root piece: each branch follows the fragment
  holding its anchor (different stems, poses and caches consistent),
  carried loads conserved, wood conserved less the plane's kerf slab
  (2 µm × section area, laid as chips by the strike handler in play;
  the removed volume is the applied cut's own account).
- `a_blow_on_a_staged_compounds_piece_works_that_piece_only` — player
  `Strike` commands aimed at the root id on the branch piece (avatar
  restaged per blow): the branch loses wood, the root piece's mass is
  bit-unchanged. Aim resolution (step 4) VERIFIED, no client change.

Two first-run reds were test-accounting errors, not code: the worked
piece's *frame* origin moves by the recentring shift (material points
are the invariant — corrected the assert and justified it in the
test), and a plane sever's kerf slab leaves the wood ledger (the
handler lays it; the direct-commit test now closes on
`removed_volume`).

### Step-0 bench (before any production change here)

Ignored bench `staged_compound_tick_measure`
(`compound_bench_tests.rs`): a 2-piece compound and a 100-piece
compound (3 m root stick + 99 side sticks, carried loads on every
bond), each dropped 0.3 m over flat ground, 600 ticks timed; physics
profile slot split from a second run built with
`--features creeer_physics/profile`. Machine shared with sibling
agents (compile queue busy during the runs) — wall numbers carry
that contention; the slot split is the load-bearing measurement.

| Scene | Shapes | Build (one-off) | p50 tick | p99 | Worst tick | Asleep |
|---|---|---|---|---|---|---|
| 2-piece | 4 | — | 0.01 ms | 1.0–1.7 ms | 2.2–4.0 ms across runs | tick 84 (1.40 s) |
| 100-piece | 200 | 53–62 ms (hulls for 100 pieces, once) | 0.41–0.70 ms | 4.2–5.4 ms | 5.97–7.60 ms | tick 112 (1.87 s) |

Profile split, worst 100-piece tick (tick 11, landing): **detect
5.585 ms of 5.97 ms wall**; mean detect 0.991 ms/tick over the 600
ticks. The 2-piece worst tick is solver-pass-bound (pass 2.65 ms,
detect 0.18 ms). So the 100-piece worst tick is **detect-bound, not
hull-rebuild-bound**: per-piece hull rebuilds are cached (the 53 ms
above is the one-off first build for 100 pieces), while contact
detection tests ~200 shapes against ground and neighbours every
awake tick.

**AABB-cull decision:** none added server-side this slice. The cull
would live inside physics detection (per-shape broadphase), which is
the sibling `engine-incremental-hull` task's files — touching it here
was out of bounds, and a server-side shape reduction would trade
collision truth for speed (LAWS 11 forbids the trade). Recorded
honestly instead: worst tick 5.97 ms > 5 ms budget on a contended
machine (p50 0.7 ms, asleep 1.87 s), detect-bound — see
`docs/future-improvements.md` (Editable solids) for the deferred
physics-side cull / per-compound shape budget. No existing assert
was weakened; the bench is a measuring test (`#[ignore]`), not a gate.

### Generalisations made

One, in `world/solids/commit_compound.rs`: a branch piece parted by a
cut spawned its outer fragments through `body_for_solid` (full
8-hull cap), while the sibling sever path (`spawn_severed_piece`)
and `build.rs`'s stated invariant keep a severed piece at
`PIECE_HULLS = 2` so a freed piece does not multiply its hull count
at severance. The outer-fragment spawn now uses
`body_for_solid_capped(..., PIECE_HULLS)` — the same cap, the same
comment's intent, one less special case. (In the staged sever test
the fragment's merged hulls were already ≤2 both ways; the fix makes
the invariant structural, not coincidental.)

Everything else in steps 1–4 is marked VERIFIED-existing by the
staged tests above — no rewrites. Single-solid paths are untouched
(`commit_solid_single` verbatim); the existing suites are the pin.

### Deviations from the plan steps, with reasons

| Plan item | Deviation | Reason |
|---|---|---|
| Test name `carving_one_piece_…` | Renamed `cutting_one_piece_…` | The banned-words gate (LAWS 7, `xtask/src/banned.rs`) bans `carving` as an inflection of `carve`; adding an allowlist entry for a new test would be new debt. "Cutting" names the same geometry. |
| Step 2 "per-piece hulls ≤2/piece" | Root piece keeps `MAX_PHYSICS_HULLS = 8`; non-root pieces ≤2 | Pre-existing measured design (`build.rs:11` comment): the root is the compound's main member and its collision outline is law-4 truth; hull *derivation* is the sibling task's and was not to be changed. Recorded, not silently widened. |
| Step 1 bonds as `Vec<CompoundBond>` | Kept `Vec<NodeBond>` (stem/branch/foliage_kg names) | Renaming forces touches in NOT-touch files (`felling.rs` birth path is GS-8's). The record already carries the generic fields (anchors, carried kg, base section); GS-8/GS-10 rename when the tree caller dies. |
| Step 0 staging API | No new production birth API; tests stage by raw registry writes | `felling.rs` (the only production caller that births compounds) is GS-8's to re-point; a second birth path here would violate one-path (LAWS 12) until GS-8 deletes the first. The generic seams are the registry fields + `body_for_compound` + commit dispatch, proved caller-free. |
| Step 4 aim | No client change; server resolution already existed (GS-5) | Inventory showed it present and correct for staged compounds; the player-blow test proves it. Brief: only if missing/wrong. |

### Limits (GS-6)

- **Detect-bound worst tick at crown scale** (above): physics-side
  per-shape detection over ~200 shapes; deferred with measurement.
- **Heterogeneous compounds share the root piece's surface tags**
  (friction/restitution): physics `Body` tags are scalar per body.
- **`NodeBond` naming and the sim/server bond-record duality**:
  server compound bonds (`NodeBond`) and sim internal bonds (`Bond`
  with GS-7's `carried_kg`) are two records for two jobs (between
  pieces vs between cells); unifying their names/shape is GS-8/GS-10
  cleanup, not this slice.
- **A `piece_pose` entry with no bond is not a legal compound state**
  in the current registry (`commit_branch_pieces` finds no bond and
  commits nothing): production writers always write the pair
  (`felling.rs`, load migration, the staged tests); no producer
  creates the unpaired state. Recorded so GS-8's birth path keeps
  writing them together (or the registry gains a constructor that
  cannot split them).

## Addendum: powered contacts finish -- heads from spec data (2026-12-15, GS-13; audit row 21 remainder)

**Step-0 inventory (verified at `1d60c2be`).** `HEAD_STEEL` (`world/mech_saw.rs:23`,
used for both heads) and the hard-coded `pitch: 0.0` are deleted. `MechKind::Saw { radius, kerf }`
and `MechKind::Cam { lift, hammer_mass, arm_len }` carried no head data; nor did their
`MechSpec` mirrors. The crown refusal lived in **two** places, one more than the brief's
inventory listed: the `has_kept_branches` guard in `apply_saw_hits`, and the sim engagement
gate — `mech_body_probes` sets `is_timber` from `is_sawable_timber`, whose first check was
the same branch refusal (`solids.rs:226`), so a full-step sawbench never even presented a
crowned stem to the server. Both are gone (deviation flagged below).

**Where the data lives now.** `MechKind::Saw` gains `pitch` (m, tooth pitch along the rim)
and `head_material` (pack material id); `MechKind::Cam` gains `head_material` (the hammer
head's own material id); `MechSpec` mirrors both. `MechKind`/`MechSpec`/`MechPartView` are
`Clone`, no longer `Copy` (a material id is a string). The server resolves each head's law
per hit from its own spec row (`workpiece_law`): an unknown id presents no contact, a
copper blade's row cuts wood exactly as its law says — no material constant remains in
server code for heads (LAWS 2). Defaults reproduce today's numbers: every pre-existing
placement (palette, showcase, staging) names the catalogue hardened tool steel at the
8 mm reference pitch, so existing saw/cam bands are unchanged.

**Pitch enters the one sizing.** The `Toothed` branch of `apply_contact` ignored pitch
everywhere (hand and powered alike). It now scales the workpiece's `u_saw` by
√(8 mm / pitch) — coarser teeth carry bigger chips per tooth, so a joule plans more kerf
(research `g3-hand-lumber.md` L2's pitch factor, exponent ½ = the fitted band's top,
written as a square root for exact deterministic arithmetic; the 8 mm reference is the
ADR-0048-pinned bow saw, at factor 1, so hand pins stand). The sim's saw load
(`14·R` resisting torque) and disc inertia density are untouched (pre-existing rows in
future-improvements).

**Pitch direction decision (fix round 1, review item 4).** Research L2 writes the factor
as `f(pitch) = (pitch/pitch_ref)^β` multiplying `u(θ)`, which read literally makes a
coarser pitch *raise* specific energy and remove less — contradicting L2's own named
fail-first test (`a_coarser_pitch_removes_more_per_stroke_at_the_same_energy`). The
implementation keeps the test's direction: removed volume per joule ∝ `(pitch/ref)^0.5`
(coarser teeth, thicker chips per tooth, lower specific energy; finer teeth rub and
choke sooner), i.e. `u_saw` scaled by the inverse √(ref/pitch). Numbers (`u` = law's
`u_saw`): 2 mm → 2.00·u (removal ×0.50, reach ×0.71), 4 mm → 1.41·u (×0.71, ×0.84),
6 mm → 1.15·u, 8 mm → 1.00·u (reference), 16 mm → 0.71·u (removal ×1.41, reach ×1.19),
32 mm → 0.50·u (×2.0). The 4→8 mm removal factor is 1.41 = (2)^0.5, the top of L2's
fitted band, and a finer pitch never beats the rip endpoint (it raises `u`). Measured
hand-saw effect at catalogue pitches: bow saw 8 mm ×1.00 (ADR-0048 pin unchanged),
frame saw 6 mm removal ×0.87, pit saw 7 mm ×0.94, crosscut 4 mm removal ×0.71 (reach
×0.84 per stroke); all hand-saw suites stayed green in the gate. The research formula
line is the wrong side if read as a `u` multiplier; L2's test name is the binding
statement and the code follows it.

**Crown disposition.** `apply_saw_hits` no longer refuses branched stems, and
`is_sawable_timber`'s branch check is deleted with it (the engagement probe then presents
crowned grain matter like any other). `has_kept_branches` itself is **deleted**: its last
production caller was that check, and the remaining callers were test staging, re-pointed
to the bonds query with no band changes. (The brief expected the fn to survive for
`solids.rs:226`; removing the check there was necessary for the player-visible goal --
sawmills working crowned stems in full-step play, not only under direct presentation —
and is flagged here as the deviation. `mech_step.rs` itself is untouched.)

**Cam head.** The striking head is the cam part's own spec material: hardness gates the
chip and density sizes the head from `hammer_mass`. The equivalent-sphere radius
(`∛(3m/4πρ)`) is retained as the one stated geometric approximation — no hammer-head
solid entity exists in the world to measure sections from, and building a measured-hammer
mount path is future work (future-improvements, "Hammer-head data"), not a second contact
path smuggled into this slice. ADR-0049's conservation bands are unchanged (staging names
the same steel the bands were paid on).

**Save/protocol.** Save **36** (entered as 36 on the branch above g3's 35; a sibling heat
task in flight also takes 36 — the merge seam renumbers) and protocol **61** (above g3's
60): `MECH` `Saw` kinds trail pitch + head id, `Cam` kinds their head id, gated `>= 36`.
Pre-36 heads read as catalogue hardened steel at the reference pitch — the steel and
pitch-blind behaviour those blades actually had, named in the one migration place
(`save/mech.rs`, LAWS 12). `MechSpec` carries the same fields on the wire, hence the
protocol bump. Decoded fixture references renewed with the save module's own
`write_decoded_references` tool (fix round 1): the 20 fixture tests failed pre-renewal
(`reads otherwise than its reference`) and pass after. Byte verification against the
parent tree: 16 references differ only in the stamp byte (offset 8, 35→36, sizes
unchanged); `v16/v17/v18_g3_world` grow by exactly 38 bytes and `v30_g3_world` by 15 —
one cam head string (15 B) plus one saw pitch+head (23 B) in those scenes, the format's
own additions; input `.bin` fixtures untouched. At the merge seam (save renumbered to
next-free above g3's v36) re-run the same tool and re-verify the same way.

**Prior work.** ADR-0049/0062 (powered contacts through the one sizing; the spherical
hammer assumption recorded there), ADR-0045 (mech primitives as spec data), audit row 21
(`audit-special-cases.md`), research `g3-hand-lumber.md` L2 (pitch factor model),
`g3-sawmill.md` (powered saw energy from shaft power).

**Validation.** `the_powered_saw_cuts_a_crowned_stem_by_contact_energy` (direct fed
presentation: dust laid, branch pieces whole, solids+laid ledger within the measured
~0.09% one-time commit-rebuild drift (2e-3 rel pin, as on the fed-rod bench; the drift
itself is the pre-existing future-improvements row, not this path); the pre-fix tree
refuses it whole),
`a_spinning_disc_cuts_a_part_still_carrying_its_crown` (the same
through full sim engagement — the probe gate's proof), `saw_pitch_changes_the_kerf_it_can_plan`
(two pitch rows differ in dust at identical energy; a copper row cuts; an unknown id cuts
nothing), and the ADR-0049 cam suites unchanged. The two pre-GS-13 crown-refusal tests are
replaced by the first two (their staging — felling, crown location, crank reach — kept;
their refusal assertions were the behaviour this task deletes).

**Limits (GS-13).** (i) Disc inertia still sizes the blade from a steel density and the
sim's saw load is still the constant `14·R` resisting torque — neither reads the spec's
`head_material` yet (audit row 20's remaining half; feed/stall following workpiece
resistance is the pre-existing future-improvements row). (ii) The palette mounts stock
hardened-steel 8 mm heads as mount-time data defaults (changeable by spec).

**Follow-up (2026-12-21, GS-13 presentation gate deleted).** The remaining timber-only
and unanchored presentation gates are deleted: `BodyProbe::is_timber` is renamed
`BodyProbe::workable` (`creeer_sim/src/mech_world/{types,work}.rs`), `is_sawable_timber`
is replaced by `is_workable_solid` (`creeer_server/src/world/solids.rs`, no `grain.is_some()`
or `is_wood` filter — any committed solid, built part solid, or loose solid piece with a
pack law row is workable), and `mech_step.rs` drops `!b.structure.is_anchored()`. The
one handler and sizing now decide every full-step powered saw contact by hardness, grain,
and contact energy. Verified by `the_powered_saw_presents_and_works_non_wood_solids`
(full-step spinning steel chips granite into one grit heap with ledger conserved; soft
copper is presented and refused by hardness with 0 dust and mass exact to 1e-9) and
`an_anchored_built_member_is_presented_to_the_powered_saw` (`mech_saw_tests3.rs`).
No save or protocol format changed (in-memory `BodyProbe` only).
## Addendum: GS-8 the fall births a compound (2026-12-15; rows 4, 5, 14)

Re-baselined at `9259818b` (GS-6 merged): W3-7 had already landed the
sever-the-played-solid fall, the born compound with branch hulls, the one
GS-5 handler, `Kind::Tree`'s deletion (proto 53) and `tree_parts()`
returning `solids.stems` keys. Step 0 therefore inventoried what was
*left* and GS-8 deletes/closes exactly that; the fall itself was not
rewritten. Proven already-generic, untouched: `go_over`'s plane sever of
the played solid (2 µm kerf laid as chips, notch faces shared —
`a_tree_that_goes_over_keeps_its_notch_on_stump_and_butt`, ledger
1e-9), `body_for_compound` with ≤2 hulls per non-root piece (GS-6),
`spawn::tree_parts`, wire replication as `Solid` compound pieces, and
`building_parts::part_geometry`, whose refusal is already bond state
(hinged or joined stem/branch solids are not yet members — a physical
state, LAWS 7; no `crowned` check exists to re-point).

### Step-0 inventory and disposition

| Remnant | Users at `9259818b` | Disposition |
|---|---|---|
| `sim::trees::Part` + `kept()`/`off()`/`cut_order` | `felling::attach_branches` (birth, empty cut list), `trees_save::migrate_saved_parts` (load), client canopy draw (empty cut list), sim oracle test | Runtime users deleted (below). Save/load kept **migration-only**: a pre-v24 save's off-counts must be honoured at load or already-cut branches resurrect with duplicated mass (`a_migrated_part_keeps_only_its_still_kept_branches`). GS-11 deletes the record with its save bump. |
| `part_mass` | migration centre only + sim oracle test | Migration-only, documented; no runtime caller. |
| `felling.rs` reading `chop::OPENING` for sever incline, stump ramp, hinge stop | fall path | Deleted: incline and stop are measured from the cells (below). `OPENING` survives only in the analytic notch-volume oracle, the save-replay wedge (`spawn.rs`) and the standing cast — GS-9/GS-11 deletions, not this task's files. |
| `contact_work.rs` "compound hook lands with GS-6" | comment only; GS-5's handler + GS-6's `commit_solid_compound` already serve born compounds | Comment reconciled; no pre-emption path exists to delete (`try_limb_or_buck_crowned` &c. already gone, verified by grep). |
| `has_kept_branches` saw refusal (`solids.rs`, `mech_saw.rs`) | powered saw | **Left for GS-13** (owns `mech_saw*` this wave; brief: do not touch). Existing refusal tests (`mech_saw_tests2`, `mech_powered_tests`) keep pinning it; the GS-5 handler path on a crowned compound is proved by the hand-blow tests below. Flagged at the merge seam. |
| `Trees.{parts,bucks,limbing}` server fields | — | Already gone (grep-clean); nothing to delete. |

### What changed

- **Birth by span enumeration.** `go_over` no longer constructs a `Part`:
  it enumerates `Tree::branches_between(cut.z, height)` (new sim fn: every
  branch of every node in the span, record order) and `attach_branches`
  takes that explicit `(node, branch)` list. It decides nothing about
  attachment — the `NodeBond`s it creates are the attachment, and a blow
  severing one parts that piece through GS-6's commit. Load migration
  passes `grown.kept(&part)` instead: the one justified migration-only
  use of off-counts. `Part` is now documented migration-only in
  `trees/felled.rs`; `part_mass` likewise (its test stays as the
  migration-centre pin, plus a new assert that `branches_between` is the
  unfiltered span).
- **Sever incline from the cells.** `notch_opening_from_cells`
  (`solids/hinge.rs`): area-weighted tilt of the played solid's cut-wood
  faces on the fall side near the cut, doubled (a wedge groove's walls
  meet at twice each wall normal's tilt from the stem axis). Measured on
  a played spruce notch: walls at 22.6° from vertical, opening **0.781
  rad** after the half notch and **0.788 rad** at the fall (after the
  back cut) — against the old constant's 0.785. The sever plane, the
  stump-ramp height and the hinge joint's angular stop all take the
  measured angle; unmeasured (no wall faces in the cells) the stop is
  unbounded and the hinge tears by fibre load pricing alone (already
  in-tree, `hinge_strength`/`release_hinges`). A notch carved by a
  different edge now closes at its own angle.
- **Client draw.** `tree_canopy::branches` takes a span tuple
  `(from, to, seed)` and enumerates `branches_between`; the notched
  standing upper (`tree_draw`) passes its span directly. No client code
  constructs or reads a `Part`. (Down crowns already draw as `Solid`
  compound pieces with foliage seeds via `solid_view` — verified, no
  change needed there; the canopy fn draws only the notched upper.)
- **Save format unchanged, byte-compatible.** `SavedTrees.parts` was
  already written empty (born solids in `SOLI` + bonds/pieces in `TREE`
  carry the state); no `VERSION` bump (v36 on this base; GS-11 owns the
  bump when it deletes the legacy fields). No protocol change.

### Tests (assertions unchanged; staging re-staged per blow)

- New `a_crowned_stem_lands_on_its_branches` (`trees_tests_g.rs`): after
  rest, no vertex of stem or bonded branch pieces below ground −0.02 m
  (measured worst +0.006 m), hinge released. Passes on the base too
  (+0.005 m) — it pins row 14 closing, it does not claim new behaviour.
- New `the_sever_incline_is_the_notch_opening_the_cells_carry`: opening
  measured from a played notch in band (0.6..1.0) rad ≈ twice the groove
  walls' tilt from first principles (edge half-angle), measured 0.781.
- Existing, unchanged assertions: `a_tree_that_goes_over_keeps_its_notch_on_stump_and_butt`
  (shared sever vertices, ledger 1e-9), `a_blow_on_a_down_branch_cuts_the_branch_where_it_lands`
  (stub keeps bond, whole-tree ledger 1e-9), `a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass`
  (ledger constant 1e-9), `a_migrated_part_keeps_only_its_still_kept_branches`.
  The branch-blow test's *staging* now re-stands per refused blow (the
  plan's staging lesson; on GS-8's birth order its once-staging failed —
  `160 blows did not part it` — while the base passed; assertions
  untouched). The piece-by-piece test passes as staged. Likewise
  `a_branch_bond_holds_under_load_and_severs_above_its_strength` now stages
  the bonded branch reaching 2× break stress under the gentlest total load
  (measured: base first bond 85 kN ≈ 15 g severs; GS-8 record-order first
  bond 170 kN ≈ 31 g lets crown drag cancel the sustained count) —
  staging only, its 0.3×/2×/ledger assertions unchanged.
- Powered saw on a crowned stem: still refused by GS-13's
  `has_kept_branches` guard (existing tests pin it); the GS-5 handler
  half is proved above. Saw leg flagged for the GS-13 merge seam.

### Before/after numbers (this machine, shared with sibling agents)

| Measure | Before (`9259818b`) | After (GS-8) |
|---|---|---|
| Crown-rest bench (`crown_rest_measure`, ignored): bonds, asleep | 155/155, tick 649 | 155/155, tick 455 |
| Crown-rest worst tick | 4.50 ms (p50 0.96) | 3.30 ms clean rerun (p50 0.92); first contended run 6.22 ms — recorded miss under contention, detect-bound as in GS-6, no assert weakened (measuring bench) |
| Lumberjack scene test | ok, 4 down | ok, 4 down (identical counts) |
| `--play-bench fell --seconds 6` | server p50 1.94 / worst 24.86 ms, trees down 0 in 6 s | see AGENT_REPORT (same 6 s params) |
| Crown clearance after rest | +0.0053 m | +0.0064 m |

### Measured and rejected

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Keep birth order thinnest-first (`cut_order`) in `branches_between` to preserve entity-id allocation | Birth order is presentation; bonds (sorted by ids at insert) are the truth. The one staging failure it caused is the documented moving-target staging fragility, fixed by re-staging | **Rejected** — record order; staging fixed |
| Derive the opening from one face's normal tilt (not ×2) | A groove's closing angle is wall-to-wall; measured walls tilt 22.6° from vertical on both sides, closing 45.2° ≈ the notch geometry the sever ramp was built for | **Rejected** — doubled, area-weighted |
| Fall back to the `OPENING` constant when no wall faces are found | Reintroduces the const read this task deletes; unmeasured means no angular stop exists in the cells, so load pricing alone decides | **Rejected** — unbounded stop fallback |
| Delete `Part` from the save format now (bump VERSION) | `parts` is already written empty; deleting the field shifts every trailing `TREE` record and belongs with GS-11's migration bump (v36 taken; renumber at that seam) | **Deferred to GS-11** — migration-only until then |

### Limits (GS-8)

- **Opening measurement assumes wedge-groove walls** near the cut on the
  fall side (faces containing the hinge direction, tilt ≥0.05 rad). A
  notch carved chiefly by splits/peels (no clean walls) measures 0: the
  sever is horizontal and the hinge has no angular stop, tearing by load
  alone. Recorded in `docs/future-improvements.md`.
- **Saw on a crowned compound still refused** by `has_kept_branches`
  until GS-13 routes powered contacts to the pieces (merge seam above).
- **`NodeBond` naming** (`stem`/`branch`/`foliage_kg`) unchanged — GS-8
  did not rename GS-6's record; the duality stands as GS-6 recorded it.
- **Stump-ramp flat-top**: the down stump's fixed collision still tops
  out at the hinge line (`cut.z`), below the ramp's front rise, as
  before (recorded limit in `felling.rs`).
## Addendum: grooved-blank cut ticks inside the budget (2026-12-15, engine-cut-tick-perf)

### Prior work

- The sibling `engine-incremental-hull` addendum above: least-bloat
  greedy grouping with per-group best-partner caching, and reuse of a
  previous group hull only when its exact input point sequence
  survives bit-identically (warm hulls equal a fresh body's hulls).
  Its blank (162 cells, grid of through bores) with *small local*
  wedge strokes measured 1.6 ms clean-worst derivation, because
  local strokes leave most groups' membership (hence point
  sequences) untouched.
- The incremental hull kernel (`creeer_physics/world/hull_build.rs`):
  tetrahedron seed, then per exterior point a visible-region walk
  plus horizon fan, triangles merged per plane. This slice changes
  only how its edge-owner maps are stored/looked up, never the
  construction order or the arithmetic.

### Step 0: where the ms went (211-cell grooved blank, base code)

Staged deterministically by ordinary saw contacts (`apply_contact`,
toothed profile, 4 mm kerf) on two faces until the blank held 211
cells — no hand-placed cells. Measured ticks: full-depth 4 mm kerf
strokes severing a slice per tick, largest fragment re-engaged,
isolated and serial (`--test-threads=1`), 30 ticks over 3 restaged
windows. Phase probes on clones; temporary instrumentation in the
hull derivation for the greedy/Hull::new split (removed after).

| Phase (per tick) | Median | Worst sampled | Calls | Cells touched |
|---|---|---|---|---|
| 1. Contact/cut apply (`apply_contact`: sizing + `apply`: clone scan, clip/subtract, coalesce past 48 cells, sliver settle) | ~0.25 ms | 0.84 ms (load spike; ~0.35 quiet) | 1 stroke | 211 scanned, patch cells split (net +1–2 cells/tick) |
| 2. Server commit (`commit_solid`: bonds/components, recenter, body rebuild) | ~3.9 ms | 4.95 ms | 1 | 211 (bond derivation over ~22k pairs, 418 bonds) |
| 2a. Hull derivation inside commit (greedy regroup + `Hull::new` ×8) | ~2.9 ms fresh-probe median | 4.3 ms | 8 hulls | 211 grouped; reuse hits **0 of 8** every regroup |
| 2b. Bonds/components inside commit | 0.3–0.55 ms | 0.69 ms | 1 derivation | 418 bonds |
| 2c. Mass properties | 0.03 ms | 0.03 ms | 2 | 211 |
| 3. Severance sweep (`structural_severances` on the connected pre-cut solid; **not in the ordinary tick** — the server helper is test-only/dead code) | ~18 ms | 22 ms | 1 sweep, every bond-row station sliced + plastic-priced | 211 per station slice scan |
| Greedy grouping alone (instrumented) | ~0.45 ms | 0.55 ms | 1 | 211 |
| `Hull::new` loop alone (instrumented: triangles ~80%, merge ~18%, rest ~2%) | ~2.0 ms | 2.6 ms | 8 | ~120–320 points per group hull |

Whole sampled tick on base: **worst 5.245 ms**, median ≈ 3.9 ms —
over the 5 ms worst-tick budget (LAWS 11), dominated by phase 2a.
The 1.6 ms figure from the earlier addendum holds for its local-
stroke workload; a through-cut renumbers enough cells that the
greedy regroup produces different groups every tick and the
exact-input reuse never fires (membership churn, not order churn:
instrumented reuse hits were 0/8 on every tick).

### The fix (exact-preserving; outcomes bit-identical)

No grouping, pricing, or outcome change anywhere: same cells, same
masses, same severances in the same tick — pinned by
`grooved_blank_cut_ticks_stay_in_tick_budget` (outcome pins recorded
from base code pass unchanged).

- `hull_build.rs`: directed-edge owner maps are sorted vecs built by
  collect+stable-sort+dedup-keep-last (the identical key→face
  contents a `BTreeMap` insertion sequence holds), looked up by
  binary search; the horizon `seen` set likewise; scratch buffers
  reused across exterior points instead of rebuilt; `merge` buckets
  triangles by root in one ascending pass (same member order).
  Hull outputs are unchanged (the physics hull suites are the pin).
- `plastic.rs`: the bisection's clipped-polygon area/first-moment
  sums are streamed from the Sutherland–Hodgman emission instead of
  materialising each clipped polygon (same vertices, same order,
  same arithmetic; 49 zone evaluations × 2 clips × every polygon
  were allocating per station). Bit-identical utilisation.
- `section.rs` + `bonds_tick.rs` (sweep only): `slice_section_of`
  takes an explicit cell iterator; the sweep precomputes per-cell
  axial centroid/box coordinates once and slices only cells whose
  AABB axial range straddles the station (cells outside it slice to
  no polygon — proven-empty exclusion, same section sums).
- Sim `solid/hulls.rs` grouping and its cache were **not** changed
  (see rejected table); server commit files were not changed (the
  profile clears them: commit minus hull derivation is ~0.6 ms).

### Measured after

Same staging/ticks, isolated+serial: **worst sampled tick
4.008 ms** (3.816 ms on the tree after merging local `g3`), typical
tick 3.0–3.5 ms; hull fresh-derivation probe median ~2.6 ms;
severance-sweep probe on the connected solid 6.7–7.2 ms (was
15–22 ms). Outcome pins (staged 211 cells; per-tick cell counts,
total masses to 1e-9, fragment counts, severing tick) identical
before and after.

### Measured and rejected

| Experiment | Verdict | Reason (measured) |
|---|---|---|
| Seed hull regrouping from previous groups (stable incremental grouping in `solid/hulls.rs`) | Rejected | Breaks the pinned invariant warm hulls == fresh-body hulls (`hull_cache_warm_matches_fresh_body`); the file is also the just-merged sibling's — escalated here instead of forked. Kernel-side exact wins taken instead. |
| Canonicalise (sort) group point sequences for the cache key | Rejected | Instrumented reuse misses are membership churn under through-cuts, not order churn: hits would stay ~0, and reordering `Hull::new` inputs risks fresh-hull drift for no measured gain. |
| Drop interior points via a subset hull before `Hull::new` | Deferred (future-improvements row) | Geometry-identical in theory and survivor order can be preserved, but degenerate coplanar triangulations make bit-identical output a study, not an assumption; current worst tick is inside budget without it. |
| Priority-queue greedy grouping (replace best-partner cache) | Rejected | Grouping measures ~0.45 ms of the ~3 ms commit; a merge-sequence rewrite risks drift for ≤0.2 ms. |
| Polar-comparator sort replacing `atan2` in `slice_cell_2d` | Rejected | Zero-vector/signed-zero angle classes make exact reproduction of the `atan2` order fragile; a ulp-different section sum could flip a severance at the boundary. |
| Cheap utilisation bounds to skip station slicing | Deferred (future-improvements row) | No rigorous cheap bound found (resisting moment has no positive lower bound without the section); the plastic bisection stays the authority. The sweep is unwired from the tick today. |

### Limits (engine-cut-tick-perf)

- **Hull derivation still re-runs eight `Hull::new` builds per cut
  tick** on through-cuts (reuse hits 0): ~2.6 ms median at 211
  cells. Inside budget today; the subset pre-filter row above is
  the next lever if blank scale grows.
- **The severance sweep remains ~7 ms** on a connected 211-cell
  solid (station slicing + 48-step bisection). It is not in the
  ordinary tick (server helper unwired, test-only); wiring it
  (W3-9) needs its own budget work — recorded in
  `docs/future-improvements.md`.
- **Timing-test load sensitivity**: this machine runs parallel
  agents; single-sample spikes of tens of ms were measured on
  unrelated timing tests under neighbour load (and 36–45 ms spikes
  inside this test's own probes during compile storms). The budget
  test is meant to run isolated+serial (its name puts it in the
  `tick_budget` serial lane); the pins are exact regardless.
- **Merge seams (flagged for the lead)**: `world/solids.rs` gains
  three lines registering the test module (GS-8/GS-13 also touch
  that file — disjoint region, trivial seam);
  `creeer_physics/src/world/hull_build.rs` and sim `section.rs` /
  `plastic.rs` were touched outside the brief's expected list,
  justified by the phase table above (the measured bottleneck
  lives there; all changes preserve outputs bit-for-bit).

## Addendum: GS-9 standing materialisation (2026-12-16; rows 1, 13)

Standing trees now materialise as rooted compounds on the existing
neighbourhood scan (12 m player / 4 m awake, cells paced 4/tick): the
GS-1 full-height stem piece (`stem_solid(0, H)`) at the `leaned_stem_turn`
root pose — one transform for render, aim, collision and strike, so the
row-13 lean mismatch dies by construction — plus every primary branch
piece with its node bond (GS-8 `attach_branches`; `carried_kg` is the
branch's foliage, base radius its solved base radius), in the GS-6
registry (`solids.bodies`/`piece_pose`/`bonds`), clamped at the foot.
`contact_standing_tree` (still present until GS-10) works on
`solids.bodies[rooted_root]` in that piece's frame and commits in place
(no recentring: the stem frame never shifts under blows). `fell`/`go_over`
severs the rooted stem itself (plane + `Sever` marks on plane-crossing
bonds, see below): the stump stays the rooted compound (branches below
the cut still bonded), the butt becomes the falling compound with its
transferred branch pieces. `notch_tree` staging plays real wedge cuts
into the materialised stem (chips laid, mass conserved).
Dematerialisation: untouched compounds (every piece at birth revision,
every bond intact, nothing fastened to the axis — partial paced ones
included) return to their tree record when the scan leaves them and at
save time. Save version **37 → 38** (bytes change: `TREE` cuts now
always empty, `TREE` trunks writes 0, `SOLI` standing specs empty,
trailing `TREE` roots added; decoded fixtures renewed and byte-verified
— v36/v5 differ only in the version stamp byte, v11 also in the
trunks/roots bytes; no input `.bin` changed). Protocol: unchanged.

Step-0 inventory (verified on this base, symbols deleted by this task):
`lay_trunks`/`lay_trunks_now`/`trunk_shapes`/`Trees.trunks` (server
`trees.rs`), `Tree::trunk_collision` (sim `trees/felled.rs`),
`Solids.standing` (server `solids.rs`), runtime
`spawn::standing_stem_solid` (server `spawn.rs`; the sim save-migration
copy stays for GS-11), `struck_stem_top` (sim `trees/chop.rs`, incl. the
client `notched_tree_upper` that consumed it), the `Cut` mirror block and
all `Trees.cuts` writes in `contact_standing.rs` (`Trees.cuts` itself
remains, always empty, until GS-11 deletes the save fields).
`clear_of_trunks` is KEPT (GS-12 owns it) and now measures in the leaned
frame like everything else; materialised hulls and the analytic refusal
coexist only until GS-12.

Design deviations from D1/D4, each measured (probe, contended machine —
relative costs are the signal):

| Choice | Measurement → verdict |
|---|---|
| Clamp by `Support::Clamped` node masks, not a Fixed joint | A Fixed joint woke every tree into an awake joint group (~16 ms/tick for a 42-tree stand; `join` wakes, sleep needs 60 still steps in-group). Support masks fix the node in the solver with no group: stand `world.step` 10.8 → 0.7 ms mean. **Taken.** |
| Rooted body carries stem hulls only (exact compound mass/centre/inertia, branch pieces hull-less in the registry) | Full compound hulls = 318 hulls/tree; 42 trees cost ~10 ms/tick of detect even asleep (shapes-cleared probe: 0.08 ms). Branch collision while standing was never in the old statics either; the fall builds full hulls. **Taken** (recorded limit below). |
| Stem hulls as ≤3-cell contiguous spans from sampled ring points (first/mid/last cell, every 2nd vertex), cached per revision | `physics_hulls` fresh grouping measured ~17 ms/stem; full-span Quickhull ~1.6 ms/span; sampled spans ~2.2 ms/stem all-in. Wider spans cone across the root flare (+4 cm at 1.5 m, GS-9 probe) — hence ≤3 cells. Deviation: 10-gon flats at cos(π/10) ≈ 0.95·r plus span chords. **Taken.** |
| Paced branch batches (24/scan, stem-or-batch alternation) on top of paced stems (1/scan) | Whole-crown materialise measured ~26 ms/tree (attach ≈ 5 ms/155 branches, hulls the rest). Sampled scan+step ticks over a 1096-tree stand: mostly 2–4 ms, worst sampled tick inside the 5 ms budget in the serial `tick_budget` run (contended dev runs spike higher — same load sensitivity the engine-cut addendum records). **Taken.** |
| Sever plane + `SolidCut::Sever` marks on plane-crossing bonds in `go_over` | The 2 µm kerf sliver settle-merges into a neighbour and rejoins the stem across the plane (coincident faces bond again; measured 1 component, empty stump on the full-height born stem). Marking crossing bonds severed (the designed mechanism) splits stump/butt by construction. **Taken.** |
| Severance tick skips rooted roots | Awake rooted trees cost ~1.4 ms/tick of bond pricing (contact attribution over 156 pieces × 42 trees) for loads a clamped stem cannot fail by while clamped. Rooted pricing is GS-10's structural tick. **Taken** (deferral below). |
| Hot-site discovery skips rooted pieces (`hot_site_discover.rs`, `hot_site_shaft_discover.rs`) | Discovery geometry-scans every `solids.bodies` entry at 10 Hz: 6,500 rooted pieces measured ~19 ms/hot-step (~3.2 ms/tick amortised). Rooted pieces can never be hearths while rooted. One-line filter each, flagged for the heat track. **Taken.** |

Payload: one materialised spruce (156 pieces) encodes **1,171,095 spec
bytes** (cell specs are f64-heavy — far above D6's tens-of-KB estimate;
pinned under 2 MiB in `materialisation_payload_is_bounded`).

Limits / deferrals (also in `docs/future-improvements.md`):
- **Client notch visibility**: rooted stems emit no solid mesh until
  GS-10's wire (procedural trunk only; `TreeCut` carries only the last
  blow height while standing, stump bytes when down). Client prediction
  statics (`tree_view::trunks`) still build centreline cylinders locally
  until GS-10 replaces them with replicated hulls.
- **Rooted pricing deferred to GS-10**: branch bonds of clamped trees are
  not priced by any tick in GS-9 (blows can still sever them by cuts).
- **Rooted branch collision**: branch pieces have no hulls while rooted
  (stem hulls only); a character can pass through a standing crown's
  branches. The fall builds full hulls.
- **Stem foot at z = 0** (GS-1 `stem_solid(0, H)` contract): on a slope the
  downhill cap edge can show at the foot, where the old promoted stem
  started below ground. GS-1 recorded limit, unchanged.
- **Conjugate stump faces**: butt rests full-face on the stump (old
  flat statics top tipped it at once); a balanced butt can creep-sleep
  on face friction instead of falling (measured in the hinge test,
  staged around with a feller's push + lean-ahead pick).
- `Trees.cuts` field, `SavedTrees` legacy fields, and the sim
  save-migration `standing_stem_solid` remain until GS-11/GS-12.

## Addendum: fragment step perf (2026-12-16, engine-fragment-step-perf)

The g3-hand-strokes drag test (154-cell slab, worst tick 51.4 ms
isolated+serial in-gate 78.2 ms) still had its physics leg after the two
addenda above removed hull derivation and the cut handler: pure
`creeer_physics` stepping of the multi-hull slab plus the fresh fragment
island a severing stroke spawns. This addendum profiles and fixes that leg
generically (LAWS 1/5/11/12: the ordinary stepping path, no slab special
case, outcomes bit-identical).

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Gregorius (GDC 2013), the separating-axis test already in `hull_sat.rs` | Face axes + Gauss-map-crossing edge pairs only | Kept algorithm; the win is hoisting per-edge quantities (below), not a new test |
| Box2D / Bullet narrowphase practice | Pairs are tested against cached, precomputed per-shape data (`Placed` here); box corners become a cached hull instead of a rebuild per pair | Adapted the caching half: a shared memoised cuboid hull (pure value) |
| House clean-window estimator (`sim/solid/tests_hulls.rs`, engine-incremental-hull addendum) | Smallest per-window worst over repeated windows on a shared machine | Adopted for the new `tick_budget` test; raw overall worst printed for the record |
| Warm-start/memoised contacts in TGS (existing `WarmMap`) | Reuse last tick's impulses | Already in tree; measured cheap, left untouched |

### Step-0 profile (base f1c085cf, isolated+serial, `--features profile`)

Staged inside `creeer_physics` only (`world/step_perf_tests.rs`): one slab
body with 16 chamfered hulls (36 edges each — a merged slab hull is
many-faced, not a cuboid) resting on a bench box, settled 60 ticks, then 8
fresh born fragments (4 on the slab top, 4 leaning on its side on the bench)
in contact. 9 bodies, 24 shapes, 160 contacts/tick. Cell counts are a
sim-level notion; hull count/sizes replicate the round-9 measurement
(154-cell slab → 16 hulls).

| Phase | Base ms (median tick) | Range over 31 ticks |
|---|---|---|
| detect (broad+sweep+narrow) | ~0.8 | 0.39–3.15 |
| pass setup | ~0.25 | 0.19–0.33 |
| TGS group solve | ~0.75 | 0.60–1.17 |
| after (anchors/sleep) | ~0.06 | 0.05–0.14 |
| **World::step total** | **2.16 median** | **worst 4.43** |

Detect indicted, two exact causes: `edge_query` rebuilt both edges'
directions, lengths and Gauss-map crosses for every one of the
edges² pairs (36×36 per slab–fragment pair, 36×12 per slab–bench pair,
~48 pairs/tick); and every box–hull pair rebuilt the box's hull from
scratch (`Hull::cuboid` per call in `narrow::shapes`).

### The fix (all value-preserving)

- `hull_sat.rs::edge_query`: per-edge direction, length and Gauss cross
  computed once per edge; the Minkowski sign conditions tested with early
  refusal (same products, same order). The dead `minkowski_face` helper
  is deleted with its only caller.
- `hull.rs::cuboid_arc` + `narrow.rs`: the cuboid hull is a pure function
  of its half extents, memoised in a bounded (256-entry, clear-on-full)
  shared cache; box–hull pairs reuse one `Arc<Hull>`. `Hull::cuboid`
  keeps its API (clone of the shared hull).
- `tgs/contact.rs` prepare + `tgs/contact/friction.rs`: contacts with a
  zero rolling lever no longer compute rolling inertias or slip/spin
  (read only under a nonzero lever). Untouched otherwise: the TGS solve
  itself measured ~0.75 ms and stays.

### Measured after

Same staging, isolated+serial: detect median ~0.22 ms (was ~0.8), total
median ~1.25 ms, clean-window worst (5 windows × 31 ticks from the spawn
tick) 1.47 ms on an unloaded machine — inside the 2 ms `World::step`
budget with the handler's 2–4.5 ms headroom restored under the 5 ms
worst-tick law. Outcome pins: all 9 bodies' final poses/velocities after
120 ticks and the scene energy reproduced **bit-for-bit** on base vs
fixed (fix stashed, pins re-run, every digit matched); slab drift under
the fragments 1.05e-10 m over 120 ticks both ways (LAWS 9). All 269
`creeer_physics` tests pass unchanged.

### Measured and rejected

| Proposal | Measurement / reason | Verdict |
|---|---|---|
| Reuse resting-contact narrowphase results across ticks (skip pairs whose poses barely moved) | Would change which contacts are found at the margin (speculative margin is load-bearing for fast bodies) and risks breaking bit-identical poses for ≤0.2 ms after the hoists | Rejected — recorded as a future row |
| Lower TGS iteration counts / early-out threshold for resting groups | Buys speed by loosening convergence (the branch experiment ADR-0071 already rejected) | Rejected (LAWS 11) |
| Cache `Placed` hull transforms per detect item and pass into `hull_hull` | Measured remainder after the hoists is ~0.2 ms detect total; the refactor touches every narrow caller for a fraction of it | Deferred (future-improvements row) |
| Serial detect for small item counts | Parallel detect measured 0.22 ms idle; serial would be slower on the target machine, though more predictable under neighbour load (spikes observed are pool contention, not work) | Rejected |

### Limits (engine-fragment-step-perf)

- **Timing-test load sensitivity** (as before): on this shared machine,
  neighbour load inflates the parallel detect phase alone to 2–6 ms on
  individual ticks (pass/TGS unchanged ~1.0 ms in the same ticks); the
  budget test is judged by the house clean-window estimator in the
  `tick_budget` serial lane, raw worst printed.
- **The real g3 drag tick is not re-measured here** (physics-only staging
  per brief): the drafting lane re-verifies its ≤5 ms assert once this
  merges. The staged scene replicates hull count and contact shape, not
  the server's saw/player bodies.
- No save/protocol change (pure stepping perf, identical outcomes).

## Addendum: wind drag areas wired (GS-10 wind, 2026-12-21)

The wind clause of D3 is wired: bonded compound roots re-price under real wind
loads, with no blow and no tree-only decision code.

**Drag areas.** `NodeBond.drag_area` (m²) is the effective drag area a branch
bond carries at its attachment. `attach_branches` derives it from the same
crown drag model `Tree::wind_on_crown` prices (`trees.rs`): the species crown's
still-air outline area `outline·length·widest` (outline factor 1, 4/3, π/2 by
shape; length = height − crown_base; widest = radius.0 + radius.1·dbh) times the
species' crown drag, shared among the bonded branches by foliage kg (the pipe
model's share, `grow.rs`). Because the sim prices `F = ½·AIR·C_d·drag_area·|v|²`
with its own fixed `C_d = 0.35` (`creeer_sim::solid::bonds_load`
`WIND_DRAG_COEFF`, private there), the bond area carries
`drag_species·outline_area/C_d_sim`, so the sim's algebra reproduces
`wind_on_crown`'s `F = ½·AIR·drag·outline_area·|v|·v` species for species — no
new wind constant (LAWS 2). A bond with no foliage or drag geometry carries
`0.0` (every hand-built bond defaults to it).

**Pricing.** `tick_compound_root` hands `compound_load` one `DragPoint` per
bond above station `s` (its anchor gates the station): area = the bond's
`drag_area`, centre = the branch piece's centre in the root frame (ADR-0071 D3:
per branch bond at the branch centre), and `wind_local = turn.conjugate() *
wind_world`, the sky wind turned into the root frame as `contact_standing`
turns it for the standing path. `structural_severances_stations` therefore
receives the combined gravity + wind `(weight_n, load_at)`; wind-shifted
overturning moments sever an overloaded or precut rooted compound in the tick
with no strike.

**Dirty gating.** `StructuralTickState.last_wind` (world frame) prices the
gate: when `(wind − last_wind).length_squared() > 0.01` (a 0.1 m/s change),
every rooted compound root and every drag-carrying compound root is marked
dirty and woken once; steady wind re-marks nothing (zero cost during steady
wind), and sleeping untouched compounds still sleep. `WIND_CHANGE_EPS_SQ` is
the tolerance, cited to ADR-0071 D3 wind Δε.

**Save.** Bond drag areas ride an additive optional `BDRA` save section
(`(stem entity, branch entity, m²)` per bond, written when any kept bond
carries a finite area), following the `HTID` pattern: older saves carry none
and reload cold-gated (zero drag until re-born); readers skip an unknown
section. No existing fixture changes; `creeer_sim` save tests 61 passed /
20 ignored untouched.

**Tests** (`world/solid_tick_wind_tests.rs`, wired in `world.rs`), release
`cargo test -p creeer_server --release solid_tick_wind`: 4 passed.
A pre-notched rooted spruce (0.95-depth wedge notch downwind at 0.7 m) holds
in calm air over 120 ticks, severs in the structural tick under 20 m/s wind
against the crown with no blow within 600 ticks, and its falling stem lies
downwind of the stump. The same staging under a 5 m/s breeze holds intact
through 600 ticks, settles asleep, and 300 steady-wind ticks re-mark nothing
and sever nothing. A bare compound whose bonds carry `drag_area == 0.0` is
unaffected by a 20 m/s wind change (no sever, bonds intact). Save round-trip:
a compound with nonzero drag areas reloads with them preserved, and 200 wind
ticks in the original and reloaded worlds stay within the solver's tolerance
(≤1e-3 m; the house save tests compare bits only immediately after load —
`building_hinge_save_tests` documents the solver rebuild tolerance).

## Addendum: GS-12 fastening and placement through solids (rows 15, 49; 2026-12-21)

**Status.** Implemented on branch `track` (commits "GS-12 placement..." and "GS-12 stem
fastening..."). Deletes audit rows 15 and 49's special paths; the Eurocode-5 joint law
(`Fastener::law`, ADR-0033) is unchanged.

### What was deleted

- `clear_of_trunks` (`world/trees.rs`) and its five call sites in `world/commands.rs`
  (`Kit`, `Crate`, `Box`, `Ball`, `Frame`): the analytic trunk-distance refusal. Placement
  overlap with a standing stem is now read by the same generic body/contact check as every
  other solid body: `add`/`add_item` lift the thing clear through `lift_clear`
  (`world/spawn.rs`), which reads the rooted compound's hulls through `world.touching`.
  Because the check reads shapes, standing trees about the placement point materialise first
  (`materialise_trees_about`, law 4: what is collided with is what is); no refusal branches
  on trees anywhere in the placement path.
- `let_go_of_tree` (`world/tree_joints.rs`): the height rule is gone. At the sever each
  fastening's ground node follows the fragment holding its anchor
  (`rider_tree_fastenings`, `world/stem_sever.rs`): above the sever plane the node is freed
  from the world (`Support::Free`) and tied `Fixed` (collide) to the falling compound's body,
  so what it held rides the fall; below it the world anchor holds on the clamped stump
  emergently. Old semantics (`felling_the_tree_lets_the_pole_go_and_it_falls`) unchanged in
  outcome: the helper's held-fast-on-axis end is freed, the pole falls with the upper
  compound.
- `Touched::Tree` / `Against::Tree` rekeyed `Touched::Stem` / `Against::Stem` (kind-named
  variants gone; the trunk contact itself stays a player action, G2.9/ADR-0033).
- The fixed tree side in `nailing.rs::sides_at` (audit row 15's `side(wood, 0.3)` of the
  part's own wood): the stem side is now the stem piece's own wood as thick as it is along
  the fastener at the contact station.

### What the stem side reads now (law 2, shape is the truth)

`tree_joint` (`world/tree_joints.rs`) targets the materialised stem piece solid
(`ensure_rooted`), not the analytic grown stem:

- **material law:** the stem piece solid's own `material` id (`solids.bodies[root].material`),
  through the same `side()`/`Fastener::law` Eurocode-5 path as any part-to-part joint;
- **thickness:** `stem_thickness_along` slices the stem solid's cells along the fastener axis
  at the contact station — a raycast chord (enter/exit) in the piece's local frame — never a
  fixed trunk thickness and never the part's wood. `between`, `Placement.contact` and the law
  itself are unchanged.

### Placement verification

- `a_crate_cannot_be_put_down_inside_a_trunk` (new, `world/trees_collision_tests.rs`): a
  crate put down on a standing stem's axis is lifted clear by the generic contact check; the
  assertion reads only generic body contacts (zero tree-specific code in the placement path).
- `trunk_collision_follows_the_curved_trunk` re-pointed from `clear_of_trunks(...).is_err()`
  to the generic refusal (crate beside the bowed trunk never overlaps the rooted stem);
  staging only, the law-4 fact (clearance measures to the leaned curved trunk) unchanged.
- `cargo test -p creeer_server --release trees_collision`: 2 passed.
- Scene spawn rings (`server/play_tests.rs`, `creeer_tools lod_bench`) tolerate the removed
  refusal string by construction (`Err(e) if e != "a tree stands there"`); crates that would
  have been refused are lifted clear instead, none left inside a trunk.

### Fastening verification

- `cargo test -p creeer_server --release tree_joints`: 7 passed before and after; assertions
  unchanged, no test staging re-pointed (the felling test's `let go at once` holds because
  the freed tied end is no longer a held-fast axis end, and the pole falls with the upper
  compound as before).
- Full `cargo test -p creeer_server --release --lib`: 504 passed, 3 failed —
  `server::reach::items_tests::a_client_knows_a_tool_as_a_tool_and_a_flake_as_a_flake`
  (word `axe` vs `tool`) and
  `world::trees_rooted_tests::materialisation_tick_budget_200_tree_stand` (worst tick
  11.042 ms vs 5 ms) **fail on the base commit `68d2919` identically** (proved in a scratch
  worktree: same panics, `548 filtered out`), and
  `world::drag_tests::drag_tests4::tick_budget_worst_tick_mid_cut...` failed only in the
  full-suite run under shared container load and passes alone (1 passed). Wall-clock
  numbers are container-load measurements, not claims.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean; `cargo fmt --all --check`:
  clean.

### Limits

- A freed tied ground node stays in the part's structure after unfastening (mass 1 kg,
  no collision) — cosmetic, noted for GS-15.
- Dust-fragment anchors at strike-commit severance are skipped when re-pointing ties
  (`re_point_fastener_ties` in `solids/commit_root.rs`).


### Review round (after REVIEW.md FIX FIRST)

- Fastening now goes through `crossing()`/`crossing_law` with the stem piece solid as the
  other member (`Against::Stem(root entity)`, pith-axis Bar, own wood, sliced chord along the
  fastener at the contact station read from its cells); `Structure::fix_to` tree use deleted
  (ground node via `Structure::ground_node`, `Support::Free`, tied `Fixed(collide)` to the
  rooted stem body node 0 from creation). `fasten_to_tree` -> `fasten_to_stem`; `Touched::Stem`
  / `Against::Stem` carry the stem solid entity, not a tree id.
- Sever-follow attaches from creation: the rider re-points each tie's rooted side to the
  falling compound above the sever plane (below stays on the stump emergently), and
  strike-commit severs re-point ties to the fragment holding each fastener's anchor
  (`re_point_fastener_ties` in `solids/commit_root.rs`).
- `materialise_trees_about` filters by trunk proximity (grown stem surface at the point's
  height), not base distance; the crate test no longer pre-roots the tree.

## Addendum: a split struck again is driven on (2026-12-23)

A blow is a line. The first along the grain opens a split 1.2 mm wide that holds that very line, so
the next blow at the same place went down it and struck nothing, without a word
(`severed_pieces_round_trip_and_stay_workable`: 38 blows for nothing after the first two). It had
been hidden: a struck piece jumped, and the next line was another. Since the free hand holds it
(ADR-0128) it is struck in the same place.

- A head driven in (`WorkRay::Driven`: a hand's blow) meets the walls of a slit narrower than
  itself 1 cm behind its edge (4 mm, an axe's 25°), and wedges there
  (`contact_work/cast.rs::cast_slit`). Only where the line itself meets nothing.
- The crack it then makes begins at the end of the split it lies in, read off the solid's own
  cells along the grain (`work/patch.rs::run_on`); the energy buys the same new crack area as
  before. In whole matter nothing changed.

**Measured and rejected.** The same for an edge slid along its groove (`WorkRay::Past`): an adze
pushed 6 cm along the grain parted the slab it should groove. Slid lengthwise it does not wedge.

## Addendum: rooting tick budget, a third off the worst tick (2026-12-30, rooting-tick)

`materialisation_tick_budget_200_tree_stand` stood at 4.6-5.0 ms of 5 quiet, 5.2-5.6 with other
work running (future-improvements, measured 2026-12-21). The goal was a real saving, a third less
in the worst tick, with the trees that come out bit for bit the same.

### Step 0: where the tick went (base, phase probes on the same machine, single threaded)

The stand test's timed ticks call `update_rooted_trees(1)` then `step()`; the worst tick was always
tick 29, where `step()`'s own `trees_after_step` scan (every `MATERIALISE_EVERY` ticks, tick
already incremented) lands on the same tick as the direct scan. Phase timers (temporary,
reverted before commit):

| Phase per scan | Base | Calls |
|---|---|---|
| scan bodies / far / dematerialise | 0.02-0.06 ms | 1 |
| branch batches (`advance_pending` loop) | 1.3-3.0 ms | 1-2 a tick |
| of which `attach_branches` (24 pieces) | 0.6-1.0 ms | 1 |
| of which `restand_rooted_body` | 0.3-2.5 ms, growing with crown | 1 |
| `rooted_body`'s `compound_mass` | 0.15-0.8 ms at 156-207 pieces | 1 |
| `refresh_compound_cache` | 0.15-0.77 ms | 1 (immediately after) |
| new-stem ticks: `materialise_with` total | 1.4-2.8 ms | 1 |
| of which fresh span Quickhull (stem hulls, cached after first) | 0.8-1.4 ms | 1 |

The physics step itself (slots `pass`/`group world` ~2.4 ms late ticks under load) is the same
with and without rooting work and is not this task's.

Counted: every branch-batch scan re-derived every piece's exact local measures
(`mass_properties()` per piece, cache miss in `piece_hulls`) inside `compound_mass`, then
`refresh_compound_cache` summed the whole compound a second time in the same tick, and looked
each piece's foliage bond up with a linear `bonds.iter().find` over all bonds per piece
(O(pieces x bonds)).

### The fix (both commits value-preserving; outcomes bit-identical)

- `refresh_compound_cache` no longer re-sums the compound the body build just summed:
  `rooted_body` returns its `compound_mass` triple and `restand_rooted_body` /
  `materialise_with` hand it to `refresh_compound_cache_measured(root, Some(meas))` (a wrapper
  keeps every other caller on `refresh_compound_cache(root)`).
- A solid keeps its own mass properties for the exact cells and density they were worked out of
  (`creeer_sim::solid::body::Measured`; it holds those cells, as its hull cache does). Same bits.
  Measured and rejected on review (2026-12-31): the same kept in the world by (piece id, revision). A
  felled tree's stump is a fresh solid under the trunk's id and at its revision, and was reckoned at the
  whole trunk's 484.5 kg, 6.5 m up, instead of its 53.8 kg
  (`a_spinning_disc_cuts_a_part_still_carrying_its_crown`).
- The foliage bond lookup in the cache rebuild scopes to the root's own bonds (branch ids unique,
  first match unchanged).

### Measured after (same test, same machine, single threaded, many runs)

Budget test, six runs after: worst ticks 2.661, 2.776, 2.814, 2.858, 2.954, 2.717 ms (tick 23/29)
against base runs 4.579-5.841 ms the same hour: about 40 % off the worst tick, past the third
asked. Phase probes after: branch-batch scans 0.8-0.9 ms (was 1.3-3.0), `compound_mass` warm
0.01-0.03 ms a call (was ~0.4 cold per call), cache rebuild 0.03 ms at full crowns (was 0.77).
Noisy full-suite and load runs still see the budget test 5.0-5.3 ms with other work running, as
every wall-clock test in this container does; standalone serial runs stay 2.7-3.0 ms.

Bit for bit: an untracked hash probe over every rooted piece's `encode_solid` bytes and per-root
bond counts (40 paced scans, id order) hashed identically on the base branch (stashed) and after
the change, 6472875920533304795; committed as
`rooted_stand_specs_bit_for_bit_since_the_base_branch`, pinning that value.

### Measured and rejected

| Experiment | Verdict | Reason (measured) |
|---|---|---|
| Pre-populate branch `piece_hulls` sentinels (empty hulls, measures only) so `compound_mass` hits | Rejected | `piece_extreme_vertex` and the fall's `keep_piece_hulls` read hulls from the same map; empty sentinels change the fall's hull reuse and the winkler extreme-vertex path. Separate memo keyed by revision instead. |
| Raise `BRANCHES_PER_SCAN` / `MATERIALISE_PER_SCAN` to finish crowns sooner | Rejected | Pacing bounds the worst tick by construction (ADR-0071 GS-9); a wider job per scan is exactly what the budget test samples. Not a saving. |
| Cache `compound_mass` totals per root revision | Rejected | Piece revisions move independently (a blow cuts one branch); a root-level cache misses almost always and adds invalidation paths. |

# Prior work: one unified matter & damage model

- **Status:** research input to the upcoming `ARCHITECTURE.md` decision (2026-12-10,
  branch `agent/research-matter`, base commit `7571bdc`). No code changed.
- **Question:** felling a tree, splitting a log, knapping flint, sawing a plank and
  breaking a bridge beam must be *one* system — solids of data-driven materials,
  bonded to each other and the ground, driven by contact → stress → material
  response (elastic, plastic dent, chip, split along grain, cut, fracture), with
  gravity and bonds deciding what happens next. Deterministic `f64`,
  server-authoritative, real-time (60 Hz tick; play-scene worst tick ≤ 5 ms on the
  dev machine, reference tick ≤ 10 ms projected to min-spec — `plan.md` §5, §Phase B).
- **Method:** code audit of this worktree (line references below) plus web research.
  Every external claim carries a fetched source link; `[derived]` marks arithmetic
  from those sources, `[unverified]` marks claims I could not fetch this pass —
  treat those as gaps, not facts. No cargo was run (read-only brief).

## 0. Recommendation in one paragraph

**Evolve the current Option B (ADR-0046) into "compound-convex cells + cohesive
bond graph", keep the implicit beam-FEA solver for slender built members, and unify
the two through one material law and one contact-work pipeline** (Candidate A, §4.1).
Cells stay exact convex CSG geometry (sharp 3 mm kerfs, 18 mm planks); what is
missing today is the *bond* layer: every shared cell face (and every beam
cross-section) becomes a cohesive bond with orthotropic strength (Hankinson),
fracture energy `G_c` per crack system, and cutting parameters `R, τ_γ, μ`
(Atkins). Contact work then has exactly two physical outcomes, both from the same
energy budget: material *removal* (tool-swept convex subtraction) and
*stress/damage* in bonds and beam elements (plastic set, cohesive softening,
severance → connected-component split). Felling, riving, knapping, sawing and
bridge collapse all emerge from that (§4.5). Voxel/SDF matter (Candidate B) and
discretise-everything-to-points/bonds (Candidate C: node-beam springs,
peridynamics, bonded particles, tet-FEM) are both rejected as the *server*
representation — for quantified resolution, stability and determinism reasons —
but each contributes mechanisms worth stealing (§4, §7).

---

## 1. What the current code already has — and the gaps to one model

### 1.1 The two matter models that exist today

| Model | Where | Representation | Damage/failure today |
|---|---|---|---|
| **Discrete solids** (ADR-0046 Option B) | `crates/creeer_sim/src/solid/` | `SolidBody{cells: Vec<ConvexCell>, base, cuts, material: String, density, grain: Option<DVec3>, revision}` (`mod.rs:114`) — a rigid union of pairwise-disjoint exact convex polyhedra, built from a compact base primitive plus a replayable `SolidCut` log (`Wedge/Plane/Peel/Bore/KeepComponent/Translate`, `mod.rs:61`). Half-space clipping is exact `f64` Sutherland–Hodgman (`clip.rs:176 split_cell`), mass/inertia exact per cell. Physics export caps at `MAX_PHYSICS_HULLS = 8` hulls by greedy minimum-bloat merge (`mod.rs:30,236`); visual cap `MAX_VISUAL_CELLS = 48`. | Geometry only. A cut either removes a convex tool volume or it doesn't. Connectivity is *binary topology*: `connected_components` (`section.rs:141`) splits pieces whose cells share a face with overlap ≥ `MIN_LINK_AREA = 1e-6 m²` within `TOUCH_EPS = 2e-4 m` (`section.rs:14`). Structural failure exists only as a cross-section check `utilisation = σ_c/f_c + σ_bend/f_bend` from exact slice polygons (`section.rs:45`), used for standing trees at strike time. |
| **Built structures** (ADR-0002/0004/0005) | `crates/creeer_physics/src/structure/` | Nodes (6 DOF) + Timoshenko beam elements; implicit Newmark/BDF2, prefactorised sparse Cholesky, energy-guarded (`docs/adr/0004`). `Material{E, G, ρ, yield, UTS, damping, elongation, hardening, Cowper–Symonds}` and analytic `Section{A, I_y, I_z, J, κ, Z, …}` (`structure/section.rs:9,146`), fed from `creeer_materials::Material` (`engineering.rs:57`: curves vs temperature, `compressive_strength`, wood `across`). | Real constitutive damage: plastic hinges with hardening/rate (`plastic.rs:1`), brittle members break at elastic section modulus `σ·W` (`plastic.rs:35`), fastened joints yield/pull out by Eurocode 5 laws (`fastened.rs`), slender members split to buckle (`buckling.rs`). This *is* a stress→response model — for beams only. |

Contact front-end today: `plan_cut` (`solid/work.rs:100`) maps a strike
(tool `ContactProfile{Blunt,Wedge,Toothed,Auger}` + hit + aim/edge dirs) to one of
six `WorkKind`s and a concrete `SolidCut`; the server applies it, spawns conserved
chips/bark, wears the tool (Archard-ish), and for standing trees checks
`CrossSection::utilisation < 1.0` at the strike height (`crates/creeer_server/src/world/contact_work.rs:145`).
Replication is already the right shape: `SolidSpec{base, cuts}` deterministic
binary codec, clients replay (`solid/codec.rs:214`).

### 1.2 Gaps against "one unified matter model" (numbered for the ADR)

- **G1 — No stress state inside a solid.** Cells are rigid; a `SolidBody` is one
  rigid physics body (`body_for_solid`, `crates/creeer_server/src/world/solids.rs:31`).
  There is no elastic/plastic dent, no internal traction anywhere except the
  tree section check. A blunt hammer blow can only be modelled as removing a chip
  volume or nothing.
- **G2 — Connectivity is binary, not a bond.** Shared-face overlap ≥ 1 mm² either
  connects perfectly or not at all (`section.rs`). No bond stiffness, strength,
  fracture energy, partial damage, or load redistribution; bond strength cannot
  depend on grain angle, face area, or history.
- **G3 — Structural failure is checked at strike time, at one height, with no
  wind.** `contact_standing_tree` slices only at the struck `z`, loads it with
  `Tree::load_at(…, wind = ZERO)` (`contact_work.rs:146`), and only when a blow
  lands. A tree weakened by rot/fire/wind, or a loose solid overloaded by a
  carried load, never re-evaluates. `commit_solid` splits only already-severed
  geometry (`solids.rs:253`).
- **G4 — Built members still use a %-through counter.** Cutting a bridge beam goes
  through `cut_member` (`crates/creeer_server/src/world/unbuilding.rs:84`):
  accumulated removed volume ÷ `notch_volume(½thick, thick)`; at 100 % the element
  is split (`structure.cut_at`). No notch geometry, no reduced section properties
  in the FEA element — the member is full-strength until it vanishes. This is
  exactly the kind of activity-specific counter Principle 14 forbids.
- **G5 — Crowned felled trees bypass solids.** Until limbed, a felled part is a
  `TreePart` hull body handled by `try_limb_or_buck_crowned`
  (`crates/creeer_server/src/world/felling.rs:147`) with its own volume
  accumulation and a "≤ 2 % area left" bucking rule (`felling.rs:197`); only a
  clean limbed log promotes to `SolidBody` (`solids.rs:115`). One tree, two
  matter models, switched by limbing state.
- **G6 — Material data for damage is fragmented and partly hard-coded.**
  `WorkMaterial::wood` hard-codes hardness 35 MPa and `cleave = 0.08·across`;
  stone gets `cleave = 0.15·strength` (`solid/work.rs:26`). The engineering
  materials table has no fracture toughness/energy `G_c/K_Ic`, no orthotropic
  moduli (only scalar `E,G` plus wood `across`), and no cutting parameters.
  `plan_cut` carries tuned constants (`CHIP_K = 0.26`, `WEDGE_FRICTION = 0.30`,
  `work.rs:88`) and classification thresholds (grain alignment > 0.72, end-grain
  > 0.75, grazing < 0.42, hardness ratios 0.25/0.75) that *decide* notch vs
  cleave vs peel instead of letting anisotropic energies decide.
- **G7 — No crack propagation.** A cleave is a pre-planned plane whose extent is
  computed up front from blow energy (`work.rs:218`); a knapping chip is a bounded
  plane slab with clamped depth/span (`work.rs:154`). Nothing advances a crack
  front under sustained wedge pressure, nothing follows a wandering grain, and
  knapping has no platform geometry (EPA, platform thickness) despite the
  experimental evidence that geometry, not blow energy, sets flake size (§3.4).
- **G8 — Non-tool contacts don't do matter work; powered saw is a second path.**
  Only swings through `ContactWork` and the mech saw mutate solids
  (`solids.rs:313 advance_saw_cuts` accumulates blade depth, applies a fixed
  3 mm-kerf plane when depth ≥ 4 cm — no hardness/energy check at all). A falling
  rock landing on a log produces TGS contact impulses but no dent, chip or split;
  the bridge beam under a dropped crate relies entirely on the FEA path.
  Per ADR-0046's own decision these should be *one* pipeline.

None of this invalidates Option B — the geometry core (exact cells, replay log,
component split, section polygon) is what every candidate below needs. The gaps
are all in the *missing bond/stress layer* and in three legacy bypasses.

---

## 2. Games and engines with general destructible/deformable matter

Verdict key: **real** = failure computed from solver force/stress vs material
thresholds; **counter** = HP/progress numbers (Principle-14 fake);
**graph** = real topology, fake loads. All URLs fetched this pass unless flagged.

| System | Matter representation | Damage / fracture rule | Real? | Cost & limits (sourced) |
|---|---|---|---|---|
| **Teardown** (Tuxedo Labs) | True voxels (MagicaVoxel palette = material per voxel; objects ≤ 256³, recommended ≤ 128³, hollow objects split to avoid traversal cost) [modding docs](https://teardowngame.com/modding/index.html) | Face-adjacency connectivity ("voxels touching only at edges/corners will fall apart"); material hardness tiers (Soft/Medium/Hard/Unbreakable) × tool table (sledge = Soft only, blowtorch = Soft + weak metal, guns add Medium, explosives all breakable) [same](https://teardowngame.com/modding/index.html) | graph + counter | Custom voxel engine, fixed 60 Hz `update(dt=0.0166667)` separate from variable render `tick` [same](https://teardowngame.com/modding/index.html); MP≤12 players, host-as-server, identical mod files required [MP docs](https://teardowngame.com/modding-mp/index.html). Multiplayer physics is not deterministically replicated voxel physics — Creëer can't take the model, only the connectivity and tick separation. |
| **Noita** (Nolla) | 2-D falling-sand cellular automata per pixel (solid/liquid/gas/powder) + Box2D rigid bodies whose pixels know their owner cell [80 Level interview](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/) | Per-pixel HP consumed by explosion ray energy (e.g. orb 350 000 vs coal 25 000 HP) *and* a durability threshold gate per material [materials wiki](https://noita.wiki.gg/wiki/Materials). No structural strain: static stone has no collapse rule; explosions convert "good candidate" pixels to collapsing sand, and collapse shapes are carved out as new rigid bodies [interview](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/) | counter + heuristic conversion | 64×64 chunks, dirty rectangles, 4-pass checkerboard ownership so border pixels have exactly one thread owner without atomics [interview](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/). Fire spreads in a *random* direction — not bit-deterministic across machines. Single-player only. |
| **Red Faction: Guerrilla** (Volition) | Geo-Mod 2.0: buildings pre-segmented into rigid chunks held by structural members `[unverified internals]` | `[unverified]` piece size/joint model not fetchable this pass (Wikipedia 429, mirrors 403) | — | Verified cost evidence only: destruction "at a tremendous cost" — 32 ms frame budget with 11 ms spent "before the first pixel is placed"; Guerrilla spaces its destructible pockets far apart so costs don't overlap [GameDeveloper](https://www.gamedeveloper.com/design/designing-for-destruction-part-1-the-cost-of-destruction). Lesson taken: hard per-tick destruction budget. |
| **Instruments of Destruction** (Radiangames) | Vehicle-built demolition sandbox, piece-based buildings `[unverified cell model]` | Physics-driven per store/devlog text [Steam](https://store.steampowered.com/app/1428100/Instruments_of_Destruction/) | real-ish physics, authored content | Dev retrospective: destruction tech hit "limitations… very difficult to work around", code became "a complete mess", visual/scale limits ended the approach [radiangames.com](https://www.radiangames.com/). Cautionary cost evidence for piece-count scaling. |
| **Besiege** (Spiderling) | Player-built block machines (70+ block types), 55 destructible levels [Steam](https://store.steampowered.com/app/346010/Besiege/) | Assembly/joint breakage `[unverified thresholds]` | assembly concept only | Not a matter model — borrow nothing except "joined rigid parts" as a structure concept. |
| **BeamNG.drive** | Node-beam soft body: point-mass nodes, massless spring beams (no bending/twisting; boxes need diagonal braces) [JBeam intro](https://documentation.beamng.com/modding/vehicle/intro_jbeam/) | **Real solver force vs thresholds:** `beamDeform` = force for permanent set, `beamStrength` = force to break; structural beams e.g. `beamSpring 8 000 000` [JBeam intro](https://documentation.beamng.com/modding/vehicle/intro_jbeam/) | **real** | Core runs **2000 updates/s** [architecture](https://documentation.beamng.com/beamng_tech/architecture/); stiff beams + light nodes explode (vendor warning) [JBeam intro](https://documentation.beamng.com/modding/vehicle/intro_jbeam/); deterministic mode exists but vendor admits "other sources of nondeterminism" remain [deterministic mode](https://documentation.beamng.com/beamng_tech/deterministic_mode/). No server-authoritative netcode. |
| **Space Engineers** (Keen) | Block grids (0.5 m small / 2.5 m large cells) | Block HP = Σ component HP; penetration subtracts HP through blocks; "functional line" below which block stops working; 0 HP → scrap, neighbours loosen [damage mechanics](https://spaceengineers.wiki.gg/wiki/Damage_Mechanics) | counter | No stress/strain statics in fetched sources; collisions convert to HP damage. Archetype of the fake to avoid. |
| **Kerbal Space Program** | Unity rigid-body parts (`[unverified]` KSP-specific breaking values — KSP wiki blocked this pass) | Unity primitive it must rest on: `Joint.breakForce/breakTorque` vs solver joint force, `OnJointBreak` callback [Unity docs](https://docs.unity3d.com/ScriptReference/Joint-breakForce.html) | real *if* per-joint values set (unverified) | Per-joint reaction-force breaking is the minimal real bond model; no stress field beyond the joint reaction. |
| **Dwarf Fortress** (Kitfox/Bay12) | Materials with six modes (impact/compression/tension/torsion/shear/bending) × yield/fracture/strain-at-yield [material science](https://dwarffortresswiki.org/index.php/DF2014:Material_science) | Parameters are physics-derived, but application is combat-only per-layer momentum thresholds; wiki notes most tokens unused and only `IMPACT_STRAIN_AT_YIELD` verified effective [strain at yield](https://dwarffortresswiki.org/index.php/DF2014:Strain_at_yield) | real parameters, fake resolution | Steal the parameter *shape* (yield + fracture + strain per mode), not the resolution. It is not a structural solver. |
| **From the Depths** | Voxel block vehicles | HP + armour/AP ratio (`AP>AC` ⇒ full damage else scaled), MSAB stacking bonus 20 % two blocks deep [armour](https://fromthedepths.wiki.gg/wiki/Armour) | counter | No solver stress. |
| **Stormworks** (Geometa) | Block-built vehicles, "vehicle damage" in survival [Steam](https://store.steampowered.com/app/573090/Stormworks_Build_and_Rescue/) | `[unverified]` per-block HP vs joint-stress not fetchable this pass | — | Do not design against it. |
| **Medieval Engineers** (Keen) | `[unverified]` — game page fetched has no structural model; wiki 401/404 this pass | `[unverified]` support-graph rules not asserted | — | Re-fetch before citing (see §9). |
| **Valheim** (Iron Gate) | Building pieces with propagated *support* scalar: `support = parent × (1 − AngledLoss·Distance)`, materials table (wood 100/10, stone 1000/100…), recomputed every 0.5 s, ≤ 50 pieces per recalc [building stability](https://valheim.weirdgloop.org/w/Building_stability) | Graph propagation; wiki itself: "does not work like real materials… resembles pressure in a plumbing system", no per-beam load limit [same](https://valheim.weirdgloop.org/w/Building_stability) | graph (fake loads) | Cheap and deterministic — but heights are tuned (wood pole 16 m) not computed. The *algorithm shape* (iterative propagation over a connection graph, cost-capped) is what Blast ExtStress does with real forces (§2.1). |
| **NVIDIA Blast** (ex-APEX) | **Pre-fractured** hierarchical chunks + support graph (bond = centroid/normal/area between chunks; support chunks form an exact cover) [introduction](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/introduction.html), [definitions](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/definitions.html) | Core damage = bond/chunk **health** [introduction](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/introduction.html); *but* the **ExtStress** extension iteratively spreads forces over the bond graph with independent tension/compression/shear limits, linear+angular momentum, cost ∝ `maxSolverIterationsPerFrame` [ExtStress](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/extensions/ext_stress.html) | graph; stress extension **real** | Pre-fracture only ("future versions *may* support runtime fracturing")[introduction](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/introduction.html); portable binary asset layout for replication [index](https://nvidia-omniverse.github.io/PhysX/blast/index.html). ExtStress is the closest shipped analogue of Candidate A's bond layer — with the iteration count pinned it is also determinism-compatible. |
| **Unreal Chaos Fracture** | `[unverified]` official docs returned JS shell only this pass (dev.epicgames.com Fracture Tool page fetched 200, no body) | `[unverified]` Voronoi/clustering/strain-field claims not asserted | — | Epic's docs body could not be retrieved with available fetchers; re-fetch with a JS-capable browser before the ADR quotes it. Blast (above) covers the same pre-fractured archetype with verifiable sources. |
| **Havok / Bullet / Unity DOTS / Jolt** | No destruction module in fetched docs: Havok catalogue = Physics/Navigation/Cloth [havok.com](https://www.havok.com/); Bullet = collision/rigid/soft robotics, no fracture [bullet3](https://github.com/bulletphysics/bullet3); DOTS Unity Physics advertises a *deterministic* rigid-body system but no fracture [Unity Physics manual](https://docs.unity3d.com/Packages/com.unity.physics@1.3/manual/index.html); Jolt: deterministic input-replication, optional f64, constraints incl. distance springs, soft bodies — no Voronoi/fracture [Jolt](https://github.com/jrouwe/JoltPhysics) | — | substrates only | Lesson: every engine ships *substrate + breakable constraints*; the matter/bond layer is always the game's own. Creëer already has the substrate (deterministic f64 TGS + implicit FEA). |
| **Tree felling in games** | Timberborn: lifecycle seedling→mature→stump, lumberjack harvest state, stump persists until demolished, logs/time per species table [wiki](https://timberborn.wiki.gg/wiki/Category:Trees). Farming Simulator: authored "Fell Trees" tutorials + separate stump-removal step [FS25 Academy list](https://www.farming-simulator.com/newsArticle.php?news_id=280). Minecraft: no tree entity — log blocks + leaf decay by taxicab distance ≤ 6/4 to nearest log [trees](https://minecraft.wiki/w/Tree), [leaves](https://minecraft.wiki/w/Leaves). Lumberjack's Dynasty/Valheim fall mechanics `[unverified]` this pass | All state-machine/block rules; fall direction is authored or emergent from block removal, never from section stress | counter/graph | Contrast with Creëer: current `utilisation ≥ 1` hinge logic is *more* physical than any of these. Keep it, generalise it (§4.5) — do not import stump-state dispensers (though "stump remains until cleared" matches Creëer's felled-part handling naturally). |

### 2.1 What the survey actually teaches

1. **Only three shipped mechanisms compute failure from solver force/stress:**
   BeamNG beams (`beamDeform`/`beamStrength`), Newton-joint `breakForce`
   (Unity/KSP-shaped), and Blast ExtStress's bond-graph force spreading. Every
   other system is HP, tier tables, or support scalars. Creëer's FEA members
   already belong to the real camp; discrete solids do not yet.
2. **Pre-fractured + island detection is the industry shape** (Blast, and
   Teardown's face-connectivity): bond graph defined at authoring/build time,
   damage severs bonds, islands become actors. Creëer's cells+bonds would be the
   same shape with runtime CSG instead of pre-fracture — strictly more general,
   determinism preserved because geometry edits are logged.
3. **Runtime arbitrary fracture (Voronoi meshing mid-game) is avoided by every
   verifiable system** — Blast explicitly defers it. Parker & O'Brien (§3.7)
   enabled tet splitting only by disabling it per-element and making fracture
   order random. For a server-authoritative game, runtime fracture must be
   *event-like and seeded* (crack plane inserted by rule), not emergent meshing.
4. **Cost discipline is always explicit**: Teardown caps object size, Noita
   simulates only dirty chunks, Valheim caps 50 support recalculations per
   0.5 s, Blast's cost is pinned to an iteration parameter, RFG budgets pockets.
   Candidate A must likewise state its per-tick caps (§4.1).

---

## 3. Science and engineering foundations

### 3.1 Wood is violently orthotropic — one strength number cannot work

Eurocode 5 / EN 338 strength classes (values as reproduced in the COFORD
*Handbook on Structural Timber Design to Eurocode 5*
[archive.org text](https://archive.org/download/eurocodea520061031/eurocodea520061031_djvu.txt);
repo's own C24 matches: `data/materials/engineering.ron` ρ 420 kg/m³, E₀ 11 GPa,
f_m,k 24 MPa):

| Class | f_m,k bend ∥ | f_t,0 ∥ | f_c,0 ∥ | f_t,90 ⊥ | f_c,90 ⊥ | f_v shear | E₀,mean |
|---|---|---|---|---|---|---|---|
| C14 | 14 MPa | 8 | 16 | 0.4 MPa | 2.0 MPa | 1.7 MPa | 7.0 GPa |
| C24 | 24 MPa | 14 | 21 | 0.5 MPa | 2.5 MPa | 2.6 MPa | 11.0 GPa |
| C27 | 27 MPa | 16 | 22 | 0.6 MPa | 2.6 MPa | 2.8 MPa | 11.5 GPa |

Derived ratios (C24): tension ⊥/∥ ≈ **1/28**, compression ⊥/∥ ≈ **1/8**,
E₉₀/E₀ ≈ 0.37/11 ≈ 1/30 (also in table). Clear-wood scatter is first-order
(USDA *Wood Handbook* FPL-GTR-190, [archive.org](https://archive.org/details/wood-handbook)):
CoV ≈ 16 % bending, 22 % MOE, 25 % tension ∥, 34 % toughness, 10 % density — so
"characteristic (5th percentile)" vs "mean" is a gameplay decision the data must
name, not hide (§8). `[unverified]` later EN 338 editions revised some entries;
check the current edition before freezing data values.

Strength at grain angle θ — Hankinson's formula (Wood Handbook §5):

```
N(θ) = P·Q / ( P·sinⁿθ + Q·cosⁿθ )     P = ∥ strength, Q = ⊥ strength
```

`n` ≈ 1.5–2 (tension, bending), 2–2.5 (compression); Q/P ≈ 0.04–0.07 tension,
0.03–0.40 compression. O(1) per evaluation — cheap enough per bond/contact.
This one function, fed per-bond/per-contact with the local grain direction, is
what makes "split along grain" and "notch across grain" differ physically
instead of by a branch in `plan_cut`.

### 3.2 Fracture energies and cohesive zones

Wood Handbook Table 5-10 fracture toughness (kPa·√m): Mode I splitting along
grain **K_Ic ≈ 250–517 kPa·√m (0.25–0.52 MPa·√m)**; Mode II in-plane shear
**K_IIc ≈ 1.7–2.2 MPa·√m** — splitting along grain is roughly 4–8× cheaper than
shearing across it, which *is* riving. `[unverified]` Mode III: no fetched
source; per-species TL/RL assignment in the OCR table is range-level only.
Modern anchor: Mode-II fracture energy of Japanese larch measured
**G_f ≈ 1.42–1.53 N/mm = 1.4–1.5 kJ/m²** (Lee et al. 2026,
[doi:10.1186/s10086-026-02262-z](https://doi.org/10.1186/s10086-026-02262-z)).
Warning, derived: converting K→G needs the right orthotropic compliance —
K = 0.35 MPa·√m gives G ≈ 330 J/m² with E⊥ = 0.37 GPa but ≈ 11 J/m² with
E∥ = 11 GPa (isotropic forms in [Qiao et al. 2023](https://doi.org/10.3390/ma16031056)).
**Store G_c per crack system (TL/RL splitting, cross-grain, shear) directly;
do not derive it from a scalar E.**

Cohesive-zone law (Anderson, *Fracture Mechanics* 3e ch.6
[archive.org](https://archive.org/download/fracture-mechanics-fundamentals-and-appl/Fracture_Mechanics_Fundamentals_And_Appl_djvu.txt);
Needleman 1987 [doi:10.1115/1.3173064](https://doi.org/10.1115/1.3173064)):
traction rises to peak `t⁰` then softens; fracture energy is the area
`G_c = ∫ t dδ` [J/m²]. Mixed-mode Benzeggagh–Kenane interpolation
([doi:10.1016/0266-3538(96)00005-x](https://doi.org/10.1016/0266-3538(96)00005-x))
mixes G_Ic/G_IIc by mode ratio. At bond scale (one bond per cell face) this is
exactly BeamNG's two thresholds in physics dress: reversible traction to peak,
then softening work until `G_c` is spent, then severed. Data per material×system:
`t⁰_n, t⁰_s` [MPa], `G_Ic, G_IIc` [J/m²], BK exponent. Process-zone length
`l_cz ≈ E·G_c/(t⁰)²` must span the bond's tributary size or response becomes
mesh-size dependent — at Creëer's cell scale (cm–dm) this is a data-sanity check
the validator can run.

### 3.3 Cutting: Atkins' separation work explains the energy numbers

Atkins, *The Science and Engineering of Cutting* (2009,
[ISBN record](https://openlibrary.org/works/OL16922361W);
[2003 IJMS](https://doi.org/10.1016/S0020-7403(03)00040-7);
[2005 EFM](https://doi.org/10.1016/j.engfracmech.2004.07.014)) extends Merchant's
shear-plane model ([1945](https://doi.org/10.1063/1.1707586)) with a fracture
term — the chip underside/new surface costs `R` [J/m²]:

```
F_c ≈ τ_γ·b·h·cos(β−γ)/(sinφ·cos(φ+β−γ))  +  R·b/tanφ   (+ ploughing if edge radius ρ>0)
u   = F_c/(b·h)  ≡  k_c   [J/m³ ≡ MPa ≡ MJ/m³]      u = τ_γ·f(φ,β,γ) + R/h + ploughing/h
```

Measured wood values (Hlásková et al. 2015 beech sawing,
[doi:10.15376/biores.10.3.5381-5394](https://doi.org/10.15376/biores.10.3.5381-5394)):
force/thickness slopes imply specific cutting energy ≈ **164 MJ/m³ across grain,
≈ 86 MJ/m³ at grain angle** `[derived: slope/kerf]`; separation-work ratios
R∥/R⊥ ≈ 0.009 (beech) / 0.035 (pine) — cutting *along* grain costs one to two
orders less separation work. Pine microtome data (Orlowski et al. 2022,
[doi:10.5552/drvind.2022.0022](https://doi.org/10.5552/drvind.2022.0022)):
R ≈ 2.7 kJ/m² (12 % MC) falling to ≈ 1.2 kJ/m² (20 % MC), τ_γ ≈ 17–20 MPa,
μ ≈ 0.6–0.7 `[unverified: table column assignment from OCR]`. Useful derived
scale: R/h at R = 2.7 kJ/m² is 54 MJ/m³ for a 0.05 mm chip, 5 MJ/m³ at 0.5 mm —
why sharp thin-chip tools transform woodworking energy, and why edge radius
(ploughing) belongs in `ContactProfile`, not a sharpness fudge.

Chip-formation regimes by grain angle (Franz/Noy via Atkins): ∥ grain → Type I
split-ahead (governed by G_Ic splitting — this is riving/cleaving);
⊥ grain → Type III crushing ahead of the edge (governed by compression ⊥);
intermediate → Type II shear. A unified contact law needs per material:
`R(θ), τ_γ(θ), μ(tool,mat)`, ploughing coefficient vs edge radius — all O(1) per
contact. Current `work.rs` constants (`CHIP_K`, fixed `across·0.35` saw work,
`cleave·0.0009` G_Ic estimate at `work.rs:232`) are placeholders for exactly these.

### 3.4 Knapping: geometry decides the flake, energy only gates it

Hertzian cone initiation scales by Auerbach's law `P_c = A·R` (Fisher 1967,
[doi:10.1063/1.1709759](https://doi.org/10.1063/1.1709759)) — initiation only.
Controlled knapping experiments (Dibble & Pelcin 1995,
[doi:10.1006/jasc.1995.0042](https://doi.org/10.1006/jasc.1995.0042);
Pelcin 1997, [doi:10.1006/jasc.1996.0190](https://doi.org/10.1006/jasc.1996.0190);
Dibble & Rezek 2009, [doi:10.1016/j.jas.2009.05.004](https://doi.org/10.1016/j.jas.2009.05.004)):
**hammer mass/velocity contributions to flake mass are "almost negligible" given
exterior platform angle (EPA) and platform thickness** — they must merely exceed
the initiation threshold. Reduced model: potential flake = f(EPA, platform
thickness/depth, surface angle) [geometry]; blow succeeds iff
`E_delivered ≥ G_c·(new surface area) + elastic storage` [energy gate].
Fracture toughness: soda-lime glass K_Ic ≈ 0.89–1.00 MPa·√m (Ray & Dutta 1999,
[doi:10.1179/096797899680381](https://doi.org/10.1179/096797899680381)) ⇒
G_Ic = K²/E ≈ 11–14 J/m² `[derived, E≈70 GPa assumed]` — glass splits almost
free once a sharp crack exists; nearly all blow energy goes elsewhere, which is
why a %-of-blow-energy chip law (current plan note) is structurally wrong.
`[unverified]` no primary flint/chert K_Ic measurement fetched — sandstone
0.36–0.69 and limestone 1.1–1.8 MPa·√m bracket it ([Qiao 2023](https://doi.org/10.3390/ma16031056));
budget a flagged placeholder (0.5–1.0 MPa·√m) plus a measurement task, and keep
grain-size/crumble behaviour data-driven per repo ADR-0030.

### 3.5 Peridynamics and bonded-particle DEM: right offline, impossible at 60 Hz server

Peridynamics (Silling & Askari 2005, [doi:10.1016/j.compstruc.2004.11.026](https://doi.org/10.1016/j.compstruc.2004.11.026)):
nonlocal bonds within horizon δ break at critical stretch
`s₀ ∝ √(G_c/(Eδ))`; bond-based form fixes ν = 1/4 in 3-D (fatal for wood/rock
anisotropy; state-based fixes exist at more cost). Neighbours per point
`≈ (4π/3)m³` for δ = m·dx: m = 2 → ~34, m = 3 → ~113 `[derived]`. Explicit
stability `dt ≲ dx/c`, `c = √(E/ρ)`: wood (E∥ 11 GPa, ρ 420) c ≈ 5.1 km/s ⇒
dx = 5 cm needs dt ≈ 10 µs ⇒ **~1700 substeps per 16.7 ms tick** `[derived]`;
even dx = 0.5 m (meaningless for a log) needs ~170.

Bonded-particle DEM (Potyondy & Cundall 2004,
[doi:10.1016/j.ijrmms.2004.09.011](https://doi.org/10.1016/j.ijrmms.2004.09.011)):
parallel bonds break in tension at σ̄_c or shear at `c̄ + σ_n·tanφ̄`; macro
{E, UCS, tensile, ν} matched by iterative micro-calibration (e.g. Shi et al.
2019 granite calibration, [doi:10.1007/s10035-019-0889-3](https://doi.org/10.1007/s10035-019-0889-3)).
Same CFL wall (`dt ~ dx·√(ρ/E)`, µs–10 µs at cm resolution). Both models also
demand full micro-state replication. **Verdict: offline calibration tools
(fit G_c, process zones) and possibly client-side rubble cosmetics — never the
authoritative matter model.**

### 3.6 Connection graphs: topology is O(V+E), stress is not in the graph

Connected components by BFS/DFS is O(V+E) ([CLRS via BFS](https://en.wikipedia.org/wiki/Breadth-first_search)),
bit-exact with id-sorted adjacency. It answers *what is severed* and fragment
mass/inertia — nothing about notch stress concentration, bending at the
remaining ligament, or load-path redistribution. Adding weakest-link capacities
(`f·A_edge`, Hankinson-adjusted) gives a statically-determinate min-cut check —
better, still blind to eccentricity/dynamics. The practical unification (and
Candidate A): **graph decides separation topology, section/beam checks decide
whether the remaining ligament fails under current loads, cohesive energies
decide what separation cost.** Creëer already owns the middle piece
(`slice_section` exact polygons + FEA σ); it lacks the first/last as data.

### 3.7 Real-time FEM fracture (Parker & O'Brien): admire the constitutive law, reject the runtime

Parker & O'Brien 2009 ([doi:10.1145/1599470.1599492](https://doi.org/10.1145/1599470.1599492),
[author PDF](http://graphics.berkeley.edu/papers/Parker-RTD-2009-08/Parker-RTD-2009-08.pdf);
lineage O'Brien & Hodgins 1999 [doi:10.1145/311535.311550](https://doi.org/10.1145/311535.311550)):
corotational tet-FEM, backward-Euler + CG (tolerance 10⁻³, designer-set iteration
cap), islands split by METIS, fracture by nodal separation tensor eigen-decomposition.
Verified from the paper text: **K blocks stored in f32**; **tet splitting
disabled** (unbounded element growth); fracture detail comes from cosmetic
"splinter" surfaces; **nodes examined in random order**, fracture event count
capped per step; demonstrated envelope ≈ **2400 tetrahedra for one glass scene**
on a 2009 quad-core. Every one of those choices is disqualifying for a
deterministic f64 server (f32, tolerance/iteration-dependent results,
schedule-dependent fracture order), and the resolution is hopeless against a
3 mm kerf: a 0.3×0.3×3 m log at 10 mm tets is ~10⁶ elements `[derived]`.
Borrow: corotational constitutive form (already effectively present in Creëer's
co-rotational beam elements) and island decomposition. Do not adopt tet-FEM.

### 3.8 Convex decomposition & CSG: offline decomposition, online half-space clips

Exact convex decomposition is NP-hard/impractical; V-HACD approximates by
concavity threshold (defaults: 32 hulls; depth 10 ⇒ ≤1024 candidate fragments;
high-accuracy settings "multiple minutes") ([V-HACD](https://github.com/kmammou/v-hacd),
[Mamou et al. 2016](https://doi.org/10.1201/b21177-15)); CoACD (SIGGRAPH 2022)
uses MCTS search, is stochastic unless seeded ([CoACD](https://github.com/SarahWeiii/CoACD)).
Decomposition bounds collision-hull counts; it creates no damage semantics and
must never run per-tick. Online, Creëer's Sutherland–Hodgman cell clipping
([Sutherland & Hodgman 1974](https://en.wikipedia.org/wiki/Sutherland%E2%80%93Hodgman_algorithm);
Ericson *RTCD* §8.3 [doi:10.1201/b14581](https://doi.org/10.1201/b14581)) is
O(V+E) per cell, exact in f64, and — unlike decomposition — produces sharp kerfs
at any thickness. Its known failure mode is slivers under repeated near-coplanar
clips: Creëer's `MIN_CELL_VOL = 5e-7 m³` culling + 48-cell coalescing budget
(`clip.rs:8`, `mod.rs:36`) is the right containment, and bond area-weighting
(§4.1) must conserve total face area when a bond is subdivided by a clip.

### 3.9 Determinism & replication rules that fall out of all of the above

1. Fixed neighbour/edge order by id; fixed-order reductions; no float atomics,
   no hash-map iteration (repo already uses `BTreeMap` ownership patterns).
2. Solvers: fixed iteration counts (Blast's cost knob becomes Creëer's
   determinism knob); no tolerance-early-exit that depends on thread scheduling
   (Parker's CG is the counter-example). Creëer's sparse direct solver is
   bit-identical by construction (ADR-0004).
3. Randomness only as `hash(body_id, revision, tick, event_index)` — replaces
   Parker/Noita-style random fracture order with eigenvalue-descending,
   id-tie-broken order.
4. Replicate *events*, not micro-state: a cut/blow event is ~10² bytes
   (tool pose/velocity, target revision, contact geom); severed bonds are u16
   ids; plastic set replicates as deltas (already `plan.md` §Multiplayer).
   Peridynamics/BPM/tet-FEM would need per-element state per tick — rejected on
   bandwidth alone (`plan.md` budget ≈ 256 kbit/s/client).

---

## 4. Three candidate architectures

### 4.1 Candidate A — Compound-convex cells + cohesive bond graph (+ beam-FEA for slender members)  ★ recommended

**Representation.** Keep `ConvexCell` CSG geometry; add the missing bond layer
and one material-law struct shared by solids and beams:

```rust
struct MatterLaw {           // per material id, from data packs (SI units)
    density: f64,            // kg/m^3
    e_par: f64, e_perp: f64, g_par: f64,        // Pa — orthotropic (wood!). Metals: e_par≈e_perp.
    // strengths [Pa] with a Hankinson exponent each (n≈1.5–2.5):
    f_t_par, f_t_perp, f_c_par, f_c_perp, f_m_par, f_v, hankinson_n: [f64; 4],
    g_split: f64,            // J/m^2 Mode-I along grain (TL/RL avg until split data exists)
    g_cross: f64, g_shear: f64,                 // J/m^2 across-grain opening / shear systems
    r_par: f64, r_perp: f64, tau_par: f64, tau_perp: f64,  // Atkins cutting: J/m^2, Pa
    mu_edge: f64, hardness: f64,                // Pa
    yield_strength: f64, ultimate: f64, elongation: f64, .. // existing ductile set (beams)
}
struct Bond {                // one per shared cell face (internal) — adjacency sorted by id
    a: u16, b: u16, area: f64,                  // m^2 (subdivided area-weighted on clip)
    normal: DVec3, centroid: DVec3,            // body-local
    t_peak: f64, g_c: f64,                     // Pa, J/m^2 — from MatterLaw via Hankinson(θ to grain)
    damage: f64,                               // 0 intact → 1 severed (cohesive softening state)
    plastic_slip: DVec3,                       // permanent micro-slip (dent memory), m
}
struct SolidBody2 {
    cells: Vec<ConvexCell>, bonds: Vec<Bond>,  // bonds derived from shared faces, rebuilt on clip
    base: SolidBase, cuts: Vec<SolidCut>,       // replay log unchanged (codec compat)
    material: u32, grain: Option<DVec3>, weak_seed: u64, revision: u32,
}
```

External bonds (fasteners, root-to-ground, tree-to-stump) are the same `Bond`
type with one endpoint outside the body — one graph for internal + attachment,
exactly Blast's support-graph shape ([ExtStress](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/extensions/ext_stress.html))
but with cohesive `G_c` instead of health, and with runtime CSG crack insertion
instead of pre-fracture. Beam elements keep their existing fields; their
capacities are re-derived from `MatterLaw` (f_m, f_v, elongation…) so a wood
species has *one* data entry feeding `utilisation`, FEA brittle break, bond
peaks and cutting energy.

**Tick algorithm (per awake solid/structure, server):**

1. **Contacts → work events.** TGS contacts and tool strikes both emit
   `WorkEvent{point, normal, slide_driving_vel, tool_profile|null, energy_J,
   impulse}` at the contact. Tool-swing strikes are just contacts whose other
   side is a hand-held tool body — G8 closes by construction.
2. **Removal test (cutting/ploughing).** Contact pressure vs `hardness` and
   sliding work vs Atkins `u(θ) = τ_γ(θ)·f + R(θ)/h + ploughing(ρ_edge)`:
   removed volume `ΔV = E_slide/(u·η)` applied as the *swept* convex profile of
   the tool over the stroke segment (generalising today's Wedge/Plane/Bore
   primitives — they become profile shapes, not action kinds). Mass conserved
   into chips/dust/sliver spawns as today.
3. **Stress test (dent / crack / fracture).** Residual impulse + gravity/external
   loads spread over bonds/beams by a **fixed-iteration, fixed-order relaxation**
   (≤ 4 iterations, distance-capped from contacts/supports; cost stated per body,
   §4.1 costs). Bond traction vs `t_peak(θ)` starts cohesive softening
   (`∫t dδ` accumulates toward `G_c`); beam measures vs capacities drive existing
   plastic flow. A bond whose damage reaches 1 on a *plane inside a cell*
   (not only at faces) triggers crack insertion: clip the cell by the crack
   plane (normal = weakest-energy direction weighted by principal tension),
   create the two new sub-bonds. Severance → existing connected-component split
   → rigid fragments with exact mass/inertia.
4. **Structural tick.** Slender bodies: existing FEA step (already implicit,
   energy-guarded, ~1.7–1.9 ms p50 for a 4 832-beam bridge on 7800X3D,
   ADR-0004 addendum). Chunky solids: critical-section utilisation as today,
   but evaluated **every tick for every ring/bond-section under current loads
   including wind and carried loads** — G3 closes. When utilisation crosses 1,
   bonds along the tension side soften progressively (creak emission exists:
   `creeer_audio::happenings::creak` already keys on utilisation).

**Costs `[derived from current measurements]`.** Per cut: clip < 50 µs at
12–60 verts/cell (ADR-0046), bonds rebuilt incrementally only for touched cells
(area-weighted subdivision, O(touched faces)); component split O(V+E) over
≤ 48 cells ≈ 10²–10³ ops. Stress spread: ≤ 200 bonds × 4 fixed iterations ≈
800 f64 ops/body/tick — noise against the 5 ms play-scene budget. The expensive
path remains FEA, already budgeted/measured (reference tick 3.4–3.9 ms at
20 000 beams after F7.6, ADR-0004). Memory: bonds ≈ 48 B × ~150/body ≈ 7 KB
worst case vs body 1–4 KB today (ADR-0046) — acceptable, and most bodies sit at
1–10 cells.

**Determinism/replication.** Bonds derived deterministically from cells+cuts;
damage/sever events appended to the same replay discipline as `SolidCut`
(new `SolidCut::Sever{bond}` / damage deltas are u16+f64, ~10 B). Fixed
iteration counts and id-order traversal everywhere (§3.9). Late join = base +
cut log + sever log + rigid states — today's `SolidSpec` codec extends, doesn't break.

**Weaknesses (honest).** (i) Crack direction is rule-inserted planes, so crack
paths are biased toward face planes and principal-tension/grain-weakest planes —
far freer than Blast pre-fracture, less free than tet-FEM's (disabled) splitting.
(ii) The slender/chunky boundary (when a member is FEA vs cells) needs a physics
rule (aspect ratio + bond-section equivalence), §9. (iii) Cohesive softening at
cell scale smears the process zone over one bond length; acceptable at cm cells
with G_c regularisation (§3.2), wrong at mm cells — guard with minimum cell size
already present (`MIN_CELL_VOL`). (iv) Implementation is an evolution, not a
rewrite — which also means G4/G5/G7 legacy paths must be actively deleted, or
the "unified" claim stays false in code.

### 4.2 Candidate B — Voxel / SDF cellular matter (Teardown/Noita shape)

**Representation.** Sparse voxel octree (Creëer's terrain already is one:
32³ chunks, Surface-Nets meshing, edit-log brushes — ADR-0006) extended to
discrete parts: per-cell material id + damage, 6-connectivity islands, dirty
-chunk updates (Noita's 64×64 + checkerboard ownership
[interview](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/)).

**Costs.** Resolution is the wall (ADR-0046 already measured this rejection):
18–25 mm planks and 3 mm kerfs need ≤ 1.5 mm cells to resolve (Nyquist);
5 mm cells ⇒ 200³ = 8×10⁶ cells ≈ 8–16 MB per m³ `[derived]` and ×64 CPU vs
20 mm. At 2 cm, kerfs vanish and notches stair-step — violating the smooth,
never-blocky art rule (`docs/art-style.md`). Physics needs convex hulls per
fragment anyway: runtime V-HACD on fresh fragments is minutes-class offline
work (§3.8), so B degenerates to cube-merged hulls with wrong inertia/contacts.
Stress inside the lattice still needs a bond model — B alone reduces to
Teardown's tier table / Noita's HP (counters, G-class fakes).

**Determinism.** CA rules are trivially deterministic *sequentially*; Noita's
threaded checkerboard + random fire direction show how easily that is lost.
Server replication = cell-change events (cheap), but authoritative rigid-body
islands spawned from voxel splits need the same event discipline as A.

**Emergence.** Felling: cut cells at base, island above becomes rigid body —
works at coarse res, direction from cut side only if a hinge rule is added.
Splitting: needs anisotropic HP along grain (a counter wearing a Hankinson hat).
Knapping: remove cells by energy/HP — flake shape is grid noise.
Sawing: kerf below resolution — fails outright. Bridge: connectivity collapse
only; no bending stress, no plastic hinge, no progressive failure — a beam
"falls" when its last cell disconnects, i.e. Valheim-with-cubes.

**Verdict: reject for discrete solids** (keep for terrain, where it already
belongs). Steal: dirty-region updates, per-tick work budgets, stump/state
persistence lessons from §2 tree survey.

### 4.3 Candidate C — Discretise matter into points+bonds (node-beam / particles / tet-FEM)

One family: replace volume by nodes joined by breakable bonds at spacing `h`;
failure = bond softening/breakage under solver force. Three flavours:

- **C1 node-beam springs (BeamNG):** beams carry axial force only; deform/break
  thresholds on beam force [JBeam](https://documentation.beamng.com/modding/vehicle/intro_jbeam/).
  Needs 2000 Hz explicit steps for stiffness (vendor figure) and explodes when
  stiff/light. Bending requires diagonal lattices (shear behaviour grid-biased).
  Deterministic mode admitted incomplete by vendor.
- **C2 bonded-particle DEM / peridynamics:** §3.5 — CFL demands ~10²–10³
  substeps/tick at cm resolution `[derived]`; ν-locking (bond-based) fights
  wood/rock anisotropy; calibration is iterative/offline. Micro-state replication
  is bandwidth-fatal.
- **C3 tet-FEM (Parker & O'Brien):** §3.7 — f32 stiffness, random-order
  fracture, splitting disabled, ~2400 tets/scene demonstrated. At kerf
  resolution (≤ 3 mm elements) a single log needs ~10⁷ tets `[derived]`.

**Emergence.** Cutting = sever bonds inside tool volume (clean, but jagged at
mesh resolution and energy accounting must still come from Atkins — C supplies
no cutting law). Splitting along grain works *only if* the lattice is aligned
with grain (pre-biased crack paths — the lattice *is* the special case).
Knapping flakes are mesh-shaped. Sawing needs `h ≪ kerf`. Bridge bending needs
beam (not spring) elements — at which point C1/C3 collapse into Creëer's
existing FEA, which is implicit, f64, bit-deterministic and measured fast
(ADR-0004): the correct member of this family already exists in-tree.

**Verdict: reject as the matter representation.** Steal: (i) BeamNG's
deform-then-break two-threshold bond semantics → Candidate A cohesive bonds;
(ii) offline peridynamics/DEM/FEM to *calibrate* G_c/process-zone data;
(iii) nothing else — Creëer's FEA already covers the legitimate runtime use.

### 4.4 Side-by-side

| Criterion | A: cells + cohesive bonds (+FEA slenders) | B: voxel/SDF cells | C: points + bonds / tet-FEM |
|---|---|---|---|
| Thin features (3 mm kerf, 18 mm plank) | exact (CSG) | fails (Nyquist, ADR-0046) | fails (`h ≪` feature ⇒ explodes count) |
| Dent / plastic set | plastic slip on bonds + existing FEA hinges | no (HP only) | yes (native) |
| Crack path freedom | rule-inserted planes at faces/weakest dir. | grid faces | mesh faces (biased) |
| Stress realism | sections + bond traction spread; FEA for beams | connectivity only | full field, wrong cost |
| Cost/log, /bridge | ~50 µs/cut `[measured ADR-0046]`; bridge FEA 1.7–1.9 ms p50 `[ADR-0004]` | ≥64× cells at needed res `[derived]` | 10²–10³ substeps/tick `[derived §3.5]`; tet-FEM 2400/scene `[Parker]` |
| Determinism | fixed-order, fixed-iteration, replay log | sequential-only; threading hazards | CG tolerance/order hazards (§3.7) |
| Replication | cut+sever events ~10² B/event | cell diffs (cheap, but hulls?) | micro-state/tick — fatal |
| Art style | sharp smooth faces | blocky (ruled out) | mesh facets at surface |
| Implementation risk | evolution of shipped code; delete 3 legacy paths | new subsystem + hull problem unsolved | rewrite of physics core; stability research project |

**Current code is closest to Candidate A by construction** (ADR-0046 Option B
was chosen over local SDF bricks for exactly the §4.2 reasons) — A is that
decision completed with the bond layer it deferred.

---

## 4.5 How the five activities emerge under Candidate A (no per-activity code)

- **Felling a tree.** Standing stem = ring cells with section bonds; roots =
  external bonds to ground cells. Axe blows remove wedge volume by Atkins
  across-grain work (today's behaviour, energy now from `R(θ),τ_γ(θ)`).
  *Every tick*, gravity moment (existing `Tree::load_at`, now with wind)
  evaluates utilisation at every ring section (G3 fix); tension-side fibres'
  bonds soften as σ→f_t(θ), compression hinge (existing `hinge()` geometry)
  carries the pivot. At utilisation ≥ 1 the section bonds sever in tension
  order → component split → upper stem becomes a falling rigid/FEA body on the
  hinge, stump stays rooted. No felling script, no %-through.
- **Splitting a log (riving).** Wedge driven along grain: contact work first
  pays ploughing/compression at the edge, residual opening traction loads bonds
  on the longitudinal crack plane. Because `G_split ≈ 10² J/m²` ≪ `G_cross`
  (§3.2), the crack advances while `E ≥ G_split·ΔA` (Griffith balance in the
  cohesive law), following the per-cell grain field; seeded per-bond strength
  variation (hash of bond id, §3.9) gives natural run-outs. Planks emerge when
  the front reaches the end — and a careless blow *across* grain pays
  `G_cross` and merely dents/chips. Same law, opposite outcome.
- **Knapping flint.** Striker contact on a platform: EPA/platform thickness read
  from the actual convex faces at the hit; potential flake geometry from §3.4
  experiments; energy gate `E ≥ G_c·A_flake(+storage)`. Pass ⇒ flake separated by
  a cone-flare plane insertion (Hertzian cone approximated by the weakest plane
  through the platform edge) and spawned as a sharp-edged solid; fail ⇒ cohesive
  damage in nearby bonds (incipient bruising) with no volume loss. Hardness also
  gates the *striker's* wear/damage by the same Archard law for both sides.
- **Sawing a plank.** Toothed profile sliding: each stroke removes
  `ΔV = E_stroke/u(θ)` as a swept kerf slab (today's Plane cut, energy now
  Atkins-derived, rip vs crosscut differing via `R(θ)`). Powered circular saw
  feeds the identical `WorkEvent` from mech power instead of swing KE (G8 fix);
  when kerf severs the last bonds across the section, components split.
  Sawdust mass = removed volume × ρ, conserved as today.
- **Collapsing bridge beam.** Built members stay FEA beams (slender rule, §9):
  overload → plastic hinge (steel) or brittle σ·W break (timber, existing
  `plastic.rs` path) → element sever → loads redistribute through FEA + fastened
  joints (Eurocode slip/yield/pull-out) + TGS contacts next tick → progressive
  collapse. Chopping a beam: tool contact removes notch volume *and* shrinks the
  element's `Section{A,I,W,Z}` to the notched polygon (exact `slice_section`
  math on the member frame) — capacity drops continuously and the beam fails
  under load by the same law, replacing G4's counter. A dropped crate does the
  same through impact `WorkEvent`s (G8).

## 6. Migration sketch (for the ADR, ordered, each step shippable)

0. **Data first:** add orthotropic strengths, `G_c` systems, Atkins `R/τ_γ/μ`,
   hardness to `creeer_materials` + species/rocks; validator range/process-zone
   checks; delete `WorkMaterial` hard-codes. *(Closes G6 data half.)*
1. **Bonds in `SolidBody`:** derive from shared faces at build/clip time
   (area-weighted inheritance), id-sorted adjacency; `connected_components`
   reads bonds (severed = damage 1). Replay-compatible: bonds are derived, only
   sever/damage events enter the log.
2. **Energy-first `plan_cut`:** swept-profile removal with `u(θ)`; keep current
   geometries as profiles; remove classification thresholds as the energy law
   proves out in tests (felling/knap benches are the gate). Log remaining
   heuristics in `docs/future-improvements.md`.
3. **Structural tick for solids:** per-tick section/bond utilisation incl. wind
   and carried loads; progressive tension-side severance; creak feeds min-cut
   warning already synthesised.
4. **Kill the bypasses:** `cut_member` → section-reduction in FEA; crowned tree
   parts promote whole (branches as tapered cell chains with node bonds) so
   limbing/bucking are ordinary contacts; mech saw → `WorkEvent` producer.
   *(G4, G5, G8.)*
5. **Impact work:** TGS contact impulses emit `WorkEvent`s (dent/chip/split from
   falls and crashes), same pipeline as swings.
6. **Validation (invariant gates, repo style):** log-split force vs `G_split`
   bracket; saw `k_c` vs Hlásková order-of-magnitude; knap flake energy gate vs
   Dibble–Pelcin geometry; existing bridge proof-load + play-benches (`fell`,
   `knap`) unchanged or improved; determinism hash on replay of cut+sever logs.

## 7. Measured and rejected (this research)

| Candidate / mechanism | Verdict | Deciding evidence |
|---|---|---|
| Voxel/SDF for discrete cuttable parts | **Rejected** (terrain keeps SDF, ADR-0006) | 3 mm kerf / 18 mm plank Nyquist + ×64 cost (ADR-0046); runtime hull problem (§3.8) |
| Peridynamics / bonded-particle DEM as server matter | **Rejected** (offline calibration only) | CFL ~1700 substeps/tick at 5 cm wood `[derived §3.5]`; ν-locking; micro-state replication |
| Tet-FEM runtime fracture | **Rejected** | f32, random-order fracture, splitting disabled, 2400 tets/scene (Parker & O'Brien 2009 §3.7) |
| Node-beam spring matter (BeamNG-style) for solids | **Rejected as runtime** (threshold semantics borrowed) | 2000 Hz explicit core; no bending; vendor nondeterminism admission |
| HP counters / tier tables / support scalars (Space Engineers, Teardown tiers, Valheim support, Noita HP) | **Rejected as laws** | counters, not stress (Principle 14); Valheim's own docs disclaim realism |
| Runtime Voronoi fracture (Chaos-shaped) | **Not assessed — `[unverified]`** | Official docs body unfetchable this pass; Blast's pre-fractured design explicitly defers runtime fracture |
| V-HACD/CoACD at runtime | **Rejected** (authoring-time only) | minutes-class, stochastic unless seeded (§3.8) |

## 8. Open questions for `ARCHITECTURE.md`

1. **Slender/chunky boundary rule:** when is a part FEA-beam vs cell-chain?
   Proposed physics inputs: aspect ratio, whether bending stress gradient across
   the section matters (span/depth), existing `member_boxes` rectangularity.
   Must be a *representation* rule, never an activity rule.
2. **Cell↔member promotion:** when a beam is chopped, promote local segment to
   cells, or only shrink its `Section`? (Shrink first — simpler, §4.5; promote
   only if playtests demand visible notch splintering.)
3. **Mean vs characteristic strengths:** deterministic solver feeding f_m,k
   (5th percentile) makes everything weaker than average — decide per use
   (survival vs creative) in data, loudly.
4. **Flint/chert G_c measurement** and wood Mode-III/`G_IIIc` data: flagged
   placeholders until measured (§3.4, §3.2).
5. **Re-fetch failures before quoting:** Chaos Fracture internals, RFG Geo-Mod
   piece/joint model, KSP part breaking values, Medieval Engineers statics,
   Stormworks detachment — all `[unverified]` above due to JS walls/401/403/429
   this pass. None is load-bearing for Candidate A.
6. **Crack-seed variation:** per-bond strength scatter from seeded hash keeps
   determinism and gives run-out realism — but how much scatter (Wood Handbook
   CoVs §3.1 say 16–34 %)? Needs a data field, not a constant.

## 9. Sources

Games/engines: [Teardown modding](https://teardowngame.com/modding/index.html) ·
[Teardown MP](https://teardowngame.com/modding-mp/index.html) ·
[Noita interview](https://80.lv/articles/noita-a-game-based-on-falling-sand-simulation/) ·
[Noita materials](https://noita.wiki.gg/wiki/Materials) ·
[RFG cost](https://www.gamedeveloper.com/design/designing-for-destruction-part-1-the-cost-of-destruction) ·
[Instruments dev](https://www.radiangames.com/) ·
[BeamNG JBeam](https://documentation.beamng.com/modding/vehicle/intro_jbeam/) ·
[BeamNG architecture](https://documentation.beamng.com/beamng_tech/architecture/) ·
[BeamNG determinism](https://documentation.beamng.com/beamng_tech/deterministic_mode/) ·
[Space Engineers damage](https://spaceengineers.wiki.gg/wiki/Damage_Mechanics) ·
[Unity Joint.breakForce](https://docs.unity3d.com/ScriptReference/Joint-breakForce.html) ·
[Dwarf Fortress materials](https://dwarffortresswiki.org/index.php/DF2014:Material_science) ·
[DF strain](https://dwarffortresswiki.org/index.php/DF2014:Strain_at_yield) ·
[FtD armour](https://fromthedepths.wiki.gg/wiki/Armour) ·
[Valheim stability](https://valheim.weirdgloop.org/w/Building_stability) ·
[Blast introduction](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/introduction.html) ·
[Blast definitions](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/definitions.html) ·
[Blast ExtStress](https://nvidia-omniverse.github.io/PhysX/blast/docs/api/extensions/ext_stress.html) ·
[Blast index](https://nvidia-omniverse.github.io/PhysX/blast/index.html) ·
[Havok](https://www.havok.com/) · [Bullet3](https://github.com/bulletphysics/bullet3) ·
[Unity Physics](https://docs.unity3d.com/Packages/com.unity.physics@1.3/manual/index.html) ·
[Jolt](https://github.com/jrouwe/JoltPhysics) ·
[Timberborn trees](https://timberborn.wiki.gg/wiki/Category:Trees) ·
[FS25 forestry](https://www.farming-simulator.com/newsArticle.php?news_id=280) ·
[Minecraft trees](https://minecraft.wiki/w/Tree) · [Minecraft leaves](https://minecraft.wiki/w/Leaves)

Science: [Wood Handbook (archive.org)](https://archive.org/details/wood-handbook) ·
[Eurocode-5 handbook / EN 338 classes](https://archive.org/download/eurocodea520061031/eurocodea520061031_djvu.txt) ·
[Anderson Fracture Mechanics](https://archive.org/download/fracture-mechanics-fundamentals-and-appl/Fracture_Mechanics_Fundamentals_And_Appl_djvu.txt) ·
[Lee et al. 2026 Mode-II larch](https://doi.org/10.1186/s10086-026-02262-z) ·
[Qiao et al. 2023](https://doi.org/10.3390/ma16031056) ·
[Needleman 1987](https://doi.org/10.1115/1.3173064) ·
[Benzeggagh & Kenane 1996](https://doi.org/10.1016/0266-3538(96)00005-x) ·
[Atkins 2003](https://doi.org/10.1016/S0020-7403(03)00040-7) ·
[Atkins 2005](https://doi.org/10.1016/j.engfracmech.2004.07.014) ·
[Merchant 1945](https://doi.org/10.1063/1.1707586) ·
[Hlásková et al. 2015](https://doi.org/10.15376/biores.10.3.5381-5394) ·
[Orlowski et al. 2022](https://doi.org/10.5552/drvind.2022.0022) ·
[Dibble & Pelcin 1995](https://doi.org/10.1006/jasc.1995.0042) ·
[Pelcin 1997](https://doi.org/10.1006/jasc.1996.0190) ·
[Dibble & Rezek 2009](https://doi.org/10.1016/j.jas.2009.05.004) ·
[Cotterell 1987](https://doi.org/10.2307/281378) ·
[Fisher 1967 Auerbach](https://doi.org/10.1063/1.1709759) ·
[Ray & Dutta 1999 glass](https://doi.org/10.1179/096797899680381) ·
[Silling & Askari 2005](https://doi.org/10.1016/j.compstruc.2004.11.026) ·
[Javili et al. 2018 peridynamics review](https://doi.org/10.1177/1081286518803411) ·
[Potyondy & Cundall 2004](https://doi.org/10.1016/j.ijrmms.2004.09.011) ·
[Shi et al. 2019 BPM calibration](https://doi.org/10.1007/s10035-019-0889-3) ·
[Parker & O'Brien 2009](https://doi.org/10.1145/1599470.1599492) ·
[Parker PDF](http://graphics.berkeley.edu/papers/Parker-RTD-2009-08/Parker-RTD-2009-08.pdf) ·
[O'Brien & Hodgins 1999](https://doi.org/10.1145/311535.311550) ·
[V-HACD](https://github.com/kmammou/v-hacd) · [CoACD](https://github.com/SarahWeiii/CoACD) ·
[Mamou et al. 2016](https://doi.org/10.1201/b21177-15) ·
[Sutherland–Hodgman](https://en.wikipedia.org/wiki/Sutherland%E2%80%93Hodgman_algorithm) ·
[Ericson RTCD](https://doi.org/10.1201/b14581)

Repo-local: `docs/adr/0046-unified-solid-interactions.md`,
`docs/adr/0004-structural-dynamics-solver.md`, `docs/adr/0005-contacts-impacts-plasticity.md`,
`crates/creeer_sim/src/solid/{mod,clip,ops,section,work,codec}.rs`,
`crates/creeer_physics/src/structure/{section,plastic,mod}.rs`,
`crates/creeer_materials/src/engineering.rs`,
`crates/creeer_server/src/world/{contact_work,solids,felling,unbuilding}.rs`,
`plan.md` (Principle 14, §5 budgets), `status.md`.

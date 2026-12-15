# Creëer — target architecture for wave 3

- **Status:** target design, 2026-12-10. Authority: `LAWS.md`. Sources: `docs/audits/g3-architecture-audit.md`, `docs/audits/quality-map.md`,
  `docs/audits/g3-interaction-audit.md`, `docs/research/unified-matter-prior-work.md`, ADR-0046/0047/0048/0049/0050/0053, `playtest-notes.md`. Names below are
  the names in the code at the time of writing.
- **Decision in one line:** Candidate A from the research — compound-convex cells plus a cohesive bond graph, one material law, one contact-work pipeline, beam
  FEA only as the solver for slender members — because it is the only candidate that keeps 3 mm kerfs, deterministic `f64` replay and the 60 Hz tick budget at
  once.
- **Already landed, not wave-3 work:** kinematic placing deleted, one grip carry (`agent/pickup-look`, ADR-0036 amended 2026-12-10); `MechWorld` saved as `MECH`
  in save v16 (ADR-0049); client chalk preview, action labels and "% through" display deleted (ADR-0053); banned-words and dependency checks in `cargo xtask`
  (ADR-0051); adaptive snapshot interpolation (ADR-0050). The audits predate some of this at base `7571bdc`; re-check their test lists on the branch tip before
  starting the branch that touches them (§6).

## 1. The matter model — one representation of a physical thing

### 1.1 Truth and derived data

| | Type | Role |
|---|---|---|
| **Truth** | `creeer_sim::solid::SolidBody { shape: Shape, material: String, density: f64, grain: Option<DVec3>, revision: u32 }` with `enum Shape { Recipe(SolidBase), Cells(Vec<ConvexCell>) }`, plus external bonds (§1.3) | The physical thing as it is now: an untouched thing is its recipe (`SolidBase`: rings, box, lump — the cheapest exact description); the first change turns it into its current cells, each face tagged with its surface (§1.1 rule f). No edit history is kept (user decision 2026-12-10: the object is the truth, a cut is only a message). Owned by the server per entity (`world/solids.rs: Solids.bodies`), replicated as `SolidSpec` (`solid/codec.rs`), saved (§4). |
| **Derived, rebuilt** | cells of a `Recipe` (built on demand, rule d); `bonds: Vec<Bond>` (§1.3); physics `creeer_physics::world::Body` with ≤ 8 `Hull`s (`SolidBody::physics_hulls`, `MAX_PHYSICS_HULLS`), mass/inertia from `mass_properties()` | Rebuilt deterministically from the shape by `body_for_solid` (`world/solids.rs:31`) whenever `revision` changes (`commit_solid`). Pose and velocity live in the physics `Body` and are saved in `WRLD`; shape never lives there. |

Rules: (a) a thing is born as a `SolidBody` — there is no lazy promotion (`ensure_solid` is deleted, §5); (b) fragments after a sever keep the parent `base`
plus a `KeepComponent` cut today; instead a fragment is its own object with its own cells, never a reference to its parent (a chip is a small object); (c) a body that cannot be rebuilt from a spec must not exist — no
entity may be physics-only matter (today's orphan-Hull bug after load is exactly this, §4); (d) derived data is a cache, built on demand and droppable: a
forest's thousands of untouched trees are recipes, and their cells and bonds are built only when touched, loaded or near a player, and dropped again when far
(LAWS 11). That is caching the same truth, not a second representation, so it is not promotion. (e) A change is applied to the current cells by the same code
on server and client (`SolidCut` is the message: wedge, plane kerf, peel, bore, sever), so both hold bit-identical cells; a client whose revision does not
follow is sent the whole current shape. (f) Every cell face keeps a surface tag (bark of ring k of the recipe's curved stem, cut wood with the stem-local frame
for growth rings, split face along grain, knapped stone…) so stored cells still draw round and textured: flat-faced storage never makes things look blocky. (g)
Slivers: after a change, cells under a minimum size (pack data per material) merge into a neighbour or leave as `Bulk` dust, mass conserved.

### 1.2 Materials are data: one `MatterLaw` per material id

One pack row per material id (engineering materials, wood species and rocks all reference it) supplies every number the solvers read; code holds no material
constants (LAWS 2). Fields (SI units):

- `density` kg/m³; orthotropic `e_par, e_perp, g_par` Pa (wood: `e_perp ≈ e_par/30`; metals: equal).
- Strengths Pa: `f_t_par, f_t_perp, f_c_par, f_c_perp, f_m_par, f_v`, each with a Hankinson exponent `hankinson_n[4]` (2–2.5); strength at grain angle θ from
  Hankinson's formula (research §3.1).
- Fracture energies J/m²: `g_split` (along grain), `g_cross`, `g_shear`. Stored directly, never derived from a scalar `E` (research §3.2: `K→G` conversion is
  off by 30× either way).
- Cutting (Atkins): `r_par, r_perp` J/m², `tau_par, tau_perp` Pa, `mu_edge`; `hardness` Pa (Vickers).
- Ductile set for FEA: `yield_strength, ultimate, elongation` (today's `physics::structure::Material` fields).
- Friction is pair data, not a bond: `friction(a, b) -> mu` from a symmetric pack table; the disagreeing code
  literals (0.5–0.9 across physics and server defaults, incl. `body_for_solid`'s 0.6) are deleted and bodies take
  their pair value at build.

`creeer_sim::items::kit::Densities` is the only lookup facade (`law(id)`, plus today's `across/hardness` kept as shorthands during migration).
`WorkMaterial::wood()/stone()` (`solid/work.rs:26,36`, with hard-coded 35 MPa hardness and 0.08/0.15 ratios) is deleted; `plan_cut` reads `MatterLaw` and
`grain: Option<DVec3>` instead of `is_wood: bool` and an `across` scalar. The oak-points-at-birch data bug is fixed in the same branch (§5 W3-1).
Thermal/chemical fields stay in `creeer_materials::Material`; `MatterLaw` is the damage/cutting view of the same row.

### 1.3 Bonds: internal faces and external attachments are one type

```rust
pub enum BondEnd { Cell(u16), Body(EntityId), Ground, Node(NodeId) } // body-local / world refs, id-sorted
pub struct Bond {
    pub a: BondEnd, pub b: BondEnd,
    pub area: f64,              // m² of shared face (subdivided area-weighted when a clip cuts a face)
    pub normal: DVec3, pub centroid: DVec3,   // body-local for Cell–Cell bonds
    pub t_peak: f64,            // Pa, peak cohesive traction from MatterLaw via Hankinson(grain angle)
    pub g_c: f64,               // J/m², fracture energy for this face's crack system
    pub damage: f64,            // 0 intact → 1 severed (cohesive softening state)
    pub slip: DVec3,            // m, permanent micro-slip: dent memory / plastic set
}
```

- **Internal bonds** (one per shared cell face) are derived at `from_base`/`replay`/`apply`, like cells. `connected_components` (`solid/section.rs`) reads bonds
  with `damage < 1` instead of today's binary `MIN_LINK_AREA` overlap test; the overlap becomes the derivation of `area`.
- **External bonds are stored truth** (in the spec/save, §4): root-to-ground, branch-to-stem node bonds, fasteners (nails, pegs, lashings, glue, welds — law
  from `Fastener::law` → Eurocode-5 `JointLaw`, unchanged), and the hinge bond left between stump and upper stem after a sever (releases when the centre of mass
  passes the pivot, today's `trees.rs` hinge-release rule). One endpoint may be `Ground` (terrain) or another body.
- **Damage updates, deterministically:** a clip that removes a face severs its bonds (`damage = 1`, sent as a `SolidCut::Sever { bond }` message); a
  structural tick (§2 step 5) severs a ring's bonds tension-side first (order: traction descending, then bond id); an external load past the bond's break
  force/torque severs it; FEA joint elements keep their existing yield/pull-out law. Fixed iteration counts (≤ 4 relaxation passes over a body's bonds) and id-
  sorted traversal everywhere — the determinism rules of research §3.9.
- Contact friction is **not** a bond; it is the contact law in `creeer_physics` reading pair friction data.

### 1.4 Every physical thing is this

- **Tree:** stem = one `SolidBody` (`SolidBase::CurvedStem` rings from §3) rooted by `Ground` bonds at its base cells; each branch = its own tapered
  `CurvedStem` solid joined by a node bond at its base ring; foliage kg is mass carried by that node bond (with a crown drag area for air resistance), laid as
  `Bulk` debris when the branch severs. No `Standing`, no trunk statics, no stump type: the stump is the severed lower component, still rooted.
- **Log, plank, beam blank:** the severed components of §1.1 — `CurvedStem`, `Box` or `Lump` solids. A plank is a `Box` component; nothing names it in code
  (LAWS 7).
- **Stone:** a `Lump` solid. Knapping is a contact that removes a chip component (§2); grit is `Bulk`.
- **Tool:** an `Item::Made(Assembly)` of `Piece`s bonded by bindings (`items/assembly.rs`); the head piece's `Edge`/`WorkingEnd` gives its `ContactProfile`, and
  its shape gives its `SolidBase` like any piece. A bare stone in hand is a single held piece. Catalogue `Tool` (`sim/tools.rs`) becomes spawn-recipe data only
  (§2).
- **Built beam/post:** one solid per part (§1.5); fastenings between parts are external bonds.
- **Held/pocketed thing:** `Item::Piece { form, .. }` is creation-recipe data. In the world every piece is a `SolidBody` entity (`Piece::solid_body()` maps
  `Form` → `SolidBase`: Block→`Box`, Rod→2-ring `CurvedStem`, Ball/Lump→`Lump`, within the stated vis/sim tolerance of LAWS 4). Pocketing an edited solid stores
  its `SolidSpec` in a new `Piece.edited: Option<SolidSpec>`; taking replays it. Hollow pieces (`wall > 0`) are containers, never contact-worked, as today.
  `Bulk` (chips, dust, soil, ore) stays `Bulk` — loose matter has no shape — built only through one `Bulk::of(material, mass_kg, temperature_k)` constructor
  reading the law, ending the four hand-built literals with magic 288.15 K / grain 0.03 / 0.35·ρ.

### 1.5 FEA: how bonded slender solids are solved, not a second kind of thing

A built structure is a set of part solids joined by external bonds. `creeer_building::assemble` derives the solver representation per part by one representation
rule (research §8.1): **slender and prismatic** (length ≥ 8× section depth, straight axis) → Timoshenko beam elements, split ≤ 1 m as today (`LONGEST`), with
each element's `Section` sliced from the part solid at its stations (`slice_section` polygon — identical to today's analytic round/rectangle sections for a
virgin part); otherwise → rigid cells (`physics_hulls`). Fastener bonds become FEA joint elements with today's `JointLaw`. Cutting a member edits its solid
(§2); stations are re-sliced and element sections shrink continuously; at zero ligament the element severs (`Structure::cut_at`) and the pieces come apart under
the existing `come_apart` attribution. Shrink-first, no promotion-to-cells branch: the truth was always cells, so there is nothing to promote (decides research
question 2). `building::Part { start, end, up, profile, material, motion }` and `Built { items, woods[] }` are deleted as stored types: `Part` survives only as
the transient input that builds a solid at `make_built` time; the built record is entity → solid + bond list.

### 1.6 What replaces what

| Today | Replaced by |
|---|---|
| `Standing` + `Tree` + `world.statics` trunk boxes + `Solids.standing` lazy stem | One rooted stem solid per tree entity (§1.4); `Tree` is generator output only (§3), never stored |
| `trees::Part { species, seed, dbh, from, to, cut[] }` | `SolidBody` (recipe carries the rings and generator version, §3; cells once changed) |
| `SolidBody { base, cuts: Vec<SolidCut> }` replayed log | `Shape::Recipe | Shape::Cells`; `SolidCut` survives only as the change message |
| `trees::Cut` summary + `trees::Section` utilisation | Deleted: depth/area/section from `slice_section` on the played solid; save derives from the spec |
| `Item::Piece` analytic `Form` geometry in the world | `Piece::solid_body()` (§1.4); `Form` is recipe data only |
| `building::Part` prism geometry + `woods[]` sidecar | Part solid + bond list (§1.5) |
| `ensure_solid` lazy promotion (3 entry points) | Deleted: born-solid (§1.1) |

## 2. The interaction chain — one strike, one aim, one carry, one joining queue

One pipeline, in `creeer_sim` so server and client run literally the same code (`sim` crates never depend on client/server, LAWS 12):

```rust
pub struct Contact { pub profile: ContactProfile, pub edge_dir: DVec3, pub aim_dir: DVec3,
                     pub energy_j: f64, pub impulse_n_s: f64 }
pub fn apply_contact(solid: &mut SolidBody, law: &MatterLaw, hit: SolidHit, c: &Contact)
    -> Result<WorkOutcome, &'static str>   // WorkOutcome { cut, changed, removed_m3, wear_m3, chips }
```

`plan_cut` (`solid/work.rs`) becomes the sizing inside `apply_contact`, keeping ADR-0048's calibrated integrals until `MatterLaw`'s Atkins/`G_c` data replaces
the fitted constants (constants already isolated in `solid/work/calibration.rs`; the law branch moves each fitted ratio into pack data with its source).

1. **Contact.** One aim (§2, aim paragraph) finds the hit; the swing, machine or falling body supplies a `Contact` at the struck point, judged as seen (`reach.rs` history)
with the client's sent aim (point, direction, blade edge).
2. **Forces at the contact.** Free bodies take the existing physics impulse first (`strikes.rs:235`); a rooted solid's root bonds take the load into the
structural tick. Collision energy is computed once, server-side, from effective masses (today `strikes.rs:237-238`; rooted: swing energy, as today).
3. **Material response.** Removal test: hardness gate and specific energy `u(θ)` size the swept tool volume; `apply_contact` returns one `SolidCut` (wedge,
plane kerf, peel, bore, chip — profile shapes, not action kinds). Removed mass is conserved into chips/dust/flake `SolidBody` or bark strip/`Bulk` at the hit
(`lay_wood_chips`/`lay_bark_strip` law, via `Bulk::of`). Archard wear on the working head, as today.
4. **Bonds.** `apply` clips the cells; cut faces sever bonds; the `Sever` is sent as a message. `commit_solid` rebuilds the derived `Body`, splits components, drops grips
on severed holders — one commit for every caller.
5. **Gravity and bonds decide.** Every tick, each awake rooted/loaded solid runs its structural tick: sections along its grain axis are sliced and the ADR-0047
plastic block is evaluated under current loads (own weight through lean/bow, wind turned into the stem frame, carried and bonded loads) — not only when a blow
lands. Utilisation ≥ 1 severs that ring's tension bonds; the upper component becomes a free solid on the hinge bond. That is felling. No felling code remains.

**One strike path.** `strikes::blow` ends in `apply_contact` for every target: standing tree (deleted `contact_standing_tree`, `Aim::Tree`, `strike_tree`,
`standing_stem_solid`), crowned felled part (deleted `try_limb_or_buck_crowned` and the `bucks`/`limbing` maps; branches are solids, §1.4), built member
(deleted `cut_member` and its volume counter, §1.5), brittle stone (wood gate in `contact_body` deleted; `Chip` runs server-side; deleted `sim::knap` shrink
logic and `break_item_with_hardness` — a flake is the removed component, grit is its `Bulk`), loose thing (`Aim::Lying` deleted: scatter lays a solid body at
spawn, so a blow lands directly). **Tools are items:** catalogue tools spawn as kit `Item::Made`s (fixed `Tool::to_item` using law densities, then the catalogue
struct goes); `work_tool_of`, `striking_edge` and the `wields: Option<u8>` index become "the held entity's head piece" everywhere; creative keys 1–4 spawn-and-
take the kit item. No branch ever asks which tool it is (LAWS 7); the banned-words allowlist shrinks with each deletion.

**One aim raycaster.** `creeer_sim::aim::cast` over body hulls, solid cells and terrain, with the origin passed explicitly (eye, shoulders, camera — caller's
choice, no hidden divergence). Deleted as separate paths: `capsule_ray` ×2 (`aim_rays.rs`, `people_ground.rs`), the tapered-cylinder tree aim in `tree_view.rs`
(a tree is a body of cells now), `mech_aim` segment maths, draft segment maths. The eye-occlusion test runs for every target kind, client and server
(interaction audit F11). Player-facing aim is this one function; physics-internal ground rays (`World::ray`, legs) stay physics-internal. The client computes
its `Target` once per frame and threads it to HUD/sounds (F14); blow sound uses the aim locked at click (F7).

**One carry.** Already one engine since pickup-look (grip in `world/hands.rs`/`hands_plan.rs`, kernel `sim::carry`); the remaining work is prediction honesty:
move `hands_plan::directly` (tether, support blocking via `World::supports`, weight share) into shared `sim` code and run that same stepping in client
`steered.rs` against the prediction world's supports, deleting the `turn_alpha` inertia guess (use the replicated shape tensor). Hands/inventory intent is
optimistic on the client and reconciled by the server's word (F6, partly landed). Swing timing (F1, F2, F7, F13: the fixed 1.000 s `TO_BLOW`, silent misses,
sound on the wrong target, swing not aimed) is wave-2 work on `agent/strike-timing`, in flight while this was written: one timing law in `sim::strike`
derived from the tool's inertia, shared by client and server. Wave 3 builds on it and does not redo it.

**One joining queue.** Fastening, unfastening and tacking are one timed-work queue (`building.rs` `UnderWay`) parameterised by bond kind and target entity; the
held/free/to-tree workflows and `fix_to` tree special-casing are deleted — fastening to a tree is fastening to a rooted solid entity. The Eurocode-5 `JointLaw`
is unchanged.

**Powered tools and digging are contacts too.** `MechKind::Saw` emits a `Contact { Toothed }` per tick at the disc intersection with energy from blade power (ω
× resisting torque from pack data); `MechKind::Cam` emits a blunt `Contact` with its hammer impulse. Deleted: raw `SolidCut::Plane` in `advance_saw_cuts`, the
magic `6.0e9` hardness and 15.0 kg in `mech.rs`. Digging is a contact on terrain (the one stated exception: earth is a continuum, edited by the `Edits` brush
log, mass conserved into `Bulk`) using the existing `sim::dig` laws. Creative `Command::Edit` stays, labelled creative-only sandbox, never survival.

**Prediction sits here, and only here.** The client predicts its own avatar, its own held load (§2 carry) and its hands state, all with shared `sim` code, and
draws the result next frame (LAWS 10). It never plans a cut: ADR-0053 deleted the preview because a predicted outcome is hidden knowledge; the server's
`apply_contact` is the only cut planner. Server "% through" note strings (`contact_work.rs:180`, `felling.rs:198`, `unbuilding.rs:118`) are deleted with the
paths that emit them; the client's display filter goes when they are gone.

## 3. Shape source — one tree generator

Started early because the user hit it in play (trunk turns straight at the first strike; felled crowns switch to low-detail leaves; cut faces show no rings):
`agent/one-tree-look` is building this section now. W3-11 takes whatever it leaves.

`creeer_sim::trees::skeleton::grow(species, seed, dbh) -> GrownTree` (f64, deterministic, in `sim`) is the single generator: stem rings (centre + radius per
ring, including bow, gnarl and root flare), branch records (base node height, own ring chain, wood/foliage kg), and `gen: u32` (`TREES_GEN_VERSION`). It
replaces `grow.rs`'s straight stem + `spine.rs` lean-only math as the stored shape's source. Render builds its tube meshes from the same rings (through the
existing `mesh_turn` frame change); the server spawns stem/branch solids from the same rings; client aim hits the same cells. Deleted: render `tree_skeleton.rs`
bow/gnarl/flare RNG and its `TreeSpec` formulas, client `tree_draw.rs` bow/hash generation, `spine::world_spine`'s third bow formula, and the unreachable
`standing_cut_stem` notch branch. Branch placement keys by (tree entity, node index) on both sides of a sever (F9). `SolidBase::CurvedStem` gains the `gen`
field: saved rings make old saves stable whatever the generator becomes; bumping `gen` requires a new save fixture (§4). Cut-face growth rings are render-only
(stem-local coordinates + origin on `FaceSurface::CutWood`, begun in the bark-look addendum to ADR-0046; playtest note 2026-12-10) and touch no simulation data.

## 4. Saving and network — truth only, derived rebuilt

- **Saved (the next save version — `agent/solid-bugs` takes v17 for its cut encoding — new optional `SOLI` section):** per solid entity its current shape (recipe incl. rings/gen if untouched, else its cells with
  face tags), material id, grain, revision, plus stored external bonds; poses stay in `WRLD`. Also saved as today: `ITEM` (incl. `Piece.edited`), `BILT`→bond records, `MECH` (v16, kept), `TREE` cells,
  `EDIT`/`PITS`, `PEOP` (add `Person.hurt` and `blade_turned`, replicated today but lost — §5 W3-0). Never saved: an untouched recipe's cells, bonds (internal), hulls, trees (`Tree`
  regrown only to *spawn* new solids, never to reinterpret saved ones).
- **Versioning rule (existing `save.rs` pattern):** bump `VERSION`, add one optional section, unknown sections skipped, missing section = empty for older saves.
  Migration lives in one place (`save/solids.rs`): v ≤ 16 saves rebuild solids from `TREE` legacy `Cut`/`Part` records (the `standing_stem_solid` replay, moved,
  not kept as a runtime path); v16 `WRLD` orphan hull bodies with no record anywhere cannot recover their cuts — documented loss on those saves, never
  fabricated geometry. Fixtures v5–v16 stay; a v17 fixture is added (v12–v15 have none today — do not repeat that).
- **Network:** `Kind::Solid(SolidEntity { spec, matter })` replicates the current shape once (on join, or when a client's revision does not follow), and every change as one `SolidCut` message with its revision. Deleted from the protocol in the rooted-tree
  branch: `TreeCut.notches`, `TreePart.debarked`, `Kind::Tree` as a separate matter kind (a standing tree replicates as its anchored solid; far-tree instancing
  is a render optimisation over spec rings, not a second truth). `MechSpec` stays as the wire encoding of `MechKind` data. Protocol bumps go in the branch that
  deletes the field, once.

## 5. Migration — ordered branches

Discipline for every branch (LAWS 12): build the shared path, move callers, delete the old path in the same branch, gate on `cargo xtask fast` plus its bench.
Line changes are production lines removed (audit estimates, tests extra); "owns" files are exclusive to that branch while it runs. Branches listed in order;
"after" is the only sequencing constraint — unlisted pairs may run in parallel.

| Branch | Becomes one (deletes) | Owns | Δ lines | Proves it | After |
|---|---|---|---|---|---|
| W3-0 `shape-truth` | The object is the truth (§1.1): `Shape::{Recipe, Cells}` with face tags and sliver rule; fragments own their cells; the replayed cut log and `KeepComponent` deleted (`SolidCut` stays as the message, applied by the same code on both sides); new `SOLI` save section with current shapes; `blade_turned`/`hurt` saved; `CurvedStem.gen` field (=1) | `crates/creeer_sim/src/solid/**` except `solid/work*` (W3-1), `save.rs`, `save/solids.rs` (new), `save/people.rs`; server `solids.rs` + save assembly; net solid codec | +100 | An edited log round-trips and is cuttable after load (orphan regression); old saves load by replaying their logs once in migration; client and server cells bit-identical after 200 blows; load time of a log with 500 cuts equals one with 1 | — (first) |
| W3-1 `matter-law` | One material law (law 2): `MatterLaw` pack fields, pair friction, `Densities::law`, oak←oak data; deletes `WorkMaterial::wood/stone` hard-codes and friction literals in physics/server defaults | `creeer_materials/**`, `data/materials/**`, `data/flora/**`, `sim/src/items/kit.rs`, `creeer_tools` validate, physics body/world default sites | −120 (data grows) | Made-up-material test drives `law()` end to end; validator range/process-zone checks; `creeer_tools validate` clean | — (parallel W3-0, W3-3) |
| W3-2 `bond-graph` | Cohesive bonds (research Candidate A core): derive `Bond`s, `SolidCut::Sever`, components read bonds, structural-tick fn in `sim` | `sim/src/solid/{mod,ops,section,codec}.rs`, `solid/bonds.rs` (new); server `solids.rs` commit split only | +200 | Sever-by-load splits a loaded stem with no blow; same change messages give bit-identical cells on client and server; mass conserved | W3-0, W3-1 (`t_peak`/`g_c` data) |
| W3-3 `dead-delete` | Truly dead code (merge 0a): `CarveWorkpiece`+tests, `debarked` map/byte/net field, `standing_cut_stem` notch branch, `sim::avatar`→test-local, dead wrappers (frame inverses), duplicate `capsule_ray` (feeds W3-12). Leaves `Tool::to_item` (W3-4 needs it) and all tree drawing/spine files (one-tree-look owns them) | `creeer_building/src/carve*.rs`, `sim/src/avatar.rs`, client `people_ground.rs`, net `entity{,_codec}.rs`, server `trees.rs` debarked lines, `sim/src/tools.rs` | −900…−1200 | Existing suites green; protocol bump is the only wire change | — (parallel all; do early) |
| W3-4 `tools-items` | Tools are items + `apply_contact` API (merge 3): kit spawn builds `Item::Made`; held head is the only `WorkTool` source; `wields` index deleted | `sim/src/tools.rs`, `sim/src/solid/work.rs` (API extraction), server `contact_work.rs` (tool half), `strikes.rs`, `felling.rs` (`striking_edge`), `world.rs`/`looks.rs`/`carry.rs` wields sites, client `held.rs`/`people.rs`/`planet_net.rs` | −200 | Made axe and catalogue-spawned axe behave identically through player actions; stone/steel ratio band (ADR-0048 tests) holds | W3-1 |
| W3-5 `stone-chip` | Stone through generic path (merge 1): wood gate deleted, `Chip` server-side from `law()`; flake = removed component, grit = `Bulk`; deletes `sim::knap` shrink logic, `break_item_with_hardness` | Server `contact_work.rs` (gate), `making.rs`; `sim/src/making.rs` | −200 | `--play-bench knap` conserves mass (flake+grit+core = struck mass); hardness refusal emerges from law, no ratio constant branch | W3-4 |
| W3-6 `powered-contact` | Saw/cam emit `Contact`s (merge 2): deletes raw plane `advance_saw_cuts`, magic hardness/mass in `mech.rs` | Server `mech_saw.rs`, `mech.rs` (strike block) | −150 | Powered saw cuts only by feeding at disc energy, dust = kerf volume; cam chips by blunt contact; ADR-0049 conservation tests still pass | W3-4 (parallel W3-5) |
| W3-7 `crowned-solid` | Crowned log is born-solid (merge 4): fell creates stem+branch solids+bonds; deletes `try_limb_or_buck_crowned`, `bucks`/`limbing` maps, `part_body`/`notched_hull`, building-parts crown refusal | Server `felling.rs`, `solids.rs` (`ensure_solid` deleted here), `trees.rs`; `sim/src/trees/felled.rs` | −300 | Lumberjack scene: solids+chips+foliage `Bulk` = tree mass to 1e-9; crown lands on branches, not through ground | W3-0, W3-2, W3-5/W3-6 |
| W3-8 `legacy-delete` | Legacy cut model retired (merge 5): deletes `trees::Cut`/`chop` sizing/`trees::Section`, `trees.cuts` map, `TreeCut.notches`, spawn `notch_tree` backdoor, server "% through" strings in the deleted paths | `sim/src/trees/{chop,section}.rs`, server `trees.rs`/`spawn.rs`, `save/trees.rs`, net `TreeCut` | −400 | v11–v16 fixtures load through migration to identical played depths (ADR-0048 replay test, re-pointed at `SOLI`); suite green | W3-7 |
| W3-9 `rooted-tree` | Standing tree is one rooted solid (merge 7): spawn stem+branches+bonds; deletes trunk statics/`trunk_shapes`, `Solids.standing`, `contact_standing_tree`, `Aim::Tree`, `Kind::Tree` matter kind; structural tick wired in `step` | Server `trees.rs`/`spawn.rs`/`contact_work.rs` (tree path)/`strikes.rs` (`Aim`), `sim/src/trees/grow.rs` (spawn records), net `Kind::Tree` | −200 | `--play-bench fell`: tree falls by section severance alone (wind/lean cases from ADR-0047 tests); forest worst-tick within budget | W3-8, W3-2 |
| W3-10 `beam-cut` | Built-member cutting by re-slicing (merge 6): deletes `cut_member` counter and `chop::chopped` here; member truth = part solid (§1.5) | Server `unbuilding.rs`, `building_parts.rs`; physics `structure` section-update call sites only | −120 | Bridge proof-load and come-apart item attribution unchanged; a notched beam fails under load by utilisation, not by counter | W3-1, W3-4 (parallel W3-7…W3-9; owns `building_parts.rs`) |
| W3-11 `one-generator` | One tree generator (merge 9, F9): `trees::skeleton` §3; deletes render/client bow formulas; bump `TREES_GEN_VERSION` + fixture | `sim/src/trees/{skeleton(new),grow,spine}.rs`, render `tree_skeleton.rs`/`tree_mesh.rs`, client `tree_draw.rs`/`tree_view.rs` | −500 | Render rings == sim rings per (species, seed, dbh); aim hits the rendered trunk; no pop standing→notched→felled in `--play-bench fell` shots | W3-9 (gen field from W3-0) |
| W3-12 `one-aim` | One raycaster (F11/F14): `sim::aim::cast`, eye occlusion all kinds, one `Target` per frame; deletes remaining duplicate ray paths | `sim/src/aim.rs` (new), physics `world/ray.rs` (shared hull test only), server `client/aim{,_rays}.rs`, client `tree_view.rs` aim, `mech_aim.rs`, draft snap segment maths | −300 | Tree behind a crate refuses on client and server; preview-less aim==server hit points in reach tests | W3-9 (parallel W3-10, W3-13) |
| W3-13 `hand-feel` | Shared carry law (F3): `directly` moves to `sim::carry` with supports; client steered calls it; deletes `turn_alpha`, dead `aimed_step` wrappers (strike timing already done by `agent/strike-timing`) | `sim/src/carry.rs`, server `hands_plan.rs`/`hands.rs`, client `steered.rs`/`held.rs` | −100 | Deck scene drawn pose within lag budget with no snap (law 9 core suite); a carried plank stopped by a post is drawn stopped on the client the same frame | — (parallel most) |
| W3-14 `joining-queue` | One joining queue (merge 10): workflows→bond-kind parameters; `fix_to` tree case deleted (bond to rooted solid) | Server `building.rs`, `building_held.rs`, `building_nails.rs`, `tacking.rs`, `tree_joints.rs`, `posts.rs` | −150 | Fastening cluster (tree joints, build flow, deck, crossing) green by player-action tests; second nail doubles withdrawal | W3-9; cluster green on tip first (§6) |

Net effect if all land: roughly **−3,500 production lines** (the audits' estimates summed, minus W3-0/W3-2 additions).

**Schedule.** First round, in parallel: W3-0, W3-1, W3-3, W3-13. Second: W3-2, W3-4. Third: W3-5, W3-6, W3-10. Then the sequential spine W3-7 → W3-8 → W3-9,
then W3-11, W3-12, W3-14 in parallel. The spine is the critical path; each step is about half a day with review. Realistic by the end of the free API period
(Dec 15): through W3-9, i.e. the standing tree is one rooted solid and felling is pure physics. W3-11/12/14 may follow at normal pace. A branch that runs late
is never merged half-done: it lands complete or waits.

## 6. What stays, and open questions

**Stays as is (clean engine parts — do not churn):** deterministic `f64` physics core (`world/contact`, `world/joint`, `world/tgs`, sparse manifolds); implicit
Timoshenko FEA + plastic hinges (`structure/`) and the Eurocode-5 `JointLaw`; terrain SDF + `Edits` log + geology/rock catalogues; `sim::solid` clip/codec
internals and ADR-0048's calibrated `plan_cut` sizing until `MatterLaw` data replaces the fitted constants; `sim::carry` kernel maths; net codec/transport and
ADR-0050 interpolation; `creeer_mech` drivetrain solver (its mirrors in `sim::mech_world` stay as its sim-side view, now emitting `Contact`s); pen-and-paper
draft aids (LAWS 8); character/ragdoll and the F-domain crates (chem/electric/fluids/orbit/…) not yet in the player loop; the avatar stays a single physics
`Body` — making people cuttable solids is out of wave-3 scope. Settled already: terrain stays SDF (earth is a continuum); foliage rides bonds as mass, not cells
(forest tick budget); clients never plan cuts (LAWS 8).

**Caveat on the audits' test lists.** The 16 failing server tests and 85 ignored tests were counted at `7571bdc`; wave-1 merges since (one carry, law-8 HUD, ignored-test labelling) changed that ground. W3-13/W3-14 must re-baseline on their tip and fix-by-test any fastening/placing failures they inherit — never carry
a red suite silently (LAWS 9/12), and never loosen a test to pass.

**Open questions for the user (5):**

**Answered by the user 2026-12-10: all five as recommended**, and the shape is the truth, not a log of cuts (§1.1).

1. Slender/chunky boundary: is length ≥ 8× depth the right FEA rule, or should short chunky members (posts, lintels) also bend as beams? Decides short-member
feel; needs a bridge-bench tick comparison. *Recommended: keep 8× (today's behaviour); a chunky post barely bends in reality, and the bench decides later.*
2. Strength basis: characteristic (5th-percentile, weaker) or mean strengths per material? *Recommended: mean, with the per-piece scatter of question 5. The 5th
percentile is an engineer's safety margin, not how wood behaves; a real branch breaks at its own strength.*
3. Foliage as bonded mass: acceptable that leaves never collide individually (crown drag yes, leaf contact no) in wave 3, revisited only if falling crowns look
wrong in play? *Recommended: yes.*
4. Measured-data gaps: flint/chert `G_c` and wood Mode-III fracture energy have no fetched measurement (research §3.4); ship flagged placeholders in pack data,
or hold those materials unknappable until measured? *Recommended: placeholders from the closest measured material (glass/obsidian for flint), each flagged
"estimate" with its source; making stone unknappable would break the first loop.*
5. Crack scatter: per-bond strength variation seeded by bond id (Wood Handbook CoV 16–34%) — how much? *Recommended: the measured scatter, deterministic by
seed; reduce only if splits look erratic in play.*

# G3 architecture audit — is the codebase turning into slop?

- **Date / HEAD:** 2026-12-10, `7571bdc` ("Phase 2-3: Option B compound-convex solid engine,
  real Item tools, unified ContactWork & cut-line preview") on `agent/arch-audit`.
- **Scope:** read-only. No production code was changed for this audit. Scratch logs are in
  `target/agent-tmp/` (git-ignored). Method: full reads/greps of `crates/`, `data/`, `docs/adr/0046`,
  `docs/g3-plan.md`, `status.md`, `plan.md`; line counts by script; `cargo test --workspace
  --release --no-fail-fast`; `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`;
  and a literal `cargo xtask fast` run (fails at its test step with the same 16, exit 1).
- **Target model (brief / Principle 14, `plan.md:291`, ADR-0046):** one matter model (solid +
  data-driven material + optional bonds), one interaction chain (contact → stress → material
  response → gravity/bonds decide), tools are solids with geometry/mass, new content is data.

## Verdict in one paragraph

**Not slop everywhere — but the G3 gameplay layer is becoming slop, and ADR-0046 claims a
unification the code has not finished.** The deep cores are disciplined: deterministic `f64`
physics, data-pack catalogues, ≤400-line files, zero `unsafe`, fmt/clippy clean, and every crate
except `creeer_server` passes its release tests. The new `SolidBody` engine is real and tested
(`crates/creeer_sim/src/solid/`, 2,542 lines incl. tests). But it sits *inside* three older
strike pipelines instead of replacing them: a standing tree is simultaneously a `Cut` summary,
an analytic `Tree`, physics `StaticShape` boxes, a leaned spine frame, **and** a `SolidBody`;
a felled log is a `Part`, a Hull body, and only later (if clean) a `SolidBody`; a catalogue tool
is still not an `Item` (`Tool::to_item` has zero production callers). Worse, the two newest
representations — `SolidBody` edits and `MechWorld` — are **not saved at all**, so save/load
silently demotes edited matter to anonymous Hull bodies and deletes every mechanical part.
Rough distance to target: **the generic engine exists (~30% of the job); the migration and
deletion (~70%) have barely started.** ADR-0046 (`docs/adr/0046-unified-solid-interactions.md:29-32`)
says the silos are deleted; §3 below shows most are still live under the same or renamed files.

Health at HEAD (details §4): **206,046 lines** of `.rs`/`.wgsl` in `crates/` (1,030 `.rs` files,
203,201 lines; 26 `.wgsl`, 2,845 lines), 25 crates + `xtask` (589 lines), 1,422 `#[test]`s.
Workspace release tests: **1,321 passed, 16 failed, 85 ignored** — all 16 failures in
`creeer_server --lib`, reproducible on this clean HEAD (one re-run in isolation).
`cargo xtask fast` therefore **cannot pass on this HEAD**: its file-length, fmt and clippy steps
pass, its release-test step fails with those same 16. This audit doc is committed under the
brief's explicit instruction despite that pre-existing failure; no code was changed to hide it.

---

## 1. Inventory of representations of matter

### 1.1 The same physical thing, represented many ways at once

| Physical thing | Live representations simultaneously | Lossy / one-way conversions |
|---|---|---|
| Standing tree | `Standing` (id+seed) → analytic `Tree` → `StaticShape::Box` trunks in `world.statics` → leaned `spine` frame → `SolidBody::CurvedStem` → legacy `Cut{notches}` | `Forest::grow` (`trees/grow.rs:79`); `Tree::trunk_boxes` (`trees/felled.rs:112`); `standing_stem_solid` (`contact_work.rs:335`); legacy mirror (`contact_work.rs:127-136`) |
| Felled log | `trees::Part{from,to,cut[]}` → physics `Body`+`Hull` → net `TreePart` → `SolidBody::CurvedStem` on first clean strike → synthetic `Item::Piece(Rod)` when built | `fell` (`felling.rs:71`); `part_body` (`felling.rs:347`); `ensure_solid` (`solids.rs:115`); `part_geometry` (`building_parts.rs:35`) |
| Loose stick / stone | `scatter::Lying` → `Item::Piece(Form)` → physics `Body:Shape` → laid scenery → pocket `Store` → held `Body` → `SolidBody` (Box/CurvedStem/Lump) | `Scatter::item` (`scatter.rs:171`); `body_of` (`item_bodies.rs:13`); `lay` (`laid.rs:36`); `ensure_solid` (`solids.rs:161`) |
| Hand tool | catalogue `tools::Tool` scalars (`tools.ron`) **vs** `Item::Made(Assembly)` **vs** `Piece{edge,working}` **vs** derived `ContactProfile` **vs** `WorkTool` | `Tool::contact_profile` (`tools.rs:61`); `Tool::to_item` (`tools.rs:83`, test-only); `work_tool_of` (`contact_work.rs:28`) |
| Built beam/post | `Item::Piece` → synthetic salvage `Item` → `building::Part` → FEA `Element{Section,Material}` + prism `Hull`s → sidecar `Built{items,woods[]}` | `piece_profile` (`building_parts.rs:316`); `assemble` (`assembly.rs:128`); `make_built` (`building_parts.rs:132`) |
| Soil/rock in ground | `Geology` column function → `Terrain` height tiles + `Edits` log → mesh chunks → dug `Item::Bulk` heap → pocket bulk; post soil `Soil{}` springs | `Geology::sample_at` (`geology/mod.rs:170`); `Terrain::rock_at` (`terrain.rs:206`); `dug()` (`digging.rs:164`); `soil::spring` (`building/soil.rs:46`) |
| Person | one `Body::Box` (105 kg) → `Person{health,hurt}` sidecar → 15 ragdoll bodies + 14 joints → back to one body; pocket mass mirrored into `body.structure.mass[0]` | `character::body` (`character.rs:114`); `ragdoll::fall/standing` (`ragdoll.rs:159,342`) |
| Rotating machine part | `creeer_mech::Part/Element` (solver) vs `sim::MechPart{MechKind×8}` vs net `MechSpec` mirror vs 2D `CarvePattern` vs abstract `Powerhouse` | `spec_to_kind/kind_to_spec` (`mech.rs:33,64`); **no** conversion `CarvePattern`→part found |

Name collisions that will bite the next reader: `Part` ×5 (`trees/felled.rs:27`,
`items/assembly.rs:12`, `building/assembly.rs:50`, net laid message, net `TreePart`),
`Section` ×3 (`trees/section.rs:36`, `solid/section.rs:22` as `CrossSection`,
`physics/structure/section.rs:146`), `Material` ×2 (`materials/engineering.rs:57` vs
`physics/structure/section.rs:9`), `Species` ×2 (`trees/species.rs:135` vs
`materials/species.rs:35`), plus `Body`/`SolidBody` and `creeer_net`/`creeer_network`.

### 1.2 `creeer_sim::solid` — the intended one matter model (real, but not yet the only one)

Files: `mod.rs` 327, `clip.rs` 351, `ops.rs` 347, `section.rs` 350, `shapes.rs` 193,
`codec.rs` 284, `work.rs` 334, `tests.rs` 356 lines.

| Type | Stores | Created / converted by |
|---|---|---|
| `SolidBody` (`mod.rs:116`) | `base, cuts:Vec<SolidCut>, cells:Vec<ConvexCell>, material:String, density, grain:Option<DVec3>, revision` | `from_base` (`mod.rs:130`), `replay` (`mod.rs:151`) |
| `SolidBase` (`mod.rs:47`) | `Box` / `CurvedStem{rings,sides,bark}` / `Lump`; `StemRing{center,radius}` (`mod.rs:40`) | `build_base_cells` → `cell_box/cell_frustum/cell_lump` (`shapes.rs:10,49,112`) |
| `SolidCut` (`mod.rs:63`) | `Wedge/Plane{kerf,extent}/Peel/Bore/KeepComponent/Translate` | `plan_cut` (`work.rs:100`); applied by `SolidBody::apply` (`ops.rs:23`) |
| `ConvexCell` (`clip.rs:39`) | `vertices,faces,volume,centroid,bounds`; face surface `Bark/CutWood/Natural` (`clip.rs:15`) | `split_cell` Sutherland–Hodgman (`clip.rs:179`) |
| `CrossSection` (`section.rs:22`) | `area,centroid,i_uu/i_vv/i_uv,vertices` → σ = M/W utilisation (`section.rs:45`) | `slice_section` (`section.rs:173`). **Duplicates** `trees::Section` (§1.3) |
| `SolidSpec` (`codec.rs:216`) | `base,cuts,material,density,grain` (cells derived on replay) | `spec()/from_spec()` (`codec.rs:226,237`); net `Kind::Solid` |
| `WorkMaterial/WorkTool/WorkPlan` (`work.rs:15,50,78`) | strength/hardness; profile+energy; `Notch/Cleave/Saw/Peel/Bore/Chip` | `wood()` (`work.rs:28`) used by server; `stone()` (`work.rs:38`) **only** by client preview + tests |
| Physics export (`mod.rs:236`) | `physics_hulls()` merged to ≤8 Hulls (`MAX_PHYSICS_HULLS`, `mod.rs:32`) | `body_for_solid` (`solids.rs:31`) — lossy bridge to `Hull` |

### 1.3 `creeer_sim::trees` — analytic legacy trees (1,460 lines excl. tests)

| Type | Stores | Notes |
|---|---|---|
| `Species` (`species.rs:135`) | wood id, density, bending/compression/across/E, dbh/height/taper, crown, `TreeForm`, biomass, colours | From `data/flora/*.ron`; trees reference by `u16` |
| `Tree` (`grow.rs:65`) | `dbh,height,crown_base,taper,density,nodes[]` (Leonardo area rule) | **Straight stem.** Never saved/replicated as geometry; regrown from `(species,seed,dbh)` |
| `Standing` (`trees.rs:62`) | `id,base,turn,species:u16,seed,dbh` | Cells saved (`SavedTrees.cells`); trees regenerated |
| `Part` (`felled.rs:27`) | `species,seed,dbh,from,to,cut:Vec<u8>` | Saved (`save/trees.rs:16`); replicated as `TreePart`. **No generator version** — changing `grow.rs` silently reinterprets old saves |
| `Cut` (`chop.rs:78`) | `z, notches:Vec<(azimuth,volume_m3)>` ≤4 | Saved + replicated; maintained **in parallel** with `SolidBody` (`contact_work.rs:127`: "for v11 save fixtures & HUD") |
| `Section`/`Notch` (`section.rs:36,21`) | 96-gon disc-minus-notches, EN1995 utilisation | **Second failure model** vs solid `CrossSection`; still used by `Tree::at_cut/self_weight` and bucking |
| `spine` helpers (`spine.rs`) | lean/bow maths, 6 render variants | Reconciles straight sim `Tree` vs curved render/`CurvedStem`; three different bow formulas exist (§3) |

### 1.4 Items, pieces, bulk, tools, making (`creeer_sim::items` 1,112 lines; `tools.rs` 248; `making.rs` 244)

| Type | Stores | Notes |
|---|---|---|
| `Form` (`items.rs:17`) | `Block/Ball/Rod/Lump` | Analytic approximations vs Hull/SolidBody exact shapes |
| `Piece` (`items.rs:58`) | `material:String, density` (snapshot), `form, wall, wear, edge?, working?` | `Piece::solid` (`items.rs:85`) has ~86 call sites |
| `Bulk` (`items.rs:137`) | `mass, composition[], temperature, specific_heat, grain, bulk_density` | Hand-built literals duplicated at ≥4 prod sites with magic constants (288.15 K, grain 0.03, 0.35·ρ): `felling.rs:131`, `contact_work.rs:288`, `digging.rs:182`, `making.rs:78` |
| `Item` (`items.rs:200`) | `Piece(Piece,Vec<Item>) / Bulk / Made(Box<Assembly>)` | Codec in `items/codec.rs`; saved ITEM/BILT. "Exactly one place" invariant (`items.rs:1-5`) |
| `Assembly` (`items/assembly.rs:20`) | `parts[], bindings[], hold`; `Swinging{mass,gyration,carry,strike,head}` (`assembly.rs:30`) | `bind/bind_split` (`making.rs:141,155`) |
| `ContactProfile` (`items/contact.rs:21`) | `Blunt/Wedge(Edge)/Toothed/Auger` | Bridge Item→`WorkTool`; only Made heads with `WorkingEnd::Auger` can bore |
| `Store` (`items.rs:278`) | pocket/container `items[]` | `refuses/put/take` (`items.rs:315`) |
| `Tool` catalogue (`tools.rs:28`) | `name,model,kind,mass,head,length,grip,radius,carry,gyration,strike,edge?,teeth?,hardness,tip` (4 tools, `tools.ron`) | **Separate matter rep.** `contact_profile()` live (`tools.rs:61`); `to_item()` (`tools.rs:83`) dead in prod (1 test caller, `solid/tests.rs:320`), and hardcodes 700/7850 kg/m³ |
| `Broken`, `knap()` (`making.rs:42,51`) | `Flake(Piece)/Grit(Bulk)`; shrinks core | Server rock-breaking path (§2); bypasses `plan_cut` Chip |

### 1.5 Server-world storage (`creeer_server::world`, `ServerWorld` in `world.rs:45-110`)

| Store | Holds | Persist / replicate |
|---|---|---|
| `Trees` (`trees.rs:25`, 399 lines) | `cuts, felled, parts, hinged, bucks, limbing, debarked, cells…`; trunks as `world.statics` tail (`trunk_shapes`, `trees.rs:269`) | `SavedTrees` (TREE). **`debarked` not saved** |
| `Solids` (`solids.rs:20`, 380 lines) | `bodies:BTreeMap<EntityId,SolidBody>, standing:BTreeMap<u64,SolidBody>, blade_turned` | **Not persisted at all.** Replicated `SolidEntity{spec,matter}` + `TreeCut.solid` |
| `Items` (`items.rs:17`) | `bodies, pockets, laid, taken, densities, kit, outfit, loose(scatter)…` | `SavedItems` (ITEM); `Inventory/Laid` messages |
| Item→`Body` shapes (`item_bodies.rs:13`) | `body_of`: Form→`Shape`, Made→single Hull of part boxes | Body in WRLD; Item sidecar in ITEM/BILT |
| `Digging/Pit` (`digging.rs:42`) | owed volume per spot + one grown terrain brush | `PITS` (volume only); heap is a laid Item; hole is an `Edit` |
| `Building/Built` (`building.rs:41,63`) | `built:BTreeMap<EntityId,Built{items,woods[]}>, under_way, cuts…` | BILT; structure itself in WRLD |
| `Person` (`people.rs:28`) | `health, hurt[4], parts(ragdoll ids)…` | PEOP (health+ids). **`hurt` not saved** (comment: "Not saved") |
| `Placed` powerhouse (`machines.rs:46`) | abstract `Powerhouse` + LOD state | MACH. **Separate from `MechWorld`** |
| `MechState` (`mech.rs:14`) | `world:MechWorld, cranks, saw_cuts…` | **Not persisted.** Full `MechNetState` snapshot on revision change |
| `Geometry` transient (`building_parts.rs:26`) | `{part:building::Part, wood, item}` snapshot at conversion | — |

### 1.6 Building + FEA structures (`creeer_building` 3,041 lines; `creeer_physics::structure`)

- `Profile` (`assembly.rs:26`): `Round/Board`. `Part` (`assembly.rs:50`): `start,end,up,profile,
  material:physics::Material,motion`. `assemble()` (`assembly.rs:128`) splits every ≤1 m,
  bakes prism Hulls per half-element. → `Structure` (`structure/mod.rs:136`, SoA nodes/elements)
  with `Element` (`element.rs:116`: 6-measure Timoshenko beam + `fastened:Option<Fastened>`),
  `Section` (`section.rs:146`: A, I_y, I_z, J…), physics `Material` (`section.rs:9`: E,G,ρ,yield,
  UTS…; `From<Structural>` at `section.rs:301`).
- Joints: one law is genuine progress — `Fastener::law` (`fasteners.rs:74`) → Eurocode-5
  `law::dowels/lashing` (`law.rs:113,204`) → `JointLaw/Fastened` (`fastened.rs:43,67`) baked into
  joint Elements. But there are three workflows on top (held, free, to-tree, tacking) plus a
  separate rigid-body `Joint` system for hinges/ragdoll/grips (§3).
- `Soil` (`soil.rs:23`): density/friction/cohesion → Winkler springs anchoring posts (`posts.rs:57`).
- `CarvePattern` (`carve_pattern.rs:29`): 2D gear/cam/wheel guides — live in draft UI only.
  `CarveWorkpiece` (`carve.rs:33`): 192-bin radial silhouette sim — **test-only, no server caller** (§3).
- `Folio/Sheet/PlannedMember/WorldSlot` (`draft.rs:66,107,157,251`): client-local RON drawings;
  **never become authoritative server matter** (guide overlay only).

### 1.7 Physics world — the universal sink (`creeer_physics::world`)

`Body` (`body.rs:12`): `Structure` + solver + `shapes:Vec<(NodeId,Shape)>` + friction/sleep/held.
`Shape` (`shape.rs:10`): `Sphere/Box/Hull(Arc<Hull>)`. `Hull` (`hull.rs:44`): vertices/faces/
edges/volume — **near-duplicate of `ConvexCell`** (same fields minus surface, plus edges;
conversion only via vertex lists). `StaticShape` (`shape.rs:50`): plane/box — used for trunk
boxes. `World` (`mod.rs:94`) codec (`world/save.rs:217`) is what actually survives save for
promoted solids (as anonymous Hull bodies, §1.9).

### 1.8 Terrain / geology / materials catalogues (the healthy part)

`Terrain` (`terrain.rs:31`): planet + height-tile cache (never saved, regenerated) + `Edits`
ordered brush log (`edits.rs:170`, saved EDIT). `Geology` (`geology/mod.rs:74`) + `Rock`
(`rocks.rs:26`: mineral mix → density `(1−φ)Σvρ`, `Solid/Loose` strength, `Breaks{grain,Gc}`) +
deposits. Digging converts volume→`Bulk` with grade composition and swell (1.5 rock / 1.25 soil).
Catalogues are cleanly pack-driven and shared server/client: `MaterialTable`
(`materials/table.rs:9`, engineering curves → `Structural` → physics `Material`), flora
`Species`, `RockTable`, `Tool` (4), `Fastener` (`fasteners.rs:40`), kit/wearables. **Duplication
is in instance representations, not definitions.** Weakness: three lookup facades bypass each
other — `Densities` (`items/kit.rs:66`) wraps Material+Rock tables, but callers reload tables
separately (`client/content.rs:83`, `kit_ui.rs:49`) or use magic fallbacks
(`contact_work.rs:46,235,308`: 3.5e7 / 4.0e6 / 450.0 when densities are `None`), and tree paths
use `Species.across` where `Densities.across(wood)` would do.

### 1.9 Persistence — the audit's most serious finding

`Save` v15 (`save.rs:84,94-125`) sections: META/EDIT/WRLD/ENTS + SURR/PARK/MACH/PEOP/AGES/
ITEM/TREE/PITS/BILT. **There is no solids section and no mech section** (grep of
`save.rs`, `persist.rs`, `save/` for `SolidBody`/`MechWorld`: zero hits).

1. **Promoted `SolidBody`s lose their edit log on save/load.** The Hull `Body` survives in WRLD,
   but the entity is then in none of `items.bodies`/`trees.parts`/`built`/`solids` — orphan
   matter that can no longer be cut (not wood-workable), built, or stowed. Standing solids are
   partially rebuilt from legacy `Cut` (`contact_work.rs:94-98`, `spawn.rs:79`), losing exact
   Peel/Bore/Saw/Cleave cuts.
2. **`MechWorld` parts/belts/cranks/saw-cuts vanish on load.** Only the unrelated abstract
   powerhouse is saved (MACH).
3. Smaller losses: `Trees.debarked` (`trees.rs:44`), `Solids.blade_turned` (`solids.rs:26`),
   `Person.hurt` (`people.rs:31`) are replicated but not saved.

Any further unification built on `SolidBody` is unsafe until its spec (`SolidSpec` codec already
exists for replication) is in the save as a new section (save v16).

### 1.10 Mech parts & people

`creeer_mech` (1,983 lines): `Part` (`drivetrain.rs:92`, scalar ω per node, no geometry) +
`Element` (Shaft/Gear/Planetary/Belt/Clutch/Bearing). `sim::mech_world` (in `creeer_sim`):
`MechKind` ×8 (`types.rs:19`: Axle/Gear/Pulley/Crank/Blades/Winch/Cam/Saw, invented densities
700–800 kg/m³), `MechPart` (`types.rs:109`, mounted on terrain or any entity), `BeltLink`.
The one bridge to matter: `SawHit` → `advance_saw_cuts` (§2.6); cam → knap. People: single
`Body::Box` + `Person` sidecar ↔ 15-segment ragdoll (`ragdoll.rs:38,76`), with pocket mass
duplicated into the body mass (`items.rs:144`).

---

## 2. Inventory of interaction paths

Entry spine: `Command` (32 variants, `creeer_net/message/command.rs:10-92`) → client `Action`
table (`bindings.rs:33-206`, Use=LMB) → `Connection` aim/strike builders
(`creeer_server/client/aim.rs`) → `ServerWorld::apply` (`commands.rs:12-235`, reach-gated) →
per-command handlers. Tick: `Server::tick` → `steer` → `ServerWorld::step`
(`world/step.rs:8-45`: machines → people → carry grip → mech → physics → mech/carry after →
blows fall → fastenings due → failures/come-apart → lay resting → trees). Tests/play scenes call
`apply` directly, skipping net tick-translation — including a quirk: `TakeToPlace` is **not**
tick-translated in `server/reach.rs:18-59` unlike every other targeted command.

| Player action | Client entry | Server chain → world change | Class |
|---|---|---|---|
| Strike body | LMB `use_tool` (`planet_view.rs:322`) | `strikes::strike` (`strikes.rs:58`) → swing → `blow` (`strikes.rs:158`) → impulse **always first** (`:233`) → `contact_body` (§2.1) | mixed |
| Strike loose thing | LMB loose branch | `loose::strike_loose` (`loose.rs:60`) rouses to body → same blow | spec entry |
| Strike standing tree | LMB tree branch | `felling::strike_tree` (`felling.rs:25`, height locked to existing cut) → `contact_standing_tree` (§2.2), **no impulse, no `contact_body`** | spec entry |
| Dig (bare hands/tool on ground) | same blow, `body.is_none()` | `digging::dig` (`digging.rs:85`) → `sim::dig` energy laws → `Bulk` heap + `cut_pit` grows one terrain brush (`holes.rs:36`) | **dedicated, no SolidBody** |
| Sandbox dig/fill (creative) | fly-mode tools | `Command::Edit` → `terrain.edit` directly (`commands.rs:208`), no heap/mass accounting | second terrain path |
| Saw/cut/cleave/notch/bore/peel (hand) | LMB with tool | `plan_cut` (`solid/work.rs:100`) → `SolidBody::apply` → `commit_solid` (`solids.rs:253`) | **generic** |
| Fell | strike tree to ≥100% | `felling::fell` (`felling.rs:71`): `Part` + `notched_hull` body + hinge `Joint` + chips; hinge release `trees.rs:186` | dedicated |
| Buck / limb crowned log | strike crowned part | `try_limb_or_buck_crowned` (`felling.rs:147-284`): legacy `Cut`/`Section` maths, crown-mass preservation, parts respawned | **dedicated, pre-empts generic** |
| Cut built member | strike structure | `cut_member` (`unbuilding.rs:84`): synthetic chop volume vs member thickness → `Structure::cut_at` | **dedicated, pre-empts generic** |
| Knap stone / brittle | strike when `contact_body`→None | `break_item_with_hardness` (`making.rs:76`) → `sim::knap` (`making.rs:51`); flake/grit laid | **dedicated; generic Chip unreachable server-side** |
| Bind head→haft | B / inventory UI | `making::bind` (`making.rs:190`) → `bind_split`; binding failure tears held item apart | dedicated |
| Strip bark (command) | X `Strip` | `making::strip` (`world/making.rs:149`) held Rod only → bast to pocket | dedicated (parallel to generic Peel) |
| Peel bark (graze) | any wedge graze | `plan_cut` Peel (`work.rs:264`) → bark strip item (`contact_work.rs:261`) | generic |
| Grab / carry / throw / drop | G/T, `Holding` keys | `carry::grab/take_hold` (`carry.rs:91`) → physics `Grip` in `hands.rs`; `throw` impulse (`carry.rs:210`) | dedicated grip engine |
| Pick loose | G/E | `loose::pick/scoop` (`loose.rs:34,170`): piece→hand/pocket, Bulk heap→pocket split | dedicated |
| Place (kinematic) | placeable parts auto-routed (`planet_aim.rs:190`) | `TakeToPlace/Place` (`placing.rs:37,123`): body **removed from physics**, teleported in on Place | **second carry engine** |
| Fasten / nail / peg / lash / tack | J/K/U | timed-work queue `building.rs:113-296` (+`nailing.rs`, `tacking.rs`, `building_held.rs`, `building_nails.rs`, `tree_joints.rs`, `posts.rs` SetPost) → `JointLaw` | dedicated workflow, unified law |
| Inventory moves | E/F + window | `items.rs` stow/take/put/open; mass→solver on container change | dedicated, no impulse |
| Mech mount/crank/belt/winch | mech panel | `apply_mech` (`mech.rs:97`): **no reach/creative gating** beyond host existence | dedicated |
| Powered saw | spinning `MechKind::Saw` | `advance_saw_cuts` (`solids.rs:316`): raw `SolidCut::Plane{kerf:0.003}`, **bypasses `plan_cut`/energy/hardness** | dedicated |
| Trip hammer | `MechKind::Cam` | velocity impulse + `break_item_with_hardness(…, 6.0e9)` magic (`mech.rs:300`), mass 15.0 invented | dedicated, knaps instead of cutting |
| Blueprint snap / draft stake | N/L, client only | `draft_snap.rs` adjusts client preview/target; server has **zero draft code**; world changes only via later Place/Fasten | client-only |
| Spawn kit/crate/frame/powerhouse, Look/Wield/TurnBlade | creative keys | `commands.rs:155-232` inline body creation; Wield is a catalogue index `Option<u8>` | sandbox/state |
| Eat/drink/mine/hew/rive/lumber-making | — | **do not exist** (no command/handler; `survival.rs` is spawn/respawn only) | absent |

### 2.1 `contact_body` — the special-case chain (verified line-by-line)

`crates/creeer_server/src/world/contact_work.rs:179-281`, sole caller `strikes.rs:239`:

1. `:188` — `try_limb_or_buck_crowned()` → buck/limb with legacy maths. Returns.
2. `:192` — `cut_member()` → built FEA member via synthetic chop volume. Returns.
3. `:196-208` — wood-workable gate (grain `SolidBody` ∥ `trees.parts` ∥ loose wood `Piece`).
   Else `None` → caller falls back to knap/binding. **This gate is why stone `SolidBody`s can
   never reach `plan_cut`'s Chip branch server-side**, and why the material at `:237` is
   hardcoded `WorkMaterial::wood(across)` (fallback 4.0e6).
4. `:210-220` — `work_tool_of` → `ensure_solid` (lazy promotion, §1.5) → two raycasts.
5. `:222-237` — grain/edge from `blade_turned` state; `plan_cut`.
6. `:238-248` — `plan_cut` error → note + `Some(0.0)` (swallows blow, blocks knap fallback);
   else `solid.apply`, Archard wear (`:254`), chips/bark laid (`:261-265`).
7. `:267` — `commit_solid`: 1 component → rebuild body; ≥2 → holders let go, entity replaced
   by fragments; empty → entity removed. **There is no path back from `SolidBody` to `Item`**
   (cut fragments stay solids; only chips/bark become items).

`plan_cut` itself (`solid/work.rs:100-320`) is genuinely generic: Bore (Auger) → Chip
(non-wood, hardness ≥0.25×) → Saw (Toothed) → Wedge family {Cleave along grain = "rive/split",
Peel on bark+graze, Notch default}. But Chip is server-unreachable (gate above) and Bore needs a
Made auger head (no catalogue auger exists). The generic engine is wider than its server wiring.

### 2.2 `contact_standing_tree` (`contact_work.rs:63-175`) — generic cut, bespoke everything else

Lazy `standing_stem_solid` promotion (`:335-389`: 5-ring straight-in-local-frame stem, replays
legacy `Cut` notches as wedges) → `plan_cut` → wear/binding → **legacy `Cut::chop` mirror**
(`:127-136`) → section utilisation (`CrossSection`, `:148-150`) → on failure `fell()` builds a
*separate* Hull part from analytic `Tree` + legacy cut snapshot and hinges it (`:169-172`).
Two failure models (solid σ=M/W vs legacy `trees::Section`) and two cut records are kept in
sync by hand on every strike.

### 2.3 Activity-word grep (identifiers in `crates/**/*.rs`, prefix match, this audit's count)

| Word | Occurrences / files | Real specialised code vs labels/benches/homographs |
|---|---|---|
| fell | 378 / 117 | code: `fell`, `strike_tree`, `Trees.felled`; rest: tree drawing, bench `felled_rods` |
| buck | 106 / 38 | code: buck branch `felling.rs:185`; most hits are FEA *buckling* + token bucket |
| limb | 129 / 36 | code: limbing branch `felling.rs:223`; anatomy `skeleton::limb`, render `Limb` struct |
| knap | 62 / 23 | code: `sim::knap`, `break_item_with_hardness`; play scripts named knap |
| lumber | 36 / 10 | **no lumber code** — play scene `lumberjack` only |
| carve | 75 / 16 | code: `building/carve.rs` library (test-only, §3); draft-UI label |
| chop | 59 / 18 | code: `trees/chop.rs` + callers `felling.rs`, `unbuilding.rs`, `contact_work.rs` |
| split | 361 / 133 | code: `commit_solid` components, `Bulk::split`; FEA/clip `split_*`, shadow splits |
| quarry | 17 / 7 | scene only (`play/quarry.rs`) |
| plank | 93 / 28 | no plank-making branch — emerges from Saw/Cleave; audio/render/test fixtures |
| saw | 217 / 74 | code: `plan_cut` Toothed branch, `Tool::teeth`, powered `advance_saw_cuts`; mesh/showcase |
| hew | 2 / 2 | comments only |
| debark | 24 / 10 | `debarked` byte (§3) — never incremented; drawing code |
| peel | 48 / 13 | generic Peel + dedicated `Strip`; tests |
| rive | 2 / 2 | comment only — implementation is `WorkKind::Cleave` |
| notch | 187 / 34 | code: `chop::notch_volume`, `Cut::notches`, `WorkKind::Notch`; ~half are mouse-wheel notches |
| nail | 558 / 83 | full fastening system (§2); audio/test labels |
| lash | 90 / 22 | `Kind::Lashing`, tacking, `law::lashing` |
| peg | 42 / 17 | `Kind::Peg` fastener law; sound labels |
| dig | 371 / 84 | code: `digging::dig`, `holes::cut_pit`, `sim::dig`; anatomy `Digit*` homographs |
| mine | 166 / 27 | **no mining verb** — digging rock *is* mining; hits are `Mineral*` geology |

Honest summary: the *-lumber/plank/rive/hew/quarry/mine* words are mostly scene names and
comments — those activities genuinely emerge from Saw/Cleave/dig. The *fell/buck/limb/knap/chop*
words are real dedicated code, and they sit **in front of** the generic path.

---

## 3. Dead / legacy code and duplication

### 3.1 ADR-0046 deletion claims vs reality (`0046:29-32`, `g3-plan.md:78`)

| Claimed deleted | Reality |
|---|---|
| `woodworking.rs`/`lumber.rs`/`lumber_ui.rs` | Files gone ✓ — but limb/buck lives on in `felling.rs:147-284`, demo `lay_lumber_demo` in `mech_showcase.rs:230` |
| `trees/chop.rs`/`trees/section.rs` | **Both live in prod** (130 + 137 lines; callers `felling.rs:168,234`, `unbuilding.rs:108`, `contact_work.rs:134,376`, `trees.rs:137`) |
| `felling.rs`/`bucking.rs` | **Live** (368 lines); bucking folded into `felling.rs:147` |
| `debark_nearest_log` | Name gone; concept lives as `Trees.debarked` byte (`trees.rs:44`) that **no code ever increments** (only propagated `felling.rs:288-307`, read `solids.rs:129`, client `tree_draw.rs:294`) — always 0. ~60 lines + 1 protocol byte/entity for a display state that cannot change |
| `standing_cut_stem` | **Live** (`tree_draw.rs:203`); sole caller passes `cut=None` always, so its ~64-line notch branch is unreachable |
| `carve_ui.rs` | File gone; `CarveWorkpiece` sim (`building/carve.rs`, 271 lines) is unwired (only `carve_tests.rs` calls it); `CarvePattern` draft drawing is live and fine |
| duplicate `placing.rs` | **Live** (231 lines) — a third carry engine beside grip-carry and prediction (§3.3) |
| `trees::skeleton` shared geometry (`0046:23`) | **No such module.** Sim has straight-stem `grow.rs`+lean-only `spine.rs`; full curved skeleton is still render-side (`render/tree_skeleton.rs`, `tree_mesh.rs:119`) plus a third client generator (`tree_draw.rs`). Three bow formulas (caps 0.32/0.45/0.65, different hashes) — ADR's "zero pop" holds for lean only |
| "All tools incl. creative 1–4 are real Items" (`0046:30`) | **False.** `work_tool_of` (`contact_work.rs:28-58`), `strikes.rs:163`, `felling.rs:53` all branch catalogue-`Tool` vs held-`Item` head vs fist. `Tool::to_item` unused in prod. Creative keys still index the catalogue (`wields: Option<u8>`, `world.rs:86`) |
| "Powered saw/cam through ContactWork" (`0046:31`) | **False** (§2 table): raw plane cut and magic-hardness knap |

### 3.2 Kept only for saves / fixtures / HUD

- **Legacy `trees::Cut` summary** — comment at `contact_work.rs:127` is explicit ("v11 save
  fixtures & HUD"). Consumers: save codec (`save/trees.rs:41`), net `TreeCut.notches`, HUD
  "% through" (`tree_view.rs:290`), play scripts. This is the largest deliberate duplication:
  ~350–450 lines across `chop.rs` Cut impl, `section.rs`, server maps, save+net codecs.
- **Save v1–v15 readers** (`creeer_sim/src/save.rs:84` VERSION=15): v1 `CREEDITS` reader
  (~25 lines), version gates in physics/structure saves, 18 fixture files (753 KB) + ~750 test
  lines pinning v1–v11 — and **no fixtures for v12–v15**, the newest formats. `save.rs:1-62`
  documents only to v14; BILT is called v14 in one place, v13 in another.
- **`creeer_sim::avatar`** (124 lines + 139 test): self-described F5 ball avatar "kept for the
  save fixtures"; zero production callers (2 sites, both `save/tests.rs`).
- **Test staging in prod type:** `spawn.rs:56ff` `notch_tree/owe_dug/set_spawn` are `pub` on
  `ServerWorld`, called only by play scenes/tests; `notch_tree` fabricates a legacy `Cut` then a
  solid — a backdoor around strikes.

### 3.3 Duplicated helpers (counts from this audit's greps)

- **Raycasters ≥8:** physics `World::ray` (`world/ray.rs:40`), server aim+`capsule_ray`
  (`client/aim.rs:114`, `aim_rays.rs:8`), `SolidBody::raycast` (`clip.rs:121`), client
  `TreeView::aim` tapered-cylinder approx (`tree_view.rs:221`, ignores bow — crosshair can miss
  the rendered trunk), `mech_aim` segment rays (`mech_aim.rs:220`), `people_ground::capsule_ray`
  (`people_ground.rs:93`, verbatim duplicate of `aim_rays.rs:32`), terrain density marchers
  (`planet_view.rs:304`, `loose_view.rs:149`), draft segment maths (`draft_snap.rs:243`).
  Consolidation prize ~250–350 lines; must preserve bit-exact client/server aim arithmetic.
- **Geometry:** Sutherland–Hodgman for solids (`clip.rs:179`) re-derived as 2D disc clip
  (`trees/section.rs:124`), polygon section maths duplicated (`trees/section.rs:61` vs
  `solid/section.rs:173` — two σ=M/W implementations), plus independent clips in physics SAT,
  terrain mesh, character feet. ~150 lines.
- **Transforms:** `Frame64` inverse helpers are dead (`math/frame.rs:48-62`, 0 callers) while
  ~29 sites hand-roll `orientation.conjugate() * (point − position)`;
  `DQuat::from_rotation_arc(Z, up)` repeated ~12× for laying items flat. A `lay_flat` helper
  and using the existing frame API removes the drift risk.
- **Tree generators ×3** (sim/render/client, §3.1): prize 500+ lines, high risk until `Part`
  carries a generator version (slated in `future-improvements.md:356`, still unimplemented).
- **Carry ×3 state machines** on one shared maths kernel (`sim/carry.rs` — the good part):
  server grip (`carry.rs`+`hands.rs`+`hands_plan.rs`), client prediction re-implementing the
  steered curves without supports (`client/steered.rs`, gap noted in future-improvements),
  kinematic placing (`placing.rs`+client `builder.rs`). Dead wrappers: `aimed_step`
  (`sim/carry.rs:140`, doc in `steered.rs` still claims it is the law), `steered_*_step` non-`_with`
  wrappers, `spine::world_spine` (`spine.rs:57`) — all zero-caller.
- **Tools ×3 representations** (§1.4): catalogue, Made Item, and client preview fabricating
  fake solids/tools from HUD substrings with invented density 500 / hardness 6e9
  (`solid_preview.rs:101-217`) — preview can disagree with the server it previews.
- **Zero-caller `pub` surface:** ~146 `pub` items whose only caller is their own file, ~60–80
  with no caller anywhere (~600–900 lines incl. `CarveWorkpiece` 335 with tests, `to_item` 59,
  `link::exchange_*` 22, frame inverses 15…). Mostly demote-to-`pub(crate)` hygiene; the
  truly dead subset above is ~400–600 lines. There are **zero** `#[allow(dead_code)]`,
  `todo!` or `unimplemented!` in the tree.
- **TODO/FIXME/HACK/XXX: 0 in every crate** (verified by grep). Deferred work lives in
  `docs/future-improvements.md` by design.
- **Bench/spike weight in prod binaries:** ~1,700 lines of `--bench/--play-bench` modules ship
  unconditionally in the client binary; F0 `physics/spike/` (1,393 lines) includes the
  XRBD/XPBD solver ADR-0002 *rejected*, yet `tools/spikes.rs:252` still gates perf on it;
  ~2,400 lines of `#[ignore]`d probe tests. Not wrong, but it is weight a new reader must
  step around, and the rejected-solver gate is actively misleading.

### 3.4 Doc contradictions (fix these regardless of code merges)

- `status.md` (2026-12-02) describes `main`/`g2` branches and "begin G3 after playtesting";
  HEAD is G3.1 Phase 2–3. Its perf table predates the solid rewrite — do not quote it as current.
- `g3-plan.md:78` claims "deletion of legacy specialized silos" — false per §3.1.
- `plan.md:69-100` layout omits `creeer_art`, `creeer_data`, `creeer_rates`, `creeer_network`
  (and `creeer_network` vs `creeer_net` is a standing naming trap); `plan.md` G3.3–G3.8 still
  lists the superseded machine catalogue that `g3-plan.md:7-19` replaced.
- `future-improvements.md:356` names a `bucking.rs` that no longer exists and misses the
  render/client generators.

---

## 4. Health numbers

### 4.1 Size per crate (`.rs` lines incl. inline tests; WGSL for render)

| Crate | Files (rs+wgsl) | .rs lines | .wgsl lines | #[test] |
|---|---:|---:|---:|---:|
| creeer_client | 173 | 38,312 | 0 | 175 |
| creeer_physics | 172 | 34,804 | 0 | 239 |
| creeer_server | 146 | 30,079 | 0 | 221 |
| creeer_sim | 131 | 23,860 | 0 | 206 |
| creeer_render | 92 | 13,935 | 2,845 | 80 |
| creeer_terrain | 39 | 9,058 | 0 | 86 |
| creeer_net | 30 | 5,395 | 0 | 34 |
| creeer_tools | 26 | 5,083 | 0 | 2 |
| creeer_audio | 24 | 4,462 | 0 | 37 |
| creeer_orbit | 25 | 4,272 | 0 | 48 |
| creeer_fluids | 26 | 4,295 | 0 | 35 |
| creeer_art | 19 | 3,861 | 0 | 37 |
| creeer_electric | 17 | 3,529 | 0 | 23 |
| creeer_math | 19 | 3,435 | 0 | 38 |
| creeer_building | 17 | 3,041 | 0 | 31 |
| creeer_chem | 19 | 2,599 | 0 | 25 |
| creeer_thermal | 14 | 2,427 | 0 | 17 |
| creeer_logic | 12 | 2,274 | 0 | 15 |
| creeer_rates | 10 | 2,043 | 0 | 16 |
| creeer_mech | 10 | 1,983 | 0 | 13 |
| creeer_materials | 10 | 1,352 | 0 | 14 |
| creeer_core | 6 | 1,173 | 0 | 17 |
| creeer_data | 8 | 940 | 0 | 6 |
| creeer_ui | 5 | 589 | 0 | 2 |
| creeer_network | 6 | 400 | 0 | 5 |
| **Total crates** | **1,056** | **203,201** | **2,845** | **1,422** |
| xtask | 3 | 589 | 0 | 0 |

File-length rule holds (max 400) but is under pressure: **52 files sit at 381–400 lines**, 5 at
exactly 400. The rule is being met by splitting, but several hot files (`contact_work.rs` 389,
`trees.rs` server 399, `solids.rs` 380, `felling.rs` 368) have no headroom for the merges below
without new submodule splits — budget for that in estimates.

### 4.2 Test run — `cargo test --workspace --release --no-fail-fast` (this audit, clean HEAD)

**1,321 passed; 16 failed; 85 ignored.** Every crate passes except `creeer_server --lib`
(160 passed / 16 failed / 45 ignored). One failure (`tree_joints` load test) was re-run alone
and fails identically, so these are base-HEAD failures, not parallel-load flakes — with the
possible exception of the Newton-iteration budget test, which is load-sensitive by nature.
`cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` both pass;
file-length passes. So `cargo xtask fast` fails **only** at its test step, on this HEAD,
before any audit change (git tree was clean; only this doc is added).

All 16 failures, with one-line causes (assertion sites in `creeer_server` test files):

| # | Test | Cause (from assertion message) |
|---|---|---|
| 1–6 | `world::tree_joints_tests::{a_pole_nailed_to_a_tree_carries_a_load_at_its_top, unfastened_at_the_trunk_the_pole_lets_go, in_survival_a_player_lashes_a_pole_to_a_tree_aiming_at_the_trunk, overloaded_the_nail_lets_go_and_the_pole_falls, a_save_keeps_a_pole_nailed_to_a_tree, felling_the_tree_lets_the_pole_go_and_it_falls}` | Shared setup assert (`tree_joints_tests.rs:63`): "it still leans on the trunk: its top 0.54 m up" — pole-to-tree fastening does not hold/release as the tests expect; one root cause, six tests |
| 7 | `server::tests::build_flow::a_stringer_lying_flat_is_rolled_onto_its_edge` | `build_flow_tests.rs:222`: rolled-onto-edge cosines 0.984 / 0.010 miss expected orientation |
| 8 | `server::tests::build_flow::a_board_nailed_while_held_holds_at_its_last_blow` | `build_flow_tests.rs:156`: "nothing touches it there to fasten to" (expected 1 fastening, got 2 states) |
| 9 | `server::tests::build_flow::a_pole_laid_across_two_logs_and_nailed_to_both` | `builder_tests.rs:248`: "the held part not met" — drawn pose ≠ met contact points |
| 10 | `server::tests::build_deck::the_deck_is_built_by_hand_at_the_site` | same `builder_tests.rs:248` "held part not met" |
| 11 | `world::building::crossing_tests::a_board_nailed_to_one_stringer_…_crossing_takes_two_nails` | `building_crossing_tests.rs:125`: "twice the withdrawal" — second nail does not double withdrawal |
| 12 | `server::tests::build_flow::a_heavy_pole_stood_up_and_set_in_its_hole` | `build_flow_tests.rs:278`: "its foot 0.38 m down" |
| 13 | `server::tests::build_flow::two_posts_set_in_their_holes_and_a_beam_nailed_across_their_tops` | `build_flow_tests.rs:48`: "its foot 0.15 m down" |
| 14 | `world::lod_tests::a_resting_stack_far_away_is_parked_and_comes_back_bit_for_bit` | `lod_tests.rs:75`: left≠right on parked-island round-trip bytes |
| 15 | `world::rim_tests::a_pole_leaning_on_a_narrow_holes_rim_rests` | `rim_tests.rs:77`: 30° pole "still moving at 0.324 m/s" |
| 16 | `play::tests::every_scene_keeps_within_its_work_and_its_bandwidth` | `play/tests.rs:234`: `log_bridge` tick 392 took 2,172 Newton iterations (over budget) |

Pattern worth the lead's attention: 13 of 16 failures are in the **fastening/placing/holding**
cluster (tree joints, build flow, deck, crossing) — i.e. precisely the three-workflow joining
and dual carry-engine area flagged in §3.3. Fixing that cluster is a prerequisite for merge M8
below, not an unrelated nuisance. The other three (LOD round-trip, rim rest, play-scene Newton
budget) are physics/solver-edge failures in the same server crate.

---

## 5. Verdict — ranked merges ("X and Y become one thing")

Migration discipline for every item: **new shared path → switch callers → delete old path**,
each step gated by `cargo xtask fast` (once §4.2's 16 are fixed by their owners). Estimates are
production lines removed (tests extra), from file sizes above.

| Rank | Merge | Lines removed | Risk | Why / first step |
|---|---|---:|---|---|
| 0a | **Delete the truly dead** (no behaviour change): `CarveWorkpiece`+tests, `debarked` byte+net field, `standing_cut_stem` notch branch, `sim::avatar`→test-local ball, zero-caller pub items/wrappers (`world_spine`, `aimed_step`, frame inverses, `exchange_*`…), `Tool::to_item`, capsule-raycast duplicate | ~900–1,200 | Low (protocol bump only for `debarked`) | Do first; purges the "claimed deleted but live" residue and proves the deletion discipline ADR-0046 promised |
| 0b | **Persist `SolidBody` + `MechWorld` before anything else** (save v16: store `SolidSpec`s + mech snapshot; migrate v11 tree fixtures) | −0 (adds ~200) | Medium | Prerequisite for every merge below. Today unification *destroys* data on save/load (§1.9) — merging more matter into an unsaved representation makes it worse |
| 1 | **Stone through the generic path**: drop the wood gate in `contact_body` (`contact_work.rs:196-208`), construct `WorkMaterial::stone` from `Densities`/rock hardness, let Chip/Bore run server-side; knap becomes Chip with flake/grit as removed-volume debris | ~180–250 (`sim::knap` shrink/flake logic + server hardness gate duplication) | Medium | `plan_cut` Chip already tested (`solid/tests.rs:336`); main risk is flake shape/wear feel. Unblocks "knapping is emergent" claim |
| 2 | **Powered tools through `ContactWork`**: saw → `plan_cut` Toothed with energy from blade ω×inertia (delete raw-plane `advance_saw_cuts`); cam → contact impulse + blunt `plan_cut`/Chip (delete magic 6.0e9/15 kg) | ~120–180 | Medium | Sawmill payoff stops being a second cutting engine; `MechKind::Saw/Cam` become pure motion sources |
| 3 | **Tools are Items**: catalogue tools spawn as real kit `Item`s; delete catalogue branches in `work_tool_of`/`strikes`/`felling::striking_edge` and the `wields: Option<u8>` index → item entity; client preview consumes server `WorkTool` instead of fabricating fake solids | ~150–250 | Medium | Makes ADR-0046's headline claim true; creative 1–4 become "spawn this kit item", not a parallel tool universe |
| 4 | **Crowned logs promote immediately**: felled `Part` → `SolidBody` at fell time (branches as bonded cells/components with crown mass), so buck/limb emerge from plane cuts + `connected_components`; delete `try_limb_or_buck_crowned`, `bucks`/`limbing` maps, building-parts crown refusal | ~250–350 + crown tests | **High** | The biggest silo win. Risks: hinge behaviour, crown biomass accounting, branch-as-item conversion. Needs play-scene gates (`lumberjack`) green first — note §4.2 #16 already red there |
| 5 | **Retire legacy `Cut`/`trees::Section`** once 0b+4 land: HUD % and save derive from solid cuts+section; delete `chop.rs` Cut impl, `trees/section.rs`, `trees.cuts/bucks` maps + codecs, net `notches` field (protocol bump) | ~350–450 | Medium-high | Kills the dual-record sync at `contact_work.rs:127-136` and the second σ=M/W model. Migrate v11 fixtures deliberately, don't just bump-and-drop |
| 6 | **Built-member cutting via solids**: derive removed volume from the member's actual section geometry (prism cells) instead of synthetic `chop::chopped` volume; `cut_member` becomes a thin FEA bridge over the same `plan_cut`/split logic | ~100–150 | High | FEA `cut_at` semantics + `come_apart` item attribution must stay bit-stable; do after 4–5 prove the pattern on trees |
| 7 | **One rooted-solid tree**: standing tree = one `SolidBody` bonded to ground (anchor), replacing `statics` trunk-box tail + `standing` solids map + lean replays; wind/self-weight from the solid's own section | ~150–250 (`trunk_shapes`, `trunk_boxes`, replay code) | High | Forest perf is the known-sensitive area (ADR-0046 Phase 1); gate with `--play-bench fell`. Also finally answers "what is a tree bonded to?" in the target model's terms |
| 8 | **One carry**: delete kinematic `TakeToPlace/Place` teleport path; placeable parts travel as grip-held bodies like everything else (builder preview becomes a grip target, blueprint snap already works client-side for both) | ~380–500 (`placing.rs` 231 + client spawn path) | **High** | Building UX + `PlacingView` protocol + the §4.2 fastening cluster must be fixed first. This is the merge users will feel most if done badly |
| 9 | **One tree generator**: sim `grow/spine` becomes the single source (emit rings/skeleton data); render `TreeSpec` radius/height formulas and client `tree_draw` bow/hash duplicates deleted; **add generator version to `Part` save first** | 500+ | **High** | Largest prize, worst save-stability risk (`future-improvements.md:356`). Only after 0b/5 give saved parts a versioned home |
| 10 | **Joining plumbing**: keep the one `JointLaw`; merge the three timed-work workflows (held/free/to-tree/tack) onto one queue; fasten-to-tree becomes "bond to a rooted solid" once 7 lands, deleting `fix_to` tree special-casing | ~120–200 | Medium | Law unification already done — this is workflow dedup. Sequence after §4.2 cluster is green |

**What is genuinely unified already (keep, don't churn):** catalogues-as-data; `SolidBody`
clip/section/replay inside `creeer_sim`; `plan_cut`'s profile-driven branch structure; the single
fastener `JointLaw`; shared carry maths in `sim::carry`; terrain SDF staying in terrain (ADR-0046
rightly rejected SDF for discrete parts); deterministic `f64` + ordered parallelism everywhere;
and the 400-line/fmt/clippy discipline itself.

**Bottom line for the lead:** the codebase is not uniformly slop — the bottom two-thirds (math,
physics, terrain, materials, net) are coherent. The slop is a *layer* (server world interaction +
client tree/tool/carry) where G3.1 built the new engine and then routed around it. The fastest
way back to the target model is not more new systems: it is 0a+0b (delete dead, save the new
matter), then 1–3 (wire stone, powered tools, and Items through the engine that already exists),
then 4–5 (trees), and only then the high-risk carry/generator merges. Fix the 16 red server
tests first — 13 of them are in exactly the fastening/placing cluster those merges touch, and
`cargo xtask fast` is the gate that makes each deletion step safe.

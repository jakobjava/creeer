# W3-7 `crowned-solid` — implementation plan

- Row: ARCHITECTURE.md:227 (merge 4, audit g3-architecture-audit.md:468). Owns server `felling.rs`, `solids.rs`, `trees.rs`; `sim/src/trees/felled.rs`. Δ ≈ −300 prod lines. After W3-0, W3-2, W3-5/W3-6. Line refs at `483a213`; re-baseline on the tip first (`solid-bugs`: staged `ensure_solid`, `STEM_SIDES` 20, rings ≤0.6 m).
- Gate: `cargo xtask fast` green (or same reds, §6), focused tests, `cargo xtask loc --since <base>`.

## 1. Goal

A tree that goes over is born solid: stem and every kept branch are `SolidBody` entities
at the fall, joined by node bonds. Striking the crown is then `apply_contact` +
`commit_solid` — the crowned path and lazy promotion disappear; the crown collides.

## 2. Current code map (483a213)

Fall: `felling.rs:71 fell` (caller `contact_work.rs:193`; test caller
`tree_joints_tests.rs:199`) → `Part` (:78), `grown.notched_hull` (:89, `felled.rs:101`),
chips from legacy `Cut::removed` (:95, `lay_chips:123`), `part_body:347` (one stem Hull,
friction 0.6/restitution 0.1 literals :364-365), `add_unlifted`+`trees.parts.insert`
(:101-102), hinge `Joint`+`trees.hinged` (:112-119, released `trees.rs:186`, `cos(OPENING)` :196).
Sim: `Part:27/off:38`, `cut_order:45`, `kept:56`, `part_mass:70` (stem+kept branches),
`part_hull:80`, `notched_hull:101` (base ring rises `tan(OPENING)` from pivot — the hinge
clearance any new stem solid must keep), `trunk_boxes:112` (stays; W3-9).
Tree data: `Branch{…wood,foliage}` `grow.rs:29` (`mass:51`, `direction:44` det trig),
`radius:182`, `stem_exact:220` (analytic ∫πr²dz), `branch:237` (wood at 0.25L + foliage 0.5L),
`above:249`; wood/foliage allocation `grow.rs:159-160` (Repola, `data/flora/trees.ron`).

Crowned strike silo: `contact_work.rs:211` pre-empts generic work →
`felling.rs:147 try_limb_or_buck_crowned` (138 lines): buck branch — `trees.bucks` entry
:190, `chop` volume :191, legacy `Section` area `left>2%` :195-197, `"% through"` note :198,
`crown_kerf:313` (60-step bisection on `stem_exact`), pieces via `replace_tree_part:286`
`part_body:298`; limb branch — `trees.limbing` entry :223, `cut_order` :229,
`notch_volume` need :234, branch laid as synthetic `Item::Piece(Rod)` radius
`sqrt(m/(ρπL))` :250-270, `replace_tree_part` :273. Clean logs only then reach
`ensure_solid` (`contact_work.rs:234`).

Promotion: `solids.rs:132 ensure_solid` — Case 1 felled part→`CurvedStem` rings
(≤5 segs of 0.85 m :149, `STEM_SIDES:16`, `bark` from `debarked<100` :146, deletes
parts/debarked/bucks/limbing :170-173); Case 2 loose `Item::Piece`→Box/Rod/Lump :178-264
(+X→+Z align :235). Callers: `contact_work.rs:234`, `mech_saw.rs:46` (W3-6 deletes),
`mech_saw_tests.rs:208` (test). Guards: `solids.rs:92 has_kept_branches`,
`:108 is_sawable_timber` (parts branch :112-114); callers `mech_saw.rs:37`, `mech.rs:239`.
`commit_solid:270` splits fragments, drops grips — no bond concept today.

Other readers: `Trees` fields `trees.rs:34/41/42(+debarked:44)`; `remove_entity:248`
cleanup :256-261; `saved_trees:315`+`restore_trees:334`; `tree_part:286` (`part_mass:289`).
Building: `building_parts.rs:35 part_geometry`, crown refusal :64-65, synthetic log :72-79,
`make_built:132` cleanup :166-168. Spawn: `spawn.rs:88 felled`, `:92 tree_parts`, `:111 hinged_part`.
Save: `sim/save/trees.rs:13` (parts:16, bucks:19, limbing:21; write :71-96, read :116-141).
Net/client: `looks.rs:118-123`, `entity.rs:116 Kind::Tree/:161 TreePart`, `tree_view.rs:178-216`,
`tree_canopy.rs:25 kept()`. Play: `lumberjack.rs:70/88/202`, ceiling 57 `play/tests.rs:113`.

## 3. Steps (each commits green alone)

0. **Re-baseline (no code).** On the tip: grep `ensure_solid|has_kept_branches|bucks|limbing|
   trees.parts|BondEnd`; run before-numbers: `trees_tests`, lumberjack scene test,
   `--play-bench fell`. Record branch count (`Tree::branch_count`, grow.rs:263 — expect
   ~90–120 for `tests_cut.rs:260` spruce dbh 0.25) and the 16 pre-existing reds (`status.md:23`).
1. **Sim constructors** (`felled.rs`, owned). `Tree::stem_solid(from, material)` and
   `Tree::branch_solid(node, branch, material)` → `SolidBody` + ledger data
   (`wood_kg`, `foliage_kg`, base point). Stem: rings ≤0.6 m, radius solved per segment so
   frustum volume = `stem_exact` segment (mass exact, radius off by <1% — assert both);
   first ring lifted by the `notched_hull` wedge formula. Branch: rings along +Z local,
   tip radius solved so volume·ρ = `branch.wood`; measure clamp residual over the species
   grid first — if any clamp binds, residual goes to the laid-chips ledger, named in ADR.
   Tests T1. (`STEM_SIDES`: export one const from `sim::solid`; server re-uses it.)
2. **Born-solid `fell`** (`felling.rs`, `solids.rs`). Stem body via `body_for_solid` (W3-1
   pair friction); one body per branch (mass `wood+foliage`, inertia `Tree::branch` rotated,
   shapes `physics_hulls`); Ball joints at base (`cone:Some(0),twist:Some((0,0))` = rigid
   bond, joint.rs:50); hinge on stem as today. New `Solids` bond registry (ids, base points,
   foliage kg, break force πr²·`t_peak(θ)`). Stop inserting `trees.parts` — old strike path
   returns `None`, generic path works at once. **Perf gate:** worst tick (`chop` helper) +
   lumberjack vs 57; if blown, stop, record compound-one-body fallback in ADR, then proceed.
3. **Bond sever + remap** (`solids.rs` `commit_solid`, `trees.rs` step hook). On split,
   assign each bond to the fragment containing its endpoint cell (stem fragment by node
   point; branch stub by base point); re-create joints between new fragment ids. When a
   branch splits so the outer component loses the base: remove bond+joint, lay foliage
   `Bulk::of(wood, foliage_kg)` at the outer fragment, rebuild stub/outer bodies wood-only.
   Load path: in `trees_after_step`, sever bonds whose joint `force()` exceeds break force
   (same foliage path, exactly-once by registry removal). Tests T3/T4/T6.
4. **Delete the crowned silo.** Remove `try_limb_or_buck_crowned`, `crown_kerf`,
   `replace_tree_part`, the `contact_work.rs:211` pre-emption (wherever W3-4 landed it),
   and its `"% through"` note. Rewrite `trees_tests.rs:180` to generic strikes (T3/T4).
5. **Delete promotion + guards** (`solids.rs`). `ensure_solid` both cases (step-0 gate:
   zero callers left; if loose-piece callers remain, first make scatter/take-out born-solid
   per §7), staged `pending`/`finish_promotion` if present, `has_kept_branches`,
   `is_sawable_timber` parts branch, `mech_saw.rs:37` guard if W3-6 left it.
6. **Delete maps + replication** (`trees.rs`; cross-owned touches flagged). Remove
   `parts/bucks/limbing`, cleanup lines, `tree_part()`; `spawn.rs:92 tree_parts()` re-pointed
   to new `Trees.stems` (tree→stem fragments, kept by `fell`/`commit_solid`/`remove_entity`).
   Delete `Kind::Tree`/`TreePart` (`entity.rs:116/161`, codec, `looks.rs:121`, client
   `tree_view.rs:178`), bump `PROTOCOL_VERSION` (`net/lib.rs:26`). `trees.rs` is 398/400:
   delete before adding, or split saved/restore out.
7. **Building parts** (`building_parts.rs`, minimal). Replace parts branch :61-88 with a
   solids branch: geometry from the stem solid (end stations + `slice_section` radii).
   Refusal becomes bond-based only: hinged, or any bond still attached → refused (a crowned
   stem is not yet a member — physical state, not a strike-path branch). Test T8.
8. **Save/migration** (`trees.rs` restore, minimal `save/solids.rs` touch). Write
   parts/bucks/limbing empty (byte-compatible; W3-8 deletes fields). On restore, a legacy
   `Part` with a WRLD body spawns born-solids at that pose via the step-1 constructors
   (only `kept()` branches — off-branches were already laid as items in their day);
   recreate hinge from the saved `hinged` list (pivot = cut-plane centre, documented
   approximation). Bonds persist via W3-0 `SOLI` external bonds; if that format lacks
   Body–Body bonds, extend it here + new fixture. Test T9.

## 4. Deletion list (gone at end of branch)

| What | Where | Allowlist lines that disappear |
|---|---|---|
| `try_limb_or_buck_crowned`, `crown_kerf`, `replace_tree_part`, `part_body` | `felling.rs:147-284, 313-343, 286-310, 347-368` | felling `bucks:58, chopped:60, limbed:65, limbing:66, try_limb_or_buck_crowned:67`; contact_work `try_limb_or_buck_crowned:54` |
| `ensure_solid` (+`pending`/`finish_promotion` if landed), `has_kept_branches`, sawable-parts branch | `solids.rs:92-127, 132-265` | solids `bucks:79, limbing:81, debarked:80` (if W3-3 didn't) |
| `bucks`, `limbing` fields + save/restore writes; `parts` field; `tree_part()` | `trees.rs:34, 41-42, 256-261, 286-310, 320-350` | trees `bucks:87, limbing:91`; building_parts `bucks:49, limbing:50` |
| `notched_hull`, `part_hull` | `sim felled.rs:80-108` | felled `chop:118` (only via `chop::OPENING`) |
| Crown refusal + parts geometry branch | `building_parts.rs:61-88` | — |
| Saw crown guard | `mech_saw.rs:37-39` (if not W3-6) | — |
| `Kind::Tree`/`TreePart` + client felled draw | `entity.rs:116,161`, `looks.rs:121`, `tree_view.rs:178-216` | — (W3-9/11 re-check) |

Stays deliberately: `fell` name + standing `Cut`/`Section` (W3-8/9 — their allowlist
lines stay); `Part`/`kept`/`cut_order`/`part_mass` in sim (save migration oracle +
client canopy until W3-8/11; delete `part_mass` only if step-0 grep shows zero prod
callers after step 7); `SavedTrees` bucks/limbing fields empty (W3-8 deletes);
`trees.felled`, `hinged`, `release_hinges`, `trunk_boxes` (W3-9). Test renames in
steps 4/5 also retire: `mech_saw_tests:132 powered_saw_refuses_a_crowned…`,
`contact_work_tests:55 felled_limbed_log…` (new names avoid banned humps).

## 5. Tests (physical fact, tolerance, source)

- T1 `born_solids_carry_the_analytic_mass` (sim, rewrites `tests_cut.rs:259` fact):
  spruce seed 9 dbh 0.25 from 0.6 — stem solid mass = `stem_exact(0.6,H)` and Σbranch
  wood = Σ`branch.wood`, Σ+foliage = `above(0.6)`, all to 1e-9 rel (existing oracle
  `tests_cut.rs:267`); ring radii within 1% of `radius(z)` (solid-bugs H8 note).
- T2 `a_down_tree_is_born_solid_bonded_and_complete` (server, player strikes only):
  after fall, stem+branches ∈ `solids.bodies`, bond count = `kept().len()`, hinged;
  Σbody masses = `above(cut.z)` to 1e-9 rel (fact already asserted `trees_tests.rs:154`).
- T3 `cutting_a_branch_off_severs_its_bond_and_lays_its_foliage`: strikes at a branch
  base (pattern `trees_tests.rs:246`); bond+joint gone, outer fragment is a solid,
  laid foliage Bulk = that branch's `foliage` kg to 1e-9, ledger bodies+laid = T2 total.
- T4 `a_severed_stem_keeps_each_branch_on_the_piece_that_carries_its_node`: axe/saw
  through stem (pattern `contact_work_tests.rs:9`); ≥2 stem fragments, every bond's
  stem endpoint on the fragment containing its node, joints re-made, ledger 1e-9.
- T5 `a_crowned_stem_lands_on_its_branches` (F9): fell + 900 ticks rest; no stem/branch
  hull point below `ground_under − 0.02` m, hinge released (asserts `trees_tests.rs:171`
  facts) — crown contact, not stem-only sink (interaction-audit F9.3).
- T6 `a_branch_bond_carries_below_its_strength_and_severs_above_it`: crate resting on a
  branch tip at <½·break_F/g holds after 120 ticks; >break_F severs + foliage laid.
  Break force = π·r_base²·`MatterLaw` peak traction at the branch angle (W3-1/W3-2,
  Hankinson — research §3.1); test computes it from the law, asserts the boundary.
- T7 powered saw: rewrite `mech_saw_tests.rs:102` — saw now cuts a crowned stem by
  contact energy (W3-6); dust+solids+foliage = before to 1e-9, nothing refused/promoted.
- T8 `a_crowned_stem_becomes_a_member_only_once_its_branches_are_off`: refused while
  bonded; built+fastens after severing (build-flow patterns); mass within 2% (end-station
  profile vs taper discretisation — stated, not silently loosened).
- T9 save/load + legacy: after T3+T4, save→load: specs, bonds, joints equal; further
  strike removes identical volume (1e-12). Legacy `Part` fixture (sim-level):
  constructors on `kept()` branches only, mass = `part_mass(part)` to 1e-9.
- T10 replay determinism: same fall twice → stem pose bit-identical at tick 900 (id-sorted bonds, `det` trig).
- Before/after: `--play-bench fell` (ADR-0048 band); lumberjack scene (re-point `drawn_stems` to `Kind::Solid`; ceiling 57 re-measured per `play/tests.rs:106` convention).

## 6. Risks and early detection

- **Perf (highest).** ~100 branch bodies+Ball joints per tree in one joint group
  (joint.rs:14) vs lumberjack ceiling 57 iterations / 6 ms own-work gate (ADR-0021).
  Detected at step 2 (before any deletion) via worst-tick + scene iterations; fallback
  is compound one-body representation, recorded in ADR addendum — never silently shipped.
- **Determinism.** Bond/fragment/joint creation order must be id-sorted and derived
  from grow order only; no HashMap iteration, no wall-clock. T10.
- **Save/protocol.** External-bond persistence and `Kind::Tree` removal each need a
  version bump (`save.rs` VERSION, `PROTOCOL_VERSION` net/lib.rs:26; lead renumbers
  clashes). Legacy hinged-part pivot is approximated — documented loss, §3 step 8.
- **Hinge clearance.** Flat base ring vs notch wedge: step 1 keeps `tan(OPENING)` lift;
  T5 catches interpenetration/sinking. Crown drag still absent (F9) — bonds may tear on
  impact; T5/T2 assert ledger+no-bury, not bond survival. Drag → future-improvements.
- **File length.** `trees.rs` 398, `felling.rs` 368 of 400: delete-first (steps 4–6) or split.
- **Pre-existing reds.** 16 server failures at base (`status.md:21-23`, incl. tree-joints
  cluster and the lumberjack ceiling test): baseline at step 0, claim only same-or-better,
  never loosen. `tree_joints_tests.rs:199` uses `fell()` directly — its fixture must be
  re-pointed, its assertions unchanged.

## 7. Dependencies on in-flight branches (assumed deliveries)

- **solid-bugs** (in shape-truth/matter-law tips): staged `ensure_solid`, `STEM_SIDES=20`,
  rings ≤0.6 m, save v17/protocol 39. Step 5 also deletes its `pending` machinery.
- **W3-0 shape-truth**: `Shape::Recipe|Cells`, current-shape `SolidSpec`, `SOLI` section,
  fragments own their cells, `CurvedStem.gen`, migration skeleton in `save/solids.rs`.
  Constructors call `SolidBody::from_base(CurvedStem{…})` — adapt names at re-baseline.
- **W3-1 matter-law**: `Densities::law(id)` (density, peak traction, pair friction),
  `Bulk::of(material, kg, K)`. Used for break force, foliage, and body friction.
- **W3-2 bond-graph**: `Bond`/`BondEnd`, internal bonds derived at apply, `connected_components`
  reads bonds, `SolidCut::Sever`. Gate at step 0: if no Body–Body external bond exists,
  steps 2–3 build the server registry (already planned) — that is the only new design here.
- **W3-4/W3-5/W3-6**: `apply_contact` API (no pre-emption), wood gate gone, saw emits
  `Contact` (T7 depends on it).
- **W3-3 dead-delete**: `debarked` map/byte/net field gone (else delete here, §4);
  loose-piece born-solid (`Piece::solid_body()` at scatter/take-out) — step-0 gate for
  step 5; if absent, minimal cross-owned touch to `item_bodies.rs`/`scatter` + report it.
- **one-tree-look/W3-11**: if `skeleton::grow` landed, constructors consume its rings
  directly; else `Tree::radius`. **strike-timing**: `Command::Strike` as today.

Record decisions as an ADR-0046 addendum (Prior work + Measured/rejected); deferrals
(crown drag, bond torque break, canopy draw until W3-11) to `docs/future-improvements.md`.

# W3-10 `beam-cut` — implementation plan

Row: `ARCHITECTURE.md` §5 W3-10 (merge 6), after W3-1 + W3-4 (parallel W3-7…W3-9; owns
`building_parts.rs`). Laws 1, 3, 4, 5, 9, 12. Line refs at g3 tip `8aff694`; re-grep at start.

## 1. Goal (3 lines)

Cutting a built beam is ordinary contact work on the beam's own solid: the notch the player sees
deepens in the member, its FEA section shrinks station by station, and it severs when the section
is spent — under load (utilisation), not when an invisible volume counter fills. The synthetic
`chop::chopped` volume and the `building.cuts` counter disappear; `Structure::cut_at` stays as
the sever, unchanged.

## 2. Current code map

Server (`crates/creeer_server/src/world`):

| Symbol | Site | Role / callers |
|---|---|---|
| `cut_member(by,id,at,(energy,locked)) -> Option<f64>` | `unbuilding.rs:84-142` | **the target.** Nearest FEA element by axis distance (`:94-103`); wood from `record.woods[e]` (`:104`); `volume = chop::chopped(energy, held_edge, across)` (`:108`); accumulates `building.cuts[(id,e)]` (`:114-115`); `share<1` → return silently (`:117-121`); else `structure.cut_at(e,t)` (`:124`), `body.recut_shapes` (`:128`), solver rebuilt (`:130-135`), `woods.push` (`:138`) |
| call site (priority 2) | `contact_work.rs:89-91` (after W3-5: `:100`) | pre-empts the generic path; sole caller. Returns volume for binding load |
| `Building.cuts: BTreeMap<(EntityId,usize),f64>` | `building.rs:49` | the counter W3-10 deletes (only writer/reader: `unbuilding.rs:114-122`) |
| `Built{items, woods: Vec<Option<String>>}` | `building.rs:63-66` | per-element wood sidecar. Readers: `apart.rs:39,95,116-124` (come-apart attribution), `building_crossing.rs:162`, `building_nails.rs:106`, `building_parts.rs:217,262,306,372`, `nailing.rs:97`, `posts.rs:118`, `tree_joints.rs:273` |
| `make_built` / `part_geometry` / `Geometry{part,wood,item}` | `building_parts.rs:26-107,132-…` | transient `building::Part{start,end,up,profile,material,motion}` → `assemble()` → FEA body. **Where the part solid is born (§3 step 1)**. Crowned-log refusal `:64-66` dies with W3-7 (log branch then reads its solid) |
| `piece_profile` / `log_form` | `building_parts.rs:316-…, ~300` | `Form`→`Profile` (Round/Board) + analytic sizes — the mapping the solid birth reuses |

Physics/building (stays, is reused):

| Symbol | Site | Role |
|---|---|---|
| `Structure::cut_at(e,t) -> (NodeId,NodeId)` | `physics/structure/split.rs:152` | the sever. Callers today: `cut_member` + tests (`split_pieces_tests.rs:52`, `assembly_tests.rs:302,363`) |
| `Body::recut_shapes(a,m,n,b)` | `physics/world/apart.rs:169` | clips member hulls at a sever (prism hulls). W3-10 keeps it at sever; per-blow hull refresh comes from the solid (§3 step 3) |
| `Section{area,i_y,i_z,torsion,shear_factor,extent,plastic_modulus,…}` | `physics/structure/section.rs:146-167` | FEA section per element; analytic constructors `solid_round` `:171` etc. Mutated in place by W3-10 (fields are `pub`) |
| `assemble()` (Part→elements ≤1 m, `LONGEST`) | `building/assembly.rs:128` | station layout the re-slice must match (`ARCH §1.5`: slice ≤1 m as today) |
| `come_apart` | `server/world/apart.rs:15`, called `step.rs:41` | piece→item attribution after sever (`woods` walk `:39-124`); must stay bit-stable (§5) |

Sim reuse: `SolidBody::apply_contact` sizing (`sim/solid/work.rs`, API since W3-4 — same entry
`contact_standing.rs:83` uses), `SolidBody::slice_section(plane_p, plane_n) -> Option<CrossSection>`
(`sim/solid/section.rs:98`; `CrossSection{area,centroid,i_uu,i_vv,i_uv,…}` `:14`), `apply_contact`
needs a `SolidHit` from `SolidBody::raycast` (`sim/solid/body.rs:46`).

**The gap:** a built member has *no* `SolidBody` today — `Geometry` is transient, `Built` keeps
only items+woods; the drawn/simulated member is FEA prism hulls. §1.5's "part solid" is created
here, at `make_built` time, from the same `Part` data.

## 3. Steps in order (each commit: `cargo xtask fast` green; bridge bench at steps 2–4)

0. **Baseline.** Re-grep §2 (W3-5 may have renumbered `contact_work.rs`; W3-7 may have changed
   `part_geometry`'s log branch). Record: blows-to-sever a standard member (e.g. 150×50 mm board,
   steel axe, fixed swing) under today's counter, bridge proof-load numbers, `--play-bench` scene
   times. ADR addendum to 0046 (Prior work: ADR-0033 G2.6 decision, ARCH §1.5; decisions D1/D2
   below). Confirm `creeer_physics` section fields need no new setter API (they're `pub` — prefer
   no physics change; if a `Section::from_cross_section` helper is cleaner, it lands in physics
   with tests, still owning nothing else).
1. **Part solid at birth (no behaviour change).** In `make_built`, beside `assemble()`, build one
   `SolidBody` per part from its `Profile`: `Board`→`SolidBase::Box` (length×section, grain along
   axis), `Round`→2-ring `CurvedStem` (radii from `Profile::Round{start,end}`). Store in a new
   `building.part_solids: BTreeMap<EntityId, Vec<PartSolid>>` where `PartSolid { solid, element0,
   axis_local }` records which FEA element range the part maps to (elements from `assemble` are
   sequential per part — verify at the call). Virgin-part check: `slice_section` at a station of
   the new solid == analytic `Section` for that profile, to 1e-9 (the §1.5 identity). Nothing
   reads it yet; draw/sim unchanged.
2. **Blow → contact on the part solid.** Replace the `contact_work.rs:89` branch: if the struck
   entity is in `building.built`, resolve (part, element, station t) by the existing nearest-axis
   search (`unbuilding.rs:94-103` logic moves verbatim), raycast the part solid in its local
   frame (pattern: `contact_work.rs:117-118`), call `apply_contact` with the locked head's
   `Contact` (pattern: `contact_standing.rs:66-74`). Chips/dust from `outcome.removed_m3` via the
   existing lay fns; wear/binding exactly as the generic path (`contact_work.rs:254` pattern).
   Commit via the one `commit_solid` semantics for the part solid (no entity split — the part
   stays one solid; components ≥2 handled by step 3's sever, see D1). Return `outcome.removed_m3`
   so binding load is unchanged.
3. **Re-slice + section shrink.** After a successful cut at station t on part P: for each element
   of P, `slice_section` its mid-station plane on the edited solid → `CrossSection`; write the
   physics `Section` (`area`, `i_y/i_vv` mapping, `extent` from polygon bounds, `plastic_modulus`
   unchanged initially — D2). `solver.refactor` + `wake` (pattern `unbuilding.rs:72-74`). At a
   station where `slice_section` returns `None` or area < a stated ε (pack data: sliver rule,
   ARCH §1.1g): sever via the existing `cut_at(e,t)` + `recut_shapes` + solver rebuild (today's
   `:124-136` block, moved not rewritten). Refresh the member's drawn hulls from the solid's
   `physics_hulls()` for the cut elements (LAWS 4: the notch is seen deepening — today it is
   invisible until sever). D1: if `apply` splits the part solid into ≥2 components, that *is*
   the sever (components become the pieces; `come_apart` attribution via step 4) — do not also
   call `cut_at`. D2: plastic modulus from the sliced polygon's section moduli (compute in the
   same helper as step 1's identity check; pure function, unit-tested against analytic values).
4. **Delete the counter path.** Remove `cut_member`, `Building.cuts`, the `unbuilding.rs:79-142`
   block, `chop::chopped`/`notch_volume` uses there. `begin_unfastening`/`unfasten_due`/
   `joint_near` in the same file stay (W3-14's queue). `Built.woods`: keep as derived cache —
   rebuild from `part_solids[e].solid.material` wherever today it is pushed/resized
   (`unbuilding.rs:138` gone; `apart.rs:116-124` keeps working off the cache). Do **not** delete
   the field in this branch (7 reader sites; W3-14/§1.5 finish that) — say so in the ADR.
   Save: `part_solids` must persist — `SOLI` keyed by entity can't hold Vec-of-parts; store per
   part under the structure entity with an index (`SavedSolids` extension or `BILT` payload —
   pick in ADR, bump save version once, add fixture).
5. **Close-out.** ADR addendum final numbers (blows-to-sever distribution vs step-0 baseline —
   expect change: counter counted *volume*, sections now shrink by *geometry*; justify from
   first principles: a 50 mm board's ligament area vs the old `notch_volume(0.5·thick, thick)`
   denominator). `docs/future-improvements.md`: chunky-post FEA boundary (ARCH open Q1) untouched.

## 4. Deletion list

| Gone | Site | Allowlist entries dying with it |
|---|---|---|
| `cut_member` | `server/world/unbuilding.rs:84-142` | `unbuilding.rs:chop`, `:chopped` (84-85) |
| `Building.cuts` field | `server/world/building.rs:49` | — |
| `chop::chopped`/`notch_volume` *uses* in server (module itself dies in W3-8) | `unbuilding.rs:108,113` | (module entries die in W3-8: `trees/chop.rs:chop,chopped`) |
| tests staging synthetic volumes for members | `unbuilding_tests`/`building_*_tests` (grep `cuts`/`cut_member` at step 0) | any `chop`/`chopped` idents in those files |

Kept on purpose: `Structure::cut_at`, `recut_shapes`, `come_apart`, `Built.woods` (cache),
`unbuilding.rs` undo half.

## 5. Tests (physical fact + numbers)

a. **Virgin identity.** For Board 150×50 mm and Round ⌀100 mm parts: sliced section area/I at
   mid-station == analytic `Section` to 1e-9 relative (step-1 helper, sim+physics cross-test).
b. **Notch severance by geometry.** Fixed swing (recorded energy J, steel axe profile) on the
   board at mid-span: after k blows the visible notch depth (solid raycast) == Σ removed depths;
   sever occurs exactly when sliced area < ε; chip mass laid == `removed_m3 × density` to 1e-9
   per blow (LAWS 3). Blows-to-sever recorded vs step-0 counter baseline with first-principles
   note (ligament area argument) — **not** asserted equal.
c. **Utilisation failure (the row's proof).** Notched-but-unsevered beam under proof load fails
   when sliced-section utilisation ≥ 1 (compute from `slice_section` + ADR-0047 block in-test);
   unnotched twin holds the same load. Bridge scene + come-apart salvage attribution unchanged:
   pieces after sever return the same `Item`s (ids/materials) as the counter path on the same
   script (record at step 0, assert at step 4).
d. **Save round-trip.** Build, notch 40% deep, save, load: part solid spec restored, next blow
   severs at the same cumulative depth (orphan regression pattern, W3-0).

## 6. Risks and early detection

- **FEA bit-stability:** `Section` writes change solver matrices — detect at step 3 by the §5c
  bridge proof-load before step 4 deletes the counter (both paths briefly coexist behind the
  member-solid flag; compare sever tick on a scripted scene).
- **Perf:** re-slice per blow is O(cells at one station) — fine; hull refresh per blow must stay
  ≤8 hulls/part (MAX_PHYSICS_HULLS); bench `--play-bench bridge` worst-tick at steps 2–4.
- **Determinism:** element→part mapping must be id-ordered, never hash-ordered; station choice
  reuses today's nearest-axis rule verbatim (same t).
- **Save:** new part-solid storage is the only format risk — bump once (step 4), fixture in the
  same commit; older saves rebuild part solids from `Built.items` at load (state the rebuild in
  ADR; geometry never fabricated beyond the virgin profile the save already implies).
- **W3-7 interaction:** `part_geometry` log branch changes under W3-7 (born-solid logs) — build
  the solid from `Profile`+`Geometry.item` only, so either branch feeds it.

## 7. Dependencies on in-flight branches

- **W3-5 `stone-chip` (in flight):** assumes `contact_work.rs` lands with wood gate deleted and
  `cut_member` still at priority 2 (`agent/w3-stone-chip` tip: `contact_work.rs:100`). W3-10
  replaces that branch; sequence after its merge or rebase the branch's contact_work hunk.
- **W3-7 `crowned-solid`:** assumes `part_geometry`'s crowned refusal gone and felled logs are
  solids; W3-10 row parallel — coordinate `building_parts.rs` (this branch owns it per ARCH §5;
  W3-7 must not edit it beyond the log branch, or merge order flips).
- **W3-1 `matter-law`, W3-4 `tools-items`:** already merged (g3 tip) — `apply_contact` API,
  `MatterLaw` via `workpiece_law`, locked-head `Contact` pattern all exist as mapped.
- **W3-8 (after, for `chop` module deletion):** this branch removes the last *server* uses of
  `chop::chopped/notch_volume` in `unbuilding.rs`; W3-8 deletes the module. `OPENING` relocation
  is W3-8 step 2, not here.

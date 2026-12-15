# Playtest 2026-12-11, area `branches` (symptom 6) — read-only audit

- Base: `677f3c4` (the user's playtest tip). Method: code trace only, no
  build/test run (this agent's brief forbids compiling). Line refs are at
  this tip unless a cited audit says otherwise.
- Symptom, in the user's words from the common brief: *"Hitting a branch
  does not make it fall off; hitting where it leaves the main stem does,
  but then the branch suddenly becomes a super-straight stick of a
  completely different length."*
- User's expected behaviour: a branch is part of the tree's real geometry;
  an axe blow anywhere on it removes wood there; when the remaining wood
  no longer holds it, it breaks off there and falls with its own shape
  and length.

## 1. Root cause, in one paragraph

A branch is never matter in this build — it is a *drawing on top of a stem
record*, and every aim, command and server path can therefore only ever
name the stem. Standing branches exist only inside the GPU archetype mesh
and in a mass record reduced to a straight chord (`Branch { azimuth,
angle, length, radius, wood, foliage }`); felled branches exist only as
curved drawing rods hung on a stem `Part` whose whole state is "how many
branches are off at each node". Nothing on either path can be aimed at,
hit, notched or severed *as a branch*: the client aim tests stem segments
(stading) or the stem hull (felled) only, the standing command carries
only a stem height, and the felled-part server handler reduces the blow
point to a stem-local height `z` and looks for a node within one node
spacing of that height. A blow mid-branch is thus either aimed at the
stem behind the branch, converted into an invisible volume counter for a
node, or misread as a cut in the stem — it cannot remove wood from the
branch where it landed. The one place a branch does detach, the handler
does not sever a branch solid at the blow: it deletes whole branches from
the node (thinnest first) and *respawns* each as a brand-new analytic
`Form::Rod` whose length is the base→tip chord, whose uniform radius is
back-solved from wood-plus-foliage mass, whose forks and foliage vanish,
whose direction is flattened onto the horizontal, and which is laid on
the ground instantly rather than falling. That respawn — not a length
constant — is the "super-straight stick of a completely different
length": straight instead of the drawn curved taper, whole-branch instead
of severed-at-the-blow, horizontal and teleported to the ground instead
of falling from where it hung.

Confidence: **high** for the felled-part path (every step is in code, cited
below); **high** that the standing path has no branch identity at all;
**medium** on which of the two the user mostly hit, because the brief does
not say — birch's lowest branches stand ~42 % of tree height (data below),
so in creative play the reachable case is overwhelmingly the felled crown.
Both paths fail the same way for the same reason, so the fix is the same.

## 2. Trace: a blow aimed at a branch, end to end

### 2.1 Standing tree: the branch is not aimable, not hittable, not present

1. **Client aim tests stem centreline segments only.**
   `crates/creeer_client/src/planet_aim.rs:75-99` checks loose things, then
   `TreeView::aim`, then bodies/terrain. `TreeView::aim`
   (`crates/creeer_client/src/tree_view.rs:219-276`) iterates
   `aim_points(stem)` and tests `segment_hit` per stem segment
   (`tree_view.rs:256-267`, height filter `(0.0..top)` at `:262`).
   `aim_points` (`crates/creeer_client/src/tree_aim.rs:10-21`) yields
   `stem_rings` plus the analytic `spine_points` tail — stem rings, never
   skeleton branch tubes. A ray whose crosshair is on a branch that
   protrudes past the trunk silhouette therefore misses the tree aim
   entirely and falls through to whatever body/terrain is behind it; a ray
   that also crosses the stem behind the branch reports the *stem* hit.
   (When not in `grown` cache the aim even falls back to the straight
   `Tree::stem_only` reference stem, `tree_view.rs:235-241`.)
2. **The branch's identity is discarded at the command.**
   `Target.tree` is `(tree_id, height_up_stem)` only
   (`planet_aim.rs:31-32,96`); `use_tool` sends it straight on
   (`crates/creeer_client/src/planet_view.rs:340-341` →
   `Connection::strike_tree`), and the wire command is
   `Command::StrikeTree { tree, height, started }`
   (`crates/creeer_net/src/message/command.rs:65-71`) — no point, no
   azimuth, no branch, no along-branch station. The `Aimed` point that
   `target()` computed is used only to lock the client's drawn swing
   (`crates/creeer_server/src/client/aim_strike.rs:59-62`).
3. **The server reconstructs a stem point and carves the stem.**
   `strike_tree` (`crates/creeer_server/src/world/felling.rs:23-48`)
   validates `0.05..height`, builds the axis point
   `base + turn·(0,0,z)` (`:38`), reach-tests to the analytic stem radius
   (`:42-45`), and locks `Aim::Tree(tree, z)` (`strikes.rs:23-27`).
   At the blow, `contact_standing_tree`
   (`crates/creeer_server/src/world/contact_standing.rs:16-54`) lazily
   creates *the lower stem solid only* via `standing_stem_solid`
   (`crates/creeer_server/src/world/spawn.rs:144-168`: rings
   `0..struck_stem_top(cut_z, height)`, `struck_stem_top =
   max(cut_z+1.3, 4.0).min(height)` in
   `crates/creeer_sim/src/trees/chop.rs:138-140`), raycasts that solid at
   height `z` from the striker's side (`contact_standing.rs:53-54`), and
   carves it with `apply_contact` (`:83`). There are no branch cells for
   the ray to hit and no branch solid to carve — a blow "on a branch" at
   node height notches the stem at that height, and a blow above the
   promoted solid's top has no cells at all. Nothing about the branch
   (its angle, its station along it, its radius there) reaches the server.
4. **Reachability note.** Birch branches start at the crown base,
   `height·(1−0.58)` (`data/flora/trees.ron:114-115`;
   `Tree::grow` `crates/creeer_sim/src/trees/grow.rs:100`), i.e. roughly
   7–10 m up a birch — beyond a standing player's reach. A standing-tree
   branch blow is mostly theoretical in this playtest; the user's branch
   was almost certainly on the felled crown, §2.2. The standing path is
   still traced because the brief asks for it and because the fix
   (W3-9, §4) must land there too.

### 2.2 Felled part: the branch is drawn but aimable only through the stem

1. **Client aim for a felled part is its stem hull, full stop.**
   `Connection::aim_skipping` builds a `Kind::Tree` shape as the stem hull
   about its centre of mass (`crates/creeer_server/src/client/aim.rs:105-109`;
   `reach_of` `:88` is only the prefilter ball). The branches the player
   sees are drawing rods emitted by `branches()`
   (`crates/creeer_client/src/tree_canopy.rs:82-209`, tube segments at
   `:186-199`) into the snapshot's `things` — they are in no aim shape,
   and the physics body of the part is the stem hull only
   (`part_hull` rings, `crates/creeer_sim/src/trees/felled.rs:87-106`;
   `part_body`, `crates/creeer_server/src/world/felling.rs:354-378`).
   So a crosshair on a protruding branch either hits the stem behind it
   (aim point = a stem-surface point, `distance` = to the stem) or misses
   the part and hits ground behind. Compare `Kind::Solid` in the same
   function (`aim.rs:184-195`): a real solid *is* raycast cell-exact —
   branches are simply not solids, so they get no such path.
2. **Server resolution throws the point away except for its height.**
   The blow arrives as `Aim::Body(part)` at the stem point
   (`strikes.rs:255-262,298`) → `contact_body` tries the crowned-part
   handler first (`crates/creeer_server/src/world/contact_work.rs:83-87`)
   → `try_limb_or_buck_crowned`
   (`crates/creeer_server/src/world/felling.rs:146-284`). Its first acts
   are to grow the tree record, take the part's mass centre, and compute
   `z = local.z.clamp(part.from, part.to)` from the blow point
   (`felling.rs:161-165`) — the point's radial distance from the stem,
   its azimuth, and its distance along any branch are never computed.
3. **Node selection is a stem-height band, not a branch.**
   It collects nodes with branches still on whose `|node.z − z| ≤ spacing`
   and takes the nearest by stem height alone (`felling.rs:166-183`).
   For the user's birch (`data/flora/trees.ron:115`: spacing 0.48 m, one
   branch per node, branch polar angle 34–58° from vertical at the base,
   `crates/creeer_sim/src/trees/skeleton_crown.rs:56-67`), a point at
   fraction `t` along a branch of chord length `L` sits at stem height
   ≈ `node.z + t·L·cos(chord angle)`; at `t = 0.5`, `L = 2 m`, angle 45°
   that is ≈ 0.71 m above the node — outside the 0.48 m band. **Blows on
   the outer half of a typical branch structurally cannot select its
   node.** Instead they fall into the handler's other branch (`:184-221`),
   which accumulates a *stem* cut (`trees.bucks`, legacy `Cut`/`Section`)
   at that `z` and eventually splits the stem (`replace_tree_part`):
   the player chops "the branch", the game cuts the trunk in the air
   beside it, and the branch stays on.
4. **When the band does select, progress is invisible and whole-branch.**
   Volume from the legacy `chop::chopped` law (`felling.rs:167`) is added
   to a per-part counter keyed by node (`trees.limbing:
   BTreeMap<EntityId,(usize,f64)>`, `crates/creeer_server/src/world/trees.rs:39-42`).
   While it accumulates, *nothing visible changes*: the drawn branch comes
   from `Part.cut` counts via `kept()` (`felled.rs:62-74`), which only
   changes when the counter passes
   `need = notch_volume(branch.radius, 2·branch.radius)` — the volume of a
   notch cut *all the way through that branch at its base radius*
   (`felling.rs:229-241`). Branches then come off in `cut_order`
   (thinnest first, `felled.rs:51-60`) — for whorled species (spruce/pine
   in the same data file) possibly branches the player never touched;
   for birch (one per node) the struck node is at least the right node,
   but the severance is still always at the node itself, from the whole
   branch, however far along it the blows landed. There is no state in
   `Part { from, to, cut: Vec<u8> }` (`felled.rs:34-48`) that could
   represent a notch at 60 % along a branch or a remaining stub.
5. **Why "hitting where it leaves the stem" works.** At the junction the
   aim ray really does hit the stem behind the branch at ≈ node height,
   so both the client aim (§2.2.1) and the server band (§2.2.3) line up,
   and enough accumulated volume eventually passes `need`. Every test and
   bench aims exactly there and thus never sees the bug: the play script
   aims at the stem-axis point `(0,0,node.z)` and even fabricates an
   `Aimed` if the ray misses (`crates/creeer_client/src/play_scripts.rs:140-162`);
   the server tests aim at the stem centreline/surface at node height
   (`crates/creeer_server/src/world/trees_tests.rs:235-250`;
   `made_tools_tests.rs:106-128`). No test aims at a branch tube point.

### 2.3 The detached branch: how the stick's shape and length are derived

On success the handler respawns each detached branch from the *record*,
not from the drawn geometry (`felling.rs:250-271`):

```rust
let radius = (b.mass() / (density * PI * b.length)).sqrt();
Piece::solid(wood, density, Form::Rod { radius, length: b.length })
```

against what was drawn. Term by term:

| Property | Drawn branch | Detached stick | Source |
|---|---|---|---|
| Centreline | 5-node curved tube: droop, tip lift, lateral wander (`skeleton_crown.rs:73-92`) | Straight chord base→tip | record `tip: bpts[4]` (`skeleton_crown.rs:94-99`); `length = |tip−base|` (`grow.rs:125-130`) |
| Length | Polyline arc along the nodes (nominal `b_len` along the start direction, `along = t·b_len`) | The chord `b.length` — shorter than the arc, and the *whole* branch from the node regardless of where the blow landed | `grow.rs:126-132` vs `skeleton_crown.rs:83-90` |
| Radius profile | Tapered per node: `r0·1.32` collar at base → `0.20·r0` at tip (`skeleton_crown.rs:82-83`), drawn segment-by-segment (`tree_canopy.rs:187-198`) | One uniform radius, tip as thick as base | `solids.rs:213-235` (2 equal rings) on promotion |
| Radius value | Base radius `rec.radius·r_scale` (`grow.rs:131`) | `sqrt((wood+foliage)/(ρπL))`: **foliage mass becomes wood volume** (`Branch::mass() = wood+foliage`, `grow.rs:50-53`; allocation `:166-170`) | `felling.rs:251` |
| Forks & leaves | Fork rods up to `0.56·L` and foliage hang on it (`tree_canopy.rs:214-255`; skeleton forks `skeleton_crown.rs:167-232`) | Gone without trace — no record, no mass line | records carry primaries only (`grow.rs:121-142`) |
| Base point | Skeleton base on the stem centreline, or on a crown leader above the split (`skeleton_crown.rs:135-164`) | `(0,0,node.z)` on the stem axis — wrong by the bow, and by the whole leader offset above a crown split | `felling.rs:260` vs `bough_base` |
| Pose/motion | Attached to the falling part | Direction flattened to horizontal (`along − up·(along·up)`, `felling.rs:262-270`), then `lay()` teleports it to the ground under its midpoint (`crates/creeer_server/src/world/laid.rs:36-48`) — no fall, no tumble, no momentum | `felling.rs:260-270`; `laid.rs:37-47` |

So the length error has no single wrong constant; it is the sum of
chord-for-arc, whole-branch-for-severed-at-the-blow (arbitrarily long if
the blow was near the tip, where the correct outer piece is short),
vanished forks, and a base displaced to the stem axis. The radius error
is likewise compound: uniform instead of tapered, and inflated by
folding the branch's foliage kilograms (for a 30 cm birch, roughly a
quarter to a third of branch mass by the data fits in
`data/flora/trees.ron:132-134`) into wood. Nothing here is a tuning
miss; the stick is a different kind of object manufactured at detach
time, which is exactly LAWS 1/4's "what you see is what is simulated"
breach for branches.

For completeness, the paths that *don't* convert branches: once
`kept()` is empty the handler returns `None` (`felling.rs:156-158`) and
the stem promotes stem-only (`ensure_solid` case 1,
`crates/creeer_server/src/world/solids.rs:147-174`); the powered saw
refuses crowned parts outright (`solids.rs:85-120`;
`mech_saw.rs:37`). `unbuilding.rs:94-103` (`cut_member`) shows the
correct point-to-segment pattern exists elsewhere in the same server —
and still would only fix targeting, not the respawn (§4.3).

## 3. Is this already known?

Yes as architecture, no as this user symptom — which is why it shipped:

- `LAWS.md:167` lists it under today's breaches ("Felled trees with
  branches go through `try_limb_or_buck_crowned`", laws 1/7), and
  `ARCHITECTURE.md:82-84` already specifies the fix's shape ("each branch
  = its own tapered `CurvedStem` solid joined by a node bond… foliage kg
  is mass carried by that node bond"), with §2 (`:148-151`) deleting the
  crowned handler and the standing path in favour of one `apply_contact`.
- Wave-3 rows **W3-7 `crowned-solid`** (`ARCHITECTURE.md:227`) and
  **W3-9 `rooted-tree`** (`:229`) are exactly this work, planned in
  `docs/plans/W3-7-crowned-solid.md` and `docs/plans/W3-9-rooted-tree.md`.
  The 2026-12-11 progress audit records both as *not started*
  (`docs/audits/w3-progress-2026-12-11.md:24,26`), and at `677f3c4` every
  symbol they delete is still live (verified above). W3-12 one-aim
  (`ARCHITECTURE.md:232`) is likewise not started.
- `docs/future-improvements.md:405` ("Trees, closer") records felled
  crowns passing through ground etc. as deferred realism — but neither
  that entry nor the audits name the specific behaviours the user hit:
  branch-blind aim, stem-height-band targeting, invisible accumulated
  progress, whole-branch severance, and the chord/Rod respawn. Those
  should be added to that entry (or closed by W3-7/W3-9's tests) so the
  symptom-patch the user asked for ("detect the object and remove what
  an axe would remove there") is tracked as behaviour, not only as
  architecture rows.

## 4. Proposed fix (senior-engineer, LAWS + Principle 14)

Make a branch born-solid matter — exactly ARCHITECTURE §1.4, sequenced as
the already-planned W3-7 → W3-9, with aim falling out of materialisation.
No branch-specific targeting code is added anywhere; a blow on a branch
becomes an ordinary blow on an ordinary solid, and severance is
`commit_solid`'s existing component split
(`crates/creeer_server/src/world/solids.rs:328-356`).

### 4.1 Sim: branch-solid constructor from the skeleton that is drawn

- Add `Tree::branch_solid(node, branch, material)` (and reuse the planned
  `stem_solid`) in `crates/creeer_sim/src/trees/felled.rs` (W3-7 plan
  step 1): rings from the *order-2 skeleton tube nodes* already in
  `Tree.skeleton.branches` (`crates/creeer_sim/src/trees/skeleton.rs:50-55`),
  scaled by `instance_scale` exactly as `tree_canopy.rs:94-102` scales
  them for drawing, so the solid a blow severs is the tube the player
  sees — curve, taper and base offset (centreline/leader) included.
  Grain = base tangent. Tip radius solved per frustum so wood volume·ρ
  equals `Branch.wood` (clamp residual to the chips ledger, named in the
  ADR addendum per the W3-7 plan — never silently).
- Foliage: follow ARCHITECTURE §1.4 (`:83`): foliage kg rides the node
  bond, laid as `Bulk` debris when the branch severs, split between stub
  and outer piece by remaining length when severed mid-branch. (The
  W3-7 plan's step 2 instead puts wood+foliage mass on the branch body;
  pin one choice in the ADR addendum before coding — see §6.) Either way
  foliage is never again folded into a wood radius.

### 4.2 Server: born-solid crown, delete the handler

- `fell()` (`world/felling.rs:60-119`): spawn the stem solid plus one
  branch solid per kept branch, joined by node bonds (external bonds,
  ARCH §1.3; rigid ball joint interim per W3-7 plan step 2), hinge on the
  stem as today. Crown now collides (closes the stem-only-crown half of
  interaction-audit F9 as a side effect).
- `commit_solid` bond remap on split: each bond follows its endpoint cell
  to the fragment containing it; a branch severed mid-length leaves the
  inner part bonded (the stub) and the outer fragment a free solid with
  the part's velocity at the sever point — it *falls*, it is not laid.
  No `lay()` teleport, no horizontalisation: the fragment's cells are the
  skeleton tube from the cut station to the tip, so length and shape are
  whatever the blow actually severed.
- **Delete** in the same branch (W3-7 plan §4):
  `try_limb_or_buck_crowned` and `crown_kerf` (`felling.rs:146-284,319-349`),
  `replace_tree_part` (`:286-316`), `part_body`/`notched_hull`
  (`felling.rs:354-378`, `felled.rs:111-118`), the `contact_work.rs:85`
  pre-emption, `trees.bucks`/`trees.limbing` (`trees.rs:41-42`) and their
  save/restore lines, `Part.cut` counting as runtime state (`Part`,
  `kept`, `cut_order` survive only as the save-migration oracle until
  W3-8), `ensure_solid`'s felled case and `has_kept_branches`/
  `is_sawable_timber` parts branch (`solids.rs:85-174`), the
  `mech_saw`/`building_parts` crown refusals (refusal becomes "still
  bonded", a physical state), and `Kind::Tree`/`TreePart` replication as
  branch solids ride `Kind::Solid` (protocol bump, lead renumbers).

### 4.3 Standing tree (W3-9) and aim (W3-12 seam)

- Materialise stem + branch solids for trees near a player (paced like
  today's trunk laying, `trees.rs:133-172`), anchored by root bonds;
  delete `Command::StrikeTree`, `Aim::Tree`, `strike_tree`,
  `contact_standing_tree`, `Solids.standing`, `standing_stem_solid` and
  trunk statics (W3-9 plan steps 3-7). A standing branch is then aimed
  and struck by the existing solid path (`aim.rs:184-195` `solid_ray`,
  `contact_body` → `apply_contact`) with no new aim code; the client's
  stem-only `TreeView::aim`/`tree_aim.rs` is deleted for materialised
  trees (far-tree GPU draw remains a render optimisation over the same
  rings, ARCH §4).
- Repoint the play script's limbing aim at the branch tube point and
  delete its fabricated fallback `Aimed`
  (`play_scripts.rs:154-162`), so `--play-bench fell` exercises the
  user's path instead of masking it.

### 4.4 Rejected interim patch

"Fix the band to nearest-branch-segment distance from the blow point,
keep everything else" — rejected: it edits a silo LAWS 1/5/7/12 already
condemn, leaves branches invisible to aim/collision, keeps invisible
progress and whole-branch severance, and still respawns a `Form::Rod`.
Matching `cut_member`'s point-to-segment pattern (`unbuilding.rs:99`)
would make targeting less wrong while entrenching all three other
defects, and that function's counter is itself deleted by W3-10. The
born-solid route is the planned, smaller-in-the-end deletion.

## 5. Tests that reproduce the user's case (fail today)

Player-action tests only (LAWS 12), using the existing feller fixtures.
All three fail at `677f3c4` for the reasons cited; none needs weakening
later — they assert physics the fix produces.

1. **`a_blow_on_a_felled_branch_cuts_the_branch_where_it_lands`**
   (server, `world/trees_tests.rs` style). Fell a birch, let it rest.
   Pick a kept branch ≥ 1.5 m; compute the world point at 60 % along its
   drawn skeleton tube (order-2 nodes, `instance_scale` — the same points
   `tree_canopy.rs` draws). Stand the player beside it, strike that point
   with the axe until severance or a blow budget.
   *Assert:* the branch separates at 50–70 % of its arc length — an inner
   stub remains bonded to the stem fragment and an outer solid fragment
   exists whose ring centres lie within 2 cm of the skeleton nodes from
   the cut station to the tip, radii tapering; mass ledger
   (stub + outer + chips + foliage `Bulk`) equals the pre-test branch
   wood+foliage to 1e-9 relative.
   *Today:* the aim point is on no aimable shape; server-side the same
   strikes either accumulate in `trees.bucks` (stem cut) or detach the
   whole branch from the node as a ground-laid `Form::Rod`.
2. **`the_crosshair_on_a_drawn_branch_names_the_branch`**
   (client/server aim). Same felled birch; cast `Connection::aim` (and
   `planet_aim::target`) along a ray through the drawn branch point at
   60 %, from the player's eye.
   *Assert:* hit body is the part/branch solid and the hit point is
   within the branch radius (≈ its local tube radius) of the tube
   centreline — not a stem point behind it, not ground.
   *Today:* returns the stem hull behind the branch or misses the part
   (`aim.rs:106-109`).
3. **`a_branch_severed_at_its_base_is_the_drawn_branch`**
   (server). As (1) but strike at 10 % along the branch until it comes
   off — the user's "where it leaves the stem" case, which *does* detach
   today.
   *Assert:* the detached piece is a tapered curved solid whose arc
   length equals the drawn tube's polyline length from the cut station
   (within discretisation tolerance stated in the test), tip radius
   < ½ base radius; foliage appears as `Bulk` of `Branch.foliage` kg
   (±1e-9), wood mass = `Branch.wood` ± chips; the piece starts falling
   from the cut pose with the part's velocity (no teleport to ground,
   no horizontal snap: its axis within a few degrees of the drawn
   branch's tangent at the cut).
   *Today:* a uniform `Form::Rod` of chord length lying flat on the
   ground, foliage folded into its radius, forks vanished.
4. Standing variant (with W3-9): **`a_low_standing_branch_can_be_cut_off_the_tree`** —
   materialised spruce/pine with a reachable low branch; aim/strike at
   50 % along it; assert a live notch appears in the branch solid per
   blow and severance follows §5.1 at that station. *Today:* no branch
   aim, no branch solid (`tree_view.rs:256-267`).

## 6. Risks and open decisions for the lead

- **Perf (highest, per W3-7 plan §6):** ~90–120 branch bodies + joints per
  tree in one joint group vs the lumberjack worst-tick ceiling. Gate at
  born-solid step 2 *before* deletions; fallback is a compound
  one-body-per-whorl representation, recorded in the ADR if measured —
  never shipped silently. Standing materialisation must stay
  neighbourhood-paced (W3-9 plan §6).
- **Foliage mass placement:** ARCH §1.4 puts foliage kg on the bond;
  W3-7 plan step 2 puts wood+foliage on the branch body. Pick one in the
  ADR-0046 addendum; the tests in §5 are written against the ledger, not
  the placement, so either passes if consistent.
- **Forks:** skeleton order-3 forks (and the client's invented fork rods)
  have no mass record. Born-solid primaries will visibly lose them on
  detachment unless forks become bonded solids too — decide scope;
  recommend primaries first, forks recorded as a known limit in
  `docs/future-improvements.md` if dropped.
- **Bond anchors:** ARCH's `Bond` lacks per-end local anchors that
  branch-follow needs (W3-9 plan D2); pin in W3-2's addendum first.
- **Save/protocol:** external-bond persistence + `Kind::Tree` removal =
  one bump each (lead renumbers); legacy `Part` restore spawns born
  solids via `kept()` as migration oracle (W3-7 plan step 8).
- **Hinge clearance / crown drag:** keep the `notched_hull` wedge lift on
  the new stem solid's first ring; crown aero drag remains future work
  (interaction audit F9) — bonds tearing on crown impact must be
  asserted against the mass ledger, not assumed away.

## 7. Verification statement

Read-only trace at `677f3c4`; every load-bearing claim cites the line
that produces it, re-read in this session. No code was run (brief:
no compiling), so runtime confirmation of the user's exact standing-vs-
felled context and any numeric length delta for a specific birch remain
unverified — §5's tests are the reproduction. Confidence: **high** on
mechanism and root cause; **medium** only on which path the user hit
most, which does not change the fix.

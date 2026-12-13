# Generic rooted solids + one contact/fracture chain — build tasks (audit groups A+B)

Design: `docs/adr/00XX-generic-rooted-solids-and-fracture.md` (Proposed; lead
numbers it at merge). Audit: `docs/audits/audit-special-cases.md` Groups A+B
(rows 1, 3–9, 11–15, 17, 19-hinge, 21-split, 34, 44, 49). Baseline for every
line reference: `g3` tip `c24d1d54` — **re-grep at task start** (step 0 in
each task); W3-10, W3-5, W3-6 have landed since the W3-7/8/9 plans were
written, so those plans' maps are stale (this file supersedes their
sequence; their per-file inventories remain useful background).

Rules for every task (LAWS 12, brief rules): build the shared path, move
every caller, delete the old path **in the same branch**; ≤400 lines/file;
targeted tests during work, `cargo xtask fast` once at the end; never
weaken a test (a changed expected value needs a first-principles comment);
save/protocol bumps once per task that changes the format (lead renumbers
clashes — current save 27, protocol 52); record deferrals in
`docs/future-improvements.md`; ADR addendum numbers cite this ADR.

Each task is at most ~1 agent-day. GS-8/GS-9 are the spine's largest: each
has internal step gates and may split at a gate into two commits/branches
without changing order. **GS-1 is first and startable on current `g3`
today** (additive sim constructors, zero behaviour change).

## Order and parallelism

```
Wave 1 (parallel):  GS-1 ─┐
                    GS-2 ──► GS-3 ──► GS-4 ──► GS-5 ─┐
Wave 2:                                     GS-7 ──► GS-6 ──► GS-8 ──► GS-9 ──► GS-10 ──► GS-12
Side (after GS-5):  GS-13 (powered), GS-14 (peel/bind, after GS-3)
Close-out:          GS-15 (deletion verification)
Spine (critical path): GS-1 → GS-6 → GS-8 → GS-9 → GS-10 → GS-12
```

GS-7 (sim bond fields/pricing) is numbered immediately after GS-6 in the
table below but runs **before** it: it is sim-only, needs no server change,
and can run in parallel with GS-5, while GS-6 (server compound) consumes it.

| Task | After | Parallel with | Rows |
|---|---|---|---|
| GS-1 born-solid constructors | — | GS-2, GS-3 | enables 4, 5, 14 |
| GS-2 one outcome + one wear | — | GS-1 | 17, 44 |
| GS-3 edge from held pose | GS-2 (shared `contact_work.rs`) | GS-1 | 11 |
| GS-4 continuous grain sizing | GS-2 | — | 34 |
| GS-5 one handler (built = hook) | GS-3, GS-4 | GS-7 | 9 |
| GS-7 bond fields + junction/hinge pricing (sim) | GS-1 | GS-5 | enables 3, 4 |
| GS-6 compound registry + body (server) | GS-5, GS-7 | — | enables 1, 4, 5, 14 |
| GS-8 crown born compound at the fall | GS-6 | — | 4, 5, 14 |
| GS-9 standing materialisation | GS-8 | — | 1, 13 |
| GS-10 tick wired, hinge by load, wire deletion | GS-9 | — | 1, 3, 7, 8, 19 |
| GS-11 legacy delete + save migration | GS-10 | — | 2, 6 |
| GS-12 fasten/place through solids | GS-10 | GS-13 | 15, 49 |
| GS-13 powered finishes | GS-5 | GS-12 | 21 (split) |
| GS-14 peel/bind as contacts | GS-3 | GS-12, GS-13 | 12 |
| GS-15 deletion + allowlist verification | all | — | 46 (A+B part) |

---

## GS-1 — Born-solid constructors in sim (startable today)

**Goal.** The shape constructors the compound paths need, proven against
the analytic mass oracles, with no server behaviour change. Salvage from
`agent/w3-crowned-solid` `sim/src/trees/felled.rs` (`stem_solid`,
`branch_solid` at its tip) — re-implemented against today's skeleton API,
not cherry-picked (15+ commits of divergence).

**Files.** `crates/creeer_sim/src/trees/felled.rs` (constructors),
`crates/creeer_sim/src/trees/stem_profile.rs` (`pith_points_at` helper if
needed — today `stem_pith_points`), `crates/creeer_sim/src/trees/tests.rs`
(or new `trees/born_tests.rs` if the 400-line rule bites).

**Steps.**
0. Re-grep: `stem_solid_rings stem_pith_points branch_solid stem_solid`
   confirm today's names; measure branch tube/allocation ratio per species
   on today's skeleton (branch measured 0.33–2.49, factor 0.63–1.72 —
   re-measure, don't copy).
1. `Tree::stem_solid(from, to, material) -> SolidBody`: rings ≤0.6 m on
   `centreline_at`/`surface_radius` (skeleton rings + 0.6 m grid), pith
   from `stem_pith_points`; mass = frustum sum (shape is truth; analytic
   `stem_exact` becomes the test oracle, measured 0.97–1.07×).
2. `Tree::branch_solid(species, node, branch, material) ->
   Option<(SolidBody, base_in_tree_frame, turn, base_radius)>`: skeleton
   tube nodes (order-2 branch, scaled by `instance_scale`) in a
   branch-local frame (+Z base→tip chord), **one uniform radius factor**
   solved so volume·ρ = `branch.wood` exactly (tip-only solve measured
   impossible for birch on the branch). None where wood/density ≤ 0.
3. Export one `STEM_SIDES` owner check (already sim-owned, `solid/mod.rs:53`).

**Tests.** `born_stem_solid_carries_the_analytic_mass_within_its_stated_band`
(per species × sizes: frustum mass vs `stem_exact` ratio inside the
measured band, ring radius within 1 % of `surface_radius(z)` — tightening
`tests_cut.rs:259`'s fact onto cells);
`born_branch_solids_carry_allocated_wood_and_drawn_taper` (Σ branch wood =
Repola allocation, Σ+foliage ledgers to 1e-9 rel; taper ratios preserved
to 1e-9; base radius factor in the measured band).

**Deletes.** Nothing (additive). **Gate.** `cargo test -p creeer_sim
--release trees::` green; no other crate touched.

## GS-2 — One outcome, one wear law (rows 17, 44)

**Goal.** `WorkKind` dies; hooks key on cut geometry; chip release and
wear are geometry/law-driven everywhere.

**Files.** `sim/src/solid/work.rs`, `sim/src/solid/work/sizing.rs`,
`sim/src/solid/work/chip_out.rs`, `sim/src/solid/work/calibration.rs`,
`sim/src/dig.rs`; server `world/contact_work.rs`, `world/contact_standing.rs`,
`world/unbuilding.rs`, `world/mech_saw.rs`; tests `sim/src/solid/work_tests{,2,3,4}.rs`,
`sim/src/law2_tests{,2}.rs`, `sim/src/dig_tests.rs`.

**Steps.**
0. Grep `WorkKind` — every reader (sim sizing/tests, server notes/bark/
   chip branches).
1. `sizing::plan` returns `SolidCut` only; `WorkOutcome{kind}` deleted.
   `chip_out::release` runs after any `SolidCut::Wedge` apply whose
   fracture budget pays (`law.g_split` — the function already re-derives
   from the wedge; delete its `kind == Notch` gate, `work.rs:110`).
2. One wear function in `sim::solid::work` (Archard, K stated once);
   `dig::wear` calls it with its abrasive multiplier as explicit argument;
   delete the second formula (`work.rs:115` inline → the one fn).
3. Server hooks: bark strip laid when the applied cut is `SolidCut::Peel`
   (any caller), flake/grit when removed cells' surfaces are `Flaked`/
   rock-law chip outcome, chips otherwise — keyed on cut+hit, never an
   outcome label. Player notes reworded to seen geometry.

**Tests.** Existing pins re-pointed from `kind` to cut variant + removed
volume (assertions on numbers unchanged: ADR-0048 depths, chip spans,
law-2 invented cases); new: `a_wedge_groove_releases_its_chip_by_its_fracture_budget`
(same groove via two profiles releases identically);
`one_wear_law_for_wood_and_ground` (same head/energy → same wear m³ in
both paths to 1e-12 rel).

**Deletes.** `WorkKind` enum + all branches; dig's second wear formula.
Allowlist: none (no banned idents in the enum).

## GS-3 — Edge direction from the held thing (row 11)

**Goal.** `blade_turned` mode dies; the blow's edge is the locked head's
edge axis under its pose at the blow. Player turns the edge by rolling
the held tool (existing Roll action).

**Files.** `world/locked_head.rs` (add `edge_axis_piece: DVec3`),
`world/strikes.rs` (`lock_head` captures it; `blow` derives world edge),
`world/contact_work.rs:125-131`, `world/contact_standing.rs:43,83`,
`world/unbuilding.rs:190` (callers read derived edge, not the flag),
`world/solids.rs` (delete map + accessors), `sim/src/save/people.rs`
(delete field; save +1, version-gated decode — check `PEOP` layout),
`creeer_net/src/message/command.rs` (delete `TurnBlade` tag 31;
protocol +1 in `creeer_net/src/lib.rs`), client `bindings.rs`,
`bindings_tests.rs`, `action_wheel.rs`, `app/planet_act.rs`, `hud.rs`,
`solid_view.rs:48`, `prompts.rs`, `prompts_tests.rs`.

**Steps.**
0. Grep `blade_turned|TurnBlade` — full reader list incl. save `people.rs`.
1. `LockedHead` gains the edge axis in piece frame at lock time
   (identity stays locked; pose follows at blow like `Aim::Body` points).
2. `blow` computes world edge: locked entity pose ∘ piece axis, projected
   ⊥ aim (existing projection in sizing stays). No-edge heads: today's
   across-grain fallback.
3. Delete flag/command/save field/client toggle in one commit series;
   wheel/Y TurnBlade actions removed (Roll remains the turn).

**Tests.** `rolling_the_held_axe_a_quarter_turn_cleaves_where_the_unrolled_blow_notches`
(player Strike on a log, both rolls, removed-volume + cut-variant facts);
`a_mid_swing_swap_still_changes_no_head` (W3-4 proofs unchanged);
codec: `TurnBlade` tag refused at new protocol.

**Deletes.** `Solids.blade_turned`, `Command::TurnBlade`, `Person.blade_turned`
save field, client `solids.blade_turned`. This is a player-action-list
change (LAWS 6): flag it to the lead in the task report — no new action,
one removed (roll already exists).

## GS-4 — Continuous grain-angle sizing (row 34)

**Goal.** No 0.72 cleave flip: bite interpolates, wedge-vs-split chosen by
the cheaper law-priced failure mode.

**Files.** `sim/src/solid/work/sizing.rs`, `sim/src/solid/work/calibration.rs`
(bite constants stay labelled process fits), tests
`sim/src/solid/work_tests{,2,3}.rs`, `sim/src/law2_tests.rs`.

**Steps.**
0. Re-measure ADR-0048 pins (depths at 0°/45°/90° edge-to-grain) on the tip.
1. Bite: `bite(θ) = lerp(BITE_ACROSS, BITE_WITH_GRAIN, (edge·grain)²)`
   (continuous; endpoints bit-identical to today).
2. Mode choice: price wedge crushing (existing integral with
   `σ(θ)` = Hankinson-compression at drive angle) vs split advance
   (`G_split` × new area); execute the cheaper the blow's energy pays
   for; when neither pays, glance/dent exactly as today. Keep calibrated
   spruce/steel depths as pins; any number that moves gets a
   first-principles comment + ADR addendum line.

**Tests.** `blows_at_44_and_46_degrees_remove_near_equal_matter`
(|Δremoved| ≤ stated ε fraction, vs today's step);
`invented_wood_cleaves_by_its_own_energies` (law-2 pack: its `g_split`/
`f_c_perp` decide its mode at a mid angle, no shipped-material constant).

**Deletes.** `cleave_orientation` threshold + `end_grain_strike` 0.75 gate
(end-grain enters through σ(θ)/G terms).

## GS-5 — One strike handler; built members are a post-commit hook (row 9)

**Goal.** `work_body` handles every solid entity (hand and machine);
`strike_built_member` becomes the built-part hook, not a pre-emption.

**Files.** `world/contact_work.rs` (handler + dispatch),
`world/unbuilding.rs` (hook reborn as `after_part_cut`; `strike_built_member`
deleted), `world/building_cut.rs`, `world/building_cut_gap.rs`,
`world/building_section.rs` (unchanged logic), `world/mech_saw.rs`
(`powered_contact` routes into the handler), `world/solids.rs`
(`ensure_solid` case split starts here — see Deletes), tests
`world/building_cut_tests.rs`, `world/building_cut_review_tests.rs`.

**Steps.**
0. Grep the three current chains (`work_body` pre-emptions, `powered_contact`,
   `strike_built_member`) and tabulate their duplicated blocks (raycast
   pattern, edge derivation, chips, wear, binding).
1. One `work_entity(by, id, at, way, energy, impulse, locked)` in
   `contact_work.rs`: resolve the struck solid (plain / part solid /
   compound after GS-6), raycast once (0.45 m / 0.8 m pattern), size via
   `apply_contact`, lay removed matter, charge wear/binding, commit,
   then hooks by registry: built → re-slice; compound → remap (GS-6).
   `by == None` (machine) takes no different physics branch.
2. `strike_built_member`'s body becomes `after_part_cut(...)` called from
   the handler; its raycast/edge/chip code deleted (handler's reused).
   `SEVER_AREA` re-derived as `MIN_CELL_VOL`/0.1 m mouth with the
   existing justification comment (sliver rule, not strength).
3. Machine-on-built works: saw contact on a structure entity resolves
   its part solid.

**Tests.** W3-10 suites re-pointed through player `Strike`/`Command` +
powered saw (assertions unchanged: virgin identity 1e-9, 5-blow board
severance ledger, utilisation 0.078 → 6.03, save round-trip);
`a_powered_blow_on_a_built_member_works_the_same_matter`
(saw on built board notches by contact energy, dust ledger 1e-9).

**Deletes.** `strike_built_member` path, hand-only pre-emption gates,
`ensure_solid`'s anchored-structures refusal as a behaviour (born-solid
completion lands in GS-11 — here only the handler stops asking).

## GS-7 — Bond fields + junction/hinge pricing in sim

**Goal.** Sim owns the extended `Bond` and the pure pricing functions the
server tick will call. No server behaviour change.

**Files.** `sim/src/solid/bonds.rs`, `sim/src/solid/bonds_tick.rs` (or new
`bonds_load.rs` if 400 lines bite), `sim/src/solid/spec_codec.rs`,
`sim/src/solid/mod.rs`, `sim/src/materials` — none; laws already carry
`f_m_par/f_c_par/g_*`. Tests `sim/src/solid/bonds_tests{,2}.rs`.

**Steps.**
1. `Bond{a_at, b_at, carried_kg, drag_area}` trailing codec fields,
   version-gated decode (literal version, the ADR-0056 fix-round
   precedent); internal-bond derivation sets centroid/0/0. Save +1.
2. `junction_utilisation(law, base_slice, force_n, moment_nm) -> f64`:
   elastic `σ = |F|/A + |M|/W` vs `f_m_par` (W = I/c from slice polygons,
   parallel-axis to the anchor) — pure fn, unit-tested against closed
   forms for a disc.
3. `hinge_utilisation(law, ligament_slice, weight_n, load_at) -> f64`:
   thin wrapper over the plastic block on the sever slice (the same rule
   `structural_severances` uses) returning also `(pivot, way)` via
   `CrossSection::hinge`.
4. Compound load helper: `(weight_n, load_at)` above a station from
   piece masses/centres + bond `carried_kg`/`drag_area` with wind —
   pure fn over `(mass, centre)[]` lumps, so the server's piece lists
   price without tree knowledge. (Replaces `Tree::load_at`'s algebra
   generically; `load_at` itself dies in GS-11.)

**Tests.** Disc junction closed-form (A = πr², W = πr³/4 to 1e-9);
`twin_laws_bracket_the_hinge` (doubled `f_m_par` halves utilisation);
codec round-trip at new version + pre-version bytes decode defaults.

**Deletes.** Nothing. **Parallel:** with GS-5 (different crates/files;
save bump coordinated by the lead).

## GS-6 — Compound registry and body (server)

**Goal.** The D1 compound exists server-side and is correct for staged
compounds; no tree uses it yet.

**Files.** `world/solids.rs` (registry fields; split to `world/solids/compound.rs`,
`world/solids/build.rs` as the 400-rule requires — branch precedent:
`solids/{build,commit,compound,load,hinge}.rs` there), `world/solids/build.rs`
(`body_for_compound`: summed mass/inertia, per-piece hulls ≤2/piece),
`world/solids_sever.rs` (commit dispatch gains the compound path),
`world.rs` (field plumbing only), `world/tests.rs` helpers.

**Steps.**
0. Bench first: stage a 2-piece and a ~100-piece compound (two logs
   bonded; a synthetic crown from GS-1 constructors) and record tick/
   sleep/detect costs on the tip's single-body path. Decide the AABB
   cull question from this measurement, in the ADR addendum.
1. Registry: `piece_pose`, `bonds: Vec<CompoundBond>`, severance cache
   (per-piece revision+mass+centre+AABB, refreshed on revision move —
   branch `2614cf0b` pattern).
2. `body_for_compound`: rebuild in place preserving rigid motion
   (snapshot pose/velocity/spin → rebuild → restore, branch pattern);
   mass/inertia exact sums (+ `carried_kg` point masses).
3. Commit dispatch: carving a piece rebuilds its compound's body; a
   piece splitting by components follows bonds (anchor's fragment keeps
   the bond; severed-off piece becomes its own compound root; carried
   foliage laid by wood-mass share). Single solids keep today's path
   verbatim (asserted by existing suites).
4. Aim resolution: world point → piece via piece poses (server-side;
   client targets the root id).

**Tests.** `a_compound_moves_collides_and_sleeps_as_one_body` (mass/
inertia vs summed pieces 1e-9; settles asleep ≤2 s);
`carving_one_piece_rebuilds_the_compound_without_moving_it`
(pose/velocity preserved, ledger 1e-9);
`a_severed_piece_becomes_its_own_compound_and_lays_its_carried_load`
(foliage `carried_kg` to 1e-9).

**Deletes.** Nothing yet (registry is additive; `ensure_solid` still
serves singles until GS-11). **Gate.** Crown-rest-style bench (100-piece
compound dropped on a slope): p50 tick and sleep time recorded; worst
tick reported honestly vs 5 ms.

## GS-8 — The fall births a compound (rows 4, 5, 14)

**Goal.** `try_limb_or_buck_crowned` and the `Part` runtime die; a fallen
tree is a born compound whose every blow is the one handler. Rebuilds
W3-7 on today's tree (salvage: branch constructors are GS-1; sever-the-played-solid
and compound commit patterns from its tip commits `67841698`, `b8c82795`).

**Files.** `world/felling.rs` (sever + birth; both legacy fns deleted),
`world/contact_work.rs` (pre-emption deleted), `world/trees.rs`
(`parts/bucks/limbing` fields, `tree_part()`), `world/spawn.rs`
(`tree_parts()` re-pointed), `world/building_parts.rs` (crowned refusal →
bond-state check: a stem whose node bonds are intact is not yet a member
— physical state, not a branch), `sim/src/trees/felled.rs` (`Part`,
`part_mass`, `part_hull`, `notched_hull`, `cut_order` dead or
migration-only per GS-11), `sim/src/save/trees.rs` (fields emptied this
task only if GS-11's bump is ready — else byte-compatible empty writes),
net `entity.rs`/`entity_codec.rs` (felled parts replicate as `Solid`
compound pieces; `Kind::Tree` deletion completed in GS-10 if the standing
side still needs it — decide at step 0 by what's left), client
`tree_view.rs`/`tree_draw.rs` (felled draw = solid pieces already drawn),
client `solid_view.rs` (compound pieces + foliage hanging).

**Steps.**
0. Record before-numbers (`--play-bench fell`, lumberjack test, branch
   counts) and the piece-by-piece staging lesson: test helpers re-stage
   per target blow (branch measured a rolling crown leaves reach with
   once-per-target staging; re-stand-and-retry staging is the pattern,
   assertions unchanged).
1. `fell` severs the played standing solid at the failing section
   (plane slab through hinge line inclined at the *notch's own* opening
   from the cells — no `OPENING` const read), lower fragment stays the
   stump piece of the rooted compound, upper fragment + born-above stem
   piece + branch pieces form the new compound; node bonds created with
   `carried_kg`/`drag_area` from the tree record. Hinge bond + joint per
   D1 (release pricing arrives GS-10; until then the existing angle rule
   is the interim bound — flagged in code as GS-10's deletion).
2. Delete the crowned silo (all of it, incl. `crown_kerf`,
   `replace_tree_part`, `%`-free notes already gone) and the
   `contact_work.rs` pre-emption.
3. Crown collides: branch hulls on the compound body (row 14).

**Tests.** GS-1 ledgers end-to-end: stump+butt notch faces share vertices,
mass to 1e-9; `a_blow_on_a_down_branch_severs_it_at_the_blow` (stub keeps
bond + remaining foliage share to 1e-9); `a_crowned_stem_lands_on_its_branches`
(no hull point below ground −0.02 m after rest; hinge released);
`a_trunk_with_its_crown_is_cut_piece_by_piece_without_losing_mass`
(re-staged per blow; ledger constant); powered saw on crowned stem
(GS-13 may land the saw half — sequence note).

**Deletes.** Everything in the ADR deletion list under "Crowned silo";
allowlist lines for `felling.rs:bucks/chopped/limbed/limbing/
try_limb_or_buck_crowned`, `contact_work.rs:try_limb_or_buck_crowned`.
**Gate.** Crown-rest bench worst tick ≤5 ms or recorded miss with the
split decision (hull budget/AABB) in the addendum.

## GS-9 — Standing trees materialise as rooted compounds (rows 1, 13)

**Goal.** No statics, no lazy lower-stem promotion: a touched tree is a
rooted compound; collision/aim/strike all read it. `contact_standing_tree`
still exists this task but works on the rooted entity's stem piece
(re-pointed, mirror already dead by GS-11's predecessor? — no: mirror
dies here, see step 2; GS-10 then deletes the handler).

**Files.** `world/trees.rs` (materialise/dematerialise, neighbourhood
pacing reused; `lay_trunks/trunk_shapes` deleted), `world/spawn.rs`
(`standing_stem_solid` runtime copy deleted; `notch_tree` re-staged as
real wedge blows on the materialised stem), `world/contact_standing.rs`
(re-pointed to `solids.bodies[stem_piece]`; `Cut` mirror block deleted —
the solid is the only record from here), `sim/src/trees/grow.rs`
(`stem_rings()`/`branch_rings()` records if GS-1 didn't cover full-height
birth — GS-1's `stem_solid(0,H)` + `branch_solid` should cover it; verify),
`world/persist.rs` (untouched compounds dematerialise to recipes in save).

**Steps.**
0. Materialise on the existing neighbourhood scan (12 m player / 4 m
   awake / 4 cells per tick): stem piece from GS-1 at
   `leaned_stem_turn` root pose (one transform — row 13 dies here),
   branch pieces + node/root bonds (`carried_kg`, `drag_area` from the
   tree record), clamped support. Client double-draw guard: stem
   replicates as `Solid` compound only when materialised (GS-10 wire);
   until then collision/aim-only with an assert no solid mesh is emitted.
1. `clear_of_trunks` deleted in GS-12, not here (placement still refuses
   via statics until then — materialised stems also register in the same
   refusal via their hulls; keep both only if tests demand, note it).
2. Delete the `Cut` mirror in `contact_standing.rs:148-186` and
   `Trees.cuts` writes; `fell()` reads the solid's section/hinge (already
   computed there) instead of `cut_snap`.

**Tests.** `a_character_walks_into_a_rooted_stem_and_stops` (≤ surface
radius penetration over 240 ticks, lean included — the row-13 law-4 test
against the *rendered* centreline);
`materialisation_payload_is_bounded` (spec bytes per tree recorded;
200-tree stand materialises paced, worst tick in budget);
dematerialise→re-materialise spec hash equal (untouched).

**Deletes.** `lay_trunks{,_now}`, `trunk_shapes`, `Tree::trunk_collision`,
`Trees.trunks`, runtime `standing_stem_solid`, `struck_stem_top` (rooted
stem is full-height from birth), `Solids.standing` map.

## GS-10 — Structural tick wired; hinge by load; one wire (rows 1, 3, 7, 8, 19)

**Goal.** The fall is the tick severing bonds under load — no handler
decides it. Wire kinds/commands collapse.

**Files.** `world/step.rs` (tick call after `blows_fall`, before
`trees_after_step`), `world/trees.rs` (`release_hinges` → hinge pricing;
`trees_since/tree_cut` deleted), `world/contact_standing.rs` (**deleted**),
`world/felling.rs` (`strike_tree`, `fell` hinge creation deleted — sever
helper from GS-8 remains as the tick's commit), `world/strikes.rs`
(`Aim::Tree` deleted; `blow` folds rooted stems into the body path:
anchored body, no impulse, swing energy), `world/commands.rs`
(`StrikeTree` handling deleted), `world/solids_sever.rs` (helper loses
`dead_code`, gains compound loads), net `message/command.rs`
(`Strike{target, look, started}`; `StrikeTree`/`StrikeLoose` tags
deleted), `message/trees.rs` (**deleted**), `message/server.rs`
(`ServerMessage::Trees` deleted), `entity.rs`/`entity_codec.rs`
(`Kind::Tree`/`TreePart` deleted; `SolidEntity.pieces` + `SolidSpec.key`),
client `tree_view.rs`, `tree_aim.rs`, `planet_view`-equivalents
(`app/planet_act.rs`), `aim.rs` (client), `held_load.rs`, `hud_seen.rs`,
`people_ground.rs`, `sounds_*.rs`, `play_bench.rs` (compiler-led `Kind`
arms), `world/looks.rs`, `world/replicate.rs` (`Drawn::Solid` for stems).

**Steps.**
0. Pin tick position + dirty flags (blow landed / bond severed /
   fastening changed / revision moved / wind Δε — wind source:
   `surroundings.sky.wind` as today).
1. Rooted tick: per dirty compound, loads from GS-7 helper over pieces
   (stem-piece stations; wind from bond drag areas); virgin-capacity
   pre-check; `structural_severances` → sever stem piece at the failing
   station (GS-8 helper) → hinge bond+joint; branch junction pricing
   with sustained ticker; hinge pricing per D3 (replaces
   `release_hinges` + `OPENING` read). Base station included (root ring).
2. Wire deletion in one protocol bump: commands, kinds, messages above;
   `Strike` gains `look` (all targets).
3. Client: aim at materialised stems is the body path (existing solid
   raycast + cache); forest draw suppressed per `key`; `emit_standing_notches`
   deleted (notch rides the stem piece's cells).

**Tests.** ADR-0047 cases through the tick with no blow
(`a_precut_stem_severs_in_the_tick_without_a_blow` ~8 % hinge at 2° lean,
band 4–18 %; wind-only backwards at 10 m/s; back-lean backwards);
`the_hinge_tears_by_load_before_any_angle` (hang repro from the branch:
notch closing <45° still falls, stress numbers recorded);
branch junction holds below / severs above its bending strength
(law-computed boundary); `--play-bench fell` (4 trees fall by severance,
worst tick in budget); double-run determinism (identical save bytes).

**Deletes.** `contact_standing_tree`, `Aim::Tree`, `strike_tree`,
`fell()`'s hinge creation, `release_hinges`, `chop::OPENING`,
`Trees.{hinged,log}` ledgers as truth, `Kind::Tree/TreePart`, `TreeCut`,
`ServerMessage::Trees`, `Command::StrikeTree/StrikeLoose`, `Trees.cuts`
field (GS-9 removed writes; gone here), `stem_only` stays ONLY if GS-11
grep shows a live non-decision caller (else deleted there).

## GS-11 — Legacy cut model deleted; save migration (rows 2, 6)

**Goal.** One section model, one mass model; old saves migrate once at
load in the one place (ADR D5).

**Files.** `sim/src/trees/chop.rs` (**deleted**), `sim/src/trees/section.rs`
(**deleted**), `sim/src/trees.rs` (`load_at/at_cut/self_weight/wind_on_crown/
bow_factor` decision paths; `Cut` re-export), `sim/src/trees/grow.rs`
(analytic integrals demoted to generator/test oracle — comment-said),
`sim/src/save/trees.rs` (layout: drop `cuts/bucks/limbing` fields;
version-gated old-layout decode discarding them), `sim/src/save/solids.rs`
(migration: pinned replay + compound birth from `Part` records),
`world/persist.rs` (restore order: migrate → compounds), `sim/src/save.rs`
(VERSION +1), fixtures (new version generated from a played world),
tests `sim/src/trees/tests_cut.rs`, `tests_hinge.rs` (re-pointed),
`world/contact_work_tests.rs` (replay test re-pointed).

**Steps.**
0. Grep every `chop::/Cut/section::Section/load_at/at_cut` production
   caller; anything alive that isn't migration moves to the tick/solid
   path first (report, don't absorb silently).
1. Migration first (no behaviour change): load path converts pre-bump
   `TREE` records to compounds (D5) behind the new version gate; §Tests
   (a) green before deleting decoders.
2. Delete runtime mirrors: `chop.rs`, `section.rs`, `put_cut/get_cut`,
   `SavedTrees` fields, `save::solids::standing_stem_solid`'s runtime
   twin already gone (GS-9) — the save copy becomes the *only* replay,
   renamed/commented as migration-only with its pinned 45° literal.

**Tests.** (a) `a_saved_notch_replays_at_the_depth_it_was_played`
(played ~240 mm replays to 1e-9 m, ADR-0048 pin; v11/v16-style fixture
worlds + every fixture version loads; new-version round-trip
byte-identical). (b) No shadow record: 20 player strikes leave no `Cut`
(type gone — compile proof) and removal = chips+bark ledger 1e-9.
(c) Fall facts re-proven through tick severance (direction within notch
azimuth ± the section's hinge way). (d) Orphan-hull documented loss
asserted, not fabricated.

**Deletes.** Whole `trees/chop.rs` + `trees/section.rs` decision paths,
`Trees.cuts/bucks/limbing` save fields, allowlist lines
(`trees/chop.rs:*`, `save/trees.rs:bucks`, test `chop` entries…).
GS-11 also completes **row 10's born-solid half**: `ensure_solid` +
`pending` deleted here or in GS-5's step 3 if scatter/take-out are
already born-solid (step-0 grep decides; `Piece::solid_body` at
scatter/take-out is the replacement — if absent, minimal
`item_bodies.rs`/`loose.rs` touch lands here and is reported).

## GS-12 — Fastening and placement through solids (rows 15, 49)

**Goal.** A trunk is a member like any other; placement resolves through
contact like every body.

**Files.** `world/tree_joints.rs` (`fix_to` path, `Touched::Tree`,
`let_go_of_tree` deleted/rekeyed; side from stem-piece slice),
`world/building_crossing.rs` (`crossing`/`joint_law` read the stem
piece's material+slice), `world/building.rs`/`building_nails.rs`/
`building_held.rs` (call sites), `world/trees.rs` (`clear_of_trunks`
deleted), `world/commands.rs` (placement refusals via contact/lift),
`world/world`-level `lift_clear` reuse.

**Steps.**
0. Re-baseline `tree_joints_tests` on the tip (record reds honestly).
1. Fasten: target = stem piece solid; thickness = slice extent along the
   fastener at the contact station (not fixed 0.3 m, not the part's wood);
   joint law unchanged (Eurocode-5). Bond anchor = stem cell at contact;
   at severance the bond follows the fragment containing the anchor
   (above-sever fastenings ride the falling compound, below hold on the
   stump — the old let-go semantics emergently).
2. Placement: delete analytic guard; lifted placement overlapping the
   stem compound is refused by the same overlap rule as all bodies.

**Tests.** Fastening cluster re-pointed (pole above sever falls with the
upper compound, below holds; second nail doubles withdrawal — existing
facts, assertions unchanged); `a_crate_cannot_be_put_down_inside_a_trunk`
(contact refusal, no tree-specific code).

**Deletes.** `fasten_to_tree`/`tree_joint` world-anchor path,
`Touched::Tree`, `let_go_of_tree`, `clear_of_trunks`, `fix_to` tree use.

## GS-13 — Powered contacts finish (row 21 remainder)

**Goal.** Saw/cam are ordinary contacts on any matter, heads from data.

**Files.** `world/mech_saw.rs` (crown guard, `HEAD_STEEL`, `pitch: 0.0`
deleted), `sim/src/mech_world/types.rs` + `world/mech.rs` (`MechSpec`
saw carries head material id + pitch; cam head = hammer part's solid),
`world/mech_saw_tests.rs`, `world/mech_cam_tests.rs`, save `mech.rs`
if the spec layout changes (version-gated).

**Tests.** `the_powered_saw_cuts_a_crowned_stem_by_contact_energy`
(dust+pieces ledger 1e-9, nothing refused/promoted);
`saw_pitch_changes_the_kerf_it_can_plan` (data-driven, two pitch rows);
cam chips stone, bruises timber (ADR-0049 conservation tests unchanged).

**Deletes.** `has_kept_branches` guard + fn (if GS-8 left it for saw),
`HEAD_STEEL`, spherical-hammer assumption.

## GS-14 — Peel and bind as contacts (row 12)

**Goal.** No outcome-named commands or form gates for peel/bind.

**Files.** net `message/command.rs` (`Strip/Bind/BindLying` deleted;
protocol +1), `world/making.rs`, `sim/src/making.rs` (`strip()` gates),
`world/building.rs` joining queue (`UnderWay` parameterised by contact:
point, direction, bast mass from pocket), client `app/planet_act.rs`
(Strip action → Strike on held piece along its axis), `inventory_ui.rs`,
`bindings.rs` (action rows re-pointed; player-action list change flagged
to lead like GS-3).

**Steps.**
1. Peel: Strike aimed at the held piece (target = held entity, look along
   its length) peels via existing graze sizing; strip material =
   `bark_material` of the hit law row (already load-validated); mass to
   pocket conserved (existing strip tests' facts, path changed).
2. Bind: contact (point+direction on head and haft) + bast item mass
   from pocket → timed queue → existing bind-split assembly; gates =
   law properties + geometry overlap (no `SHORTEST_HAFT`/`is_strip`
   kind checks — lengths enter through the solids' actual extents).

**Tests.** `peeling_a_held_branch_by_a_strike_lays_its_own_bast`
(per-species strip material, ledger 1e-9);
`binding_a_head_to_a_haft_by_contact_holds_under_load`
(assembly pull test; refusals name geometry/law facts only).

**Deletes.** `Command::Strip/Bind/BindLying`, `making::strip` form gates,
server `Strip` handler. (Repeated-strip farming guard from the bug-hunt
audit comes free: peel removes actual bark cells, so a stripped piece
has none left to peel.)

## GS-15 — Deletion verification (row 46, A+B part)

**Goal.** Prove groups A+B are gone, in code and in the allowlist.

**Files.** `xtask/banned-words-allowlist.txt` (lines for GS-deleted symbols
only — play-scene names (`lumberjack`, `quarry`, bench `fell`/`knap`) are
Group E's, recorded not renamed here), `LAWS.md` known-breaches table
(lead's edit — prepared as a suggested diff in the report if the lead
prefers), `docs/future-improvements.md` sweep, this file's task table
ticked off.

**Steps.** Grep every symbol in the ADR deletion list (must be zero hits
outside `save/` migration + tests asserting absence); `cargo xtask fast`
(banned-words must pass with the shrunken allowlist); made-up-material
suite (ADR D7) green end-to-end; benches `fell`, `knap`, bridge recorded.

**Deletes.** Remaining A+B allowlist lines. Report: line-count delta
(`cargo xtask loc`), bench numbers, open limits handed to the lead.

# G3 trees-later — work after W3-9: hand boards and beams, shafts and slab gears, powered mill

Status: plan only (docs task, no code). Baseline is `W3-9` done (`docs/plans/W3-9-rooted-tree.md`):
a standing tree is one rooted solid, a down tree is born solid with bonded branches
(`docs/plans/W3-7-crowned-solid.md`), and every later stem/log is ordinary matter on the one
contact path (`apply_contact`). If W3-9 has not merged when a branch starts, re-grep the §2
inventories of those plans first (their step-0 convention) and apply the tasks below to felled
solids; nothing here assumes a standing-tree store.

Sources this plan merges (read them before branching; line numbers there may drift):

- `docs/research/g3-hand-lumber.md` §4 steps L0–L7 — hand breakdown by hand.
- `docs/research/g3-shafts-and-gears.md` §4 steps S0–S7 — round shafts, first gears.
- `docs/research/g3-sawmill.md` §5 steps S0–S8 — first powered reciprocating mill.
- `docs/milestones/g3-plan.md` G3.1 phases 2–4 and “Decided with the user (2026-12-12)”.

How the three research step lists became the tasks below:

- The research “L”, “S” numbering collides across documents, so every task here is named
  `g3-<short>` (branch-ready) and cites its source step. Two research steps that edit the
  same code were merged into one task, never duplicated: data rows (hand L0 + shafts S0)
  became `g3-packs-hand-tools`; the tangential peel branch serves both bark work and shaft
  work, so it lives once in `g3-peel-species`, and the shallow pull scrape is its sibling
  branch in `g3-pull-shave`.
- User decisions already taken (2026-12-12) are baked in, not re-asked: **slab gear first,
  pegged cog wheels come with the mill, every gear is hand-made, never prebuilt**; parts are
  recognised from made shape and material at mount; cuts stay ordinary contacts (law 7).
  Where `g3-sawmill.md` allowed shipping extruded-contour cogs for v1, this plan overrides
  it: face/lantern meshes run on hand-made slabs/staves from the start.
- Assumptions taken here (override at the questions in §9 if you disagree): marks are
  visual-only in v1 (aim-snap is a follow-up); moisture/shrinkage stays deferred (shape
  green, no shrinkage sim); tallow is a thin material body between cheeks, not a flag.

Conventions for every task: one branch, ≤400 lines per `.rs` file, zero `unsafe`,
deterministic `f64`, worst server tick ≤5 ms (aim 2–3 ms), behaviour tests drive the world
through player actions only (LAWS 12) and are written failing-first, `cargo xtask fast`
green before merge. Activity words are outcome names only (LAWS 7): no task below adds a
function, mode or branch keyed on a tool or activity; new identifiers were checked against
the banned-substring list. ADRs land as addenda (ADR-0046 for sizing/solids changes,
ADR-0045/0062 for mech/mill changes) with a Measured-and-rejected table; deferral rows for
`docs/future-improvements.md` are proposed in the task and copied by the lead at merge
(avoid parallel edits to that file).

## 1. Dependency waves and parallelism

“Parallel” means disjoint files (no shared `.rs`/`.ron` edits), verified against the file
lists in §3. Where two tasks touch the same file they are listed as serialised even if
logically independent; the lead may still run them in parallel worktrees and merge in the
listed order, but plan for a merge cost on that file.

| Wave | Tasks | Why these can overlap |
|---|---|---|
| 0 | `g3-packs-hand-tools` ∥ `g3-crank-slider` | Data packs only vs `creeer_mech` only — disjoint. Everything hand-related waits for packs. |
| 1 | `g3-peel-species` → `g3-saw-angle` → `g3-pull-shave` → `g3-hew-face` (serial chain on `solid/work/sizing.rs`); ∥ `g3-surface-marks`, `g3-shaft-measure` (code), `g3-gate-mount` chain | Sizing tasks share one file, so they queue. Marks (spec/codec/save/client), measure (section read), and the mech chain touch disjoint files. |
| 2 | `g3-hand-work` ∥ `g3-gate-mount` ∥ `g3-rotor-flow` (interface + bucket law) | Hand-work needs the three sizing branches landed; gate-mount needs only crank-slider; rotor-flow needs no gate. `types.rs` edits between rotor-flow and face-mesh are serialised (see wave 3). |
| 3 | `g3-brace-bore` → `g3-slab-gear`; ∥ `g3-face-mesh`, `g3-gate-cut` | Bore feeds the slab centre; face-mesh needs gear-measure’s interface, gate-cut needs gate-mount + saw pricing. Rotor-flow’s `types.rs` fields must land before or after face-mesh, not interleaved. |
| 4 | `g3-gear-measure` ∥ `g3-gear-draw` (after interface freeze); ∥ `g3-peg-wheel` ∥ `g3-carriage-feed` ∥ `g3-lathe-spin` | Measure (sim topology) and draw (client) are disjoint once the derived-tuple interface is frozen. Peg-wheel is a build proof scene; carriage-feed is mech topology; lathe is a new emitter file. |
| 5 | `g3-mill-grease`; then `g3-bench-hand` ∥ `g3-bench-mill` | Grease state builds on face-mesh data + gear-measure dry drag. Benches are disjoint scene files and close each chain. |

Hard ordering rules (file conflicts, not preferences):

- `sizing.rs` chain: peel → saw-angle → pull-shave → hew-face, in that merge order.
- `data/tools.ron` / `data/materials/engineering.ron` / `data/friction.ron`: packs first;
  later tasks that extend packs (`g3-face-mesh`, `g3-mill-grease`) merge serially.
- `crates/creeer_sim/src/mech_world/types.rs`: gate-mount, face-mesh and rotor-flow all add
  fields/variants — sequence their merges (gate-mount → face-mesh → rotor-flow, or
  rotor-flow before face-mesh if the lead prefers water first; either way one at a time).
- Protocol bumps: marks (one trailing field), gate-mount/face-mesh/rotor-flow `MechSpec`
  additions, mill-grease `MECH` field. Each bump rides its own branch with a fixture; the
  lead renumbers clashes at merge. Do not stack two bumps in one branch.

## 2. What “done” looks like per track

- **Boards and beams by hand:** a felled stem on player-built trestles can be stripped to
  its species bark thickness, scored and trued to a face, split by levered force, and ripped
  along a player-drawn line — every outcome from edge/teeth/face contacts and hand travel,
  mass conserved to chips/dust/strips.
- **Shafts and first gear:** a billet is hewn to an octagon, shaved round by pulling contacts,
  gauged with held calipers, bored with a cranked brace, and a thick slab is sawn to a tooth
  outline and bored at the centre. The mounted slab’s measured pitch radii, tooth count,
  backlash, efficiency and bearing drag drive the drivetrain — no catalogue gear in play.
- **Mill:** a crank pin, built frame and blade cut a board whose dust equals the kerf, while
  feed-per-stroke, rake, water/wind power and a slipping belt decide stall or progress.
  Pegged cogs and a stave pinion replace slab teeth once the mill’s own boards exist.

## 3. Tasks

### `g3-packs-hand-tools` — bark law, hand-tool recipes, tallow (data only)

- **Source:** hand L0 + shafts S0 (merged; identical files).
- **Goal:** per-wood bark thickness/separation energy and species bast materials; recipes for
  broad axe, maul, froe, scaling wedge, gluts, bark spud, drawknife, spokeshave, adze,
  frame saw, pit blade, crosscut saw, brace + auger/spoon bits, calipers; tallow material
  and greased wood pair friction. No behaviour change.
- **Files:** `data/materials/engineering.ron`, `data/tools.ron`, `data/friction.ron`,
  `data/flora/trees.ron` (bark single-source: move into the law or validator-check equality),
  `crates/creeer_materials/src/law.rs` (+ validator/tests in `crates/creeer_materials/src/*_tests.rs`).
- **Depends on:** — (baseline only). **Parallel with:** `g3-crank-slider` only.
- **Failing-first tests:** validator range checks (bark ≤ stem radius, separation > 0);
  made-up-material test — an invented wood with invented bark values drives peel depth with
  no code change (LAWS 2 pattern); recipe harness — each new recipe spawns at its row mass
  (existing `tools.rs` equivalence pattern).
- **Perf gate:** none (pack data; `creeer_tools validate` must accept the rows).
- **Save/protocol:** none (content hash covers packs).

### `g3-peel-species` — peel to the species thickness, tangential blunt included

- **Source:** hand L1.
- **Goal:** peel depth capped by the species bark thickness (not a fixed 4 mm); tangential
  blunt/edge work (spud push, drawknife pull on bark) peels; square blunt blows still only
  bruise; the laid strip is the stem species’ bast, mass-exact; any removal from a loose
  solid lays its matter (closes the tiny-removal gap).
- **Files:** `crates/creeer_sim/src/solid/work/sizing.rs` (peel branch),
  `crates/creeer_sim/src/solid/work.rs` (depth constant → law read),
  `crates/creeer_sim/src/solid/ops.rs` (`apply_peel`),
  `crates/creeer_server/src/world/contact_work.rs` (strip species, bulk laying) + its tests.
- **Depends on:** `g3-packs-hand-tools`. Serialised first in the `sizing.rs` chain.
  **Parallel with:** `g3-crank-slider`, `g3-gate-mount` chain (disjoint files).
- **Failing-first tests:** `a_spud_pass_removes_bark_to_the_species_thickness_and_no_deeper`
  (spruce 8 mm vs oak 20 mm); `a_tangential_blunt_contact_peels_bark` and
  `a_square_blunt_blow_on_bark_only_bruises`; `peeled_strip_material_matches_the_stem_species`
  (mass to 1e-9 kg); zero-energy pin extended (`zero_energy_peels_nothing`).
- **Perf gate:** same bounded clip as today, one extra law read; worst tick unchanged.
- **Save/protocol:** none (strips are ordinary item matter).

### `g3-saw-angle` — continuous grain angle and tooth pitch in sawing energy

- **Source:** hand L2.
- **Goal:** replace the binary rip/cross switch with `u(θ)` interpolated on the law’s own
  Hankinson-shaped endpoints (pure rip and pure cross keep today’s numbers), plus a bounded
  pitch factor fitted to measured bands and labelled in calibration. No endpoint may move.
- **Files:** `crates/creeer_sim/src/solid/work/sizing.rs` (Toothed branch),
  `crates/creeer_materials/src/law.rs`, pack rows in `data/materials/engineering.ron`
  (serial after packs), `crates/creeer_sim/src/solid/work/calibration.rs`,
  `crates/creeer_sim/src/solid/work_tests*.rs`.
- **Depends on:** `g3-packs-hand-tools`; file-serial after `g3-peel-species`.
  **Parallel with:** mech chain only.
- **Failing-first tests:** `saw_energy_interpolates_with_grain_angle_at_fixed_endpoints`
  (θ = 0/45/90 monotonic, endpoints exact for spruce);
  `coarser_pitch_removes_more_per_stroke_within_the_measured_band`;
  made-up-material law test (invented `u_saw`/rip drive both endpoints).
- **Perf gate:** one deterministic trig call per stroke; collisions unchanged.
- **Save/protocol:** none.

### `g3-pull-shave` — shallow pulling scrape on fresh wood (shaft core)

- **Source:** shafts S1 (core sizing branch).
- **Goal:** a near-tangent wedge contact on a fresh wood face sizes a bounded shallow plane
  cut (chip thickness from stroke energy via a fitted `u_shave` fraction of `u_saw`, clamped
  0.3–3 mm/pass; sub-floor remainder conserved as dust). Bark peel branch stays first;
  cross-grain scraping still refuses/tears — grain decides, no shaving mode.
- **Files:** `crates/creeer_sim/src/solid/work/sizing.rs` (new branch),
  `crates/creeer_sim/src/solid/work/calibration.rs`,
  `crates/creeer_sim/src/solid/work_tests*.rs`; `crates/creeer_sim/src/solid/ops.rs` only
  if the shallow-plane path needs it (it should not).
- **Depends on:** `g3-packs-hand-tools`; file-serial after `g3-saw-angle`.
  **Parallel with:** `g3-surface-marks`, mech chain.
- **Failing-first tests:** `a_tangent_edge_pull_shaves_along_grain_and_not_across_it`
  (40 J pull removes 0.4–2.5 mm; mass = chips to 1e-9);
  `eight_plane_kerfs_leave_a_measurable_octagon_section` (slice area within 2% of analytic
  octagon; 16 further shaves bring radial spread < 0.5 mm);
  `finishing_passes_stay_inside_the_cell_budget` (200 passes, cell count bounded, volume
  monotone — the dust-floor guard).
- **Perf gate:** one bounded plane clip per stroke (<0.2 ms worst-tick addition); stroke
  rate ≤2/s/player.
- **Save/protocol:** none (cells already in `SOLI`).

### `g3-hew-face` — broad-axe geometry: shallow cuts jaw to a face

- **Source:** hand L4.
- **Goal:** let a long-edge wedge (broad axe row from packs) cut at its real shallow
  half-angle when the edge is long; the scored-face + chip-release loop then trues a face.
  Felling calibration must not move: if the shallow allowance shifts it, ship the broad axe
  as a long-edge axe instead and record the measurement (either outcome is acceptable;
  silently moving felling is not).
- **Files:** `crates/creeer_sim/src/solid/work/sizing.rs` (Wedge half-angle floor),
  `crates/creeer_sim/src/solid/work_tests*.rs`; play pin in
  `crates/creeer_server/src/play/tests.rs` if a scene assertion is needed.
- **Depends on:** `g3-packs-hand-tools`; file-serial after `g3-pull-shave`.
  **Parallel with:** mech chain, `g3-surface-marks`.
- **Failing-first tests:** `scored_cuts_juggle_a_face_flat_within_tolerance` (Ø300×2 m spruce
  on trestles: best-fit-plane deviation ≤3 mm over the middle 80%, waste in the 25–45% band);
  `stem_fall_still_lands_in_the_pinned_band` (existing ADR-0048 pins untouched).
- **Perf gate:** `chip_out` probes already bounded (≤50/strike); hewing is cocked-blow
  rate-limited. Worst tick unchanged.
- **Save/protocol:** none.

### `g3-hand-work` — sustained hand force feeds the one contact path

- **Source:** hand L3 (the load-bearing interaction). Physical wedge-as-body driving stays
  deferred behind this (bond softening first); write the accumulator so a later body can
  replace its energy source without touching sizing.
- **Goal:** held tools in contact accumulate hand work `E = F·Δx` per tick/stroke (force
  bounded by the existing carry spare-force law; travel from post-solve tool motion, never
  intent) and emit ordinary `Contact`s — the hand analogue of the powered path’s
  `power × DT`. Covers spud pushes, drawknife pulls, saw push-strokes, froe levering and
  wedge-row drawing. Two grips on one blade sum both players’ work (solo frame saw is the
  v1 path; see open question Q2).
- **Files:** `crates/creeer_sim/src/strike.rs` / `crates/creeer_sim/src/carry.rs` (shared
  hand-work accumulator, client/server identical like the swing law),
  `crates/creeer_server/src/world/contact_work.rs` (emission alongside existing callers;
  Cleave per-tick clamp so one tick’s travel cannot teleport a split),
  `crates/creeer_sim/src/solid/work/sizing.rs` only for the clamp.
- **Depends on:** `g3-peel-species`, `g3-saw-angle`, `g3-pull-shave` (sizing must accept
  per-tick energies; tangential peel must exist for the spud).
  **Parallel with:** `g3-gate-mount`, `g3-rotor-flow` (disjoint).
- **Failing-first tests:** `a_pushed_stroke_removes_no_more_than_hand_work_pays_for`
  (volume ≤ ΣF·Δx / u(θ)); `stationary_hands_remove_nothing`;
  `a_levered_blade_advances_a_split_by_travel_not_in_one_tick`;
  `a_saw_stroke_at_sustainable_cadence_crosscuts_a_300mm_spruce_log_in_the_measured_band`
  (wide band; fail if off by >2×); two-avatar sum test if two-grip ships here, else defer
  to `g3-bench-hand` follow-up note.
- **Perf gate:** O(1) accumulator per held tool; contacts at stroke cadence (≤~70/min).
- **Save/protocol:** none (server-derived from replicated motion; client predicts
  sound/animation only).

### `g3-surface-marks` — player-drawn chalk/scribe lines on solids (in-world aid)

- **Source:** hand L5. Visual-only in v1 (see assumptions); server sizing stays mark-blind.
- **Goal:** a held chalk/scribe piece lays body-local surface points while crossing a face;
  marks render on the solid, move with it, and drop when their face is cut away. Zero
  physics effect. Client aim-snap to a nearby mark is a named follow-up, not this branch.
- **Files:** `crates/creeer_sim/src/solid/mod.rs` + `spec_codec.rs` (trailing marks field),
  `crates/creeer_sim/src/save/solids.rs` (migration, one site + v-next fixture),
  `crates/creeer_server/src/world/contact_work.rs` (mark-laying contact),
  client solid rendering (`crates/creeer_client/src/solid_view.rs` if present on the tip,
  else the solid-draw module found at step 0).
- **Depends on:** `g3-packs-hand-tools` (chalk/scribe piece rows).
  **Parallel with:** sizing chain after packs (disjoint files), mech chain.
- **Failing-first tests:** `a_surface_mark_survives_a_save_round_trip`;
  `a_cut_removing_the_marked_face_drops_the_mark`;
  `marks_do_not_change_cut_outcomes` (same contact with/without marks → bit-identical cut);
  `a_mark_moves_with_its_solid`.
- **Perf gate:** render-only O(points); server cap (e.g. 512/solid, oldest drop, stated in
  code comment). No per-tick cost.
- **Save/protocol:** one trailing optional `SOLI` field + one protocol bump in this branch.

### `g3-shaft-measure` — gauging roundness with held calipers (no HUD numbers)

- **Source:** shafts S3.
- **Goal:** a caliper item (two legs + hinge bond from packs) reads across a shaft by fit,
  and a test-visible `measure_across` helper computes the same spread from slice sections
  for physics/tests. Survival shows no number (LAWS 8); the creative tape stays separate.
- **Files:** `crates/creeer_sim/src/solid/section.rs` (`measure_across` over `slice_section`),
  `crates/creeer_sim/src/items/` (caliper hinge/setting state if not expressible as bonds),
  tests in `crates/creeer_sim/src/solid/*_tests*.rs`.
- **Depends on:** `g3-packs-hand-tools`, `g3-pull-shave` (proof needs a shaved blank).
  Code may start in wave 1 against the existing section API.
  **Parallel with:** sizing chain (disjoint files), mech chain.
- **Failing-first tests:** `measure_across_reads_octagon_corners_above_flats` (spread ≈
  0.08·R); `shaved_blank_measures_true_at_four_stations` (spread < 0.5 mm);
  `caliper_hinge_holds_its_setting_when_carried`.
- **Perf gate:** O(cells) per player action, never per tick.
- **Save/protocol:** none (setting lives in item bond state, saved with items).

### `g3-brace-bore` — cranked boring: auger and spoon bits by turns

- **Source:** shafts S4. Sizing exists (Auger → Bore); this task wires the energy source.
- **Goal:** the `turn` action on a held brace supplies energy per revolution
  (`E_rev = u_bore·πr²·pitch`, torque ≈4–5 N·m for Ø25 green spruce); depth is metered by
  turns. Spoon bit (no lead screw) feeds by push and wanders with aim — geometry differs,
  mode does not.
- **Files:** `crates/creeer_server/src/world/` hands/crank emission (file found at step 0
  beside `contact_work.rs`; `g3-hand-work` accumulator pattern reused, not forked),
  `crates/creeer_sim/src/solid/work/sizing.rs` only if the per-contact depth clamp needs a
  per-revolution form — avoid if possible (sizing serialisation).
- **Depends on:** `g3-packs-hand-tools`, `g3-hand-work` (shared hand-energy plumbing
  decision). **Parallel with:** mech chain; serialises after hand-work on server hands code.
- **Failing-first tests:** `brace_turns_bore_to_depth_by_energy_accounting`
  (Ø25 × 100 mm ±10%, hole then accepts the pack peg at JointLaw capacity);
  `spoon_bit_bores_off_axis_where_auger_geometry_refuses`.
- **Perf gate:** bore clip ≈16 half-space clips per contact, ≤2 contacts/s; <0.2 ms.
- **Save/protocol:** none (cells in `SOLI`).

### `g3-slab-gear` — first gear from one slab, cut by hand (proof scene, slab-first slice)

- **Source:** hand §1.8/L6 cog-slab slice + shafts §1.4/§5 gear loop (slab half only;
  pegged wheels wait for `g3-peg-wheel`; recognition waits for `g3-gear-measure`).
- **Goal:** crosscut a thick slab (60–100 mm), scribe the tooth outline with marks, saw the
  outline by strokes, bore the centre — a hand-made gear blank whose actual outline is then
  measurable. No new sizing; this task proves the chain composes and pins the tolerances
  recognition will read.
- **Files:** play scene reusing `crates/creeer_server/src/play/scenes.rs` registration +
  new scene file under `crates/creeer_server/src/play/`; drafting pattern reuse from
  `crates/creeer_building/src/carve_pattern.rs` (guide only).
- **Depends on:** `g3-surface-marks`, `g3-hand-work`, `g3-saw-angle`, `g3-brace-bore`.
  **Parallel with:** mech chain (`g3-gate-mount` onward, disjoint files).
- **Failing-first tests (scene assertions):**
  `outline_strokes_and_centre_bore_leave_a_slab_within_tolerance` (outline deviation, bore
  Ø/position, mass = slab − kerf − bore dust to 1e-6);
  `slab_section_spreads_are_measurable_by_slice` (feeds `g3-gear-measure` fixtures).
- **Perf gate:** scene worst tick ≤5 ms (contacts are stroke-paced).
- **Save/protocol:** none.

### `g3-gear-measure` — shape-derived drivetrain numbers for made wheels (slab slice)

- **Source:** shafts S6, slab-first slice. This is the step that closes ADR-0045’s promise
  for survival play: the catalogue becomes a spawn/creative recipe only.
- **Goal:** on topology rebuild, derive from a mounted solid’s slice sections: pitch radii
  (root/tip percentiles), tooth count (radial-profile peaks; lantern staves read the same
  way later), mesh eligibility by centre distance (oversize = backlash allowance, no
  ±0.035 m constant), efficiency from pair friction, bearing drag from journal radius/load,
  shaft twist `GJ/L` from the sliced polar moment, inertia/balance from actual cells.
  Degrade to “no mesh” on a badly mis-cut wheel, never to a wrong ratio.
- **Files:** `crates/creeer_sim/src/mech_world/topology.rs` (+ `topology_build.rs` if split
  there on the tip), `crates/creeer_sim/src/mech_world/types.rs` (delete invented densities
  from inertia), `crates/creeer_mech/src/drivetrain.rs` unchanged (slots exist),
  `data/friction.ron` greased pairs (serial pack edit after `g3-packs-hand-tools`).
- **Depends on:** `g3-slab-gear`, `g3-packs-hand-tools`, `g3-shaft-measure` (section reads).
  **Parallel with:** `g3-gear-draw` after the derived-tuple interface is frozen;
  `g3-rotor-flow` only if `types.rs` merges are sequenced.
- **Failing-first tests:** `two_made_wheels_mesh_at_the_counted_ratio`;
  `centres_too_far_leave_a_visible_gap_no_mesh` (+2 mm → mesh with tappable backlash);
  `tallow_changes_efficiency_and_drag` (dry η band vs filmed η band);
  `one_short_tooth_shows_once_per_revolution` (CoM offset + torque ripple; symmetric wheel: none);
  existing three-wheel jam behaviour preserved.
- **Perf gate:** recognition on `dirty` rebuild only, capped (≤64 solids/rebuild else defer
  a tick — record if hit); steady tick unchanged; mount/edit worst tick <5 ms.
- **Save/protocol:** derived params rebuilt from saved cells on load (deterministic) — no
  new save section. Wire keeps `MechKind` as spawn encoding; bump only if client/server
  derivation is not byte-exact (decide in-branch with a byte-exact test).

### `g3-gear-draw` — made parts draw their cells, not the ideal contour

- **Source:** shafts §3.2.4/S6 client half (LAWS 4).
- **Goal:** a mounted made solid meshes from its actual cells (the solid-draw path logs
  already use); the ideal spur contour remains only as the paper/drafting guide and for
  creative catalogue spawns. A mis-cut cog must be visible as mis-cut.
- **Files:** `crates/creeer_client/src/mech_meshes.rs`, `mech_view.rs` (+ parts/view split
  files as found), `crates/creeer_render/src/extrude_shapes.rs` (guide contour reuse only).
- **Depends on:** `g3-slab-gear`; integrates after `g3-gear-measure` interface freeze.
  **Parallel with:** `g3-gear-measure` (disjoint client vs sim files).
- **Failing-first tests:** `made_gear_draws_its_cells_not_the_guide` (rendered vertices vs
  cell hulls equal within stated tolerance; short cog visible);
  `catalogue_spawn_still_draws_the_guide_contour` (creative path unchanged).
- **Perf gate:** mesh rebuild on spec change only (existing cache pattern); no per-frame
  rebuild. Worst frame unchanged.
- **Save/protocol:** none (draws replicated cells).

### `g3-crank-slider` — prismatic node + crank-slider solver element (`creeer_mech` only)

- **Source:** sawmill S1 (§3.3A). Also serves pumps, bellows, treadle lathes later.
- **Goal:** a drivetrain part may translate along an axis; an exact slider-crank constraint
  `x(θ) = r·cosθ + √(L² − r²sin²θ)` with virtual-work torque/force reflection, energy booked
  at midpoint speeds like gear losses. Dead centres are regular (constraint row `(dx/dθ, −1)`).
- **Files:** `crates/creeer_mech/src/drivetrain.rs`, `elements.rs`, `step.rs`/`solve.rs`/
  `book.rs` only if assembly needs the row shape (it should not), `crates/creeer_mech/src/tests.rs`.
- **Depends on:** — . **Parallel with:** `g3-packs-hand-tools` and the whole hand sizing chain.
- **Failing-first tests:** `crank_slider_matches_the_analytic_displacement` (1e-12 over a
  revolution incl. dead centres; stroke = 2r for three L/r ratios);
  `force_reflects_by_the_jacobian` (τ = F·dx/dθ at 30°/90°/150°);
  `dead_centre_crossing_gains_no_energy` (10 s ledger closes); locked rotor blocks the slider.
- **Perf gate:** O(1) per element; drivetrain budget unchanged.
- **Save/protocol:** none (solver-internal until `g3-gate-mount`).

### `g3-gate-mount` — crank pin + built frame as mounted matter

- **Source:** sawmill S2. The frame is built matter riding a prismatic node; there is no
  gate kind. Spike decision (physical pitman body vs reduced element) is recorded here —
  see open question Q5; drawn pin-to-pin geometry is honest either way.
- **Goal:** mount a crank pin on a shaft and a prismatic node on a built frame; discover the
  crank-slider edge from pin-to-frame datum distance (like gear-mesh discovery); remove the
  datum (host moved out of tolerance) and the drive stops — no ghost drive through air.
- **Files:** `crates/creeer_sim/src/mech_world/types.rs` (`CrankPin` datum),
  `topology.rs`/`solver.rs` (discovery), `persist.rs`, `crates/creeer_net/src/message/mech.rs`
  + `mech_codec.rs` (`MechSpec::CrankPin`, one bump), `crates/creeer_server/src/world/mech.rs`,
  `crates/creeer_client/src/mech_view.rs` (pitman drawn pin-to-pin).
- **Depends on:** `g3-crank-slider`. **Parallel with:** hand chain (disjoint files).
- **Failing-first tests:** `a_mounted_crank_pin_reciprocates_a_built_frame` (0.44 m stroke
  at shaft speed); `pin_out_of_reach_stops_the_gate`;
  `mid_stroke_save_round_trip_is_bit_exact` (angle saved, translation derived).
- **Perf gate:** discovery on mount/edit only (`dirty` pattern); steady tick unchanged.
- **Save/protocol:** `MECH` gains pin/frame rows (bump with fixture); frame/blade solids
  save via existing paths.

### `g3-face-mesh` — perpendicular mesh: face wheel + stave cage, wooden mesh from data

- **Source:** sawmill S3 (§3.3B), re-scoped by the 2026-12-12 decision: staves and face cogs
  are hand-made pieces (shaved/bored/sawn in earlier tasks), never catalogue spawns in play.
  Solver unchanged (`Element::Gear` is a scalar ratio at any shaft angle).
- **Goal:** discover face-gear ↔ lantern meshes between perpendicular shafts from placed
  geometry (ratio by counting `N_cog/N_stave`, sign by side); wooden efficiency/backlash and
  bearing drag come from material-pair data, replacing iron constants. Per-cog solid
  replacement (knock out, drive spare) must already be expressible as bond break/make.
- **Files:** `crates/creeer_sim/src/mech_world/types.rs` (lantern/face datums),
  `topology.rs` (perpendicular discovery + wooden numbers),
  `data/materials/engineering.ron` (mesh/journal pair rows; serial pack edit),
  `crates/creeer_render/src/extrude_shapes.rs` (guide contours only),
  client stave draw in `mech_meshes.rs` (instanced from made stave solids).
- **Depends on:** `g3-gate-mount`, `g3-gear-measure` (derived-params pattern),
  `g3-packs-hand-tools`. `types.rs` merge serialised with `g3-rotor-flow`.
  **Parallel with:** `g3-gate-cut` (disjoint files), hand bench work.
- **Failing-first tests:** `face_wheel_and_stave_cage_mesh_by_placed_geometry`
  (windshaft→wallower ratio/direction from placement alone);
  `wood_mesh_stalls_where_iron_mesh_would_pass`;
  jammed face-mesh triangle brakes safely (existing jam lineage).
- **Perf gate:** discovery O(wheels × cages) on edit only.
- **Save/protocol:** new `MechSpec` variants — fold into gate-mount’s bump only if the lead
  holds it open; otherwise one bump here with fixture. No other save change.

### `g3-peg-wheel` — built-up pegged cog wheel + lantern as bonded player assemblies

- **Source:** shafts S5 (assembly half) landing with the mill per the user decision.
  Mortises are cut by wedge contacts into the rim solid; cogs/staves seat and peg/wedge by
  JointLaw bonds; a cog under overload shears/slips at its bond before the rim splits.
- **Goal:** prove the historical article end-to-end as player actions (build rim segments,
  cut mortises, seat cogs, peg, fit hub), mass = parts + chips to 1e-9, one cog pull-off
  leaves the wheel otherwise intact, and `g3-gear-measure`/`g3-face-mesh` read the assembly
  back (count, pitch, no mesh when centres are wrong).
- **Files:** play scene under `crates/creeer_server/src/play/` (+ `scenes.rs` registration);
  `data/fasteners.ron` only if a cog-peg row is missing (serial pack edit);
  no new sim systems expected — if one seems needed, stop and write it up (likely wrong).
- **Depends on:** `g3-face-mesh`, `g3-slab-gear` (cog stock source), `g3-brace-bore`
  (mortise/peg holes). **Parallel with:** `g3-carriage-feed`, `g3-lathe-spin`.
- **Failing-first tests:** `pegged_cogs_seat_and_a_pulled_cog_shears_first`;
  `lantern_staves_read_back_by_count`; `assembly_mass_equals_parts_plus_chips`.
- **Perf gate:** ~20 solids × ≤48 cells, existing island/bond gating; scene worst tick ≤5 ms.
- **Save/protocol:** none (`SOLI` per solid + bonds, existing).

### `g3-rotor-flow` — flow sample + bucket/float rotor laws (delete the sea-radius hack)

- **Source:** sawmill S4 (§3.3C). Scope per open question Q4: provider interface + flume
  turbine link + open-stream local velocity; catchment discharge deferred and stated.
- **Goal:** per-rotor `(flow velocity, density, immersion)` from a provider (wind unchanged;
  flume via the existing pipe/turbine link joule-exactly; open stream from the dammed/carved
  channel survey). Sails/floats reuse blade-element torque on the sampled flow; buckets book
  fill/spill gravity torque `τ(θ)=Σ m_i·g·arm_i` so efficiency emerges (overspeed spill and
  tailwater drowning collapse torque physically). Still sea returns zero flow.
- **Files:** `crates/creeer_sim/src/mech_world/types.rs` (`StepContext` provider, `Blades`
  rotor geometry fields), `work.rs` (dispatch + delete `sea_radius`/`wind×0.25` path),
  `crates/creeer_server/src/world/mech.rs` (sample builders),
  `crates/creeer_fluids` reuse only (`turbine_curve`), tests in `mech_world/tests*.rs`.
- **Depends on:** — (baseline mech). `types.rs` merge serialised with `g3-face-mesh`.
  **Parallel with:** hand chain, `g3-gate-mount` (before face-mesh merge point).
- **Failing-first tests:** `still_stream_gives_no_rotor_torque` (sea regression);
  `bucket_wheel_delivers_its_head_power_band` (H=3 m, Q=0.30 m³/s example in band,
  shaft work ≤ ρgQH by construction);
  `overspeed_and_drowning_collapse_bucket_torque`;
  undershot float example in band; flume joule closure over 60 s if the link lands here.
- **Perf gate:** O(buckets ≤~48) per rotor per tick; samples O(1) per rotor; pipe stepping
  stays on its multi-rate budget, not the 60 Hz tick.
- **Save/protocol:** `Blades` field additions bump `MechSpec`/`MECH` (fold with face-mesh
  bump if cadence allows, else own bump here). Stream sample derives from saved terrain.

### `g3-gate-cut` — edge-line powered contact priced by the wood law (the mill’s cut)

- **Source:** sawmill S5 (§3.3D) — the milestone proof. Blade steel sequencing per Q3
  (catalogue blade piece as assembled matter until G3.2 forge work replaces it).
- **Goal:** the reciprocating blade presents Toothed contacts per segment only while moving
  through material in its cutting direction; required force is priced server-side from
  `u(θ)` × kerf × engaged height × measured feed advance, reflected through the crank
  Jacobian so torque pulses; if the shaft cannot pay, speed and feed fall together and the
  cut thins (stall is emergent). Stationary blade removes nothing; correct rake clears the
  upstroke, zero rake drags and heats observably. Dust = kerf volume × density, one heap.
- **Files:** new `crates/creeer_server/src/world/mech_gate.rs` (≤400 lines; factor the
  shared helper with `mech_saw.rs` only if presentations truly diverge),
  `crates/creeer_sim/src/mech_world/work.rs` (gate work gathering, `gate_hits` output),
  `crates/creeer_server/src/world/mech.rs` (probe gains priced `u` + engaged-height datum;
  sim never reads packs differently from server).
- **Depends on:** `g3-gate-mount`, `g3-saw-angle` (priced `u(θ)`). Hand-crank drive (180 W)
  suffices to prove it — no water needed. **Parallel with:** `g3-face-mesh`.
- **Failing-first tests:** `hand_cranked_frame_saws_at_fine_feed_and_stalls_at_coarse`
  (power boundary in §1.6 bands; hardwood stalls where spruce passes);
  `stationary_blade_in_kerf_removes_nothing`;
  `correct_rake_upstroke_removes_nothing_wrong_rake_drags`;
  `kerf_dust_equals_removed_volume_times_density` (1e-9 rel, shared-commit drift tolerance
  documented, not hidden); board separates only when bonds sever.
- **Perf gate:** ≤3 raycasts per gate per cutting tick; zero contacts at rest (sleeping island).
- **Save/protocol:** none (transient contacts; solids save normally).

### `g3-carriage-feed` — intermittent feed from the upstroke (pawl spike, reduced fallback)

- **Source:** sawmill S6 (§3.3E). Spike policy per Q5: build the physical rocker/pawl/
  ragwheel first, bench it, fall back to a reduced ratchet element only on measured
  jitter/cost/determinism failure — never a feed-rate setting either way.
- **Goal:** carriage advance per stroke equals a built pin datum (±0.5 mm over 200 strokes
  at 60 and 100 spm), only while the gate moves in its feed direction; pawl lifted → carriage
  free/returnable; datum changed mid-pass takes effect next stroke.
- **Files:** physical path — play/build proof under `crates/creeer_server/src/play/` +
  client draw in `mech_view.rs`; reduced path if spiked —
  `crates/creeer_mech/src/elements.rs` (`RatchetFeed`), `mech_world/topology.rs` discovery,
  datum field rides the gate-mount bump family.
- **Depends on:** `g3-gate-cut` (feed datum), `g3-gate-mount`.
  **Parallel with:** `g3-peg-wheel`, `g3-lathe-spin` (disjoint unless reduced element chosen,
  then serialise `elements.rs`/`topology.rs` merges with face-mesh).
- **Failing-first tests:** `feed_advances_once_per_upstroke_by_the_pin_datum`;
  `no_advance_on_the_cutting_stroke`; `pawl_lifted_carriage_returns_without_feeding`.
- **Perf gate:** physical spike must hold ≤5 ms worst tick, gate+carriage+log awake at
  100 spm for 60 s (bench numbers in the ADR addendum, scratch in `target/agent-tmp/`).
- **Save/protocol:** carriage/dogs/rails are structures (no new state); reduced datum is one
  `MechPart` field (rides existing bump).

### `g3-mill-grease` — tallow state: journals and meshes decay by revolutions

- **Source:** sawmill S7 + shafts §1.5 (grease half; dry derivation already in
  `g3-gear-measure`). Tallow stays a material (thin body / rubbed deposit), never a flag.
- **Goal:** rubbing tallow onto a journal deposits a greased state that lowers pair drag via
  pack data and decays with shaft revolutions (stopped mill keeps grease; dusty running eats
  it). Dry journal stalls the rated wheel example; freshly greased it carries.
- **Files:** `data/materials/engineering.ron` / `data/friction.ron` (lubricant pairs; serial
  pack edits), `crates/creeer_sim/src/mech_world/work.rs` (pair lookup replacing bearing
  constants), `crates/creeer_server/src/world/mech.rs` (deposit contact → state),
  `crates/creeer_sim/src/save/mech.rs` (one field per bearing part).
- **Depends on:** `g3-face-mesh` (pair data path), `g3-gear-measure` (dry drag derivation).
  **Parallel with:** `g3-lathe-spin` (disjoint), bench scenes not yet.
- **Failing-first tests:** `dry_journal_stalls_greased_journal_carries`;
  `grease_decays_by_revolutions_not_wall_time`; `grease_state_survives_save_load`.
- **Perf gate:** O(1) per bearing.
- **Save/protocol:** one `MECH` field per bearing + fixture bump in this branch.

### `g3-lathe-spin` — reciprocating lathe accelerator (optional, after hand finishing)

- **Source:** shafts S7. Deliberately last in the shaft chain: a shaft must already be
  finishable by hand (`g3-pull-shave` + `g3-hand-work`).
- **Goal:** treadle + spring pole (built FEA beam) + cord belt spin a workpiece between
  centres; a held chisel emits wedge contacts priced by surface speed × tool force on the
  drive stroke only (return stroke refuses by relative-velocity sign, no stroke flag);
  cord slip under overload stalls turning.
- **Files:** new emitter beside `crates/creeer_server/src/world/mech_saw.rs` pattern
  (new file, e.g. `mech_lathe.rs`), play proof under `crates/creeer_server/src/play/`.
- **Depends on:** `g3-pull-shave`, `g3-hand-work`. **Parallel with:** `g3-peg-wheel`,
  `g3-carriage-feed`.
- **Failing-first tests:** `drive_strokes_round_a_station_return_strokes_do_not`
  (20 strokes ≥2 mm; return ≈0); `cord_slip_under_overload_stalls_turning`.
- **Perf gate:** one contact per drive stroke; belt/shaft already islanded.
- **Save/protocol:** none.

### `g3-bench-hand` — workbench slice: trestles to cog slab end-to-end

- **Source:** hand L6 (+L7 paperwork in this branch). The scene is the test (LAWS 12):
  scripted player actions only.
- **Goal:** fell→strip→trestles→crosscut to bolts→hew one beam square→split one bolt by
  lever→rip one board on a frame saw→slab (crosscut, scribed outline via marks, outline
  strokes, centre bore). Time bands from research §1.6 (compression via Q1 decision);
  any two-player pit-saw follow-up is recorded here, not built, unless Q2 says otherwise.
- **Files:** new scene under `crates/creeer_server/src/play/` (+ `scenes.rs`, `tests.rs`
  registration); starter trestle Folio/data only if needed; tool art tokens within
  `docs/art-style.md` budgets (≤2k tris LOD0 per tool in the addendum note).
  ADR-0046 addendum (sustained contacts, peel/saw changes, hew-angle decision with tables)
  + `docs/future-improvements.md` rows proposed for the lead to copy.
- **Depends on:** `g3-peel-species`, `g3-hew-face`, `g3-hand-work`, `g3-surface-marks`,
  `g3-slab-gear`, `g3-brace-bore`, `g3-shaft-measure`.
  **Parallel with:** `g3-bench-mill` (disjoint scene files) once chains land.
- **Failing-first tests (scene):** `workbench_slice_conserves_mass_and_stays_in_budget`
  (bolt→products+chips+dust+strips to 1e-6; worst tick ≤5 ms; per-operation time bands).
- **Perf gate:** `--play-bench` timing for the scene reported in the branch; worst tick gate.
- **Save/protocol:** none.

### `g3-bench-mill` — starter folio + mill bench scene (playtest without dam-digging)

- **Source:** sawmill S8. No new systems.
- **Goal:** a “Sawmill” starter Folio (side sheet: crank circle/pitman/stroke/wheel;
  plan sheet: rails/carriage/flume line) beside the existing starters, and a scripted
  `sawmill` bench (creative water stub or flume link, wheel, geared crank, frame, carriage,
  one log, N boards) the lead/user can play immediately. Gate/frame truth is diagnosed with
  string/plumb/gauge aids (built matter), never HUD warnings.
- **Files:** folio RON under `data/` drawings (path found at step 0 beside existing
  starters), `crates/creeer_server/src/world/mech_showcase.rs` or new play scene under
  `crates/creeer_server/src/play/` (+ registration), `docs/art-style.md` §8 mill entry via
  ADR addendum (timber/iron/leather tokens; no hazard paint — mills predate it).
  ADR-0045/0062 addendum with Prior work lifted from `g3-sawmill.md` §1–§2 and the
  Measured-and-rejected table (spike outcomes, disc-saw torque adoption decision).
- **Depends on:** `g3-gate-cut`, `g3-carriage-feed`, `g3-rotor-flow`, `g3-face-mesh`,
  `g3-peg-wheel`, `g3-mill-grease`. **Parallel with:** `g3-bench-hand`.
- **Failing-first tests (scene/bench):** `mill_bench_cuts_boards_within_tick_and_dust_gates`
  (worst tick, boards/minute in band, dust conservation); folio stake/snap assertion
  (ADR-0044 pattern: frame snaps to dimension, physics unchanged).
- **Perf gate:** bench in the `cargo xtask fast` perf gates; 60 s soak at rated speed.
- **Save/protocol:** none beyond bumps already taken by dependencies.

Explicitly deferred (recorded in the ADR addenda / `docs/future-improvements.md` at merge,
not silently dropped): grain wander/knots/run-out; bark season and kerf bind; player
fatigue; physical wedge-as-body + bond softening; two-player pit saw (unless Q2 pulls it
in); aim-snap to marks; moisture/shrinkage; catchment discharge; per-cog wear rates and
blade flexure; gang gates; powered rotary lathe with flywheel; disc-saw adoption of the
law-priced load (decide in `g3-gate-cut` branch, file if shapes diverge).

## 4. Open questions for the user (please answer; recommendations given)

1. **Hand-work pace: true physics or compressed feel?** Real pit-saw ripping is 10–25 min per
   board (research §1.6); the G3 feel target is ~1–2 min per log/cog. This blocks number-pinning
   in `g3-hand-work`. *Recommended: keep physics true; compress only via top-of-band human
   cadence/power in data; accept solo ripping at ~3–5 min/board as the mill motivator.*
   Alternative is a labelled world-setting pace factor (off in survival honesty) — say if wanted.
2. **Two-person pit saw in the first slice?** Phased two-grip pushing is the riskiest hands
   interaction and gates `g3-bench-hand` scope. *Recommended: ship solo frame saw first
   (trestle-rested, one player); two-grip pit work as a follow-up once solo hand-work is proven.*
3. **Blade steel before smelting exists?** A survival mill needs a flat steel blade before
   G3.2. This gates whether `g3-gate-cut`/`g3-bench-mill` are playable in survival.
   *Recommended: ship with the existing catalogue blade piece as assembled matter, framed in
   the ADR as the part G3.2’s first forge work replaces; never flint blades.*
4. **Water-drive depth?** Full catchment discharge is a terrain-hydrology project.
   *Recommended: `g3-rotor-flow` ships provider interface + flume-turbine link + local-velocity
   stream sample from the player’s own dam/channel; catchment Q deferred and stated.*
5. **Spike policy for reciprocation mechanics?** Physical pitman body and physical pawl feed
   may jitter or blow the tick at 100 spm. *Recommended: spike both (`g3-gate-mount`,
   `g3-carriage-feed`); ship reduced solver elements if spikes fail determinism/tick — drawn
   geometry stays honest either way, and the measurement goes in the ADR table.*

Non-blocking assumptions already taken above (marks visual-only, moisture deferred, tallow as
material) can be overridden with a note on the relevant task; they do not need a separate answer.

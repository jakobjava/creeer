# ADR-0044: Pen & paper 2D drafting and site build guides

- **Status:** In progress (G3.0, 2026-12-06; `docs/milestones/g3-plan.md` — implemented, awaiting playtest)
- **Context:** Building a simple footbridge in G2 proved the physics, fasteners, and site loop, but building anything more complex (trusses, towers, aligned bearing frames for G3 mechanical power) purely freehand by eye is slow and fiddly. At the same time, the user wants minimal prebuilt parts, a KSP-like physical feel rather than a Factorio machine-box loop, and a strictly **2D white-paper drafting system** (reserving 3D interactive editing for CAD later) that makes building complex assemblies in 3D accurate via Litematica-style guides and snapping.
- **Builds on:** ADR-0033 (fastened joints), ADR-0036 (holding by hand), ADR-0038 (HUD, prompts, bindings), ADR-0039 (bridge site & kit), `docs/art-style.md` (grounded industrial visuals), `plan.md` principle 13 (precision is technology).
- **Evidence:** `crates/creeer_building/src/draft.rs` & `draft_starters.rs` (data model, 2D→3D projection, cross-sheet references, RON I/O, starter Footbridge); `crates/creeer_client/src/draft_ui/` (`mod.rs`, `bars.rs`, `canvas.rs`, `draw.rs`, `tools.rs` — white-paper 2D editor); `crates/creeer_client/src/draft_site.rs` & `draft_snap.rs` (site staking, chalk guides, sheet filter, ray & hold snapping); `crates/creeer_client/src/builder.rs` and `holding.rs` (blueprint snapping); `crates/creeer_client/src/measure.rs` (site measuring tape); `crates/creeer_client/src/bindings.rs`. Tests: `draft_tests.rs`, `draft_ui::tools::tests`, `draft_snap::tests`, `measure::tests`, `bindings_tests.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **Litematica** (masa, Minecraft mod) | Projects saved schematics as ghost guides in the 3D world with layer/slice filtering (`All`, `Single Layer`, `All Below`), missing/placed/wrong-block status tinting, and optional placement assistance | Taken: staking a design into the 3D world, cycling single-sheet vs all-sheets views, dimming slots once a real matching part is placed, and assisted snapping. Adapted: grounded chalk/ink wireframes instead of translucent block ghosts; physics parts keep real mass and fasteners |
| **Poly Bridge** (Dry Cactus, 2016) | 2D side-elevation drafting grid with node/endpoint snapping, fixed-length/angle indicators, copy/mirror tools, and distinct member materials | Taken: fast 2D endpoint/midpoint/grid/angle snapping and horizontal mirror for symmetric trusses. Not taken: auto-built 3D extrusion from one click (Creëer's player still builds the real 3D structure on site) |
| **LibreCAD / QCAD / traditional 2D drafting** | White/light drafting sheet, separate construction layer (thin pencil lines/circles) and object layer (thick ink), orthogonal/polar snapping (`15°`, parallel, perpendicular), exact numeric entry, and metric dimension callouts | Taken: white paper with zoom-adaptive metric grid (`m`), thin grey construction geometry, dark ink scaled members, toggleable snap modes, and optional typed length |
| **Traditional carpentry lofting & architectural drawing sets (folios)** | Complex 3D timber frames (trusses, barns, ship hulls, bridges) are authored as a set of 2D sheets — elevations (`Side`, `Front`) and plans (`Top`) — laid out full-size on a lofting floor or staked with batter boards and chalk lines | Taken: an assembly is a **Folio** of named 2D sheets on orthogonal planes (`Side` XZ, `Front` YZ, `Top` XY) at meter offsets, staked together as one site layout with chalk/string wireframes |
| **KSP VAB / SPH** | Full 3D assembly editor with part snapping, angle snap, symmetry, and CoM/aerodynamic overlays | Deferred to **3D CAD** (G6/G7): keeping pen & paper strictly 2D makes unlocking 3D CAD a genuine technological step |

## Decision

### 1. Folio data model (`creeer_building::draft`)

An assembly design is a **Folio** (a collection of named 2D sheets), serialised as human-readable RON (`drawings/<name>.ron`) so designs persist across sessions and can be shared cleanly:

- `Folio { name: String, sheets: Vec<Sheet> }`
- `Sheet { name: String, plane: SheetPlane, offset: f64, guides: Vec<Guide>, members: Vec<PlannedMember> }`
  - `SheetPlane`:
    - `Side` — vertical XZ plane (`u` along assembly length `+X`, `v` vertical `+Y`, plane offset along `+Z`)
    - `Front` — vertical YZ plane (`u` across assembly width `+Z`, `v` vertical `+Y`, plane offset along `+X`)
    - `Top` — horizontal XZ plan (`u` along `+X`, `v` across `+Z`, plane offset along `+Y` height)
  - `Guide`: `Line { a: [f64; 2], b: [f64; 2] }` or `Circle { centre: [f64; 2], radius: f64 }` (thin pencil construction geometry; never projects as a buildable member).
  - `PlannedMember`: `{ start: [f64; 2], end: [f64; 2], width: f64, thickness: f64, part_name: Option<String>, on_edge: bool }`
    - `width` is drawn to exact metric scale in the 2D sheet; `thickness` is the out-of-plane depth used for 3D guide wireframes and slot matching.
- **2D→3D projection:** Given a staked assembly origin `Frame64` (on the planet's local horizon frame), every `PlannedMember` projects deterministically to a `WorldSlot` (`centre`, `turn`, `half_extents`, `length`, `sheet_index`).
- **Cross-sheet references:** `Folio::cross_references(sheet_idx)` intersects every member on *other* sheets with the active sheet's plane (within its thickness) and returns 2D reference points/boxes so heights, spans, and spacings line up across `Left Side`, `Right Side`, `Front`, and `Deck Plan` without any 3D editor.
- **Starter folios:** Ship a built-in `"Footbridge"` 3-sheet folio (`Left Side`, `Right Side`, `Deck Plan`) matching `data/kit.ron` timber sizes so players can try staking and building immediately.

### 2. White-paper 2D drafting UI (`creeer_client/src/draft_ui/`)

Split into ≤ 400-line modules (`mod.rs`, `canvas.rs`, `tools.rs`), opened/closed with **`N`** (`Action::DraftPad` in `Planet` context):

- **White paper look:** Warm drafting white (`#FAF8F4`), subtle zoom-adaptive metric grid (`1.0 m` major, `0.25 m` / `0.10 m` minor), origin axes, scale bar, dark charcoal ink outlines of members to real physical width, thin grey pencil construction guides, muted red/blue dimension (`2.40 m`) and angle (`45.0°`) callouts, and faint grey cross-sheet reference ticks.
- **Folio & sheet bar:** Create/load/save/delete Folios; tab bar for sheets (`+ Sheet`, duplicate, rename, `Side / Front / Top` selector, `offset (m)` input).
- **Tools:**
  - `Member`: choose cross-section from the timber/part catalog, click start → end (`Z` toggles flat/on-edge, optional numeric length input + `Enter`).
  - `Pencil Line` & `Pencil Circle`: thin construction geometry.
  - `Select / Move / Delete` + `Mirror` (flip selected or whole sheet horizontally about a line/axis for symmetric trusses).
  - `Undo / Redo` (`Ctrl+Z` / `Ctrl+Y`): erasing on paper is free.
- **Toggleable snaps:** Grid (`0.10 m` / `0.05 m` / `0.01 m` / off), Endpoint / Midpoint / Intersection, Angle (`15°` + horizontal/vertical/perpendicular/parallel), and Cross-sheet reference ticks.

### 3. Staking on site & Litematica-style chalk guides (`creeer_client/src/draft_site.rs`)

- **Stake / move / clear (`L` or button in Drafting Pad):** Aim on terrain or an existing structure to position the Folio origin; `Scroll` rotates yaw in `15°` steps (`Ctrl+Scroll` `2°`), `Shift+Scroll` adjusts elevation in `0.05 m` steps, `Left Click` pins the Folio on site, `Right Click` cancels.
- **Grounded site rendering (`DebugLines`):** Crisp chalk-white / charcoal-ink wireframes along each planned member's real 3D box (matching `docs/art-style.md` — no glowing sci-fi holograms). Slots whose pose matches a real physical part in the world (within `0.06 m` center and `8°` axis) dim to a subtle built-green outline; the single slot currently targeted for snapping highlights cleanly.
- **Sheet cycling (`,` / `.`):** Cycle between `All Sheets` and individual sheets (`Sheet 1`, `Sheet 2`, …) with a compact HUD readout. (Uses `,` / `.` rather than `[` / `]` so it works unshifted on German QWERTZ and US QWERTY alike.)

### 4. Blueprint snapping (`builder.rs` and `holding.rs`)

- **Kinematic placement (`Builder::update`):** When placing a part within `0.35 m` of a visible, unfilled `WorldSlot`, the preview snaps cleanly to the slot's exact 3D pose (hold `Ctrl` to suppress snapping for freehand placement).
  - **Length mismatch:** Exact lengths snap centered; a *longer* part snaps flush to the aimed end (`Shift+Scroll` cycles start-flush / centered / end-flush) and shows `+X.XX m overhang` near the crosshair so it can be nailed and sawn to length; a *shorter* part snaps along the slot axis and notes the shortfall.
- **Physical two-handed carry (`Holding::update`):** While physically holding a loose timber (`G`) near an unfilled slot (`≤ 0.30 m`, `≤ 20°`), softly snaps the **target hold frame** to the slot. Real hand strength and weight still apply — light parts glide into exact alignment for `J` nailing, while heavy beams still need props, a second player, or a G3.1 winch.

### 5. Simple site measuring tape (`creeer_client/src/measure.rs`)

- Toggle with **`M`** in `Planet` context (currently bound only in `System`, zero clash).
- Click Point A → aim/click Point B: draws a crisp chalk measurement line with HUD readout (`distance m`, horizontal span `Δh`, vertical rise `Δy`) so the player can measure a gully or frame before sketching on white paper.

### 6. Keybinds (all verified conflict-free in `Planet` context)

| Key | Action | Context |
|---|---|---|
| `N` | Open / close 2D Drafting Pad (white paper) | Planet |
| `L` | Stake / move / clear active Folio on site | Planet |
| `,` / `.` | Previous / next active Folio sheet (`All` ↔ individual) | Planet |
| `M` | Point-to-point site measuring tape | Planet |

## Measured and rejected

*(To be recorded during G3.0 implementation.)*

## Validation

- Unit tests in `creeer_building::draft`: 2D→3D projection for `Side`/`Front`/`Top` + offsets, cross-sheet intersections, mirror math, RON round-trip, and starter `"Footbridge"` folio sanity.
- Unit tests in `creeer_client`: blueprint slot matching, length overhang/shortfall alignment, sheet filtering, and `bindings.rs` clash verification.
- `cargo xtask fast` green (`≤ 400` lines/file, `fmt`, `clippy -D warnings`, release tests) + `cargo test -p creeer_client --release`.
- Interactive `--bridge` playtest: measure gully (`M`) → draft multi-sheet truss + deck Folio on white paper (`N`) → stake (`L`), cycle sheets (`,` / `.`), snap & nail real timber, and proof-load.

## Cost

- **Simulation / physics tick:** `0.00 ms` (drafting, staking, and visual guides live client-side; real placed bodies use the existing `Command::Place` / `Holding` paths unchanged).
- **Client frame budget:** `< 0.2 ms` for debug-line guide rendering and slot proximity checks (typical Folio has 10–100 planned members).

## Limits

- Strictly 2D orthogonal sheets (`Side`, `Front`, `Top` at meter offsets); arbitrary tilted 3D construction planes and interactive 3D editing wait for **3D CAD** (G6/G7).
- Staked Folios are local client state in G3.0 (not yet replicated to other multiplayer clients or saved inside `.creeer` world saves; RON files in `drawings/` persist designs across sessions).
- Survival item gating (crafting paper and charcoal/pencil before opening `N`) is deferred until G3.2/survival progression; freely accessible during G3 development.
- No stress, mass, or center-of-mass simulation inside the 2D drafting pad (reserved for 3D CAD).

## Addendum 2026-12-11: the stake follows the crosshair and rests on the ground

Prior work: playtest audit `docs/audits/play-2026-12-11/stake-and-carry.md` §1 and
bug-hunt `docs/audits/bug-hunt/drafting.md` #5/#6 (both CONFIRMED by code read).
The preview frame was rebuilt from the live camera forward each frame and refreshed
only while walking, so in fly mode it froze and panning pivoted the folio about the
player; the anchor was the first ray hit of any kind, so a slope across the footprint
buried or floated the far members.

Change (client-side only, no protocol change): `Drafting::update` now runs in both
walk and fly (`app/planet.rs`, one call before the split) and a click recomputes the
frame from the click-time camera instead of pinning the cached preview. The yaw
reference is a world direction captured at the stake's first aim (or the pinned
folio's own +X when re-staking to move it); the wheel turns about it, so panning
translates without rotating. A body under the crosshair projects down along local
up to the terrain; the rigid frame then lifts by the highest ground under its
footprint (slot start/centre/end rays, the `kit_ui::where_put` pattern) plus the
wheel lift. Yaw/lift reset on pin, cancel and re-entry.

Measured and rejected: rebuilding the frame from the live camera forward plus a yaw
offset (previous behaviour) — panning rotated the folio by the pan.

## Addendum 2026-12-12: the radial pen finished, and the hand-work numbers checked (G3.1 phase 2 steps 0+2)

Prior work: `docs/research/g3-drafting-jig.md` §3.2/§4 (steps 0 and 2 — steps 1
and 4 are other branches: marks on solids, and the dedicated bench view the
user chose on 2026-12-12 instead of the research's camera assist);
`docs/research/tool-work-calibration.md` (ADR-0048's measured bands);
bug-hunt `docs/audits/bug-hunt/drafting.md` #15 (symmetry corruption, confirmed
by code read), #3 (non-finite RON values), #11 (pad hover cost — deferred here);
ADR-0048/0056/0062 (cut sizing, matter laws, powered contacts).

### Step 2 — the pen, finished (paper only, no simulation)

- **Persisted.** `Sheet` gains `outlines: Vec<RadialPattern>` (`#[serde(default)]`,
  so pre-existing `drawings/*.ron` load with empty outlines — pinned by
  `folio_persists_outlines_and_old_ron_loads_empty`). The pad's working pattern
  is now an index (`pattern_idx`) into the active sheet's list, created lazily
  as the starter 12-tooth gear guide; edits snapshot through the existing
  `push_undo`, so pattern edits are undoable like every other folio edit.
  Clear Page clears outlines with guides/members. Patterns still do not
  project to world slots (they are carving guides, not planned members).
- **Symmetry-change bug fixed (#15).** `RadialPattern::set_symmetry`
  re-canonicalises every sector point into the new sector
  (`angle rem_euclid(new step)`), sorts, and merges wrap-aware duplicates
  (`min(|a−b|, step−|a−b|) < 0.04·step`, keeping the larger radius).
  `add_radial_point`'s dedup is wrap-aware on the same terms — a point just
  past the boundary now replaces one just before it instead of duplicating.
- **Proximity eraser.** Right-click in the Carve tool removes the sector
  point nearest the (sector-canonicalised) cursor within 14 px/zoom, via
  `hits_point`/`remove_at`; pop-last-point is deleted.
- **Layout guides.** `layout_guides()` derives pencil construction geometry
  from the pattern: bore, pitch, root and tip circles, one spoke per
  division, and 4 mm chord-step tick crosses (radial + tangential arms) on
  the pitch circle at every division — exactly what stepping the divisions
  off with dividers on wood produces (research §1.2). Drawn through the
  existing graphite `draw_guide` path; a fold-1 cam gets circles only.
- **Honest gear guide.** Named module geometry replaces the fractional
  trapezoid: `m = 2R/N`, addendum `1.00·m`, dedendum `1.25·m` (0.25·m tip
  clearance for hand-cut teeth), tooth thickness `π·m/2` at the pitch circle
  exact by straight-flank interpolation (tip half-angle `0.16·step` is the
  one fitted shape choice, commented in code). Straight flanks, not an
  involute — wooden cogs are laid out with rule and template.
- **Validation.** `validate()` rejects non-finite/absurd radii, fold outside
  `1..=36`, pitch inside bore, and insane sector points; `Folio::from_ron`
  applies it to every outline (patterns only — the folio-wide audit of #3
  stays follow-on, recorded in `docs/future-improvements.md`).
  `contour_is_simple()` (proper-crossing + duplicate-vertex tests) gates the
  paper drawing: a crossing contour draws in red pencil with a written note
  instead of ink. Measured cost: 1000 checks on a 36-tooth gear take
  18.4 ms total in release (0.018 ms per frame) —
  `contour_check_on_a_36_tooth_gear_stays_cheap`.
- **Renamed for LAWS 7.** `CarvePattern`/`carve_pattern` became
  `RadialPattern`/`radial_pattern` (client draw file likewise): the type now
  lives on `Sheet`, and referencing the old banned-word identifiers from new
  files would have grown the allowlist by 4 entries instead of shrinking it
  by 2. The RON format is unchanged (serde field names only).

### Step 0 — hand-work calibration check (data only, one row corrected)

The research (§1.6/§1.8) proposed repinning sawing to 15–35 MJ/m³ and boring
to ≈1.1 MJ/m³ so a cog outline saws in 1–2 minutes. Re-derived against the
ADR-0048 bands (full arithmetic in `tool-work-calibration.md` §8), both
proposals confuse net with gross specific energy: 15–35 MJ/m³ is the
*powered* saw band and 1.1 MJ/m³ needs a 20–30 mm/turn auger lead screw
(real brace bits advance a few mm/turn; at 3 mm/turn the pack values imply
sane hand torques). The shipped green-wood anchors stand (spruce 60/15,
oak 113/28, inside the measured gross/net bands). One row was genuinely
inconsistent: seasoned `spruce_c24` (the slab/timber row) carried 50/12
MJ/m³ independent estimates that break ADR-0048's across-scaling every
green row follows. It is now `u_saw = (100/3)·2.5 MPa = 83 MJ/m³`,
`u_bore = 8.3·2.5 = 21 MJ/m³`, pinned by `work_tests4`. Measured
consequences: the §1.8 outline kerf (1.09×10⁻⁴ m³) prices at 9020 J gross
— minutes as pure kerf, so the 1–2 minute target must come from method
(split the waste, saw tooth gaps, pare), which the physics already rewards
via `g_split` vs `u_saw` — not from lowering the price of cutting; the
Ø62×52 mm bore prices at 3297 J (≈30 N·m at a 3 mm pitch). No code changed;
the data hash moves with the C24 row, and ADR-0048's stroke bands (which
read `spruce_green`) are untouched.

### Measured and rejected

| Variant | Measured | Why not |
|---|---|---|
| Reset sector points when the fold changes (bug-hunt sketch) | Loses the player's whole drawing on a stepper click | Re-canonicalising preserves the folded drawing; both paths now keep the contour simple (tests above) |
| Keep the pattern pad-local (status quo) | A saved folio silently lost its gear/cam pattern; undo never covered it | Patterns are folio data now (`Sheet.outlines`) |
| Repin `u_saw` to 15–35 MJ/m³ and `u_bore` to ≈1.1 MJ/m³ (research §1.6) | Places gross hand work in the net powered band; bow-saw stroke counts fall out of the §5 worked example; bore needs a 20–30 mm lead-screw pitch | Rejected with arithmetic in `tool-work-calibration.md` §8; only the inconsistent C24 row moved (50/12 → 83/21) |
| Grow the banned-words allowlist for `CarvePattern` references in `draft.rs` | `cargo xtask banned-words` reported 4 new (path, identifier) hits | Renamed to `RadialPattern`: allowlist −2 entries, check green |
| Fractional-trapezoid gear guide (+0.85·m / −1.05·m) | Tip measured 0.137 m vs pitch+1.00·m = 0.140 m on the 12T guide | Named module proportions (above); pitch thickness exact |

### Validation

- `draft_tests`: wrap-aware boundary replacement; named module geometry
  (tip/root/pitch-thickness arc); symmetry re-canonicalisation at 36×/6×/1×
  (canonical, sorted, no duplicate consecutive contour points, simple);
  layout-guide circles/spokes/ticks; bowtie rejection; `validate()` cases;
  proximity eraser; folio RON round-trip with outlines, old-RON load,
  NaN-outline rejection; contour-check cost guard. Red first: the wrap and
  module tests failed on the old code (duplicate count 2≠1; tip 0.137≠0.140).
- `work_tests4` (step 0): across-scaling on all five shipped woods and the
  cog-slab bands. Red first: C24 failed both (50 vs 83 MJ/m³; 12 outside the
  15–45 net drilling band).
- `cargo xtask fast` — see the agent report for the run, including the one
  pre-existing `creeer_client` failure proven on the base commit.

### Cost / limits

- Simulation tick: unchanged (0 ms — paper only). Client frame: layout-guide
  drawing is bounded (≤4 circles + 3·36 ticks/spokes at fold 36) and the
  contour check measured 0.018 ms above.
- Save/protocol: none. Folio RON gains an optional `outlines` field
  (serde-default); no `.creeer` or wire change. Data hash moves (C24 row).
- Deferred (in `docs/future-improvements.md`): pattern→slab transfer
  (step 5, needs marks from step 1); pad hover revision cache (#11);
  folio-wide RON validation (#3 beyond patterns); `mirror_u` does not mirror
  outlines (centred symmetric patterns unaffected; a cam's handedness is);
  starter cog size (12T Ø240 mm default vs an 8T first cog — the research's
  open question Q4, a starter-content choice for the bench branch).

### Fix round 1 (2026-12-12, REVIEW.md verdict FIX FIRST)

- **Items 1+2 fixed — the pen is never dead, and creation is coherent.**
  The starter pattern is now pad-local (`starter_pattern`): shown on every
  sheet (restoring the pre-round-0 always-present pattern), never persisted
  and never snapshotted. The first real draw on a sheet materialises it
  into that sheet in exactly one undo step (`carve_click`/`carve_erase`
  snapshot once whether creating or editing; `with_pattern_edit` snapshots
  folio patterns only). Entering the Carve tool, switching sheets
  (`select_sheet`), "+ sheet" (`add_sheet`), Clear Page
  (`clear_active_sheet`), folio load/starter replacement (`replace_folio`)
  and undo-to-outline-less all leave the pen drawable with no tool
  re-click. Saving after tool-entry alone persists no outline (tested).
- **Item 3 fixed — validation bounds the expanded contour.** `validate()`
  now rejects an expanded contour over 512 vertices
  (`sector_points.len() × symmetry > 512`; the O(n²) paper check then costs
  ≤131k segment pairs worst-case, so a hand-edited 10⁴-point sector cannot
  freeze the pad), points with radius `< bore_radius`, and
  `pitch_radius ≤ bore_radius`. All shipped guides validate (tested at
  folds 6/12/36, cam and wheel), so legitimate old RON folios still load.
- **Item 4 fixed — simplicity is a true simplicity test.**
  `segments_touch` catches proper crossings *and* endpoint-on-segment
  touches (vertex-on-edge, non-consecutive duplicate vertices) and
  collinear overlaps, at the same O(n²) cost the 512 bound makes cheap
  (measured: 0.051 ms/check at 144 edges, 0.47 ms/check at the 504-edge
  validation bound, release). One failing case per category is pinned in
  `draft_tests` (all three pass as "simple" on the round-0 code).
- **Item 8 fixed.** The `work_tests4` diagnostic now prints expectations in
  MJ/m³ (divided by 1e6), matching the labelled units; assertions unchanged.
- **Items 5–7 remain deferred, explicitly.** (5) The revision-cached hover
  intersections (#11) are not built: the per-frame recompute is pre-existing
  cost and the research's cache-counter test spec for it is unmet — recorded
  in `docs/future-improvements.md`. (6) `Sheet::mirror_u` still does not
  mirror outlines (a fold-1 cam keeps its handedness under Flip L/R) —
  canonical-sector mirroring is not trivial and is not half-implemented.
  (7) `pattern_idx` never advances in the UI: only `outlines[0]` of a sheet
  is reachable; any further persisted outlines in a RON folio are
  unreachable from the pad (now stated here and in future-improvements).

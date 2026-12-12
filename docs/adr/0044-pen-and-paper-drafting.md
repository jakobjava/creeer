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

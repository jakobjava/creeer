# G3 plan: pen & paper drafting, mechanical power & physical metal

Status: **in progress** (planned 2026-12-06). Branch `g3`, squash-merged into `main` as "G3" at its end.

G3's loop: **measure a site, sketch a contraption or structure as 2D drawings on white paper, stake the drawings into the world to build cleanly with real parts, power it with composable mechanical primitives, and smelt/cast your first metal parts physically.**

Re-planned with the user on 2026-12-06 (superseding `plan.md`'s 2026-10-22 factory-machine list):
- **Few prebuilt parts — no Factorio/Satisfactory magic boxes.** Players should not gather items, drop them into a prebuilt machine GUI, and receive finished items in their inventory.
- **KSP-like feel, slightly more rudimentary.** Real physics and real material differences underneath, composed from a small set of understandable physical primitives rather than a hardcore engineering or metallurgy simulator.
- **Pen & paper drafting first (2D only).** Building complex multi-part structures and aligned mechanical frames purely freehand is fiddly. A **strictly 2D white-paper drafting system** (a Folio of named 2D sheets per assembly) lets the player design accurately with snapping, angles, and metric units, then stake the Folio in 3D for Litematica-style build guides and snapping. True 3D interactive editing stays reserved for **CAD** later (G6/G7).

## Principles

1. **Pure 2D on white paper; 3D is CAD.** The pen-and-paper drafting tool is strictly 2D orthographic sheets on crisp white drafting paper (metric grid, ruler, angles, snapping, eraser/undo). A 3D assembly is a **Folio** — a collection of 2D sheets (different sides/elevations/plans) staked together in the world (ADR-0044).
2. **Guides assist placement, never bypass physics.** Staked drawings show grounded chalk/ink site guides and snap placement previews / hand target frames cleanly into alignment, while parts keep their real mass, length, fasteners, and FEA physics.
3. **Composable mechanical primitives over prebuilt machines.** Rather than separate Windmill, Water Wheel, Crane, or Sawmill blocks, provide a small set of physical primitives (bearings, shafts, gears/pulleys, belts/ropes, blades/cranks, winch drums, cams/saw blades) that bolt onto any G2 structure and run on `creeer_mech`.
4. **Physical, tactile heat & metal.** Heating, airflow (bellows), melting, and pouring into moulds happen in the world with visible temperature glow (`creeer_thermal` + `creeer_chem`), not slot-based crafting GUIs.
5. **Fast dev loop & invariant gates** (`status.md` rules, revised 2026-12-01): `cargo xtask fast` for commits, `cargo xtask ci` before milestone merge; max 400 lines per `.rs`/`.wgsl` file, zero `unsafe`, deterministic `f64`.

## Sub-milestones

### G3.0 Pen & paper 2D drafting, site staking & measuring tape (ADR-0044)

First sub-milestone — upgrades the building loop so complex structures and mechanical frames are fun and accurate to build:
- **Folio data model (`creeer_building::draft`):** named Folio containing multiple 2D `Sheet`s (`Side` XZ, `Front` YZ, `Top` XY + meter offset), pencil construction lines/circles, scaled `PlannedMember`s, 2D→3D projection, cross-sheet reference intersections, RON persistence (`drawings/<name>.ron`), and starter folios (e.g., `"Footbridge"`).
- **White-paper 2D drafting editor (`creeer_client/src/draft_ui/`):** opened with `N`; warm-white drafting paper, zoom-adaptive metric grid (`m`), dark charcoal ink part outlines to real scale, live length (`m`) and angle (`°`) callouts, faint cross-sheet reference ticks, sheet tabs, mirror/flip, undo/redo, toggleable grid/endpoint/midpoint/intersection/angle snaps, and optional typed lengths.
- **Site staking & Litematica-style chalk guides (`creeer_client/src/draft_site.rs`):** stake/move/clear a Folio on site (`L`), rotate/elevate with scroll, cycle active sheet (`,` / `.`) between `All` and individual sheets, rendered as grounded chalk/ink wireframes with built-slot detection.
- **Blueprint snapping (`builder.rs`, `holding.rs`):** snap kinematic `Builder` previews and physical two-handed `Holding` targets to nearby unfilled blueprint slots; longer timbers snap flush with overhang callout for sawing.
- **Site measuring tape (`creeer_client/src/measure.rs`):** point-to-point distance readout (`M`) showing total length (`m`), horizontal span (`Δh`), and height rise (`Δy`).
- **Then the user plays:** measure the bridge gully, draft a multi-sheet truss + deck Folio on white paper, stake it across the gully, snap and nail real timber, and proof-load it.

### G3.1 Composable mechanical power (`creeer_mech` + structures)

Planned in detail after G3.0 is played (ADR-0045 when started):
- Bearing / journal mounts fastened to any G2 structure; rotating shafts/axles transmitting torque and reaction loads into the frame.
- Parametric gears, pulleys, belts/ropes, hand crank, and attachable blades/paddles (windmill / water wheel built from parts, not prebuilt blocks).
- Physical work end-effectors: winch drum (rope lift / crane / drawbridge), cam/lever (trip hammer), and driven saw blade.
- **P4 (networks beside the tick)** as needed for drivetrain topology edits.

### G3.2 Physical heat, smelting & casting (`creeer_thermal` + `creeer_chem`)

Planned in detail after G3.1 is played (ADR-0046 when started):
- Fire & charcoal hearth / clay-stone kiln; bellows (hand-pumped or mechanically driven by G3.1 shafts) raising temperature via real airflow.
- Crucible melting & carbothermic reduction (copper, bronze, iron/steel) with visible blackbody glow, poured into simple moulds (bars, plates, rods, gear blanks, tool heads, nails) that cool into real physical parts whose material properties (`E`, yield, UTS) feed straight into G2 physics.

### G3.3 Play scenes & demo

- **Play scenes:** mechanical drivetrain + windmill/winch contraption; multi-sheet drafted bridge/crane; smelting & casting loop.
- **Demo:** measure a site, draft a windmill-driven winch or trip-hammer frame on 2D white paper, build it from staked guides, smelt and cast metal parts for it, and run it in real time.

## Order

G3.0 (Pen & paper 2D drafting + site guides + measuring tape) → **the user plays** → G3.1 (Composable mechanical power) → **the user plays** → G3.2 (Physical heat & casting) → G3.3 (Scenes & demo) → **the user plays** → squash-merge into `main`.

## Decided with the user (2026-12-06)

- Minimal prebuilt parts; no Minecraft/Factorio/Satisfactory inventory-slot machines.
- KSP-like feel (grounded real physics, rudimentary & approachable parts, not a hardcore engineering simulator).
- Start G3 with the pen-and-paper drafting system before mechanical power and metallurgy.
- Strictly **2D** on **white paper**, with snapping, angles, and metric units (`m`); true 3D editing waits for CAD.
- Multi-sheet **Folios** (a collection of 2D drawings for different sides/plans of an assembly) staked into 3D for Litematica-style building.

## Status (2026-12-06)

| Step | State |
|---|---|
| First-person look-down fix | Done (`e6c7bc9` on `g3`): headless first-person outfit, pitch-down eye clearance, first-person facing |
| G3.0 Pen & paper 2D drafting | Implemented (`docs/adr/0044-pen-and-paper-drafting.md`), verified with `cargo xtask fast` + client tests; ready for user playtest |
| G3.1 Mechanical power primitives | Outlined; detailed ADR after G3.0 playtest |
| G3.2 Physical heat & casting | Outlined; detailed ADR after G3.1 playtest |
| G3.3 Play scenes & demo | Pending |

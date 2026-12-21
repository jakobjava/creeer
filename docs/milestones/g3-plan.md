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
6. **Fundamental physical interactions over specialized scripts** (`plan.md` Phase B Principle 14, ADR-0046, 2026-12-08): tree felling, limbing, bucking, debarking, riving planks, sawing on a circular sawmill, and 3D shaping emerge from ONE compound-convex solid cutting/cleaving/fracture engine and real physical tools rather than separate mode menus, 2D carving windows, or bespoke tree-chop pipelines.

## Sub-milestones

### G3.0 Pen & paper 2D drafting, site staking & measuring tape (ADR-0044)

First sub-milestone — upgrades the building loop so complex structures and mechanical frames are fun and accurate to build:
- **Folio data model (`creeer_building::draft`):** named Folio containing multiple 2D `Sheet`s (`Side` XZ, `Front` YZ, `Top` XY + meter offset), pencil construction lines/circles, scaled `PlannedMember`s, 2D→3D projection, cross-sheet reference intersections, RON persistence (`drawings/<name>.ron`), and starter folios (e.g., `"Footbridge"`).
- **White-paper 2D drafting editor (`creeer_client/src/draft_ui/`):** opened with `N`; warm-white drafting paper, zoom-adaptive metric grid (`m`), dark charcoal ink part outlines to real scale, live length (`m`) and angle (`°`) callouts, faint cross-sheet reference ticks, sheet tabs, mirror/flip, undo/redo, toggleable grid/endpoint/midpoint/intersection/angle snaps, and optional typed lengths.
- **Site staking & Litematica-style chalk guides (`creeer_client/src/draft_site.rs`):** stake/move/clear a Folio on site (`L`), rotate/elevate with scroll, cycle active sheet (`,` / `.`) between `All` and individual sheets, rendered as grounded chalk/ink wireframes with built-slot detection.
- **Blueprint snapping (`builder.rs`, `holding.rs`):** snap kinematic `Builder` previews and physical two-handed `Holding` targets to nearby unfilled blueprint slots; longer timbers snap flush with overhang callout for sawing.
- **Site measuring tape (`creeer_client/src/measure.rs`):** point-to-point distance readout (`M`) showing total length (`m`), horizontal span (`Δh`), and height rise (`Δy`).
- **Then the user plays:** measure the bridge gully, draft a multi-sheet truss + deck Folio on white paper, stake it across the gully, snap and nail real timber, and proof-load it.

### G3.1 Composable mechanical power & real woodworking (`creeer_mech` + `creeer_render::extrude` + trees)

Expanded with the user on 2026-12-07 — wooden contraptions must have real extruded 3D geometry and come from authentic, methodical woodworking rather than magic "wood → contraption" shortcuts:
- **Phase 1 — Rock-solid mechanical geometry & primitives (ADR-0045):**
  - 2D-contour → 3D-extruded solid mesh generator (`creeer_render::extrude`) producing real toothed spur gears, raked circular saw blades, eccentric snail cams, grooved pulleys, pillow-block bearings, solid leather belts, and properly attached windmill sails.
  - Reliable attachment-first aiming/cranking, gear-mesh shaft snapping, and waist-high `--mech` live showcase.
- **Phase 2 — 2D Paper Radial Symmetry Pen + Interactive Close-Up Carving Jig:**
  - Radial `N`-fold symmetry pen and gear/cam layout guides on the `N` white drafting paper.
  - Close-up workbench carving jig: clamp a wooden slab, scribe the 2D paper pattern onto it, manually saw & chisel along the ink outline, and bore the centre axle hole — your actual cut path shapes the real extruded 3D mesh and affects friction/balance!
- **Phase 3 — Realistic Tree Felling, Visuals & Debarking Overhaul:**
  - Overhaul trees from thin sticks to thick, tapered, buttressed trunks with organic branching and canopy silhouettes.
  - Visible 3D directional felling notch, realistic felling/limbing/bucking, and debarking logs into clean sapwood + usable bark.
- **Phase 4 — Primary Lumber Breakdown & Powered Sawmill Payoff:**
  - Deeply methodical (~1–2 min per log/cog by hand) hewing, chalk-line rip-sawing on sawhorses (planks, beams, thick cog slabs), and shaving true round shafts — making your first G3.1 waterwheel/windmill-driven sawmill a genuine progression milestone.
- **P4 (networks beside the tick)** for drivetrain topology edits.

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

## Decided with the user (2026-12-12)

- **No prebuilt parts, ever:** even gears are hand-carved; bellows are built from leather and wood. Mech parts are
  recognised from the made shape and material (measured at mount), never spawned as analytic parts in play.
- **The game runs in real time** (charcoal mound 1–3 days, bloomery 4–8 h): no world-clock compression, no catch-up
  while away. **Sleeping skips time:** while the player sleeps the world fast-forwards through the same physics
  (coarser steps), so a burn really finishes overnight. The multiplayer rule (everyone asleep? a bed per player?) is open.
- **A dedicated bench view** for close work on small parts; later the same seated view hosts CAD. Cuts stay ordinary
  contacts (law 7); only the camera and input change.
- **First gear from one slab;** built-up pegged cog wheels come with the sawmill.
- **G3.2 (heat and metal) and the symmetry pen start now,** in parallel with the W3 chain and before the G3.1 playtest.
- Research for all of this: `docs/research/g3-*.md`.

## Status (2026-12-21)

| Step | State |
|---|---|
| First-person look-down fix | Done (`e6c7bc9` on `g3`): headless first-person outfit, pitch-down eye clearance, first-person facing |
| G3.0 Pen & paper 2D drafting | Done (`docs/adr/0044-pen-and-paper-drafting.md`, bare white paper, Ring tool, bridge-grounding fix `95a9cd4`). Workbench starter folio in `draft_ui` in progress |
| G3.1 Mechanical power & unified physical solids | Mostly done (`docs/adr/0045`, `0046`, `0121`, `0124`, `0125`): hand strokes, rotary boring, Phase 4 rip-sawing & wedge chamfering, 1-tick severance sync fix, GS-6/8/9/10 (incl. wind drag), GS-12 (generic trunk fastening & placement), GS-13 (powered saw/cam on non-wood & anchored built members), cut built-member FEA mass conservation + overload-break partitioning, TGS SoA + compound BVH perf (`<= 5 ms` saw-drag gate passing). GS-11 and GS-14 in progress; GS-15 allowlist cleanup remains |
| G3.2 Physical heat & casting | End-to-end physical chain proven in `forge_e2e_tests`: friction heat step 3 (`heat_inward`), data-driven `spark_yield` + visible/audible sparks (protocol 66), 3-strike real flint-and-steel `char_cloth` ignition, player-hinged built-board bellows + face-patch strip detection, `[X]` overnight sleep fast-forward (ADR-0123), `[Y]` player molten pouring (`Command::Pour`, protocol 67) → cooled `Cu-Sn-10` casting with real `MatterLaw`. Heated bulk/solid glow pass and bellows built-weight polish in progress |
| G3.3 Play scenes & demo | Playable raw-matter clearings ready: `--woodworking-preview`, `--sawmill-preview`, `--forge-preview` |
| User playtests of G3.1 / G3.2 | The carving bench (`--cog`) playtested once (fixes merged); `--woodworking-preview` (the same bench with tools and stock beside it, added 2026-12-21), `--sawmill-preview` and `--forge-preview` awaiting first human playtest |

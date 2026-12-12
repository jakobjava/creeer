# ADR-0045: Composable mechanical power primitives

- **Status:** In progress (G3.1, 2026-12-07; `docs/milestones/g3-plan.md`)
- **Context:** With G2 timber structures and G3.0 pen-and-paper 2D drafting in place, players need mechanical power to hoist heavy loads (granite blocks, timber beams), run hammers/saws, and harvest wind or water energy. Rather than adding prebuilt magic machine blocks (Windmill, Water Wheel, Crane, Sawmill), G3.1 provides a small set of KSP-like physical primitives that bolt onto any G2 structure and run on `creeer_mech::Drivetrain`.
- **Builds on:** F6.4 (`creeer_mech::Drivetrain`), F6.6 (`creeer_sim::surroundings` wind & sea), ADR-0033 (fastened structures), ADR-0038 (HUD, prompts, bindings), ADR-0044 (2D drafting & staking).
- **Evidence:** `crates/creeer_sim/src/mech_world/` (`mod.rs`, `types.rs`, `solver.rs`, `work.rs`, `tests.rs`); `crates/creeer_net/src/message/mech.rs`; `crates/creeer_server/src/world/mech.rs`; `crates/creeer_client/src/mech_view.rs`, `mech_ui.rs`, `mech_aim.rs`.

## Prior work

| Source | What it does | For Creëer |
|---|---|---|
| **Create** (Minecraft mod) | Shafts, cogwheels, belts, water wheels, windmills, mechanical bearings and gantries coupled by stress-unit networks | Taken: visible spinning shafts, auto-meshing cogwheels at exact centre distances, point-to-point belts, and composability. Not taken: abstract stress units or block-grid snapping — Creëer uses continuous 3D torque/inertia/efficiency via `creeer_mech::Drivetrain` with reaction loads into real FEA frames |
| **Besiege / KSP Breaking Ground** | Attachable hinges, axles, wheels, winches and blades mounted onto arbitrary structural frames | Taken: mount a bearing/axle on any timber member or post, bolt gears/pulleys/blades/winches onto that shaft, and feel real weight, reaction torque, and structural sag |
| **Classical machine design** (Euler–Eytelwein belt capstan, blade-element wind rotors, Hill human power curve) | Analytical torque, slip, and power laws from geometry and material friction | Taken: `creeer_mech::belt_capacity` for real belt slip under overload, tip-speed-ratio blade torque with natural runaway speed limit and axial thrust, and power-capped hand cranking |

## Decision

### 1. Eight composable primitives (`creeer_sim::mech_world`)

Every mechanical part is either **mounted to a host** (`MountHost::Entity(id)` at `(local_pos, local_axis)` in the host's frame, or `MountHost::World` anchored to ground) or **mounted coaxially on an existing shaft** (`shaft_id` + axial offset):

1. **Bearing & Axle (`Axle { radius, length }`):** Journal bearing mounted to any structure member, body, or ground anchor; creates a rotating drivetrain node with real cylinder inertia (`½ m r²`) and bearing friction (`viscous`, `coulomb`). Coaxial axles whose ends meet within `0.08 m` couple automatically via compliant `Element::Shaft`.
2. **Spur Gear (`Gear { radius, teeth }`):** Mounted on a shaft. Auto-meshes with any gear on a parallel shaft when radial centre distance matches `r_a + r_b ± 0.03 m` and axial offset overlaps, creating `Element::Gear { ratio: -(teeth_a / teeth_b), efficiency: 0.96, backlash: 0.01 }`.
3. **Pulley (`Pulley { radius }`) + Belt (`Link::Belt { pretension, mu }`):** Mounted on a shaft; any two pulleys on parallel shafts can be linked by a belt whose torque capacity comes from `creeer_mech::belt_capacity(tension, r_min, wrap, mu)`. Exceeding capacity causes real, visible belt slip.
4. **Hand Crank (`Crank { arm_radius }`):** Mounted on a shaft. Holding Left Click (bare hands; `Shift` reverses) applies human crank torque capped by a Hill-like curve (~`40 N·m` stall, ~`180 W` peak power).
5. **Wind / Water Blades (`Blades { count, length, chord, pitch }`):** Radial pitched sails on a shaft hub. Computes blade-element torque and axial thrust from `surroundings.sky.wind` (air density `ρ`) or immersion below sea level (`ρ = 1000 kg/m³`), naturally self-limiting at runaway tip-speed ratio. Toggleable feathering brake locks/releases the rotor.
6. **Winch Drum (`Winch { radius, max_rope }`):** Mounted on a shaft with a toggleable ratchet brake (`Element::Clutch` to `HOUSING`). Winds/unwinds rope (`ΔL = -Δθ · r`) hooked to any rigid body: applies unilateral spring-damper tension `+T` to the hoisted body, `-T` reaction to the host structure (so under-braced cranes sag or break under FEA), and load torque `-T · r` to the shaft.
7. **Cam & Trip Hammer (`Cam { lift, hammer_mass, arm_len }`):** Rotating cam lifts a weighted hammer against gravity (`τ_load = m g · arm_len · lift_rate`) and releases it once per revolution, delivering a downward strike impulse (`m · √(2 g h)`) to any body below the hammer head.
8. **Driven Saw Blade (`Saw { radius }`):** Spinning circular saw on a shaft; above cutting speed (`ω > 8 rad/s`), applies real cutting torque while sawing timber bodies touching its cutting plane.

### 2. P4 topology & `creeer_mech` island solver

- Connected components of shafts (via coaxial couplings, auto-meshed gears, and belts) partition into independent `creeer_mech::Drivetrain` islands.
- Topology is rebuilt **only when edited** (`dirty` flag), preserving shaft angular speeds and angles across edits. Steady-state ticks run zero topology work and step each island deterministically at `60 Hz` (`DT = 1/60 s`).
- Each tick applies `drivetrain.reaction()` (housing reaction torque) plus winch rope reaction, wind axial thrust, and cam reaction back into `ServerWorld`'s physics bodies.

### 3. Protocol, visuals, and controls

- Protocol bumped to `PROTOCOL_VERSION = 35` with `Command::{MountMech, LinkBelt, HookWinch, CrankMech, ToggleMechBrake, RemoveMech}` and `ServerMessage::Mech(MechNetState)` (sent only when mechanical parts exist).
- Client renders every primitive in 3D using `DemoMeshes` + `DebugLines` (spinning shafts, toothed gear rims, spoked pulleys, pitched windmill sails, cranks, coiled winch drums + taut ropes, rising/dropping trip hammers, spinning saw discs, and belts highlighted orange while slipping) with smooth client-side angle extrapolation.
- **`Tab`** (`Action::MechPalette`) toggles the Mechanical Parts palette (German-QWERTZ friendly, zero clash). Left Click mounts (with live 3D alignment and gear-mesh snap highlight) or interacts with bare hands (hold to crank, tap winch for brake, tap blades to feather); **`U`** removes aimed parts.
- Bridge site starts with a gentle `6 m/s` breeze (adjustable in `F3` Planet debug window) and ships a starter `"Windmill & Winch"` 2D Folio alongside `"Footbridge"`.

## Validation

- Unit tests in `creeer_sim::mech_world`: gear ratio & torque multiplication, belt slip under overload, blade-element wind equilibrium & thrust, winch hoisting a mass with host reaction & ratchet brake hold, cam trip-hammer drop impulse, and P4 topology edit preserving angular velocity.
- Protocol encode/decode round-trip tests in `creeer_net`.
- `cargo xtask fast` green (`≤ 400` lines/file, `fmt`, `clippy -D warnings`, release tests) + `cargo test -p creeer_client --release`.
- Interactive `--bridge` playtest: build a timber post/A-frame, bolt wind blades or hand crank + gears/belt + winch drum, hoist a granite block, and watch real torque, slip, and frame loads.

## Limits

- Mechanical assemblies are not yet persisted inside `.creeer` save files (added alongside G3.2 persistence).
- Water-wheel current uses ocean immersion depth; flowing rivers/channels arrive with terrain hydrology later.
- Survival item crafting of metal gears/bearings connects in G3.2 (physical smelting & casting).

## Addendum 2026-12-11: bug-hunt fixes (docs/audits/bug-hunt/mech.md)

Fourteen findings were verified against this design; thirteen were fixed on
`agent/fix-mech` (one, #11, was WRONG). The changes below amend §2's "rebuilt only
when edited" and the save limits; everything else stands.

- **Topology follows hosts (was: edited only).** Each island stamps its member
  poses at rebuild; a host drifting relative to its mates (or a lone axle moving
  at all) forces rediscovery that tick. Rediscovery compares grid neighbours
  (4.2 m cells, above every coupling's reach), not all pairs — the parked-island
  grid in `sim::lod` is the in-repo precedent, followed here.
- **Drivetrain state is kept.** Elements are keyed stably (shaft/gear by axle
  pair, belt by link, bearing/brake by axle); twist, grip, carried torque and
  flow survive rebuilds and are saved trailing the `MECH` section (save v22), so
  a loaded world steps bit-identically. Each belt record also keeps its loop
  length: a span that no longer fits the loop drives nothing.
- **Hosts are joints, not frames.** `MountHost::Entity(entity, node)`: the mount
  tracks its structure node as the body bends, reactions load the joint nearest
  their point, and a cross-host island splits its housing reaction per axle
  (`Drivetrain::reaction_on`: bearing/brake/motor/gyro shares per part).
- **Boundaries validate.** Degenerate specs (zero teeth, negative radii/lengths)
  are refused at command, attach and restore alike; crank engagements are
  validated and end with their player; a winch whose load is absent freezes its
  rope and locks its drum; the transition to an empty machine rides the reliable
  channel (the per-tick stream stays unreliable).
- **Strikes book at total mass.** A cam blow's momentum enters at the struck
  body's total mass (KE gain exactly ½J²/M), and probes report total mass.

### Prior work

- Capstan capacity is Euler–Eytelwein's with ΔT radius-independent given T₀ — the
  torque limit acts on the pulley the element names (textbook belt-drive law; the
  earlier min-radius form was wrong on the driver side).
- Neighbour-bucketed rediscovery follows the parked-island grid already in
  `crates/creeer_sim/src/lod.rs` (same cell-neighbourhood argument).
- Per-part reaction shares decompose `book::finish`'s existing term loop — no new
  solver path; gear/belt/shaft terms between parts are internal and reach a mount
  only through that part's housing elements.
- The reliable-for-one-shot pattern matches the session's existing reliable
  outbox for spawns (renet retransmits reliable messages until acked); the
  unreliable snapshot stream is unchanged where it self-heals.

### Measured and rejected

| Experiment | Outcome |
|---|---|
| Fake 4000 N·m cycle brake (pre-fix) as a jam proof: `three_gear_loop_jams` at ~12000 N·m input with the brake patch restored | Test still passed — a stuck clutch reads as jammed through the redundant multipliers, so the triangle test cannot discriminate. Kept as the jam-outcome test; `four_gear_loop_rotates` at the same input is the discriminator (locks solid, speeds ~1e-13, with the brake patch; rotates with real gears). |
| Per-node reaction charging *all* element terms to each node's frame | Both frames of a belted pair netted to zero (belt torque and crank-stator torque cancelling on one side, brake torque on the other) — physically the mount-load path. Restricted shares to housing-mounted elements (bearing, brake, motor, gyro). |
| Winch test with a fixed probe load | Drum stalls at torque equilibrium (rope stretch vs crank stall), winding only 4 cm — the probe must ride the rope (hoisted load) for a wind-in precondition; test fixed accordingly, assertions unchanged in spirit. |

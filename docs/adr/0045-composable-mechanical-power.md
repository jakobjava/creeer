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

## Addendum 2026-12-13: rotor flow samples, float and pocket laws (g3-rotor-flow)

Source: `docs/research/g3-sawmill.md` §3.3C/S4 and `docs/plans/g3-trees-later.md`
(`g3-rotor-flow`, open question Q4 answered with the plan's recommendation:
provider interface + flume link sample + surveyed-stream slot, catchment
discharge deferred). This addendum amends Decision §1.5 ("Wind / Water
Blades") and deletes the Limits bullet "Water-wheel current uses ocean
immersion depth; flowing rivers/channels arrive with terrain hydrology
later" — the sea-radius hack is gone.

### Prior work

| Source | What it does | For Creëer |
|---|---|---|
| Overshot-wheel theory (Reynolds 1979/1983; Nuernbergk 2025, via the sawmill research §1.7/§2) | Bucket torque from retained-water weight with spill/friction losses; η to ≈0.85 for a good wheel, optimum near rim speed 1–1.5 m/s at this size | Taken as the model shape: fill/spill gravity torque `τ(θ)=Σ mᵢ·g·armᵢ` so efficiency emerges from pocket geometry, discharge and head — never an assumed η |
| Poncelet undershot theory (research §1.7) | Flat-float power peaks at float speed ≈ stream/3; plain floats are drag paddles | Taken: float law is flat-plate drag (`½ρCdA|vₙ|vₙ`, Cd≈1.28) on immersed paddles, swept in tests against the flutter-wheel example |
| This repo's pipe turbines (F6.8, ADR-0016; `creeer_fluids::pipes::turbine_curve`, `sim::hydro`) | Euler runner torque `T=ρQ(aQ−r²ω)`, joule-exact against the drivetrain ledger | Taken for the enclosed-runner path, which already exists outside `mech_world`. A flume feeding a pocket wheel samples the same link's discharge/head/density (`flume_flow_sample`); the joule-exact Euler hookup into a `MechWorld` island is deferred (Limits) |
| This repo's blade-element sails (ADR-0045 §1.5) | 3-station flat-plate Cl/Cd, natural runaway | Unchanged for sails; now fed per-rotor sampled `(velocity, density)` instead of global wind × sea hack |

### Decision

- **Flow is a per-rotor sample, supplied each tick.** `StepContext` loses
  `wind`/`air_density`/`sea_radius` and gains `rotor_flow: Vec<RotorFlow>`
  (`part, velocity m/s, density kg/m³, discharge m³/s, head m, immersion m`).
  A rotor with no sample (or a non-finite one) is in still fluid: no torque.
  The server builder (`world/mech.rs::rotor_flow_samples`) samples the sky
  wind/air density at each rotor in air, and still ocean water (zero
  velocity, ocean density, depth over the wheel) below the sea surface.
- **`Blades` gains `rotor: RotorGeom::{Sail, Float, Pocket{…}}`** (built
  geometry data; pocket count, per-pocket volume m³, spill arc rad).
  Sails keep the blade-element law on the sampled flow; floats take drag on
  immersed radial paddles (stream across the wheel, immersion = stream
  depth at the wheel).
- **Pocket (overshot) law is stateless fill/spill gravity torque**
  (`mech_world/rotor.rs::pocket_wheel_torque`): delivery at the headrace
  level crossing on the descending side, fill over one pocket spacing
  capturing `min(Q·2π/(N|ω|), Vp)` at Froude-scaled capture (below), retained
  until the tailwater, draining over `max(spill, |ω|·t)` with
  `t=√(2·depth/(g−ω²R))`, weighted by the emerged fraction below the
  tailwater, minus the exit kinetic-energy flux `½ṁ(ωR)²` spent in the
  tailrace. Captured discharge never exceeds the delivered `Q` and each
  kilogramme falls at most the head, so mean shaft power at any speed is
  at most `ρgQH` (swept in tests; the bound is a revolution mean — the
  instantaneous torque ripples as pockets pass).
- **Save v27**: each `MECH` `Blades` kind trails its rotor geometry; older
  rotors decode as sails (the only kind that existed). Fixture references
  renewed after verifying every fixture and its reference decode to
  identical saves under the new code.

### Measured and rejected

| Experiment | Outcome |
|---|---|
| Mean-power bound asserted at a single shaft angle (flume test, first draft) | Spurious 0.3% "violation" (21.6 kW vs 21.5 kW bound at ω=3.4): the ρgQH bound is a revolution mean; instantaneous pocket torque ripples above it. Test fixed to angle-average; law unchanged. |
| Fill ramp *before* the delivery point (first draft) | Water appeared in pockets above the headrace surface, breaking the ρgQH bound by 4 W in 8826 W at ω=3.7 (measured). Rejected: pockets fill over the spacing *after* the delivery crossing, so no parcel appears above the headrace level. |
| No exit loss, no centrifugal terms (first draft) | Unloaded pocket wheel settled at ω=3.68 rad/s (rim 7.4 m/s, ~5× design) measured in the mounted test — torque-balance runaway far past any real overshot wheel's. Added, in order: exit kinetic-energy flux `½ṁu²` (water leaves at rim speed), centrifugal drain time `√(2h/(g−ω²R))`, and Froude capture at the lip falling to zero at `ω²R=g`. Settled runaway now at the spill-limited boundary (~2.2 rad/s for the Ø4 m example). |
| Undershot flutter example against the research's η≈0.35 (330 W) | Flat radial paddles cannot reach it: flat-plate drag theory caps a bottom paddle at `½ρCdA(v−u)²u`, ≈176 W instantaneous at u=v/3 for the §1.7 patch, and arc-averaging over immersion brings the mean to the low hundreds of watts (measured in band 40 W–kinetic-flux in tests). 330 W assumes Poncelet-curved floats; recorded as the model's honest number for the built shape (flat floats), not chased by inflating Cd. |

### Limits (deferred, stated)

- **Open-stream velocity**: no river/stream flow field exists in terrain or
  sea to survey (verified by grep: no river, stream or current model), so
  the server builder supplies wind and still-sea samples only. The
  `RotorFlow` slot (velocity/discharge/head/immersion) is the interface a
  future channel survey fills; catchment discharge stays deferred per Q4.
  No velocity is invented.
- **Flume joule-exactness**: no pipe network is stepped in the player loop
  (verified: no `creeer_fluids` pipes in `creeer_server`), and `MechWorld`
  islands expose no drivetrain nodes for `hydro::prepare/finish` to couple
  to. `flume_flow_sample` derives an honest `(Q, H, ρ)` sample from a
  stepped link today; joule-for-joule closure against `turbine_work`
  lands with the leat-as-built-matter work. Proposed
  `docs/future-improvements.md` row (copied by the lead at merge): "Flume
  link into MechWorld: step a pipe network in the server loop and couple
  turbine/pocket samples joule-exactly; open-stream velocity/catchment
  from a terrain channel survey."
- **Wire/UI**: `MechSpec` is unchanged this branch (protocol stays 51);
  the palette mounts sails and float/pocket geometry rides the
  face-mesh-bump fold the plan allows. Pocket wheels are sim-proven and
  save-carried but not yet palette-placeable or drawn as pockets
  (client draw is the gear-draw/face-mesh tasks' files).
- **Capture linearisation**: lip capture falls linearly to zero at Froude
  1; the threshold is first-principles (`ω²R=g` at the mouth), the linear
  form is a stated model, not a measurement.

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

## Addendum 2026-12-13: prismatic parts and the crank-slider element (`g3-crank-slider`, solver only)

Branch `agent/g3-crank-slider` (plan `docs/plans/g3-trees-later.md` §3
`g3-crank-slider`, research `docs/research/g3-sawmill.md` §1.5/§3.3A/S1).
Solver-internal only: no mounting, save or protocol change (those are
`g3-gate-mount`). What landed in `creeer_mech`:

- **Generalised parts.** A part is rotary (angle rad, ω rad/s, N·m, kg·m²)
  or prismatic (`PartKind::Prismatic`: translation m along its axis, m/s, N,
  kg), with one generalised place `coord` integrated every step (trapezoid
  on speeds — every part now tracks its place; before, only speeds existed).
  Housing torque/momentum exclude prismatic parts: their housing effort is a
  force, not a torque, and stays out of `reaction()` (see Limits).
- **`Element::CrankSlider { a, b, crank_radius, pitman_len }`** (`crank.rs`
  formulas): slider place x(θ) = r·cosθ + √(L² − r²sin²θ) (m from the crank
  centre), θ from the top-dead-centre line; dx/dθ =
  −r·sinθ·(1 + r·cosθ/√(L² − r²sin²θ)) (m/rad), zero at both dead centres.
  `add()` refuses pitman ≤ crank radius and wrong part kinds. The slider's
  `coord` is projected onto x(θ_new) each step, so what is placed is what
  the constraint solves (research §3.3A, LAWS 4).
- **The row.** −(dx/dθ)·ω_a + v_b, torques (−λ·dx/dθ on the crank, +λ on
  the slider; λ = pitman force in N) — virtual work, dead centres regular
  (no division by dx/dθ anywhere). Evaluated as a *midpoint* velocity row
  −J·ω_new + v_new = J·ω_old − v_old with J at the predicted midpoint angle
  θ_old + ½h·ω_old, so the midpoint speeds satisfy v = J·ω exactly and the
  pair books no work (the existing midpoint booking, `step.rs`/`book.rs`).
  A step whose midpoint solution leaves the slider off the end-of-step
  curve by more than the midpoint rule's O(h²) endpoint error (a locked or
  just-braked crank meeting a moving slider — where the midpoint row would
  bounce the slider back through the crank) latches that element onto the
  plain backward-Euler row for the rest of the step: the slider stops, its
  kinetic energy booked as the element's loss/heat. Places advance by the
  same trapezoid. `carried()` reports the crank torque λ·dx/dθ (0 at a dead
  centre, where the pitman force itself is finite — it is
  carried/(dx/dθ) away from dead centre).

Tests (`crank_tests.rs`, all against closed forms written out in the test):
displacement to 1e-12 m over a revolution landing exactly on both dead
centres, stroke exactly 2r at L/r = 5.5, 5, 4/3; force reflection
τ = F·dx/dθ to 1e-9 relative at 30°/90°/150° and 0 at dead centre; 10 s of
free reciprocation (45 kg gate, 11 kg·m² flywheel, 100 rpm, ≈32 dead-centre
crossings) gains no energy in any step and conserves kinetic energy to
<1e-6 relative; a locked rotor stops a 3 m/s slider in one step, booking its
202.5 J as heat. All 19 `creeer_mech` tests pass (13 pre-existing unchanged).

### Prior work

- Slider-crank kinematics and the mill numbers (r = 0.22 m, L = 1.2 m, 100 rpm,
  45 kg gate, ≈11 kg·m² flywheel for δ ≈ 0.1): `docs/research/g3-sawmill.md`
  §1.5 from the Ledyard operating mill; the element is its §3.3A reduced form.
- The F6 drivetrain's own pattern: rigid constraints as multipliers, losses
  booked at midpoint speeds (`step.rs`/`book.rs` header identities). The
  midpoint row is that booking taken seriously for a nonlinear constraint:
  for the linear elements the endpoint and midpoint rows coincide, which is
  why no other element needed the right-hand side.
- Games survey (Create's shaft networks, Besiege/KSP mountable rotors,
  Stormworks pistons): `docs/research/g3-sawmill.md` §2. Taken: composable
  power paths and mountable matter. Refused: stress-unit/RPM abstractions
  and rate-based conversion — this element converts rotation to translation
  by constraint alone, with no rate setting anywhere.
- Index-1 DAE practice (midpoint/trapezoid with a backward-Euler impact
  step): symmetric schemes conserve energy but reflect impacts; the latch
  below is that standard split, sized from the scheme's own O(h²) error
  bound (`step.rs::latch_fallback`), not a tuned threshold.

### Measured and rejected

All drift numbers from a standalone 1-DOF elimination prototype of the same
equations (crank I, slider m, r = 0.22 m, L = 1.2 m, ω₀ = 10.5 rad/s, 10 s),
cross-checked by the Rust tests above. "BE" = endpoint velocity row
v_new = J·ω_new; "midpoint" = the shipped row.

| Experiment | Outcome |
|---|---|
| BE row, J at step start / predicted midpoint / fully implicit J(θ_new) / secant Δx/Δθ (four placements) | Never gains energy (per-step KE ratio ≤ 1 by Cauchy–Schwarz) in any placement — but dissipates secularly: I = 11 kg·m², m = 45 kg loses 62% of KE in 10 s at the 60 Hz tick, 8.8% at h = 1e-3 (I = 2: 84–90% / 24–35%). Placements differ by <0.1% of KE end-value: J placement is not the lever, the rectangle place update is. Rejected as the primary row (≈37 W of phantom load at the rated machine); kept only as the impact fallback, where its dissipation is the physics. |
| Pure midpoint row, no fallback | KE drift ≈1e-11 J over 10 s at h = 1/60, 1e-3, 1e-4 (exact, as derived) and endpoint curve error ≤1e-2 m/s at 60 Hz falling ∝h². But a locked crank bounces the slider: v = +3 → −3 → +3 m/s step after step, position frozen — and a brake engaging mid-stroke would bounce the gate instead of stopping it. Rejected alone; ships with the BE latch (3 m/s impact stops in one step, 202.5 J booked as heat, `locked_rotor_blocks_the_slider`). |
| Fully implicit J (fixed-point iteration on ω_new within the step) | No measurable gain over the explicit midpoint predictor: the midpoint row books no work for *any* J (row and torques share it), and the predictor's angle is O(h²) from the true midpoint (θ_end over 10 s agrees to 3e-2 rad at 60 Hz, 4e-4 at 1e-3, between the two). Rejected: extra refactorisations per round for nothing. |
| Physical pitman body + pin joints instead of a reduced element (research §3.3A spike) | Not spiked in this branch: the plan's task boundary is the solver element (S1); the spike belongs to `g3-gate-mount`, where the pitman is first drawn pin-to-pin. Recorded as that branch's decision (open question Q5 there), not prejudged here. |

### Limits (deferrals proposed for `docs/future-improvements.md`)

- `reaction()` stays torque-only: a crank drive's guide/pitman force on the
  housing is not reported (readable today only as carried/(dx/dθ), singular
  at dead centres). `g3-gate-mount` must give prismatic housing forces a
  home (force vector beside the torque) before a gate frame can feel them.
- A crank island refactorises every step (its Jacobian turns with θ, and the
  factorisation key now includes it). Island matrices are small (a handful
  of parts), so this is O(1) elements at a constant factor — but a scene
  with many crank islands at 60 Hz has not been measured; `g3-gate-mount`'s
  bench must.
- Impacts slower than the latch tolerance (16× the O(h²) bound; ≈0.11 m/s
  for the rated gate at 60 Hz) bounce elastically instead of stopping:
  ≤0.3 J for a 45 kg gate, and the next consistent step absorbs the state.
- `coord` is unwrapped: a crank at 100 rpm accumulates ≈5e8 rad/year, where
  f64 place resolution reaches ≈1e-7 rad. Wrap on rebuild (with the saved
  angle, in `g3-gate-mount`'s persist) if a forever-running mill matters.
- Two crank elements on one slider: the later projection wins silently.
  Discovery (`g3-gate-mount`) must emit at most one per slider.
- `response()` predicts with the midpoint row: on a crank part its
  end-speed semantics differ from a pure-BE machine's. No electric machine
  drives a crank part today; revisit if one does.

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
- **Save v28** (renumbered from the branch's v27 at merge, above the metal
  pool's v27; the rotor gate is `>= 28`, the pool's stays `>= 27`): each
  `MECH` `Blades` kind trails its rotor geometry; older rotors decode as
  sails (the only kind that existed). Fixture references renewed after
  verifying every fixture and its reference decode to identical saves
  under the new code.
## Addendum 2026-12-13: crank pin + built frame as mounted matter (`g3-gate-mount`)

Branch `agent/g3-gate-mount` (plan `docs/plans/g3-trees-later.md` §3
`g3-gate-mount`, research `docs/research/g3-sawmill.md` S2/§3.3A, open
question Q5). The crank-slider element above is now mounted matter:
a crank pin on a shaft reciprocates a built frame on its prismatic node,
and the edge exists only while the mounting datum fits. Save **v29**,
protocol **53** (entered as v27/protocol 52 on the branch — one bump there:
`MechKind` tags 8/9 in `MECH`, renumbered at merge above the pool's v27/
protocol 52 and rotor flow's v28;
element tag 5, `MechSpec::CrankPin`/`Slider`, `MechCommand::MountSlider`,
replicated `MechPitmanView` pairs; fixtures renewed — every older
decoded reference changed by the version-stamp byte only, verified).

- **`MechKind::CrankPin { offset }`** (m): a pin point on a shaft, pure
  geometry (its inertia is a steel pin + web at the offset). Attaches via
  the existing `attach_to_axle` path.
- **`MechKind::Slider { mass, pitman_len }`**: the prismatic node, mounted
  on a host frame by the new `mount_slider` (`MechCommand::MountSlider`):
  `local_pos` is the slider pin's datum point at mid-stroke, `local_axis`
  the guide direction, `mass` (kg) the riding frame, `pitman_len` (m) the
  built pitman's pin-to-pin datum. It defines its own drivetrain node
  (`dt.slider`) like an axle defines a rotary one, with the usual bearing
  (guide friction) and brake elements. The frame itself stays ordinary
  built matter — there is no gate kind (ADR-0046).
- **Discovery** (topology rebuild only — mount/edit/host-move dirty
  pattern, steady tick does no search): a pin + slider pair becomes
  `Element::CrankSlider{a: crank axle, b: slider, r: pin offset, L:
  pitman datum}` when the guide is perpendicular to the shaft
  (|s·a| ≤ 0.1), the datum point lies within 0.08 m of the pin plane, the
  guide line passes within 0.08 m of the crank centre, and the
  centre-to-datum distance along the guide matches the pitman datum
  within 0.08 m (research S2's ±0.08 m, gear-mesh-like). **At most one
  drive per slider**: two pins in reach refuse the slider entirely
  (carried crank-slider review minor — no silent last-wins projection).
  Hosts are stamped per island as before, so carrying the frame out of
  tolerance re-discovers on the next tick and the edge dissolves that
  tick: no ghost drive through air (`pin_out_of_reach_stops_the_gate`).
- **State**: the crank angle is saved state (`MechPart.angle`, wrapped to
  [0, 2π) in the drivetrain itself at write-back — the unwrapped-`coord`
  deferral above, answered); the slider's translation is derived,
  `u = x(θ) − L`, re-seeded from the saved angle on every rebuild.
  A slider saved mid-stroke therefore restores bit-for-bit
  (`mid_stroke_save_round_trip_is_bit_exact`: angle/speed/torque bits
  equal for 240 ticks after restore). A free slider (no edge) keeps its
  saved translation and speed and decays under guide friction alone.
- **Client**: pitmans are replicated as `(pin, slider)` pairs and drawn
  pin-to-pin from the solved pin points (`pitman_points`: pin at
  centre + r·(cosθ·s + sinθ·(a×s)), eye at datum + s·u) — the measured
  pin-to-pin distance is the datum length at every angle (tested).
  The pair vanishes with the edge; unpaired pins/sliders draw their own
  web/eye from their replicated angle/translation.
- **Carried minors from the crank-slider merge**, each pinned in-tree:
  production-tick (h = 1/60) energy/latch leg (`production_tick_...`:
  10 s, rated machine, no energy gain in any step, element heat at
  rounding level — the latch never fires on smooth motion at the game
  tick); direct slider-speed = dx/dθ·ω in motion
  (`slider_speed_is_jacobian...`: worst midpoint error 2.0e-3 m/s,
  worst end-speed error 2.4e-2 m/s at h = 1/60); discovery ≤1
  CrankSlider per slider (above).

### Prior work

- Slider-crank kinematics, the Ledyard mill numbers (r = 0.22 m, L = 1.2 m,
  100 spm, 45 kg gate) and the belt-length precedent (a loop fixed at
  link time drives nothing once its span no longer fits — the same
  "datum or nothing" shape): `docs/research/g3-sawmill.md` §1.5–1.6, §3.3A, S2.
- Gear-mesh discovery in this crate (centre distance ± tolerance, rebuild
  on host move, neighbour bucketing): the datum check mirrors it exactly,
  including its 27-cell grid (crank reach follows each slider's pitman).
- Games survey (Create auto-mesh discovery, Besiege/KSP mountable rotors):
  research §2. Taken: composed power paths discovered from placed
  geometry. Refused: any placed "gate" block or pitman recipe item.

### Measured and rejected

| Experiment | Outcome |
|---|---|
| Mean-power bound asserted at a single shaft angle (flume test, first draft) | Spurious 0.3% "violation" (21.6 kW vs 21.5 kW bound at ω=3.4): the ρgQH bound is a revolution mean; instantaneous pocket torque ripples above it. Test fixed to angle-average; law unchanged. |
| Fill ramp *before* the delivery point (first draft) | Water appeared in pockets above the headrace surface, breaking the ρgQH bound by 4 W in 8826 W at ω=3.7 (measured). Rejected: pockets fill over the spacing *after* the delivery crossing, so no parcel appears above the headrace level. |
| No exit loss, no centrifugal terms (first draft) | Unloaded pocket wheel settled at ω=3.68 rad/s (rim 7.4 m/s, ~5× design) measured in the mounted test — torque-balance runaway far past any real overshot wheel's. Added, in order: exit kinetic-energy flux `½ṁu²` (water leaves at rim speed), centrifugal drain time `√(2h/(g−ω²R))`, and Froude capture at the lip falling to zero at `ω²R=g`. Settled runaway now at the spill-limited boundary (~2.2 rad/s for the Ø4 m example). |
| Undershot flutter example against the research's η≈0.35 (330 W) | Flat radial paddles cannot reach it: flat-plate drag theory caps a bottom paddle at `½ρCdA(v−u)²u`, ≈176 W instantaneous at u=v/3 for the §1.7 patch, and arc-averaging over immersion brings the mean to the low hundreds of watts (measured in band 40 W–kinetic-flux in tests). 330 W assumes Poncelet-curved floats; recorded as the model's honest number for the built shape (flat floats), not chased by inflating Cd. |

| Physical pitman body + pin joints instead of the reduced element (research §3.3A/Q5 spike) | **Not spiked as a physics body in this branch**: the task's file scope is the mounting/protocol slice (physics joint work lives outside it), so the spike gate could not be run honestly here. The reduced element ships (as the crank-slider addendum above already anticipated): measured at the production tick it gains no energy, latches only on genuine nonsmooth events (guide stick at dead centres, ≤0.18 m/s identity error for a few steps), steps bit-exactly across save/restore, and costs nothing measurable in the steady tick (worst 1.9 µs on the gate rig, zero island rebuilds in 600 steady ticks). The pitman is drawn pin-to-pin from solved points either way (LAWS 4). Recorded as a deferral below, not prejudged. |
| End-speed identity v = J(θ)·ω asserted at MechWorld level | Rejected as a mounted-level pin: through each dead-centre crossing the guide bearing's stick/slip takes the BACKWARD-Euler latch for ~6 steps (0.13–0.18 m/s identity error vs a 0.12 m/s smooth bound; ≤0.06 m/s outside |J| < 0.2). The identity is pinned where it is exact — creeer_mech's friction-free rig (worst midpoint 2.0e-3 m/s). The place identity u = x(θ) − L is exact on every MechWorld step including latched ones (deviation 0.0 measured), and is the mounted pin instead. |
| Deriving pitman length from placed geometry at discovery (no datum field) | Rejected: the pin-to-datum distance varies with θ by ±r through a revolution, so no rotation-invariant datum exists to read; the built pitman's length is mounting data on the slider, checked against placement within tolerance — the belt loop's shape. |
| Two pins in reach driving one slider (first candidate wins) | Rejected: the solver's place projection is last-wins per element order, so "first" would be an accident of build order. Discovery refuses ambiguous sliders outright (tested: shaft turns, frame never moves, `crank_drives` empty). |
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
- **Wire/UI**: `MechSpec` is unchanged this branch (protocol unchanged by
  this branch; 52 on g3 from the pool at merge, 53 after the
  g3-gate-mount seam below);
  the palette mounts sails and float/pocket geometry rides the
  face-mesh-bump fold the plan allows. Pocket wheels are sim-proven and
  save-carried but not yet palette-placeable or drawn as pockets
  (client draw is the gear-draw/face-mesh tasks' files).
- **Capture linearisation**: lip capture falls linearly to zero at Froude
  1; the threshold is first-principles (`ω²R=g` at the mouth), the linear
  form is a stated model, not a measurement.

### Limits (deferrals proposed for `docs/future-improvements.md`)

- Physical pitman body with pin joints (eye play, timber flexure, a
  pitman that can break) — spike deferred per the table above; the
  reduced element's grip is perfect until its datum leaves tolerance.
- Guide side-force reaction on the frame host is not reported: the
  crank-side housing torque is (existing `reaction_on` path for rotary
  nodes); the pitman force λ·sinφ into the gate frame awaits the
  prismatic housing-force home noted in the crank-slider addendum.
- A free slider has no travel end-stops: carried off its guides it keeps
  its momentum under bearing friction alone (its datum point is its
  host's; only the solver translation grows).
- No client palette entry mounts a pin/slider yet (server command +
  `MountSlider` exist; the mech panel wiring is a follow-up beside
  `g3-bench-mill`'s folio).
- Re-engagement onto a turning shaft snaps the slider's place onto
  x(θ) at rebuild (its speed is kept as saved; the solver's latch books
  the engagement impact) — a pitman eye being slipped onto a moving pin
  is, in truth, also an impact.

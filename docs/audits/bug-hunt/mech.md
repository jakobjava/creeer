# Bug hunt — mech (creeer_mech solver, sim::mech_world, mech placing/linking, MECH save)

Scope read fully: `crates/creeer_mech/src/{lib,drivetrain,elements,solve,step,grip,book,dense,tests,gear_tests}.rs`;
`crates/creeer_sim/src/mech_world/{mod,types,solver,topology,work,persist,tests,tests_persist}.rs`;
`crates/creeer_server/src/world/{mech,mech_saw,mech_showcase,mech_tests,mech_saw_tests,step,persist,regions,commands}.rs`;
`crates/creeer_sim/src/save/mech.rs`, `save.rs` (MECH wiring), `save/mech_tests.rs`;
net `message/mech{,_codec}.rs` for spec/command validation reachability.
Checked against `docs/audits/*`, `docs/future-improvements.md`, ADR-0012/0045/0049 and LAWS.md.
Known/deferred items deliberately **not** repeated: powered-saw raw plane cut and the cam's
magic hardness/15 kg (ARCH §5 W3-6 deletes them), disc-box √2 overreach (future:130),
invented primitive densities (LAWS 2, quality-map), generic "no reach/creative gating on
`apply_mech`" (g3-architecture-audit), shaft-damping-as-heat (future:128).

14 findings, most severe first.

---

## 1. Parking a host entity silently deletes its whole machine — wrong physics, high

- Where: `crates/creeer_server/src/world/mech.rs:201-202` (`retain_hosts` over live
  `self.ids` only); `crates/creeer_sim/src/mech_world/solver.rs:262-274`;
  `crates/creeer_server/src/world/regions.rs:84-118` (parking removes bodies from `ids`).
- Failure: mount an axle + winch on a timber frame (`MountHost::Entity`), walk >3 km away
  (`lod::PARK`, `crates/creeer_sim/src/lod.rs:24`). The frame's resting island parks, so its
  id leaves `ids`; the very next tick `retain_hosts` treats it as destroyed and removes the
  axle, all its children and their belts. Return home: frame intact, machine gone, no reset
  of anything in the player's hands. Should: parked is temporarily absent, not destroyed
  (`ServerWorld::is_parked`, regions.rs:129-131, already distinguishes this).
- Fix sketch: retain a part when its host is live **or parked/returning**; skip stepping
  islands whose hosts are all parked instead of deleting them.
- Test: `mech_parts_survive_host_parking` — park the host island, tick 10×, assert part/belt
  counts and revision unchanged; unpark, step, assert the winch still hoists.

## 2. Degenerate mech specs (and restored saves) poison the island with inf/NaN or panic — crash, medium

- Where: `attach_to_axle` validates almost nothing (`solver.rs:97-153`: only saw kerf and
  `along` are clamped); gear ratio `−ta/tb.max(1)` (`topology.rs:187`) is 0 when the
  lower-id gear has `teeth = 0`; `elements.rs:62` then computes `through/ratio = inf` in the
  rigid torque terms; `save::mech::get_kind` (`save/mech.rs:94-131`) and
  `MechWorld::restore` (`persist.rs:25-42`) accept any finite values with no range checks.
- Failure scenarios (all reachable by a crafted `Command::Mech` — the net codec only checks
  finiteness, `mech_codec.rs:62-101`):
  (a) Gear{teeth:0} meshing a cranked gear: while `Free` it is harmless, but once the other
  shaft moves it crosses into `Meshed`, the assemble writes ±inf into the multiplier column,
  the Schur complement goes NaN and `book::finish` writes NaN speeds. NaN speeds are then
  written by the MECH save (`w.f64`, unchecked) and rejected by `Reader::finite()` on load:
  the save becomes unloadable and the live world is poisoned.
  (b) Pulley{radius<0}: `belt_capacity` goes negative (`topology.rs:214`), a slipping belt's
  torque then pushes **along** the slip — the ledger books negative dissipation (energy
  created, LAWS 3).
  (c) A restored/save-crafted Axle{length<0}: the next `attach_to_axle` calls
  `along.clamp(-0.5*length, 0.5*length)` with min>max (`solver.rs:119`) — `f64::clamp` panics.
- Fix sketch: one validation/clamp helper applied in `attach_to_axle`, `mount_axle` paths and
  `restore` (teeth ≥ 1, radii/lengths finite and in sane ranges, pretension/mu re-clamped,
  ids nonzero/unique, axle refs exist and are axles); reject the rest.
- Test: `degenerate_mech_specs_are_refused` — attach Gear{teeth:0} against a meshing,
  cranked gear and step 10×: assert attach refused (or ratio never 0) and every speed finite;
  restore Axle{length:-1} then attach: assert no panic. Negative-radius pulley: assert refused
  and belt dissipation ≥ 0 over 60 steps.

## 3. Islands freeze their topology, node axes and host at rebuild time; multi-host islands react on one host only — wrong physics, high

- Where: rebuild only when `dirty`   (`solver.rs:283-286`, set by edits/restores only);
  node axis captured once (`topology.rs:245` `dt.part(j, p.world_axis)`); edges derived from
  world positions at that moment (`topology.rs:120-224`); island host = first Entity found
  (`topology.rs:237-241`); spin and reaction emitted only for that host (`solver.rs:321-342`).
- Failure: (a) An axle on a loose/moving body belted to a world axle: the body topples or is
  carried metres away and rotates 90°, but the belt keeps transmitting at the stale ratio
  about the stale axes, through empty air. (b) Conversely, moving a host **into** gear-mesh
  position never couples the gears until an unrelated edit sets `dirty`. (c) A belt joining
  axles on two different entity frames (or world + entity): the whole housing reaction and
  gyroscopic spin go to the first entity frame; the other mount feels no torque at all, so
  load paths and structural failure are wrong on one side.
- Fix sketch: stamp each island with its member hosts' poses and set `dirty` when a host pose
  changed relative to its island-mates; emit the reaction per axle in its own mount frame
  (restrict cross-host islands to the frames they actually span, or split the reaction by
  element terms per node).
- Test: `belt_stops_transmitting_when_hosts_separate` — belt two entity axles, translate one
  host 2 m, step: assert the driven axle is no longer driven; and
  `gear_mesh_forms_when_hosts_move_into_mesh` — slide a host crate into mesh distance, step,
  assert the output speed = −(ta/tb)·input within tolerance with no mount/unlink in between.

## 4. Everything host-related is rigid to structure node 0 — wrong physics, medium

- Where: mounting converts through node 0 only (`mech.rs:115-120`); `host_pose` returns
  `position[0]`/`orientation[0]` (`mech.rs:274-283`); all reactions are applied as
  `load[0]`/`torque[0]` with the arm measured from `position[0]` (`mech.rs:292-296`).
- Failure: mount an axle on a joint mid-span of a timber structure. As the FEA structure
  bends, that joint moves and rotates relative to node 0, but the axle (and winch drum, gear
  centres, saw disc) tracks the node-0 frame rigidly — it visibly floats off the bent beam,
  gear-mesh distances are computed at the wrong place, and every reaction (wind thrust,
  winch pull, housing torque) loads node 0 instead of the member the machine is bolted to.
  If the structure breaks at that member, the part follows whichever fragment kept node 0, or
  vanishes via `retain_hosts`, instead of staying on its member.
- Fix sketch: store the mount node (nearest structure node at mount time) in `MountHost`,
  pose/reaction lookup per node; `load[node]`/`torque[node]` with the arm from that node.
- Test: `mounted_axle_tracks_its_structure_node` — 6 m beam structure, axle mounted at the
  far joint, load mid-span until it sags >2 cm: assert axle `world_pos` stays within 5 mm of
  its joint's world position, not at the node-0-frame prediction.

## 5. Island rebuild and save/load discard all drivetrain state — desync, high

- Where: `build_island` creates a fresh `Drivetrain` (`topology.rs:232`), so shaft twists
  start at 0 and grips at defaults (`drivetrain.rs:175-188`: gears-with-backlash `Free`,
  belts/clutches `Stuck`); `snapshot` keeps no island state (`persist.rs:12-20`) and
  `restore` clears islands (`persist.rs:40-41`); any topology edit anywhere rebuilds **all**
  islands (`solver.rs:283-286`).
- Failure: a coaxial shaft pair carrying 300 N·m at save (twist 0.05 rad at k=6000,
  ≈7.5 J of strain) reloads with twist 0: the preload torque and its energy vanish, speeds
  jump next tick. A belt slipping at save comes back `Stuck` for a tick; a backlash gear
  meshed on a flank comes back `Free` mid-play and disconnects until it crosses the play
  again. The same happens without any save: mounting any unrelated part rebuilds every island
  and resets the running machines' twists/grips. A loaded world therefore does not step
  bit-for-bit like the saved one (LAWS 10).
- Fix sketch: snapshot per-element twist/grip/flow (rebuild order is deterministic: sorted
  ids, fixed edge order) and restore them into the rebuilt islands; on rebuild, carry state
  over matched by (element kind, axle pair).
- Test: `loaded_island_steps_bit_identically` — coaxial pair under steady torque (twist ≠ 0)
  plus a slipping belt; snapshot/restore; step both worlds 120 ticks; assert speeds, twists
  and grips equal to the last bit (or within 1e-12).

## 6. Belt capacity is computed on the smaller pulley and depends on link click order — wrong physics, high

- Where: `topology.rs:214` — `belt_capacity(belt.pretension, ra.min(rb), PI, belt.mu)`;
  but `Element::Belt` capacity is the torque limit **on node a** (`elements.rs:97-110`,
  `drivetrain.rs:65-66`), and a/b are stored in the order the player clicked them
  (`mech.rs:138-146`, `solver.rs:156-190`).
- Failure: capstan capacity on side a is ΔT·r_a. With r_a=0.24 m, r_b=0.16 m, pretension
  450 N, μ=0.45 (showcase station 1 defaults): code gives 2·450·0.609·0.16 ≈ 87.6 N·m on the
  driver; the physical limit is ΔT·0.24 ≈ 131 N·m. The belt slips at ⅔ of the correct
  torque — and linking the same two pulleys in the opposite click order silently changes
  when it slips.
- Fix sketch: capacity from the a-side radius: `belt_capacity(pretension, ra, PI, mu)`
  (ΔT is radius-independent given T₀; torque scales with the pulley it acts on).
- Test: `belt_slip_threshold_does_not_depend_on_click_order` — 0.24→0.16 m pulleys linked
  both ways; assert both slip at the same driver torque (≈131 N·m at the values above)
  within 1%.

## 7. Crank engagements never expire and are never validated — wrong physics, high

- Where: `mech.rs:159-166` inserts `(crank, dir)` for any id with no existence/kind/reach
  check; the map is cleared only by an explicit stop command from the same player (the only
  two sites touching `cranks` in the server). `gather_work` then applies the torque every
  tick (`work.rs:175-182`).
- Failure: a player starts cranking and disconnects (or a crafted client sends one `Crank`
  for a crank across the planet, then walks away): the server keeps applying up to 40 N·m /
  180 W forever with nobody holding the crank — energy from nothing, and a machine that runs
  unattended. Entries for removed crank parts also accumulate for the session.
- Fix sketch: validate at insert (part exists and is a `Crank`, player within reach);
  clear entries on player removal and on part removal; drop entries whose part vanished.
- Test: `crank_engagement_ends_with_the_player` — start cranking, remove the player entity,
  step 60 ticks: assert the shaft decays under bearing friction alone (speed strictly
  decreasing, no constant-speed plateau) and the crank map is empty.

## 8. Gear cycles are replaced by a fake 4000 N·m brake — wrong physics, medium

- Where: `topology.rs:296-316` — a gear edge joining axles already in the same gear group
  becomes `Element::Clutch{a, HOUSING, BRAKE_CAPACITY}` instead of a gear.
- Failure: (a) Four gears in a square loop have a consistent ratio product and should rotate
  freely; the fourth mesh instead brakes one shaft solid (any torque < 4000 N·m), locking a
  perfectly good loop. (b) A three-gear triangle genuinely jams, but only via the brake:
  above 4000 N·m the "brake" slips and the loop rotates while violating the third mesh
  ratio, dissipating at the fake brake instead of locking. ("Safe handling" per the file
  header, but wrong in both directions.)
- Fix sketch: always add the `Gear` element; the Schur solver already drops dependent rows
  (`solve.rs`, and the jammed two-ratio case passes in `gear_tests.rs`), so consistent cycles
  rotate and inconsistent cycles lock at ω=0 with no brake element.
- Test: `four_gear_loop_rotates` — cranked square loop: assert all speeds nonzero with
  pairwise ratios satisfied to 1e-9; `three_gear_loop_jams` — triangle under >4000 N·m
  input: assert every axle speed stays < 1e-9 (no brake slip-through).

## 9. Belt links accept non-parallel pulleys — wrong physics, medium

- Where: `link_belt` checks only kind and same-axle (`solver.rs:156-190`); the ratio sign is
  `dot >= 0 ? +1 : -1` (`topology.rs:209-213`) with no parallelism test (gears and coaxial
  couplings both require `|dot| ≥ 0.985`, `topology.rs:136,180`).
- Failure: belt a pulley on an east-facing shaft to one on a north-facing shaft (normal
  clicks in the Belt tool, `mech_ui.rs:178-195` — the client checks kind only). The solver
  rigidly ties ω_b = +(r_a/r_b)·ω_a about perpendicular axes: an impossible belt that locks
  the shafts together at a made-up ratio, instead of refusing the link.
- Fix sketch: reject at link time (and skip at rebuild) when `|axis_a · axis_b| < 0.985`.
- Test: `belt_between_perpendicular_pulleys_is_refused` — two pulleys at 90°, `link_belt`
  returns `None`; parallel pair still links.

## 10. Cam strike impulse is applied to structure node 0 scaled by node-0 mass — wrong physics, medium

- Where: `mech.rs:300-312` — `velocity[0] += impulse / masses()[0]`; probes also report
  `masses()[0]` as the body mass (`mech.rs:233`). `Structure::masses()` is per-node
  (`crates/creeer_physics/src/structure/mod.rs:196-199`).
- Failure: exact for one-node rigid bodies (the showcase granite anvil), but strike a built
  FEA structure (hammer over a frame/anvil timber): the whole impulse goes into joint 0's
  velocity divided by joint 0's mass. With node masses ~total/10, joint 0 gets 10× the rigid
  Δv and the step injects ~10× the hammer's kinetic energy into one joint — the energy guard
  then fights a spike the hammer never had. The same node-0 mass feeds winch rope stiffness
  for hooked structures.
- Fix sketch: apply the strike as an impulse/load at the structure node nearest `at`
  (through the reactions path, `mech.rs:286-297`), using total mass only for genuinely
  rigid bodies; report probe mass as `total_mass()` for structures.
- Test: `cam_strike_on_structure_adds_no_energy` — strike a ≥4-node structure with known j:
  assert total KE gain ≤ ½j²/M_total·(1+tol) and no node's |Δv| exceeds 2j/M_total.

## 11. Grip-update noise scale mixes a speed into a torque — wrong physics, medium

- Where: `grip.rs:63` passes `&x[d.parts.len()-1..]` — [last part's speed, rigid-element
  multipliers…] — into `scale()` (`grip.rs:16-23`), which expects per-element carried
  **torques**. The other caller (`step.rs:163`, `forwards`) passes the real `carried` vec.
- Failure: units mismatch. When the last part spins fast (say 100 rad/s) but torques are
  ~0.1 N·m, the "torque scale" becomes ~100, the rounding threshold `noise` inflates ~1000×,
  and real gear/belt power below it is judged `Neutral` (lossless, `through = 1`): the
  efficiency intermittently vanishes and output torque jumps by 1/η for those steps.
  Slipping elements (absent from the slice) conversely understate the scale.
- Fix sketch: build the per-element carried vector exactly as the second loop of `update`
  already does (λ for rigid, `-terms[0].1` for sliding) and pass that to `noise`.
- Test: `flow_noise_uses_torques_not_speeds` — last part free-spinning at 100 rad/s, small
  loaded gear train: assert steady output/input power ratio stays at η within 1e-6 (no
  Neutral steps), where the buggy scale drops the loss.

## 12. A winch keeps winding against a vanished/absent load — wrong physics, medium

- Where: `work.rs:215-265` — `rope_out` is advanced and stored unconditionally; tension is
  only computed if the hooked body is in `ctx.bodies`. Probes contain live, non-player
  bodies only (`mech.rs:217-241`); nothing clears `hooked` when the load is destroyed,
  parked, or the target was a player avatar (accepted by `hook_winch`, `solver.rs:193-216`,
  then silently inert forever).
- Failure: hook a load, it parks (3 km rule) or is destroyed: the drum keeps winding
  `rope_out` to its top/bottom stop with no tension (only the 6 N·m slack drag opposes), the
  client still draws a rope to a ghost entity (`mech_view` `hooked`, `mech.rs:362`), and
  when the load returns the stretch `dist − rope_out` is whatever the blind winding left
  behind — a slack rope or a tension spike that was never cranked in.
- Fix sketch: when the hooked probe is absent, pause `rope_out` (and clear `hooked` if the
  entity no longer exists anywhere, parked included); reject avatar targets at hook time.
- Test: `winch_pauses_when_hooked_load_is_absent` — hook, remove the probe body, crank
  60 ticks: assert `rope_out` unchanged and (`hooked` cleared or tension stays 0 with no
  winding); re-add the body: assert no tension jump beyond k·(initial stretch).

## 13. The one-shot "mech cleared" update rides the unreliable channel and can be lost forever — desync, medium

- Where: `session.rs:369-374` — `ServerMessage::Mech` is sent on `UNRELIABLE` when the world
  is active (then it self-heals next tick) or when the revision changed. Removing the last
  part bumps the revision exactly once: if that single packet drops, `mech_rev` already
  equals the new revision and the world is inactive, so nothing is ever resent.
- Failure: client keeps rendering (and aiming at) a machine that no longer exists, indefinitely,
  until some unrelated mech edit bumps the revision again. Clicking the ghost only earns
  refusals.
- Fix sketch: send the transition-to-empty (and any revision-only update while inactive) on
  the reliable channel, or keep resending the empty state until the next revision change.
- Test: `empty_mech_state_is_not_a_one_shot` — drive the session send condition with a
  dropping mock transport: remove the last part, drop the first Mech packet, assert an empty
  `MechNetState` is delivered within the next ticks without any further edit.

## 14. Topology rediscovery is O(n²) on every edit tick — perf, medium

- Where: `collect_edges` scans all axle pairs and all gear pairs (`topology.rs:127-195`);
  `rebuild_islands` runs on the next step after **any** mount/attach/link/remove anywhere
  (`solver.rs:283-286` sets one global `dirty`).
- Failure: building an n-axle machine incrementally costs a full O(n²) pairwise pass per
  tick while building; a client mounting one axle per tick (parts cost nothing and are
  uncapped, `mount_axle`) forces O(n²) work every tick forever — 2000 axles ≈ 2M pair checks
  (coaxial + gear) per tick on the server thread, plus a full island rebuild (fresh dense
  drivetrains) each time. Worst-tick budget (LAWS 11) is unbounded in part count.
- Fix sketch: bucket axles/gears by world position cell (the parked-island grid in
  `crates/creeer_sim/src/lod.rs:191-288` is the in-repo precedent) so only neighbours in
  mesh/coaxial tolerance are compared; ideally rebuild only the touched island.
- Test: `rebuild_scales_with_neighbours_not_parts` — 2000 far-apart axles, one mount:
  assert the rebuild compares < 50 candidate pairs (count via a test hook) or completes
  under a wall-time bound that is O(n), not O(n²).

---

## Checked and sound

- `creeer_mech` core maths: constraint rows and torque terms for gear/belt/planetary/clutch/
  bearing (`elements.rs`), backward-Euler midpoint energy booking (`book.rs`), backlash
  plastic-impact loss, redundant-constraint dropping (`solve.rs`/`dense.rs`) — all match the
  closed-form tests in `tests.rs`/`gear_tests.rs`; no sign/ratio error found, including the
  antiparallel-axis conventions for coaxial shafts, gears and open belts.
- Determinism: `BTreeMap` iteration throughout `mech_world` (ids sorted), the `HashSet`s in
  `mech_before` are membership-only, `factor_full` tie-breaks deterministically, sim paths
  are `f64` only. No client-side mech simulation exists to disagree with the server (views +
  angle extrapolation only).
- MECH codec encoding itself is loss-free for parts/belts/counters/revision (v16 fixture,
  `save/mech_tests.rs`); the save findings above are about missing solver state (5) and
  missing range validation (2), not about dropped fields. `Reader::finite()` does reject
  NaN/inf on decode everywhere in the mech codecs.
- Belt slip sign under negative (crossed) ratio, gear ratio signs, winch torque sign vs.
  rope-out direction, and cam lift/strike sampling at ordinary speeds all trace correctly;
  the saw engagement over-emission in `work.rs:297-318` is the known W3-6 near-miss, excluded
  per the scope note above.

---

## Verification

Independently re-traced for every finding against callers, upstream guards and tests. No code
was compiled (read-only brief).

| # | Verdict | Reason (file:line) |
|---|---|---|
| 1 | KNOWN | Already reported as `docs/audits/bug-hunt/saving.md:12-31`; path itself confirmed — parking strips ids (`crates/creeer_server/src/world/regions.rs:84-118`, only ragdolls spared at :87), `mech_before` retains over live `self.ids` only (`crates/creeer_server/src/world/mech.rs:201-202`), `retain_hosts` deletes (`crates/creeer_sim/src/mech_world/solver.rs:262-274`), and regions run before step (`crates/creeer_server/src/server.rs:163-164`). |
| 2 | CONFIRMED | Boundary-reachable, not stock-UI/writer-reachable: the panel only offers teeth 8–32 and positive radii (`crates/creeer_client/src/mech_panel.rs:63-86`) and `mount_axle` clamps axle length (`solver.rs:69-72`), but the net codec checks finiteness only (`crates/creeer_net/src/message/mech_codec.rs:62-101`), `attach_to_axle` clamps only saw kerf/`along` (`solver.rs:97-153`), restore/`get_kind` accept any finite values (`save/mech.rs:94-131`, `persist.rs:25-42`). Teeth-0 as the lower-id gear gives ratio 0 (`topology.rs:187`) → `through/ratio` = ±inf (`elements.rs:62`) once meshed; negative pulley radius makes `belt_capacity` negative (`topology.rs:214`, `drivetrain.rs:85-88`); negative restored axle length makes `along.clamp(-0.5·length, 0.5·length)` panic (`solver.rs:119`). Network/save input is the reachable path — the generic no-reach-gating item excluded in the scope note does not cover this crash/NaN-save mode. |
| 3 | CONFIRMED | Edges/axes are frozen at rebuild (`topology.rs:120-224`, node axis `topology.rs:245`); rebuild happens only when `dirty` (`solver.rs:283-286`), and `dirty` is set only by mount/attach/link/remove/restore (`solver.rs:90,150,187,246,255`, `persist.rs:41`) — moving hosts never sets it. Island host is the first Entity found (`topology.rs:237-241`) and spin/reaction go only to it (`solver.rs:321-342`); no same-host guard exists in belt linking (`solver.rs:156-166`) or gear/coaxial discovery. |
| 4 | CONFIRMED | Mount converts through node 0 only (`crates/creeer_server/src/world/mech.rs:115-120`), `MountHost::Entity` stores no node (`types.rs:10-15`), pose is node 0 (`mech.rs:274-283`) and reactions load `load[0]`/`torque[0]` (`mech.rs:292-296`, removed at :321-322). Any multi-node body can be a host — `apply_mech` has no single-node guard (`mech.rs:111-126`) — so a bending structure's axle/reaction really is pinned to node 0's frame. |
| 5 | CONFIRMED | `build_island` makes a fresh `Drivetrain` (`topology.rs:232`), preserving only part speeds (`topology.rs:246`); twists start 0 and grips at defaults (`drivetrain.rs:175-188`). `snapshot` keeps no island state (`persist.rs:12-20`), `restore` clears islands (`persist.rs:40-41`), and any edit rebuilds all islands (`solver.rs:283-286`). The existing persist test checks parts/ids only (`tests_persist.rs:17-62`), not stepping identity. |
| 6 | CONFIRMED | Capacity uses `ra.min(rb)` (`topology.rs:214`) but the element's capacity is the torque limit on node a (`drivetrain.rs:65-66`, `elements.rs:97-110`), and a/b are click order (`solver.rs:156-190`). ΔT is radius-independent given T₀, so the a-side limit is ΔT·r_a; with r_a > r_b the code slips early, and reversing click order changes the threshold. ADR-0045:24 names `r_min`, but that does not make the a-side torque limit radius-independent. |
| 7 | CONFIRMED | `Crank` insert validates nothing beyond player/dir (`mech.rs:159-166`); the only other `cranks` touches are the stop-remove itself and collecting values each tick (`mech.rs:257-262`). Disconnect only drops the session and logs Left, avatar left in place (`crates/creeer_server/src/server.rs:237-243`); nothing clears the map, and `gather_work` applies the torque indefinitely (`work.rs:175-182`). Removed crank parts likewise are never pruned (remove path `mech.rs:173-182` touches only `MechWorld`). |
| 8 | CONFIRMED | A gear edge closing a gear group becomes a 4000 N·m clutch-to-housing instead of a `Gear` (`topology.rs:296-316`): a consistent 4-gear loop is therefore braked solid, and a jammed triangle rotates above 4000 N·m through the fake brake with the third mesh absent. The solver's dependent-row dropping (`solve.rs:7-12`, `dense.rs:51-102`) and the two-ratio jam test (`gear_tests.rs:240-261`) support the proposed fix direction. |
| 9 | CONFIRMED | `link_belt` checks only kind/same-axle/dup (`solver.rs:156-173`), the client Belt tool checks kind only (`crates/creeer_client/src/mech_ui.rs:178-195`), and the rebuild sign test is `dot >= 0` with no parallelism threshold (`topology.rs:209-213`) — unlike coaxial/gears at `|dot| ≥ 0.985` (`topology.rs:136,180`). Perpendicular pulleys really do get a rigid made-up ratio. |
| 10 | CONFIRMED | Strike is applied as `velocity[0] += impulse / masses()[0]` (`mech.rs:300-312`) and probes report node-0 mass (`mech.rs:233`), while `Structure::masses()` is per-node (`crates/creeer_physics/src/structure/mod.rs:196-199`); a multi-node target near the anvil reaches this through the probe filter (`mech.rs:206-241`, `work.rs:276-294`). Qualification: the report's "~10× the hammer's KE" is conditional (it is j²/2m_node0 vs j²/2m_hammer, i.e. depends on m_hammer/m_node0, and a local impulse's effective mass is not the total mass) — the wrong-node/wrong-mass location is confirmed, the exact energy factor is not universal. |
| 11 | WRONG | Misreads the slice: `d.parts` includes the housing (node 0, `drivetrain.rs:106-155`), so the real part speeds occupy indices `0..=parts.len()-2` and multipliers start at index `parts.len()-1` (`crates/creeer_mech/src/solve.rs:131-136`); `&x[d.parts.len()-1..]` at `grip.rs:63` therefore starts at the first multiplier λ — a torque (`elements.rs:45-62` puts −λ on node a) — and excludes the last part's speed entirely. A fast last part cannot inflate this scale. (Only a lesser residue stands: sliding elements' carried torques are absent from the slice, so `scale` can understate — not the reported speed-into-torque failure.) |
| 12 | CONFIRMED | `rope_out` is advanced and stored unconditionally; tension is computed only if the hooked body is in `ctx.bodies` (`work.rs:215-265`). Probes exclude players and contain only live bodies (`mech.rs:217-241`), `hooked` is cleared only at hook time (`solver.rs:193-216`), and avatar targets are accepted by `apply_mech` (`mech.rs:147-157`). Parked/destroyed/avatar loads therefore wind blind and stay drawn as hooked (`mech.rs:362`). |
| 13 | CONFIRMED | One-shot empty update rides UNRELIABLE and `mech_rev` is advanced before sending (`crates/creeer_server/src/session.rs:369-374`); when inactive there is no resend until the next revision change. The unreliable channel really drops (link test: 120–180 of 200 arrive, `crates/creeer_net/src/link.rs:263-292`), so a lost transition-to-empty leaves a permanent ghost machine. |
| 14 | CONFIRMED | `collect_edges` is a full axle-pair and gear-pair scan (`topology.rs:127-195`) run by `rebuild_islands` on the next step after any edit (`solver.rs:90,150,187,246,255` set one global dirty; :283-286 rebuilds). No part cap exists in `apply_mech` (`mech.rs:101-192`). Qualification: command rate is token-bucketed at 5/s + burst 10 (`session.rs:30-33,103-110,316`), so "one axle per tick" spam is overstated — but each individual edit tick still costs O(n²) in total part count with no bound. |

### CONFIRMED findings ranked by what a player notices first

(1 is KNOWN/confirmed, listed for impact order; 11 is WRONG and excluded.)

1. **#1 (KNOWN)** — walk 3 km away and back: the whole machine bolted to the parked frame is simply gone.
2. **#5** — mounting or removing any unrelated part, or save/load, visibly resets running shafts' preload/twist and slipping/meshed grips: machines jump a beat on the next ordinary build action.
3. **#3** — belt/gear trains keep driving through empty air after hosts move apart, gears refuse to engage when slid into mesh, and one side of a cross-frame drive feels no reaction.
4. **#7** — disconnect while cranking (or walk away after a crafted crank): the machine keeps running unattended at up to crank power forever.
5. **#12** — winch rope keeps winding to a parked/destroyed/avatar load, draws to a ghost, then slams or hangs slack when the load reappears.
6. **#4** — an axle mounted mid-span visibly floats off its sagging beam and loads the wrong joint.
7. **#13** — removing the last part: with a dropped packet the client renders/aims at a ghost machine indefinitely (clicks only earn refusals).
8. **#6** — a belted drive slips at ~⅔ of the correct torque, and the slip point depends on which pulley was clicked first.
9. **#8** — a four-gear loop locks solid; a jammed triangle creeps through its fake brake under high torque.
10. **#9** — belt link between perpendicular shafts is accepted and locks the shafts at an invented ratio.
11. **#10** — trip-hammer hits on a framed (multi-node) anvil kick the wrong joint at the wrong mass (energy factor conditional, see table).
12. **#2** — only via crafted commands/saves (stock UI and writer cannot produce these): NaN-poisoned live world and unloadable save, negative-capacity belt energy creation, clamp panic on load+attach. Catastrophic if triggered, invisible in normal play.
13. **#14** — only with very large part counts: every mount/remove/link tick pays a full O(n²) rediscovery, an unbounded worst-tick cost.

## Fixes (agent/fix-mech, 2026-12-11)

- #1 FIXED 6a6e838 (parked hosts keep their machines) + 7590efe (parked islands fully frozen: no blind gather/write-back)
- #2 FIXED d91361e (degenerate specs refused at every boundary)
- #3 FIXED afe6b20 (islands stamp member poses and rebuild on host drift; belts carry a loop length; per-axle reactions via `reaction_on`)
- #4 FIXED 14cedfe (`MountHost::Entity(entity, node)`; mounts track and load their own structure joint)
- #5 FIXED 27fbb56 (twist/grip/carried/flow carried by element key across rebuilds; trailing MECH state, save v22)
- #6 FIXED 29aab72 (capstan capacity at the driver-side radius)
- #7 FIXED 72baee1 (crank engagements validated, pruned, ended with the player)
- #8 FIXED 7a0ec66 (cycle-closing meshes are gears) + 4f351ca (four-gear test discriminates at >4000 N·m by revert probe)
- #9 FIXED ea5fd1e (non-parallel belt links refused)
- #10 FIXED e8595f3 (strike impulse booked at total mass; probes report total mass) — the 15 kg / 6.0e9 hardness constants in the same block remain W3-6's, per ARCHITECTURE §5
- #11 WRONG (no fix; slice starts at the first multiplier, as the verification table shows)
- #12 FIXED 7590efe (absent hooked load freezes rope_out and locks the drum; gone loads unhooked; avatars refused at hook time)
- #13 FIXED 3ce6209 (transition to empty rides the reliable channel)
- #14 FIXED 8c59f55 (grid-bucketed neighbour rediscovery; 2000 axles in <50 comparisons)

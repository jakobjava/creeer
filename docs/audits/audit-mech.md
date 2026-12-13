# Audit — mech (creeer_mech + sim::mech_world), base g3 d0e01f4b

Read-only audit. No code was changed for this report. Scope read in full:
`crates/creeer_mech/src/{lib,drivetrain,elements,solve,dense,step,grip,book}.rs` and its
`tests.rs`/`gear_tests.rs`; `crates/creeer_sim/src/mech_world/{mod,types,edit,validate,solver,
topology,topology_build,work,persist}.rs` and its five test files; plus the crossing callers
`crates/creeer_sim/src/save/mech.rs` (+ tests), `crates/creeer_server/src/world/{mech,mech_step,
mech_saw}.rs` (named only where a mech bug crosses into them), `session_mech.rs` for old finding
13, and `crates/creeer_net/src/message/mech_codec.rs` for boundary validation reachability.
Laws applied: LAWS 2 (data, not constants), 3 (conservation), 7 (no activity-named code — no
violation found in scope), 9 (core bugs), 10 (determinism / save-load bit identity), 11
(worst-tick 5 ms), 12 (one path / tests play the game). The earlier audit,
`docs/audits/bug-hunt/mech.md`, is reconciled in §3; its fix list (2026-12-11) was re-verified
against this base rather than trusted.

Counts: **0 blockers, 3 major, 7 minor**, plus 7 suspected/unverified (§4). Findings are ranked
major > minor; "blocker" would mean crash/data loss reachable in ordinary play — none confirmed.

Two branches are running in other worktrees on unmerged slices of this area
(`docs/plans/g3-trees-later.md` wave 0/2). Where their direction changes a finding it is flagged
in the finding: `g3-crank-slider` (prismatic element in creeer_mech only) and `g3-rotor-flow`
(deletes the sea-radius hack, finding m6; adds `Blades` fields in `types.rs`).

---

## 1. Major findings

### M1. Rocking a cam shaft backwards across the drop creates energy from nothing

1. **Player sees:** a trip hammer that keeps striking, or a backward-driven
   cam shaft that gains power, with nobody paying for the lift. Rock the crank
   back and forth across the drop point (or drive the cam shaft continuously
   backwards through a belt/gear from any prime mover) and each cycle/rev pays
   out `m·g·h` of hammer energy that no shaft work supplied.
2. **Root cause:** `crates/creeer_sim/src/mech_world/work.rs:118-131` (`cam_phase`):
   lift rises smoothly on `[0, 0.82·TAU)` and is returned as `(0.0, 0.0)` on
   `[0.82·TAU, TAU)` — a discontinuity at `0.82·TAU`. The load torque is
   `-m·g·lift·dlift/dθ` (`work.rs:144`), sampled at the tick's start angle
   (`work.rs:295`), so crossing the discontinuity backwards (lift 0 → ~1 in
   one tick, where `dlift/dθ ≈ 0` at the cosine top) is charged ~no work.
   `cam_step` (`work.rs:145-152`) then credits a full `m·g·prev_lift·lift_m`
   strike on the next forward crossing.
3. **Failing scenario:** Cam{lift 0.35 m, hammer 12 kg, arm 0.7 m}, `g = 9.80665`:
   `m·g·h = 41.2 J`. Rock the shaft between phase 0.80 and 0.85 (lift at 0.80
   is ≈0.999 m·g·h of potential). Physically expected (LAWS 3): over a closed
   rocking cycle the shaft's net work ≥ 0 minus losses, and strike energy
   emitted ≤ that work plus bearing dissipation — a conservative load over a
   closed path returns its energy. Actual: forward crossing emits a 41.2 J
   strike; backward crossing restores the lift for ≈0 work (torque there is
   the cosine's tail, `sin(πu)→0`); net shaft work ≈ the small rise-segment
   integral only. Continuous backward rotation is worse: +`m·g·h` of shaft
   energy per revolution, every revolution (free lift at the jump, paid back
   as recovered work descending the rise). At the validated extremes
   (`validate.rs:72-80`: lift ≤ 2 m, hammer ≤ 1000 kg) that is ≈19.6 kJ/rev of
   free power. Forward, high-speed sampling also matters: at
   `ω·dt > 0.82·TAU` (≈310 rad/s at 60 Hz) whole drops fall between samples.
4. **Severity:** major (energy creation, LAWS 3; an exploitable, repeatable
   free-power loop). Frequency: needs a cam driven backwards or rocked —
   a hand crank with `dir = -1` suffices (server accepts it,
   `crates/creeer_server/src/world/mech.rs:178-200`). Confidence: high —
   traced in the sampler; no guard exists.
5. **Failing-first test (fix branch):** `crank_rocking_across_cam_drop_creates_no_energy`
   in `mech_world` tests: cam as above on a cranked axle; drive `dir=-1`
   while phase > 0.85, `dir=+1` below 0.80 (crank stall 40 N·m > max cam load
   torque ≈12.6 N·m, so the rock is drivable); run 20 cycles; sum strike
   energies from `StepOutput::strikes` and sum crank+cam shaft work
   (`Σ torque·speed·dt` over the axle as written back). Assert
   `strike_total ≤ shaft_work_in + 1e-6·strike_total`. Today it fails by
   ≈41 J/cycle. A unit-level companion can integrate `cam_step`'s torque over
   a synthetic backward angle path and assert `∮T dθ ≤ 0` over a closed loop
   that emits a strike.
6. **Save/protocol/perf:** `angle`/`cam_lift` are saved (`save/mech.rs:153-157`), so a
   crafted or merely unlucky save position reproduces it after load; no
   protocol change needed for the fix (continuous flank or reverse-crossing
   charge are internal). Perf: none. Note for `g3-crank-slider`: its
   dead-centre row is regular, but any element whose generalized force is
   sampled from a discontinuous profile needs the same closed-loop work test.

### M2. A mixed island keeps driving the shafts of an absent (parked) host

1. **Player sees:** walk away from a cart whose winch is belted to a
   world-mounted windmill, leaving the windmill running. The cart parks unseen,
   but its drum/axle keeps being driven through the belt at the stale pose —
   speeds and angles advance while the frame is gone — and the machine comes
   back spinning with whatever speed the belt gave it. Winch `rope_out`/cam
   lift inside `gather_work` are frozen (that guard works), so a cam's lift
   also jumps on return (angle advanced, `cam_lift` did not), potentially
   emitting a strike nobody wound up.
2. **Root cause:** `crates/creeer_sim/src/mech_world/solver.rs:116-123`: an
   island is stepped when **any** axle's host is present (`World => true`,
   entity `is_some()`), not when all are. The frozen-parked fix (old #1)
   covers only islands whose every host is absent. The parked axle's pose is
   retained stale (`update_world_poses` skips absent hosts,
   `solver.rs:189-195`), the belt length still fits that stale pose, so the
   element drives normally; `write_back_speeds` then advances its speed/angle
   (`solver.rs:214-225`). Its housing reaction is emitted to the parked entity
   and silently dropped server-side (`mech_step.rs:182-184`), so torque is
   transferred to an absent frame with no reaction anywhere.
3. **Failing scenario:** World axle A (cranked/wind) belted to entity axle B
   (host 77, winch on B). Spin up, then set `host_pose(77) = None` (parked,
   exactly as the server presents it) and keep cranking A for 600 ticks.
   Physically expected: B is absent — time does not pass there (the
   all-absent-island rule, `solver.rs:114-115` comment) — so B's speed,
   angle and rope stay at their park values. Actual: B is driven to A's belt
   speed; angle advances `ω·t`. The existing parking test
   (`crates/creeer_server/src/world/mech_tests2.rs:104`) only covers the
   both-axles-on-one-parked-frame island, which is why this survived.
4. **Severity:** major (wrong physics / magic drive through an absent frame;
   residual of old #1). Frequency: any cross-host belt/mesh where one frame
   parks while the other stays near a player — plausible in normal play.
   Confidence: high.
5. **Failing-first test:** `belt_does_not_drive_parked_axle_in_mixed_island`
   (mech_world tests): world axle + entity axle belted, crank the world side;
   then `host_pose` returns `None` for the entity host only; snapshot B's
   speed/angle; step 600 ticks still cranking; assert B's speed and angle are
   bit-unchanged and no reaction is emitted for entity 77. The fix branch must
   first choose the semantics (freeze the whole island, or hold the absent
   node), and the test pins whichever it chooses for A as well.
6. **Save/protocol/perf:** speeds/angles advanced while parked are what a save
   keeps, compounding the error across load. No protocol change. Perf:
   freezing a mixed island saves work. Related known limit (not this bug):
   the gyroscopic share still uses the first host's spin
   (`docs/future-improvements.md:180`).

### M3. Worst tick is unbounded: dense O(n³) factorisation on every rebuild and grip/flow change, with no island-size cap

1. **Player sees:** hitching/freezes while building a large machine — every
   mount, and every slip/stick or power-direction change, can cost a full
   dense factorisation of the whole island (or every island) on that tick.
2. **Root cause:** `crates/creeer_mech/src/solve.rs:90-110` builds the Schur
   complement `S` (O(nc²·np)) and `crates/creeer_mech/src/dense.rs:51-102`
   factorises it with full pivoting (pivot search + elimination, O(nc³));
   the parts block is Cholesky-factorised too (`solve.rs:72`, O(np³/3)).
   `step.rs:117-130` (`prepare`) refactors whenever `h`, build version, grips
   or flows differ from the cached key — i.e. on grip/flow transitions, up to
   ROUNDS=30 times in one step (`step.rs:18,190-218`). An edit anywhere sets
   one global `dirty` and rebuilds **all** islands fresh
   (`solver.rs:70-90`, `topology.rs:170-191` reuse only applies to
   motion-triggered rebuilds), discarding every cached factorisation; a fresh
   `Drivetrain` (`topology_build.rs:281`) always factors on its first step.
   Nothing caps part count, island size, or axle count in `edit.rs` or the
   server command path. steady-state steps with unchanged grips/flows reuse
   the factorisation, so this is a worst-tick (LAWS 11), not average, failure.
3. **Failing scenario (sizing, from the asymptotics):** every axle contributes
   a stuck-at-rest bearing constraint, so a chain of N axles has np≈N,
   nc≈2N (bearings + meshes). N=100: S-build ≈4·10⁶ mults, factor ≈10⁷ ops —
   borderline against 5 ms. N=300: S-build ≈1.1·10⁸, factor ≈1.4·10⁸ — tens
   of ms on this class of machine, per refactor, and a 200-shaft mill (the
   roadmap's own play scene, `docs/milestones/future-roadmap.md:122`) sits in
   this range if belted/shafted into one island. Building it incrementally
   re-factors all islands on **every mount tick**, so cost grows while the
   player builds, not only at the end.
4. **Severity:** major under LAWS 11 (worst tick has no bound in part count).
   Frequency: only large machines; confidence high on the asymptotics,
   medium on the exact N where 5 ms breaks (machine-dependent).
5. **Failing-first test:** `large_island_rebuild_stays_in_tick_budget`:
   gear-chain 200 world axles in one island (centres at pitch sum), step to
   steady state, then (a) mount one unrelated axle and time the next step,
   (b) force a grip flip (brake a slipping belt). Assert each tick < 5 ms in
   release (wall-clock, with the same tolerance style as
   `moving_host_rebuilds_only_its_own_island`'s elapsed assert), and assert
   the scaling ratio step(200)/step(100) stays below the cubic prediction.
   A fix may cap island size, amortise rebuilds off-tick (roadmap P4), or go
   sparse — the test only pins the budget.
6. **Save/protocol/perf:** loading a save with a large island pays the same
   factorisation on its first tick (load hitch). No save/protocol change.
   `g3-rotor-flow`/`g3-crank-slider` do not change this (same dense solve);
   `g3-gear-measure`'s "steady tick unchanged" gate inherits it.

---

## 2. Minor findings

### m1. `poses_stale` compares axes absolutely, so a rigidly rotating island rebuilds (and refactors) every tick

1. **Player sees:** a belted machine on a turning vehicle/frame pays a full
   island rebuild + factorisation every tick it yaws faster than ~5°/s,
   for no relative motion at all.
2. **Root cause:** `crates/creeer_sim/src/mech_world/topology.rs:73`: position
   drift is anchor-relative, but the axis test `p.world_axis.dot(axis) <
   0.999_999` compares against the absolute build-time axis. A rigid rotation
   of the whole island rotates every axis together (relative geometry
   unchanged, position drift 0 by the anchor-relative formula) yet trips the
   test after ~0.08° of yaw.
3. **Scenario:** two belted axles on one entity frame, frame yawing
   0.2°/tick (12°/s): relative poses constant. Expected: no rebuilds after
   the first. Actual: `poses_stale` true every tick → fresh build of that
   island every tick (reuse check also uses `poses_stale`,
   `topology.rs:172-174`) → dense refactor per tick (see M3).
4. **Severity:** minor (perf churn; correctness preserved by state carry-over).
   Confidence: high.
5. **Test:** `rigidly_rotating_island_is_not_stale` — belted pair on one
   entity host yawed 0.2°/tick for 120 ticks; assert `island_builds` (test
   instrumentation, `solver.rs:27-29`) does not grow after the first build.
6. **Impact:** save/protocol none. Fix sketch: make the axis test
   anchor-relative like position (compare against the anchor axis's change),
   or stamp relative axes.

### m2. A restored wrong-kind grip permanently disables a belt, brake or bearing

1. **Player sees (crafted/corrupt save only):** a loaded machine whose belt
   never transmits again, or whose engaged brake (4000 N·m) lets the shaft
   spin freely forever — no error, no recovery by toggling.
2. **Root cause:** grips are restored verbatim: `clamp_restored`
   (`persist.rs:23-47`) fixes twist/carried but not `grip`; the codec maps
   unknown grip codes to `Stuck` (`save/mech.rs:223-232`) and any code is
   accepted. But `grip::update` only transitions out of the states each
   element kind can be in: Belt (`grip.rs:105-122`) and Clutch
   (`grip.rs:123-137`) and Bearing (`grip.rs:138-152`) have no path out of
   `Free`/`Meshed`, and `is_rigid`/`sliding` (`elements.rs:33-41,91-115`)
   treat those states as carrying nothing. So Belt+`Free` = dead belt,
   Brake+`Meshed(±1)` = brake that never holds, Bearing+`Free` = no Coulomb
   friction, forever.
3. **Scenario:** save (or restore) a belt element state with
   `grip = Grip::Free`, carried at capstan capacity; crank the driver.
   Expected: belt grips/slips and transmits (state is derived, not authority).
   Actual: driven axle never moves, `slipping` stays false. Legitimate saves
   never write these (writer writes live grips, `save/mech.rs:212-221`), so
   this is a crafted-save hole, hence minor.
4. **Severity:** minor. Confidence: high (no transition exists in `update`).
5. **Test:** `restored_wrong_kind_grip_is_reset` — restore Belt grip=Free and
   Brake grip=Meshed(1) beside a cranked axle; step 120 ticks; assert the
   belt transmits (driven speed ≈ driver) and the braked axle stays at 0
   under 30 N·m. Fix: normalize grip by element kind at restore/build (like
   `clamp_restored` does for twist), in one place.
6. **Impact:** save-only fix possible (no bump) if normalization lands in
   `restore`; making the codec strict instead would need a version decision.
   Same shape applies to `Flow` codes (unknown → Forward, benign).

### m3. A second gear mesh between the same axle pair is silently dropped

1. **Player sees:** two gear pairs mounted between the same two shafts (e.g.
   at different axial positions) with different tooth counts: only the first
   pair constrains anything; the second pair visibly interpenetrates and
   spins through, instead of jamming (inconsistent ratios) or being refused.
2. **Root cause:** `topology_build.rs:310-371`: `seen_pair` admits one
   Coaxial/Gear edge per unordered axle pair — first in edge order wins
   (coaxial edges are collected before gear edges, `topology_build.rs:86-186`).
   `elem_keys_for` (`topology_build.rs:238-272`) dedups identically, so the
   drop is consistent and invisible in saves.
3. **Scenario:** axles A,B; pair 1: 12T/12T at r=0.12+0.12; pair 2 at another
   axial offset: 12T (r 0.08) / 24T (r 0.16), same centre distance 0.24 m.
   Ratios −1 and −2 between the same shafts are inconsistent — physically
   the train jams (cf. two-ratio jam in `gear_tests.rs:240-261`). Actual:
   only pair 1 (lower gear id) is built; the train rotates freely at −1.
4. **Severity:** minor (contrived builder error; silent simulation of
   interpenetrating teeth is the wrong failure mode). Confidence: high.
5. **Test:** `second_gear_mesh_on_same_axle_pair_is_not_silently_dropped` —
   build the scenario, crank A; assert either speeds → 0 (jam) or the second
   mesh is refused at discovery with the first intact. Pin one behaviour.
6. **Impact:** none on save (keys unchanged for the kept mesh); a refusal fix
   is topology-local.

### m4. A winch rope is tied to the load structure's node 0, whatever was hooked

1. **Player sees:** hook a winch to the far end of a built timber frame and
   the rope length/tension are measured to joint 0 (wherever that is — often
   the opposite end); the frame hoists as if pulled from joint 0, or the drum
   winds to a length that leaves it slack/taut wrongly.
2. **Root cause:** the hook stores only an entity id (`edit.rs:164-191`,
   `MechPart.hooked: Option<u32>`, `types.rs:143`); the server supplies joint
   0's pose as the load position at hook time
   (`crates/creeer_server/src/world/mech.rs:169`) and every tick as the probe
   position (`crates/creeer_server/src/world/mech_step.rs:121`). Mounting
   learnt per-node tracking (old #4); hooking did not. `BodyProbe` carries a
   single position (`types.rs:215-222`), so MechWorld cannot express a
   hooked joint.
3. **Scenario:** 6 m beam structure (≥4 joints), drum 2 m above the far
   joint (joint 4, ~6 m from joint 0). Hook the beam. Expected: `rope_out`
   starts ≈2 m (drum→joint 4) and tension lifts that end. Actual:
   `rope_out` ≈ √(2² + 6²) ≈ 6.3 m to joint 0; hoisting pulls the wrong end
   and the far end may be dragged through the ground.
4. **Severity:** minor (winches on multi-node loads are a core use, but the
   machine still roughly works). Confidence: high.
5. **Test:** server-level `winch_hook_uses_hooked_joint_not_node0`: hook a
   multi-joint beam at its far joint, assert initial `rope_out` within 0.05 m
   of drum→far-joint distance and that tension acts at that joint (load rises
   at the hooked end first).
6. **Impact:** fix needs a hooked-node field: MECH save + protocol bump (lead
   renumbers) or derive the joint server-side per tick from the probe —
   either way, a deliberate field/API decision for the fix branch.

### m5. One gravity/wind/sea sample (at the first part) serves every machine on the planet

1. **Player sees:** a cam trip-hammer on the far side of the planet strikes
   along the first machine's "down", and underwater rotors decide submersion
   by the first machine's datum — wrong gravity direction grows with angular
   separation (90° away ⇒ strike direction ≈90° wrong).
2. **Root cause:** `StepContext` carries one `gravity`/`wind`/`sea_radius`
   (`types.rs:226-241`); the server samples them at
   `parts().next()` — the lowest-id part anywhere
   (`crates/creeer_server/src/world/mech_step.rs:134-148`). `gather_work`
   uses `gravity` for cam load/strike direction (`work.rs:168-169,301`) and
   `sea_radius` for blade submersion (`work.rs:199`).
3. **Scenario:** cam machine A at spawn (id 1), identical cam B 90° around
   the planet (centres still ~6.4·10⁶ m apart, well within buildable
   distances). Expected: B's strikes point along B's local down
   (dot with local down ≈1). Actual: ≈0 (A's down is tangent at B).
4. **Severity:** minor (needs planet-scale multi-site builds; single-site
   play unaffected). Confidence: high.
5. **Test:** `distant_machine_uses_local_gravity` — two cams 90° apart on a
   sphere of radius R in one MechWorld with per-part context after the fix;
   assert each strike impulse's dot with its local down > 0.999. Today the
   context cannot express this, which is the finding.
6. **Impact:** API change (`StepContext` per-part sampling or a closure like
   `host_pose`); no save/protocol change. `g3-rotor-flow`'s per-rotor flow
   provider is the natural vehicle — coordinate merges there.

### m6. Submerged blades are driven by `wind × 0.25` at water density (sea-radius hack)

1. **Player sees:** a "waterwheel" fully submerged in a still sea spins up
   whenever the wind blows (flow = wind/4 at ρ=1000 ⇒ ~50× the dynamic
   pressure of the same wind in air), and a wheel in a real stream with calm
   air gets nothing.
2. **Root cause:** `work.rs:199-204`: `sub = sea_radius > 0 && |world_pos| <
   sea_radius`, then `(rho, flow) = (1000.0, wind * 0.25)`. Partial immersion
   is binary on the hub centre.
3. **Scenario:** still-sea regression: Blades underwater, wind 8 m/s, no
   current. Expected: zero torque (still water; `g3-rotor-flow`'s planned
   `still_stream_gives_no_rotor_torque`). Actual: flow 2 m/s at ρ=1000 drives
   the rotor hard.
4. **Severity:** minor, and **already planned for deletion** by
   `g3-rotor-flow` (wave 2, `docs/plans/g3-trees-later.md:420-443`) — listed
   so the fix branch does not re-derive it; `g3-rotor-flow` changing it is
   expected, not a conflict. Confidence: high.
5. **Test:** the plan's own `still_stream_gives_no_rotor_torque` (sea
   regression) in that branch.
6. **Impact:** that branch bumps MechSpec/MECH for rotor geometry; none here.

### m7. `creeer_mech`'s public API accepts degenerate parameters that create inf/energy or panic

1. **Player sees:** nothing today — no in-game path constructs these (all
   game-side parameters are validated constants, §3 #2). A future caller
   (e.g. `g3-crank-slider`, `g3-gear-measure` deriving numbers from shapes)
   gets silent energy creation or a panic instead of a refusal.
2. **Root cause:** `Drivetrain::add` performs no validation
   (`drivetrain.rs:192-206`): `ratio = 0` reaches `through/ratio` = ±inf
   (`elements.rs:62`); efficiency outside (0,1] makes `through` amplify
   torque (negative dissipation — energy created, LAWS 3); negative
   clutch/belt capacity pushes along the slip (`elements.rs:97-113`,
   `set_capacity` accepts negatives, `drivetrain.rs:239-252`); negative
   stiffness/damping/viscous can make the parts block indefinite →
   `prepare` panics on the assert (`step.rs:124`), and a NaN diagonal slips
   past `cholesky`'s `d <= 0` check into NaN speeds (`dense.rs:13-16`
   returns true with NaN). `part()` asserts `inertia > 0` (NaN panics there —
   good) but accepts +inf (`drivetrain.rs:177-189`).
3. **Scenario:** direct-API table: Gear{ratio:0} meshed and cranked → inf
   multiplier, NaN speeds, poisoned ledger; Gear{efficiency:1.5} → output
   power 150% of input; Clutch{capacity:-10} slipping → torque along slip.
   Expected: refusal (panic at construction with a named precondition, or a
   clamped zero capacity like `belt_capacity`'s guard,
   `drivetrain.rs:85-101`). Actual: all accepted silently.
4. **Severity:** minor (unreachable from game boundaries today; a trap for
   the wave-0/4 branches deriving parameters from measured shapes).
   Confidence: high that the values are accepted.
5. **Test:** `degenerate_drivetrain_parameters_cannot_create_energy_or_inf` —
   table-driven over the cases above; assert construction refuses (or
   sanitizes) and, for any accepted form, 100 steps keep speeds finite and
   ledger dissipation ≥ −1e-12.
6. **Impact:** API-only; asserts must be checked against existing
   benches/callers (all use sane constants — verified by grep over
   `Element::` constructions).

---

## 3. Reconciliation with the earlier audit (`docs/audits/bug-hunt/mech.md`)

| Old # | Verdict on this base | Evidence |
|---|---|---|
| 1 parked host deletes machine | FIXED, with residual M2 | `mech_step.rs:66-77` retains parked hosts; `solver.rs:116-123` freezes all-absent islands; test `mech_parts_survive_host_parking`. Residual: mixed islands (M2). |
| 2 degenerate specs poison/panic | FIXED at game boundaries; residuals m2, m7 | `validate.rs` ranges/clamps at attach/mount/restore; `belt_capacity` guard `drivetrain.rs:88-93`; topology zero-teeth/non-positive-radius skips `topology_build.rs:167-169,197-203`; tests `degenerate_mech_specs_are_refused`, `crafted_save_element_state_is_clamped_to_physical_ranges`. |
| 3 frozen topology / one-host reaction | FIXED, residuals M2, m1 + known gyro limit | `poses_stale` rebuild + belt loop length (`topology_build.rs:209-215`) + per-axle `reaction_on` (`solver.rs:153-166`); tests `gear_mesh_forms_when_hosts_move_into_mesh`, `belt_stops_transmitting_when_hosts_separate`, `cross_host_island_reacts_on_both_hosts`. Gyro single-spin remains documented (`docs/future-improvements.md:180`). |
| 4 host rigid to node 0 | FIXED, residual m4 | `MountHost::Entity(u32,u32)` (`types.rs:16`), nearest-joint mount (`mech.rs:117-132`), per-node loads (`mech_step.rs:189-204`); test `mounted_axle_tracks_its_structure_node`. Hooked loads still node 0 (m4). |
| 5 rebuild/save discards state | FIXED, residual m2 | `ElemKey/ElemState` carry-over (`topology_build.rs:373-380`), trailing MECH state at v25 (`save/mech.rs:273-289`); test `loaded_island_steps_bit_identically` passes (see §5). Crank engagements remain unsaved by design (`save/mech.rs:4-5`, input not state). |
| 6 belt capacity on smaller pulley | FIXED | `belt_capacity(pretension, ra, PI, mu)` a-side (`topology_build.rs:223`); test `belt_slip_threshold_does_not_depend_on_click_order`. |
| 7 crank engagements never expire | FIXED | validate+prune+release (`mech.rs:178-261`, `mech_step.rs:51`, inbox release); test `crank_engagement_ends_with_the_player`. |
| 8 gear cycles fake brake | FIXED | always `Element::Gear` (`topology_build.rs:344-353`); tests `four_gear_loop_rotates`, `three_gear_loop_jams`. |
| 9 non-parallel belt links | FIXED | link-time refusal (`edit.rs:128-130`) + rebuild skip (`topology_build.rs:206-208`); test `belt_between_perpendicular_pulleys_is_refused`. |
| 10 cam strike at node-0 mass | FIXED (mass); new sampling bug is M1 | total-mass impulse (`mech_step.rs:13-22`), probe total mass (`mech_step.rs:125`); test `cam_strike_on_structure_adds_no_energy`. |
| 11 grip noise mixes speed | WRONG (adjudication stands) | slice starts at first multiplier (`grip.rs:63`, layout `solve.rs:131-136`); residual scale-understatement is suspected S4, not this bug. |
| 12 winch winds against absent load | FIXED | freeze+lock (`work.rs:226-283`), `retain_hooks` (`edit.rs:236-247`), avatar refusal (`mech.rs:166-168`); test `winch_pauses_when_hooked_load_is_absent`. Residual m4 (which joint). |
| 13 one-shot empty update lost | FIXED | reliable empty transition (`session_mech.rs:29-37`); tests in `session_mech_tests.rs`. Note (not scored): while active, full state is resent every tick per client (`session.rs:378-390`) — see S7. |
| 14 O(n²) rediscovery per edit | FIXED, residuals M3, m1 | grid neighbours (`topology_build.rs:49-82`), motion-rebuild island reuse (`topology.rs:170-175`); tests `rebuild_scales_with_neighbours_not_parts`, `moving_host_rebuilds_only_its_own_island`. Dense factor cost (M3) and the acknowledged O(n) rescan (`docs/future-improvements.md:181`) remain. |

Checked-and-sound from the old audit re-verified and still true: gear/belt/
planetary constraint rows and torque signs (re-derived planetary power flow
at `elements.rs:64-82` — dissipation sign correct both directions);
backward-Euler midpoint booking (`book.rs:60-91`); backlash plastic-impact
loss; redundant-row dropping (`dense.rs:51-102`); determinism (BTreeMap
iteration, sorted neighbour lists `topology_build.rs:79-80`, `f64`-only sim
paths, no client-side mech simulation); MECH codec field losslessness
(parts/belts/counters/revision/elem_state at v25, fixtures in
`save/mech_tests.rs` + `save/v25_tests.rs`).

Constants that are not data (LAWS 2), noted not scored — all pre-known and
owned by `g3-gear-measure` (wave 4): bearing/shaft/gear/belt efficiencies and
frictions (`topology.rs:21-33`), shaft stiffness 6000 N·m/rad independent of
axle size/material, invented densities and inertia floors in
`MechKind::inertia` (`types.rs:54-91`; a 10 mm gear's true J≈6·10⁻⁷ kg·m² is
floored to 0.01), BRAKE_CAPACITY 4000 N·m as a universal hold. The fix
branches for M3/m1 should not entrench them further.

---

## 4. Suspected, unverified (not findings)

- **S1. Active-set non-convergence is silent.** `step.rs:18` caps rounds at
  30; on exhaustion the step books the last solve under the pre-update grips
  (`step.rs:208-216`) and `MechReport.settled=false` is ignored by the only
  game caller (`solver.rs:142` discards the report). No scenario was
  constructed that exhausts 30 rounds; a fix branch should stress many
  near-capacity friction elements switching per step and assert on
  `settled` in tests.
- **S2. Braked blades are aerodynamically invisible.** `work.rs:196-198`
  skips aero torque *and* thrust when `p.brake`, while the solver also locks
  the axle at 4000 N·m. If "brake" means feathering (`types.rs:138`) this is
  intended; if it means locking, a storm-loaded locked rotor transmits no
  aero load to its frame. Intent unclear — needs a design word, then a test
  either way.
- **S3. Blade aerodynamics ignore host motion.** Flow is `ctx.wind` only
  (`work.rs:205-209`); a rotor on a moving host sees no apparent wind
  (host velocity is available in `HostPose` and used for the winch drum,
  `work.rs:233-238`, but not here). Related known limit:
  `docs/future-improvements.md:179` (linear acceleration).
- **S4. Grip-noise scale omits slipping elements' carried torques** (the
  residue of old #11): `grip.rs:63` scales by multipliers + part
  torque/load only, so a drivetrain carried only by slipping elements can
  have scale 0 ⇒ noise 0 ⇒ flow direction judged on rounding power; the
  two-flip Neutral cap (`grip.rs:178-186`) bounds the damage to transient
  lossless steps. Unconstructed.
- **S5. Saw shaft load is charged on proximity while the server may discard
  the hit.** `work.rs:325-344` applies `14·R` resisting torque per body
  within bounding-radius reach; the server refuses contacts with feed
  < 0.1 mm/tick (`mech_saw.rs:246-248`), so shaft power can be dissipated
  cutting nothing — breaking the stated contract in `types.rs:262-268`
  ("shaft work removed is the cutting energy delivered") in the zero-feed
  case. Adjacent to the already-known constant-torque deferral
  (`docs/future-improvements.md:183`); the discard asymmetry itself is
  unmeasured.
- **S6. Winch damping uses the host joint's velocity, not the drum point's.**
  `winch_rope_force`'s `stretch_dot` (`work.rs:103`) ignores
  `ω_host × (drum − joint)`; damping-only error, stiffness term exact.
- **S7. Full mech state is resent every tick to every client while any
  machine exists** (`session.rs:378-390`), unchanged revision or not:
  O(parts) encode per client per tick. Mechanism certain; impact unmeasured
  (delta sync is the eventual fix; new-session catch-up currently depends
  on the stream).
- **S8. Cam strike sampling at extreme speed / target search.** Strikes are
  detected from tick-start angles (`work.rs:295`), so `ω·dt` spanning a
  whole revolution misses drops (also noted in M1); target selection uses
  the probe's node-0 position + bounding radius (`work.rs:302-311`), so a
  long structure's near joint can be missed and the strike energy silently
  vanishes (target `None`). Unconstructed at playable speeds.

---

## 5. Verification (existing tests only, this base)

Commands run with output to `target/agent-tmp/*.log` (compile-queue bound,
polled from the log files):

- `cargo test -p creeer_mech --release` → `target/agent-tmp/mech.log`
- `cargo test -p creeer_sim --release mech` → `target/agent-tmp/sim-mech.log`
  (mech_world unit tests + save mech fixtures matched by the filter)
- `cargo test -p creeer_server --release mech` → `target/agent-tmp/server-mech.log`
  (server mech integration tests: winch hoist, showcase, crank-ends-with-
  player, parking survival, cam energy)

Final polled results: `mech.log` — 13 passed, 0 failed; `sim-mech.log` —
27 passed, 0 failed, 3 ignored (the fixture-writer tests), 303 filtered out;
`server-mech.log` — 15 passed, 0 failed. No test was modified, weakened, or added by this audit; no
scratch reproduction was kept (findings above are traced, with failing-first
tests specified for the fix branch rather than run here, per the brief's
existing-tests-only rule).

Coverage gaps worth recording: no test rocks a cam backwards (M1), parks one
host of a mixed island (M2), times a >100-axle island (M3), yaws a rigid
island (m1), restores a wrong-kind grip (m2), double-meshes an axle pair
(m3), hooks a multi-joint load (m4), or samples gravity off the first part
(m5). The old audit's tests otherwise cover their findings well.

## 6. Scope covered / not covered; open questions

Covered: all of `creeer_mech` and `mech_world` listed at the top, their unit
tests, the MECH save section, and the named server/net callers where a mech
defect crosses. Not covered (owning audits/branches): solids/saw sizing and
`apply_contact` internals, thermal delivery of drivetrain heat (`take_heat`
is never called by mech_world — brake/belt heat is booked in the island
ledger and discarded on rebuild; nothing player-visible consumes it today),
client mech view/aim/render, `powerhouse`/`drive`/`hydro` drivetrain
callers except the shared `response()` caveat (grip state frozen at response
time — documented in ADR-0012), planet-scale LOD/parking internals beyond
the mech-visible seam.

Open questions for the lead:

1. M2 semantics: freeze a mixed island whole when any member host is absent,
   or hold the absent node at its parked speed inside the solve? The first
   stops the present machine too; the second needs per-node presence in
   `Drivetrain`.
2. M1 profile: continuous steep flank segment (real cam) vs charging the
   jump on reverse crossing — the flank changes strike timing/energy
   detection and needs its own measured table if adopted.
3. M3: cap island size at mount time, amortise rebuilds off-tick (roadmap
   P4), or invest in a sparse Schur factorisation? The 5 ms gate needs one
   of these before large mills are a supported build.
4. m4: does the hooked joint ride in `MechPart` (save+protocol bump) or stay
   server-derived per tick? Affects the fix branch's version ask.
5. S2: is a braked Blades part feathered (no aero) or locked (aero load
   through the brake)? One word settles whether S2 becomes a finding.

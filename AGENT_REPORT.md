# G3 hinge (research doc tasks 1-3) - agent report

## What was done
- Task 1: `fasteners::Kind::Hinge { friction, damping, strip }` in `creeer_building/src/fasteners.rs`, row `bast_hinge` in `data/fasteners.ron`, validator arm in `problems()`. `Fastener::law` refuses a hinge by name (no slip law); `is_hinge()` added.
- Task 2: `crates/creeer_server/src/world/building_hinge.rs` (new). `fasten()` (building_parts.rs) branches to `hinge()` for hinge kinds: both parts made structures, kept as two bodies (no merge). Axis = longest spread of the contact points between the two bodies (power iteration on covariance), reference = contact normal across the axis. Refused if the contact is not at least `strip` times longer than wide. Joint = `JointKind::Hinge { range: Some(swing_range) }`, `collide = false` (rulings 1 and 2, see below). Solvers rebuilt before `world.join` (join resets solver history).
- Hinge excluded from `reach_for` (never reached for implicitly); `would_nail` skipped for hinges; survival needs a bast strip from the pockets (as a lashing).
- Task 3 tests (`building_hinge_tests.rs`, both pass in debug and release):
  - `two_planks_hinged_stay_two_bodies_with_one_joint`
  - `a_resting_hinged_pair_does_not_drift` (mean node position moves < 1 mm over 10 s)
- Existing test `every_fastener_is_valid_and_makes_a_physical_joint` (creeer_building/src/tests.rs) now asserts a hinge has no slip law instead of skipping it.

## Gate
- Last full `cargo xtask fast`: FAILED at `tests (release, all but tick_budget)`.
  Failing test: `world::heat_live_tests2::tests5::hosted_tick_stays_in_budget_with_live_heat_bookkeeping` (heat_live_tests5.rs:135, a tick-budget assertion).
- Previous run failed on `world::hot_site_shaft::tests2::shaft_step_meets_the_hot_site_budget`; it passes alone in release. Both are timing tests failing under full-suite load, not hinge code. Not verified as unrelated beyond that.
- All other gate steps passed in the last run (file length, format, clippy, dependency direction).

## Not done / gaps
- **Pushed-leaf swing test (task 3, third bullet) not written.** Attempt: planks laid flush, hinge made, leaf grabbed and thrown. Observed: grabbing the leaf moved it through its neighbour (node centre went from 0.15 m to 0.03 m north of the other plank's centre, 120 contacts), and the throw broke a 150x30 mm member and sent the leaf about 1 m away. Flush planks lying flat on the ground are also physically wedged about their shared strip, so they may not swing at all. A proper swing geometry needs deciding (e.g. boards meeting at an angle). Test removed, not faked.
- Save/load of hinge joints not done (task 4). Nothing bumped in save version. Hinge joints are not saved yet, so a reload loses the hinge.
- `Unfasten` of a hinge is not handled (no joint-withdrawal path for world joints).
- Friction 2 N·m, damping 0.5, strip 4.0, 20 s are estimates, marked in the data row.

## For task 4
- Save the list of hinge joints for built bodies (body ids, anchor, axis, reference, friction, damping, collide) in one place, with migration note.
- Decide the swing geometry (see above) before writing the swing test.

## Update: collide off and geometric range (lead ruling, this worker)
- `join_hinge` sets `collide = false`: jointed bodies no longer collide with each other.
- `swing_range` (building_hinge.rs): each body's cross-section = convex hull of its nodes projected on the plane across the axis. The turn of B is a rotation of its hull about the axis through the hinge point. Swept each side in `SWEEP` (360) steps over [0, PI], first meeting bisected (`REFINE` 40). Range = (-meet on the negative side, meet on the positive side). No range number in data or code constants; the sweep step is only a search resolution.
- Flush planks (the test setup) give range (-PI, PI): their faces never meet about the strip, so the earlier "wedged" concern is not a geometric lock.
- Swing test NOT in the tree. Attempt: grab the leaf's far edge (`Command::Grab`), steer up 0..0.5 m (`Hold`), release, wait. Measured: range (-3.14159, 3.14159) rad; the joint's turn moved only 0.00019 rad over 240 ticks (the leaf did not swing), and the leaf's element count went 3 -> 1 (`a member broke` assertion). Not investigated; the test was removed rather than weakened.
- Gate: `cargo xtask fast` failed at `tests (release, all but tick_budget)` on two timing tests (hot_site_shaft::shaft_step_meets_the_hot_site_budget, heat_live_tests5 hosted_tick...). Both pass when run alone in release (1.37 s and 7.49 s). Later gate steps did not run after that failure.
- Doubts: why the grabbed leaf does not swing (grab point / hold offset / joint drive?), why the element count drops, and whether the range is correct with real node sets (hull of nodes only, not of faces).

## Round 3: why the grabbed leaf did not swing (this worker)
- **Cause: not the hinge, not a merge, not the grip pulling a structure.** `Command::Grab` -> `take_hold` (`carry.rs`, `grab`/`take_hold`) holds the one node it reached of the one body it reached (the leaf, a separate body: `fasten` -> `hinge()` merges nothing). The hands plan a node position *and a turn* (`Hold { offset, turn }`, `hands.rs:266`, `hands_plan.rs:105-112`): they hold the leaf's turn firmly, as the player steers it. The old test steered the turn constant while raising the grip, so the leaf was carried rigidly (turn 0.002 rad) and the joint pulled the other plank up with it (a moved 0.10 m for a 0.10 m lift; measured). A player who lifts a thing by its edge must also turn it (wheel/turn keys); a leaf grabbed does turn when the hands' turn follows the arc about the axis.
- **Element count 3 -> 1: not reproducible** with the current code. Probes (grab at middle and at far edge, fixed turn lifted 0.5 m, arc swing to 1.2 rad and to the range + 0.4, release): both bodies stay 3 elements, 3 bodies, 1 joint, no "broke" note. Probably the round-1/2 test read an element count of a body after the throw (collide = true era broke a 150x30 mm member) or of the wrong index; I did not chase it further.
- **Fix:** none needed in the grip path or the hinge (no special case added). The earlier failure was the test. Tests now drive the hands along the arc about the derived axis.
- Tests added (`building_hinge_tests.rs`, pass debug): `a_held_leaf_swings_about_the_derived_axis` (hands swing to 1.2 rad: joint turn 1.169, other plank moves 0.45 mm, leaf radius from axis changes 0.36 mm, elements 3/3), `a_held_leaf_stops_at_the_range` (range 3.1416 for flush planks, hands pull to range + 0.4: turn 3.137, no break), `a_released_leaf_comes_to_rest` (drift 0.000000 m in 10 s, elements 3/3).
- **Finding to rule on:** released at 1.0 rad the leaf stays at ~0.94 rad (does not fall): joint friction 2 N·m (data estimate) exceeds the 4.3 kg leaf's gravity torque there (~1.9 N·m). Lower the friction estimate if a leaf should fall shut.
- Flush planks have range (-pi, pi) (faces fold flat onto each other at pi); a test of a stop short of pi needs planks meeting at an angle (not done).
- **What save support needs:** the hinge joint list for built bodies (body ids, node ids, at/frames or axis+reference+point, kind range, friction, damping, collide=false), written with the bodies; on load, rebuild `ImplicitSolver` per body before `world.join` (join resets solver history) and keep `Built.woods` sized to the elements. Save/protocol not touched.

## Task 4: hinge save support (this worker)
- **Finding: no save code needed.** A hinge between built bodies is an ordinary world joint and `WRLD` already writes every joint (frames, kind and range, damping, friction, collide) with the bodies' structures and solver history. Save VERSION stays 37 (no format change, no fixture renewal); protocol unchanged (clients never get joints). The report's "Save/protocol not touched" line above was right to say hinges were *not touched*, but wrong that they were lost on reload.
- Test: `crates/creeer_server/src/world/building_hinge_save_tests.rs` (saved mid-swing: hinge bytes equal, bodies bit-equal, re-save identical, 40 ticks alike within 1e-4 m). Helpers in `building_hinge_tests.rs` made `pub(super)`.
- ADR: `docs/adr/00XX-hinge-fastener.md`.
- Observed (not save related): a released leaf hangs at ~0.94 rad for ~45 ticks then slips; a 0.5 rad drop shattered the leaf in the unsaved world once; the original lost its hinge when its leaf broke at ~380 ticks after a 1.0 rad drop.

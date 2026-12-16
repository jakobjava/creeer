# G3 hinge (research doc tasks 1-3) - agent report

## What was done
- Task 1: `fasteners::Kind::Hinge { friction, damping, strip }` in `creeer_building/src/fasteners.rs`, row `bast_hinge` in `data/fasteners.ron`, validator arm in `problems()`. `Fastener::law` refuses a hinge by name (no slip law); `is_hinge()` added.
- Task 2: `crates/creeer_server/src/world/building_hinge.rs` (new). `fasten()` (building_parts.rs) branches to `hinge()` for hinge kinds: both parts made structures, kept as two bodies (no merge). Axis = longest spread of the contact points between the two bodies (power iteration on covariance), reference = contact normal across the axis. Refused if the contact is not at least `strip` times longer than wide. Joint = `JointKind::Hinge { range: None }`, `collide = true` (range comes from contact, ruling 1). Solvers rebuilt before `world.join` (join resets solver history).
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

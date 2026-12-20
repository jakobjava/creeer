//! GS-10 increment (ADR-0071 D3): load-driven bond failure in an actual world
//! step for physically equivalent supported and loose bonded bodies — the
//! tick prices them, no strike handler decides, no tree is involved.

use super::compound_registry_tests::{flat_spot, stage_compound, stick, turn_z_to_east, Extra};
use super::tests::world;
use super::*;

/// Stages the two-stick compound airborne `height` m over the flattest spot:
/// root stick along east, side stick bonded 0.35 m up its axis. Returns
/// `(root, branch, up)`.
fn airborne(w: &mut ServerWorld, height: f64) -> (EntityId, EntityId, DVec3) {
    let (feet, east, _north, up) = flat_spot(w);
    let turn = turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * height;
    let (root, ids) = stage_compound(
        w,
        stick(2.0, 0.15),
        origin,
        turn,
        vec![Extra {
            solid: stick(1.2, 0.07),
            pos: DVec3::new(0.0, 0.6, 0.35),
            turn: side_turn,
            anchor_root: DVec3::new(0.0, 0.1, 0.35),
            anchor_piece: DVec3::new(0.0, 0.0, -0.5),
            carried_kg: 0.0,
            base_radius: 0.07,
        }],
    );
    (root, ids[1], up)
}

/// Clamps `root`'s body node (supported: the rooted twin) and wakes it.
fn support(w: &mut ServerWorld, root: EntityId) {
    if let Some(idx) = w.index(root) {
        w.world.bodies[idx]
            .structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    }
}

/// Weakens every bond of `root` to `stress` Pa, then hangs `force` N at the
/// compound's centre each tick while stepping `ticks` world steps. Returns
/// whether any bond of `root` severed.
fn hang_until(w: &mut ServerWorld, root: EntityId, force: DVec3, ticks: u64) -> bool {
    w.solids.prev_motion.insert(root, (DVec3::ZERO, DVec3::ZERO));
    for _ in 0..ticks {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].structure.load[0] = force;
            w.world.bodies[i].sleep.asleep = false;
            w.world.bodies[i].wake();
        }
        w.step();
        if !w.solids.bonds.iter().any(|b| b.stem == root) {
            return true;
        }
    }
    false
}

#[test]
fn load_driven_bond_failure_severs_supported_and_loose_twins_in_world_steps() {
    let mut w = world();
    let (feet, east, _north, up) = flat_spot(&w);
    let _ = (feet, east, up);
    // Supported twin: clamped foot, weak bond, hang load.
    let mut sup = world();
    let (root_s, branch_s, up_s) = airborne(&mut sup, 3.0);
    for b in sup.solids.bonds.iter_mut() {
        b.break_stress = 1.0e3;
    }
    support(&mut sup, root_s);
    let severed_s = hang_until(&mut sup, root_s, -up_s * 3000.0, 300);
    // Loose twin: identical staging, no clamp.
    let mut loo = world();
    let (root_l, branch_l, up_l) = airborne(&mut loo, 3.0);
    for b in loo.solids.bonds.iter_mut() {
        b.break_stress = 1.0e3;
    }
    let severed_l = hang_until(&mut loo, root_l, -up_l * 3000.0, 300);
    assert!(
        severed_s,
        "supported twin: the bonded branch let go under load in world steps"
    );
    assert!(
        severed_l,
        "loose twin: the bonded branch let go under load in world steps"
    );
    assert!(
        !sup.solids.bonds.iter().any(|b| b.branch == branch_s),
        "supported: the branch bond severed"
    );
    assert!(
        !loo.solids.bonds.iter().any(|b| b.branch == branch_l),
        "loose: the branch bond severed"
    );
}

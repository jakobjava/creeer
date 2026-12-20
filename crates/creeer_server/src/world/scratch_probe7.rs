
use super::compound_registry_tests::{flat_spot, stage_compound, stick, turn_z_to_east, Extra};
use super::tests::world;
use super::*;

#[test]
fn probe7_upright_hung() {
    let mut w = world();
    let (feet, east, _north, up) = flat_spot(&w);
    // upright root stick: +Z world up
    let origin = feet + up * 3.0;
    let root_solid = stick(2.0, 0.15);
    let branch_solid = stick(1.2, 0.07);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let (root, ids) = stage_compound(&mut w, root_solid, origin, creeer_math::glam::DQuat::IDENTITY, vec![Extra {
        solid: branch_solid,
        pos: DVec3::new(0.0, 0.6, 0.35),
        turn: side_turn,
        anchor_root: DVec3::new(0.0, 0.1, 0.35),
        anchor_piece: DVec3::new(0.0, 0.0, -0.5),
        carried_kg: 0.0,
        base_radius: 0.07,
    }]);
    let branch = ids[1];
    if let Some(idx) = w.index(root) {
        w.world.bodies[idx].structure.set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    }
    w.solids.prev_motion.insert(root, (DVec3::ZERO, DVec3::ZERO));
    let mut split_tick = None;
    for k in 0..200 {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].structure.load[0] = -up * 30000.0 + east * 3000.0;
            w.world.bodies[i].sleep.asleep = false;
            w.world.bodies[i].wake();
        }
        w.step();
        if w.solids.bodies.len() > 2 { split_tick = Some((k, w.solids.bodies.len())); break; }
    }
    eprintln!("PROBE7 upright hung strong bonds: split={split_tick:?} bonds={} bodies={} branch={}", w.solids.bonds.len(), w.solids.bodies.len(), w.solids.bodies.contains_key(&branch));
}

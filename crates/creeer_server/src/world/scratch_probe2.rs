
use super::compound_registry_tests::{stick, stage_compound, Extra};
use super::tests::world;
use super::*;
use creeer_sim::solid::SolidBody;

#[test]
fn probe2_supported_junction() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    let (feet, east, north, up) = super::compound_registry_tests::flat_spot(&w);
    let turn = super::compound_registry_tests::turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * 1.0;
    let root_solid = stick(2.0, 0.15);
    let branch_solid = stick(1.2, 0.07);
    let (root, ids) = stage_compound(&mut w, root_solid, origin, turn, vec![Extra {
        solid: branch_solid,
        pos: DVec3::new(0.0, 0.6, 0.35),
        turn: side_turn,
        anchor_root: DVec3::new(0.0, 0.1, 0.35),
        anchor_piece: DVec3::new(0.0, 0.0, -0.5),
        carried_kg: 0.0,
        base_radius: 0.07,
    }]);
    let branch = ids[1];
    // finite break stress
    w.solids.bonds.iter_mut().for_each(|b| b.break_stress = 2.0e5);
    if let Some(idx) = w.index(root) {
        w.world.bodies[idx].structure.set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    }
    // hang a big load at centre: over strength
    let up2 = up;
    for _k in 0..60 {
        if let Some(i) = w.index(root) {
            w.world.bodies[i].structure.load[0] = -up2 * 4000.0;
            w.world.bodies[i].sleep.asleep = false;
        }
        w.solids.prev_motion.insert(root, (DVec3::ZERO, DVec3::ZERO));
        w.step();
    }
    eprintln!("PROBE2 supported: bonds={} bodies={} branch_present={}", w.solids.bonds.len(), w.solids.bodies.len(), w.solids.bodies.contains_key(&branch));
    for b in &w.solids.bonds { eprintln!("PROBE2 bond over={} bs={}", b.over_ticks, b.break_stress); }
    if let Some(idx) = w.index(root) { let s=&w.world.bodies[idx]; eprintln!("PROBE2 asleep={} vel={:?}", s.sleep.asleep, s.structure.velocity[0]); }
}


use super::compound_registry_tests::{stick, stage_compound, Extra};
use super::tests::world;
use super::*;
use std::fs;

fn stage(w: &mut ServerWorld, clamp: bool) -> (EntityId, Vec<EntityId>) {
    let (feet, east, north, up) = super::compound_registry_tests::flat_spot(w);
    let turn = super::compound_registry_tests::turn_z_to_east(east, up);
    let side_turn = creeer_math::glam::DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let origin = feet + up * 1.0;
    let root_solid = stick(2.0, 0.15);
    let branch_solid = stick(1.2, 0.07);
    let (root, ids) = stage_compound(w, root_solid, origin, turn, vec![Extra {
        solid: branch_solid,
        pos: DVec3::new(0.0, 0.6, 0.35),
        turn: side_turn,
        anchor_root: DVec3::new(0.0, 0.1, 0.35),
        anchor_piece: DVec3::new(0.0, 0.0, -0.5),
        carried_kg: 50.0,
        base_radius: 0.07,
    }]);
    w.solids.bonds.iter_mut().for_each(|b| b.break_stress = 2.0e4);
    if clamp {
        if let Some(idx) = w.index(root) {
            w.world.bodies[idx].structure.set_support(0, creeer_physics::structure::Support::Clamped);
            w.world.bodies[idx].wake();
        }
    }
    (root, ids)
}

#[test]
fn probe4_supported() {
    let mut w = world();
    let (root, ids) = stage(&mut w, true);
    let branch = ids[1];
    let mut log = String::new();
    for k in 0..120 {
        w.step();
        log.push_str(&format!("tick {} bonds {} bodies {}\n", k, w.solids.bonds.len(), w.solids.bodies.len()));
        if w.solids.bonds.len() == 0 { log.push_str(&format!("SEVER at {}\n", k)); break; }
    }
    fs::write("/tmp/p4s.txt", log).unwrap();
}

#[test]
fn probe4_loose2() {
    let mut w = world();
    let (root, ids) = stage(&mut w, false);
    let branch = ids[1];
    let mut log = String::new();
    for k in 0..120 {
        w.step();
        log.push_str(&format!("tick {} bonds {} bodies {}\n", k, w.solids.bonds.len(), w.solids.bodies.len()));
        if w.solids.bonds.len() == 0 { log.push_str(&format!("SEVER at {}\n", k)); break; }
    }
    fs::write("/tmp/p4l.txt", log).unwrap();
}

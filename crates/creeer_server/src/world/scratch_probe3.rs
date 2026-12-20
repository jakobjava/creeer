
use super::*;
use creeer_sim::solid::{FaceSurface, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};
use std::fs;

#[test]
fn probe3_write() {
    let mut w = super::tests::world();
    let feet = w.ground_under(w.spawn());
    let up = feet.normalize();
    let turn = creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up);
    let mut solid = SolidBody::from_base(
        SolidBase::CurvedStem {
            rings: vec![
                StemRing { center: DVec3::new(0.0,0.0,-1.5), radius: 0.15 },
                StemRing { center: DVec3::new(0.0,0.0,0.0), radius: 0.15 },
                StemRing { center: DVec3::new(0.0,0.0,1.5), radius: 0.15 },
            ],
            sides: 12, bark: true, r#gen: STEM_GEN,
        },
        "spruce_green", 8000.0, Some(DVec3::Z));
    solid.apply(SolidCut::Wedge { point: DVec3::new(0.15,0.0,0.0), into: DVec3::NEG_X, edge: DVec3::Y, depth: 0.26, half_angle: std::f64::consts::FRAC_PI_6, half_width: 0.30, surface: FaceSurface::CutWood });
    let mass_before = solid.mass();
    let body = super::solids::body_for_solid(&solid, feet + up*0.5, turn, w.items.densities.as_ref()).expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    let clampme = std::env::var("CLAMP").is_ok();
    if clampme { if let Some(idx) = w.index(id) {
        w.world.bodies[idx].structure.set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    } }
    let east = turn * DVec3::X;
    let leanq = creeer_math::glam::DQuat::from_axis_angle(east, 2f64.to_radians());
    if let Some(idx) = w.index(id) {
        w.world.bodies[idx].structure.orientation[0] = leanq * turn;
        w.world.bodies[idx].wake();
    }
    let mut log = String::new();
    for k in 0..200 {
        w.step();
        log.push_str(&format!("tick {} bodies {} bonds {}\n", k, w.solids.bodies.len(), w.solids.bonds.len()));
        if w.solids.bodies.len() != 1 { log.push_str(&format!("SPLIT at {}\n", k)); break; }
    }
    let mass_after: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    log.push_str(&format!("after bodies={} mass {:.9} vs {:.9}\n", w.solids.bodies.len(), mass_after, mass_before));
    fs::write(if clampme {"/tmp/p3s.txt"} else {"/tmp/p3l.txt"}, log).unwrap();
}

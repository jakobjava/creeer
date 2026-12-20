use super::tests::world;
use super::*;
use creeer_sim::solid::{FaceSurface, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};

#[test]
fn probe_upright_lean() {
    let mut w = world();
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
    assert!(solid.apply(SolidCut::Wedge {
        point: DVec3::new(0.15,0.0,0.0), into: DVec3::NEG_X, edge: DVec3::Y,
        depth: 0.20, half_angle: std::f64::consts::FRAC_PI_6, half_width: 0.30,
        surface: FaceSurface::CutWood,
    }).changed);
    let mass_before = solid.mass();
        let law0 = w.items.densities.as_ref().and_then(|d| d.law_for_solid(&solid));
    eprintln!("DBG cells={} bonds={} comps={} law={}", solid.cells().len(), law0.map(|l| solid.bonds(&l).len()).unwrap_or(0), solid.components_with_law(law0.as_ref()).len(), law0.is_some());
    let body = super::solids::body_for_solid(&solid, feet + up*0.5, turn, w.items.densities.as_ref()).expect("body");
    let id = w.add_body(body, None);
    w.solids.bodies.insert(id, solid);
    if let Some(idx) = w.index(id) {
        w.world.bodies[idx].structure.set_support(0, creeer_physics::structure::Support::Clamped);
        w.world.bodies[idx].wake();
    }
    // lean 12 degrees about the east axis after upright
    let east = turn * DVec3::X;
    let leanq = creeer_math::glam::DQuat::from_axis_angle(east, 45f64.to_radians());
    if let Some(idx) = w.index(id) {
        w.world.bodies[idx].structure.orientation[0] = leanq * turn;
        w.world.bodies[idx].wake();
    }
    {
        let g0 = w.world.planet.as_ref().map_or(DVec3::ZERO,|p| p.acceleration(feet));
        eprintln!("up={up:?} grainworld={:?} gravworld={g0:?} g_root={:?}", turn*DVec3::Z, turn.conjugate()*g0);
    }
    for k in 0..120 {
        w.step();
        if w.solids.bodies.len() != 1 { eprintln!("split at tick {}", k); break; }
    }
    let law0 = w.items.densities.as_ref().and_then(|d| d.law_for_solid(w.solids.bodies.get(&id).unwrap()));
    if let Some(l) = law0 { let solid = w.solids.bodies.get(&id).unwrap().clone(); for ww in [11394.118191112273f64, 113941.18, 1139411.8] { let s2 = solid.structural_severances(&l, ww, DVec3::new(0.0028296783916940665,-1.5010951904436511,-1.5), DVec3::Z); eprintln!("DBG direct w={ww} sev={} hinge={:?}", s2.len(), s2.first().map(|x| x.hinge)); } }
    let mass_after: f64 = w.solids.bodies.values().map(SolidBody::mass).sum();
    eprintln!("bodies={} mass {:.6} vs {:.6}", w.solids.bodies.len(), mass_after, mass_before);
}


use super::tests::world;
use super::*;
use creeer_sim::solid::{FaceSurface, STEM_GEN, SolidBase, SolidBody, SolidCut, StemRing};
use std::fs;

#[test]
fn probe5_bracket() {
    let mut w = world();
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
    let law = w.items.densities.as_ref().and_then(|d| d.law_for_solid(&solid)).unwrap();
    let mass = solid.mass();
    let mut out = String::new();
    out.push_str(&format!("mass={mass} cells={}\n", solid.cells().len()));
    for (w_n, ecc) in [(mass*9.81, 0.0), (mass*9.81, 0.05), (mass*9.81, 0.252), (5930.0, 0.252), (16000.0,0.05), (16000.0,0.252)] {
        let sev = solid.structural_severances(&law, w_n, DVec3::new(ecc,0.0,0.0), DVec3::Z);
        out.push_str(&format!("w={w_n} ecc={ecc} sev={} hinge={:?}\n", sev.len(), sev.first().map(|s| s.hinge)));
    }
    fs::write("/tmp/p5.txt", out).unwrap();
}

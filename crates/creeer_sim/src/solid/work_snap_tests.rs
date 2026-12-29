//! What a push breaks off a piece (`work/snap.rs`, ADR-0154), against a beam's own formula.

use super::*;
use crate::items::kit::Densities;
use crate::solid::{FaceSurface, PlaneExtent, SolidBase, SolidCut};
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::DVec3;

const DEEP: f64 = 0.022;
const TALL: f64 = 0.02;

fn law() -> MatterLaw {
    static LAW: std::sync::OnceLock<MatterLaw> = std::sync::OnceLock::new();
    *LAW.get_or_init(|| {
        let base = Densities::from_data(&creeer_data::Data::base()).expect("base pack");
        base.law("spruce_c24").expect("spruce")
    })
}

/// A block, its top at y = 0, sawn down [`TALL`] either side of each of the `fins` (its middle and
/// how thick it is, along x).
fn finned(fins: &[(f64, f64)], grain: DVec3) -> SolidBody {
    const GAP: f64 = 0.006;
    let half = DVec3::new(0.08, 0.05, 0.5 * DEEP);
    let surface = FaceSurface::CutWood;
    let block = SolidBase::Box { half, surface };
    let mut solid = SolidBody::from_base(block, "spruce_c24", 450.0, Some(grain));
    for x in fins
        .iter()
        .flat_map(|(x, thick)| [-1.0, 1.0].map(|side| x + side * 0.5 * (thick + GAP)))
    {
        let point = DVec3::new(x, half.y, 0.0);
        solid.apply(SolidCut::Kerf {
            point,
            normal: DVec3::X,
            kerf: GAP,
            extent: PlaneExtent {
                center: point,
                along: DVec3::Y,
                half_along: TALL,
                across: DVec3::Z,
                half_across: DEEP,
            },
            surface,
        });
    }
    solid
}

/// Pushed along x on the fin's side, so far over its root.
fn pushed(solid: &SolidBody, x: f64, thick: f64, over: f64) -> Option<Snap> {
    let hit = DVec3::new(x - 0.5 * thick, 0.05 - TALL + over, 0.0);
    weakest(solid, &law(), hit, DVec3::X)
}

/// How much went (m3): as a piece, or as chips.
fn off(solid: &SolidBody, snap: &Snap) -> f64 {
    let mut solid = solid.clone();
    let chips = solid.apply(snap.cut.clone()).removed_volume;
    let mut parts: Vec<f64> = (solid.components_with_law(None).iter())
        .map(SolidBody::volume)
        .collect();
    parts.sort_by(f64::total_cmp);
    chips + if parts.len() > 1 { parts[0] } else { 0.0 }
}

#[test]
fn a_fin_lets_go_at_its_root_as_a_beam_does() {
    let l = law();
    for (grain, strength) in [
        (DVec3::Y, l.f_m_par),
        // (Its root's volume is a ten thousandth of the tables': 0.2 powers of it.)
        (DVec3::X.cross(DVec3::Y), 0.0),
    ] {
        for thick in [0.0015, 0.003, 0.006] {
            let solid = finned(&[(0.0, thick)], grain);
            let over = 0.015;
            let snap = pushed(&solid, 0.0, thick, over).expect("a fin");
            let area = DEEP * thick;
            let strength = if strength > 0.0 {
                strength
            } else {
                l.f_t_perp * det::pow(0.01 / det::pow(area, 1.5), 0.2)
            };
            let beam = strength * DEEP * thick * thick / 6.0 / over;
            println!(
                "{grain} {:.1} mm: {:.1} N ({beam:.1}), {:.3} J, off {:.2} cm3",
                thick * 1e3,
                snap.force,
                snap.energy,
                off(&solid, &snap) * 1e6
            );
            assert!((snap.force / beam - 1.0).abs() < 0.12, "not as a beam");
            let whole = DEEP * thick * TALL;
            let left = off(&solid, &snap) / whole;
            assert!((0.8..1.2).contains(&left), "{left} of the fin went");
        }
    }
}

#[test]
fn thick_wood_holds_and_what_stands_beside_it_stays() {
    let solid = finned(&[(-0.03, 0.002), (0.0, 0.002), (0.03, 0.014)], DVec3::Y);
    let thin = pushed(&solid, 0.0, 0.002, 0.015).expect("a fin");
    let whole = DEEP * 0.002 * TALL;
    assert!((0.8..1.2).contains(&(off(&solid, &thin) / whole)));
    let thick = pushed(&solid, 0.03, 0.014, 0.015);
    let force = thick.map_or(f64::INFINITY, |s| s.force);
    println!("thin {:.0} N, thick {force:.0} N", thin.force);
    assert!(force > 25.0 * thin.force, "a tooth goes as a splinter does");
}

#[test]
fn short_grain_goes_far_easier() {
    let force = |grain: DVec3| {
        let solid = finned(&[(0.0, 0.004)], grain);
        pushed(&solid, 0.0, 0.004, 0.015).expect("a fin").force
    };
    let (long, slant, short) = (
        force(DVec3::Y),
        force(DVec3::new(1.0, 1.0, 0.0).normalize()),
        force(DVec3::X),
    );
    println!("along it {long:.0} N, slant {slant:.0} N, across it {short:.0} N");
    assert!(long > 4.0 * short && slant < 0.6 * long);
}

#[test]
fn it_is_quick() {
    let solid = finned(&[(-0.03, 0.002), (0.0, 0.002), (0.03, 0.014)], DVec3::Y);
    let start = std::time::Instant::now();
    for _ in 0..100 {
        assert!(pushed(&solid, 0.0, 0.002, 0.015).is_some());
    }
    let took = start.elapsed().as_secs_f64() * 10.0;
    assert!(took < 5.0, "{took} ms");
    println!(
        "COST {:.3} ms, {} cells",
        start.elapsed().as_secs_f64() * 10.0,
        solid.cells().len()
    );
}

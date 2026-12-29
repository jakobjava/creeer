//! An edge on uneven wood (ADR-0137): it rides on what stands highest, takes no more than the
//! push parts, and makes the wood even.

use super::*;
use crate::items::Edge;
use crate::solid::work::Bite;
use crate::solid::{FaceSurface, SolidBase};

fn board() -> SolidBody {
    SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.011, 0.045),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        420.0,
        Some(DVec3::X),
    )
}

fn bite(solid: &SolidBody, normal: DVec3) -> Bite {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
    let data = creeer_data::Data::open(root, &[]).expect("the packs");
    let d = crate::items::kit::Densities::from_data(&data).expect("materials");
    let law = d.law_for_solid(solid).expect("spruce");
    let knife = Edge {
        angle: 0.35,
        length: 0.09,
        radius: 1e-5,
    };
    Bite::of(solid, &law, &knife, normal, 200.0, 0.0, 0.3).expect("cuts")
}

/// The board's whole width, or part of it, gone over once.
fn over(b: &mut SolidBody, bite: &Bite, z: f64, half: f64) -> f64 {
    let up = DVec3::Y * 0.011;
    let (on, half) = (up + DVec3::Z * z, DVec3::Z * half);
    let (felt, apart) = b.felt(DVec3::Y, on, half);
    let mut lies: Vec<f64> = felt.iter().map(|f| f.lies).collect();
    let depth = bite.goes(&mut lies, apart).expect("parts it");
    let strip = Shaved {
        from: on - DVec3::X * 0.1,
        to: on + DVec3::X * 0.1,
        half,
        depth,
    };
    assert!(b.shave_felt(DVec3::Y, strip, &felt));
    depth
}

/// Narrower on the wood it goes deeper, for the same push: as much wood comes off or more.
#[test]
fn the_less_of_it_is_on_the_wood_the_deeper_it_goes() {
    let b = board();
    let bite = bite(&b, DVec3::Y);
    let goes = |wide: f64| bite.goes(&mut [0.0; 32], wide / 32.0).unwrap_or(0.0);
    println!(
        "along the grain, 200 N: 90 mm {:.2} mm, 45 mm {:.2}, 20 mm {:.2}, 5 mm {:.2}",
        goes(0.09) * 1e3,
        goes(0.045) * 1e3,
        goes(0.02) * 1e3,
        goes(0.005) * 1e3
    );
    assert!(goes(0.045) > 1.9 * goes(0.09));
    assert!(goes(0.02) > 1e-3);
    assert!(goes(0.005) <= crate::solid::work::THICKEST + 1e-12);
}

/// A ridge left between two strokes comes off first, and no more than stands up is needed for
/// the edge to meet the rest.
#[test]
fn a_ridge_comes_off_before_the_wood_beside_it() {
    let mut b = board();
    let bite = bite(&b, DVec3::Y);
    let side = over(&mut b, &bite, -0.03, 0.02);
    over(&mut b, &bite, 0.03, 0.02);
    let off = |b: &SolidBody, z: f64| b.off_at(DVec3::new(0.0, 0.011, z), DVec3::Y, 0.011);
    assert!(off(&b, 0.0).abs() < 1e-12, "a ridge");
    let level = over(&mut b, &bite, 0.0, 0.05);
    assert!((off(&b, 0.0) - level).abs() < 1e-12);
    assert!((off(&b, 0.03) - side.max(level)).abs() < 1e-12);
    // Then again and again: one even face.
    for _ in 0..4 {
        over(&mut b, &bite, 0.0, 0.05);
    }
    assert!((off(&b, 0.0) - off(&b, 0.03)).abs() < 1e-12);
}

/// Over a hollow narrower than itself the edge lies on its lips and takes from them, not from
/// the floor.
#[test]
fn it_lies_on_the_lips_of_a_hollow() {
    let mut b = board();
    let up = DVec3::Y * 0.011;
    let strip = Shaved {
        from: up - DVec3::X * 0.1,
        to: up + DVec3::X * 0.1,
        half: DVec3::Z * 0.015,
        depth: 1.8e-3,
    };
    assert!(
        b.shave(strip)
            && b.shave(Shaved {
                depth: 1e-5,
                ..strip
            })
    );
    assert!(b.shave(Shaved {
        from: strip.from + DVec3::Z * 0.035,
        to: strip.to + DVec3::Z * 0.035,
        half: DVec3::Z * 0.005,
        depth: 1e-5,
    }));
    assert!(b.hollow_shaved(DVec3::Y, up) > 0.0);
    let floor = up - DVec3::Y * 1.8e-3;
    let (felt, apart) = b.felt(DVec3::Y, floor, DVec3::Z * 0.05);
    let mut lies: Vec<f64> = felt.iter().map(|f| f.lies).collect();
    let goes = bite(&b, DVec3::Y).goes(&mut lies, apart).expect("cuts");
    assert!(goes < 0.0, "the floor is not reached: {goes}");
    let whole = Shaved {
        from: floor - DVec3::X * 0.1,
        to: floor + DVec3::X * 0.1,
        half: DVec3::Z * 0.05,
        depth: goes,
    };
    assert!(b.shave_felt(DVec3::Y, whole, &felt));
    let lip = b.off_at(up + DVec3::Z * 0.025, DVec3::Y, 0.011);
    assert!((lip - (1.8e-3 + goes)).abs() < 1e-9, "{lip}");
    assert!(b.off_at(floor, DVec3::Y, floor.y).abs() < 1e-9);
}

/// A face worked by hundreds of strokes every which way keeps no more strips than are its
/// surface, and one push more stays light.
#[test]
fn a_face_worked_all_over_stays_light() {
    let mut b = board();
    let bite = bite(&b, DVec3::Y);
    let up = DVec3::Y * 0.011;
    let (mut worst, mut most, mut gone) = (0.0_f64, 0, 0.0);
    let whole = b.volume();
    for k in 0..600 {
        let share = |by: f64| (f64::from(k) * by).fract();
        let on = up + DVec3::new(0.2 * share(0.618) - 0.1, 0.0, 0.06 * share(0.414) - 0.03);
        let round = creeer_math::glam::DQuat::from_rotation_y(0.8 * share(0.271) - 0.4);
        let (way, half) = (round * DVec3::X, round * DVec3::Z * 0.02);
        // As a hand goes: bit by bit.
        for step in 0..8 {
            let began = std::time::Instant::now();
            let from = on + way * (0.01 * f64::from(step) - 0.04);
            let to = from + way * 0.01;
            let level = b.raycast(to + DVec3::Y * 0.01, -DVec3::Y, 0.02);
            let Some(on_plane) = level.map(|h| h.point.y) else {
                continue;
            };
            let at = |p: DVec3| DVec3::new(p.x, on_plane, p.z);
            let (felt, apart) = b.felt(DVec3::Y, at(to), half);
            let mut lies: Vec<f64> = felt.iter().map(|f| f.lies).collect();
            let Some(depth) = bite.goes(&mut lies, apart) else {
                continue;
            };
            let strip = Shaved {
                from: at(from),
                to: at(to),
                half,
                depth,
            };
            if b.shave_felt(DVec3::Y, strip, &felt) {
                gone += b.settle_shaved(DVec3::Y, at(to));
                if step == 0 {
                    gone += b.hollow_shaved(DVec3::Y, at(to));
                }
            }
            worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
            most = most.max(b.shaved.len());
        }
    }
    println!(
        "600 strokes: {most} strips at most, {} cells, a push {worst:.2} ms at worst, {:.1} cm3 off",
        b.cells().len(),
        gone * 1e6
    );
    assert!(most <= 128, "{most}");
    assert!((whole - b.volume() - gone).abs() < 1e-12);
    assert_eq!(b.components_with_law(None).len(), 1);
}

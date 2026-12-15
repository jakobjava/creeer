//! G3.2 step-7 fix round (REVIEW.md blockers 3, minor 5): gradient
//! damage must not accumulate at a steady operating gradient, the
//! planar fast-vs-slow rig is brief test 5 restored, and the wall
//! conduction area sums the coplanar hot face. Written test-first
//! against `5c9675a2`: steady-hold saturates under the old linear
//! rate, the planar slow arm clamps at 1.0 under it, and the area
//! reads one cell's face instead of the summed hot face.

use crate::enclosure::{WallBuild, WallIsland, WallSolid, wall_face_area_m2};
use crate::fuel_tests::mat;
use crate::solid::{FaceSurface, SolidBase, SolidBody, shapes};
use creeer_math::det;
use creeer_math::glam::DVec3;

const AMBIENT: f64 = 293.15;

fn clay_slab() -> WallSolid {
    let s = det::pow(2.0, 0.5) / 2.0;
    let material = mat("clay_fired");
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(s, s, 0.10),
            surface: FaceSurface::CutWood,
        },
        "clay_fired",
        material.density,
        None,
    );
    WallSolid {
        solid,
        material,
        damage: 0.0,
    }
}

fn island(cavity_k: f64) -> WallIsland {
    let w = clay_slab();
    WallIsland::new(
        std::slice::from_ref(&w),
        &WallBuild {
            ambient_k: AMBIENT,
            pressure_pa: 101_325.0,
            gravity: 9.81,
            contents_area_m2: 2.0,
            contents_emissivity: 0.9,
            cavity_k: Some(cavity_k),
        },
    )
}

#[test]
fn steady_hold_gradient_damage_stays_bounded() {
    // Planar clay wall (face 2 m2, L 0.20 m, shock_gradient 350 K)
    // driven to its operating point in a 1193 K cavity (steady
    // inner-outer gradient ~730 K > shock), then held 7 simulated
    // days at dt 60 s. At a steady operating gradient damage must
    // not keep consuming the wall: growth day1 -> day7 <= 0.01 and
    // total < 0.5. (Old linear rate saturates toward 1: RED.)
    let mut island = island(1193.15);
    let steps_day = 1440usize; // 86400 s at dt 60
    for _ in 0..steps_day {
        island.step(60.0, None);
    }
    let grad = island.inner_k(0) - island.outer_k(0);
    let day1 = island.damage_gradient(0);
    assert!(
        grad > 350.0,
        "rig sits at a steady gradient above shock (measured {grad:.0} K)"
    );
    for _ in 0..6 * steps_day {
        island.step(60.0, None);
    }
    let day7 = island.damage_gradient(0);
    println!("steady hold: gradient {grad:.0} K, damage day1 {day1:.5} day7 {day7:.5}");
    assert!(
        day7 - day1 <= 0.01,
        "no consumption at steady gradient: growth {:.5} over days 1-7",
        day7 - day1
    );
    assert!(day7 < 0.5, "total gradient damage stays bounded: {day7:.5}");
}

fn planar_run(cavity_of: &dyn Fn(f64) -> f64, dt: f64, max_s: f64) -> f64 {
    let mut island = island(AMBIENT);
    let mut t = 0.0;
    while t < max_s && island.inner_k(0) < 1400.0 {
        island.step(dt, Some(cavity_of(t)));
        t += dt;
    }
    assert!(
        island.inner_k(0) >= 1400.0,
        "hot face reaches the stated peak ({:.0} K)",
        island.inner_k(0)
    );
    island.damage_gradient(0)
}

#[test]
fn planar_fast_ramp_shocks_more_than_slow() {
    // Brief test 5 restored on the planar one-face wall: cavity
    // stepped straight to 1473 K (fast) vs ramped over 72 h to the
    // same cavity peak, both stopped at the same hot-face peak
    // (1400 K). Fast > 0 and slow <= half of fast, stated here.
    // (Old linear rate: slow arm accumulates at its quasi-steady
    // gradient and clamps at 1.0: RED.)
    let fast = planar_run(&|_| 1473.15, 20.0, 200_000.0);
    let slow = planar_run(
        &|t| AMBIENT + (1473.15 - AMBIENT) * (t / 259_200.0).min(1.0),
        60.0,
        600_000.0,
    );
    println!("planar gradient damage fast {fast:.5} slow {slow:.5}");
    assert!(fast > 0.0, "fast step shocks the wall: {fast:.5}");
    assert!(
        slow <= 0.5 * fast,
        "slow ramp at most half the fast damage: slow {slow:.5} vs fast {fast:.5}"
    );
}

#[test]
fn hot_face_area_sums_coplanar_cell_faces() {
    // Two cells side by side under one hot face: each top face is
    // 0.5 m2, the summed hot-face area is 1.0 m2. (Old definition
    // returned the largest single cell face, 0.5 m2: RED.)
    let lo = shapes::cell_box(
        DVec3::new(-0.25, 0.0, 0.0),
        DVec3::new(0.25, 0.5, 0.1),
        FaceSurface::CutWood,
    )
    .expect("lo cell");
    let hi = shapes::cell_box(
        DVec3::new(0.25, 0.0, 0.0),
        DVec3::new(0.25, 0.5, 0.1),
        FaceSurface::CutWood,
    )
    .expect("hi cell");
    let solid = SolidBody::from_cells(vec![lo, hi], "granite", 2650.0, None);
    assert_eq!(solid.cells().len(), 2, "two cells side by side");
    let area = wall_face_area_m2(&solid);
    println!("summed hot-face area {area:.6} m2 (single cell face 0.5 m2)");
    assert!(
        (area - 1.0).abs() < 1e-9,
        "hot face sums both coplanar top faces: {area} m2"
    );
}

fn bonded_wall(damage: f64) -> WallSolid {
    let lo = shapes::cell_box(
        DVec3::new(0.0, 0.0, -0.15),
        DVec3::new(0.1, 0.1, 0.15),
        FaceSurface::CutWood,
    )
    .expect("lo cell");
    let hi = shapes::cell_box(
        DVec3::new(0.0, 0.0, 0.15),
        DVec3::new(0.1, 0.1, 0.15),
        FaceSurface::CutWood,
    )
    .expect("hi cell");
    let material = mat("granite");
    let solid = SolidBody::from_cells(vec![lo, hi], "granite", material.density, None);
    WallSolid {
        solid,
        material,
        damage,
    }
}

#[test]
fn stepping_severs_bonds_at_full_damage() {
    // Fix-round minor 7(a): stepping (not a direct hook call) a
    // bonded multi-cell wall at full seeded damage severs its
    // internal bonds; at zero damage none sever. (Pre-fix,
    // stepping severed nothing: RED — the accessor did not exist
    // and no wiring ran.)
    for (seed, severed) in [(1.0f64, true), (0.0f64, false)] {
        let w = bonded_wall(seed);
        let mut island = WallIsland::new(
            std::slice::from_ref(&w),
            &WallBuild {
                ambient_k: AMBIENT,
                pressure_pa: 101_325.0,
                gravity: 9.81,
                contents_area_m2: 2.0,
                contents_emissivity: 0.9,
                cavity_k: Some(AMBIENT),
            },
        );
        for _ in 0..3 {
            island.step(1.0, None);
        }
        let bonds = island.unit_solid(0).bonds_with_law(None);
        assert!(!bonds.is_empty(), "two stacked cells share a bond");
        if severed {
            assert!(
                bonds.iter().all(|b| (b.damage - 1.0).abs() < 1e-12),
                "stepping at full damage severs every internal bond"
            );
        } else {
            assert!(
                bonds.iter().all(|b| b.damage.abs() < 1e-12),
                "stepping at zero damage severs none"
            );
        }
    }
}

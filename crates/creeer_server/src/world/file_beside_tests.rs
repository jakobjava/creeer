//! What stands beside a file, over the face it is on, is not cut by it (ADR-0155).

use super::*;

/// The gap's width and depth, and the tooth's between it and the next (m); how far aside it leans, as
/// in a piece stood turned in the vice (rad).
const GAP: f64 = 0.010;
const DEEP: f64 = 0.014;
const TOOTH: f64 = 0.014;
const TURNED: f64 = 0.35;

/// Flat on the floor of a gap narrower than itself, a file takes that floor and cuts nothing out of
/// the teeth to either side. (It cut a slit under them at the floor's level, and from the next gap the
/// rest of it: a finished tooth all but came off; the user, 2026-12-29: "i do not want bugs where
/// working on the piece can cause cuts like this which can mess up all the work".)
#[test]
fn a_file_wider_than_its_gap_cuts_nothing_from_the_teeth() {
    let mut f = Filer::before_the_gap();
    let surface = FaceSurface::CutWood;
    let half = 0.5 * BLANK;
    let block = SolidBase::Box { half, surface };
    let mut blank = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
    let (s, c) = det::sin_cos(TURNED);
    // (The blank's own: down the gap, and across it.)
    let (into, across) = (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s));
    let mouth = |side: f64| DVec3::Z * half.z + across * (0.5 * side * (GAP + TOOTH));
    for side in [-1.0, 1.0] {
        blank.apply(SolidCut::Kerf {
            point: mouth(side),
            normal: across,
            kerf: GAP,
            extent: PlaneExtent {
                center: mouth(side),
                along: into,
                half_along: DEEP,
                across: DVec3::Y,
                half_across: 0.013,
            },
            surface,
        });
    }
    f.w.commit_solid(f.site.board, blank, None);
    wait(&mut f.w, f.ada, 60);
    let (before, density) = (f.mass(), f.w.solids.bodies[&f.site.board].density);
    let feels = |f: &Filer, from: DVec3, way: DVec3| {
        let solid = &f.w.solids.bodies[&f.site.board];
        (solid.raycast(from, way, 0.1)).map_or(0.1, |hit| hit.distance)
    };
    for side in [-1.0, 1.0] {
        for _ in 0..200 {
            let on = mouth(side) + into * feels(&f, mouth(side), into);
            let (pos, turn) = (f.w.piece_world_pose(f.site.board)).expect("posed");
            #[allow(clippy::cast_precision_loss)]
            let seen = f.w.tick as f64;
            let stroke = Stroke {
                target: Target {
                    body: Some(f.site.board),
                    at: pos + turn * on,
                    seen,
                },
                into: turn * into,
                along: turn * DVec3::Y,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: false,
            };
            f.w.stroke(f.ada, &stroke).expect("filed");
            wait(&mut f.w, f.ada, 1);
        }
        let deep = feels(&f, mouth(side), into) - DEEP;
        // (Up from the new floor: how far it is to the walls.)
        let mut widest = 0.0_f64;
        for k in 1..60 {
            let at = mouth(side) + into * (DEEP + deep - 1e-4 * f64::from(k));
            let to = [across, -across].map(|way| feels(&f, at, way));
            widest = widest.max(to[0] + to[1]);
        }
        println!(
            "side {side}: {:.2} mm deeper, walls {:.2} mm apart at most",
            1e3 * deep,
            1e3 * widest
        );
        assert!(deep > 5e-4, "it does not file the floor: {deep} m");
        assert!(widest < GAP + 1e-4, "a slit into a tooth: {widest} m wide");
    }
    let gone = (before - f.mass()) / density;
    println!("{:.1} mm3 gone", 1e9 * gone);
    assert_eq!(f.w.solids.bodies.len(), 1, "it came apart");
}

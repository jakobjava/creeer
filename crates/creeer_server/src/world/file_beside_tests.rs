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

/// A spike on a gap's floor is filed off straight from the side: the file level just over the floor,
/// its edge against the spike, goes through the foot of it as a hand presses it on; the floor stays
/// as it is and so do the teeth. (The user, 2026-12-29: "it becomes difficult to remove things like
/// spikes. the file should be independent of the piece".)
#[test]
fn tick_budget_a_spike_is_filed_off_from_the_side() {
    /// The gap's half width and its depth, the spike's width and its height (m).
    const HALF: f64 = 0.024;
    const DEEP: f64 = 0.030;
    const SPIKE: (f64, f64) = (0.003, 0.012);
    const OVER: f64 = 0.4e-3;
    let mut f = Filer::before_the_gap();
    let surface = FaceSurface::CutWood;
    let half = 0.5 * BLANK;
    let block = SolidBase::Box { half, surface };
    let mut blank = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
    let mut saws = |x: f64, kerf: f64, deep: f64| {
        let point = DVec3::new(x, 0.0, half.z);
        blank.apply(SolidCut::Kerf {
            point,
            normal: DVec3::X,
            kerf,
            extent: PlaneExtent {
                center: point,
                along: DVec3::Z,
                half_along: deep,
                across: DVec3::Y,
                half_across: 0.03,
            },
            surface,
        });
    };
    let beside = HALF - 0.5 * SPIKE.0;
    saws(-0.5 * (HALF + 0.5 * SPIKE.0), beside, DEEP);
    saws(0.5 * (HALF + 0.5 * SPIKE.0), beside, DEEP);
    saws(0.0, 2.0 * SPIKE.0, DEEP - SPIKE.1);
    f.w.commit_solid(f.site.board, blank, None);
    wait(&mut f.w, f.ada, 60);
    let cog = f.site.cog.clone();
    let (up, east) = (cog.up(), cog.east);
    let places = [-0.030, -0.018, -0.006, 0.006, 0.018, 0.030];
    let before = places.map(|x| f.deep(x));
    let (spike, first) = (f.deep(0.0), f.mass());
    println!("the gap {before:.4?} m deep, the spike's top {spike:.4}");
    // (Its middle half its thickness over what it slides on.)
    let high = f.top - up * (before[2] - OVER - 0.5 * WIDE);
    let (mut strokes, mut was) = (0, f64::MAX);
    loop {
        let from = high - east * 0.012;
        let at = f
            .rests(f.site.board, from, east, (WIDE, FLAT))
            .expect("the tooth");
        let gone = (at - f.top).dot(east);
        // (Through it there is nothing to press on any more, up to the tooth.)
        if gone > was + 1.2e-3 {
            break;
        }
        was = gone;
        strokes += 1;
        assert!(strokes < 400, "it is not through: at {gone} m");
        #[allow(clippy::cast_precision_loss)]
        let seen = f.w.tick as f64;
        let stroke = Stroke {
            target: Target {
                body: Some(f.site.board),
                at,
                seen,
            },
            into: east,
            along: cog.north,
            travel: 0.015,
            swept: DVec3::ZERO,
            narrow: true,
        };
        let began = Instant::now();
        f.w.stroke(f.ada, &stroke).expect("filed");
        wait(&mut f.w, f.ada, 1);
        f.worst = f.worst.max(began.elapsed().as_secs_f64() * 1e3);
    }
    let left = f.deep(0.0);
    let gone = (first - f.mass()) / 430.0;
    println!(
        "{strokes} strokes, {:.0} mm3 gone, {:.2} mm of it left, worst {:.2} ms, {} pieces",
        1e9 * gone,
        1e3 * (before[2] - left),
        f.worst,
        f.w.solids.bodies.len()
    );
    // (What it goes through is as thick as it is; what stood on that came off.)
    assert!(
        before[2] - left < 1.0e-3,
        "{left} m deep, the floor {}",
        before[2]
    );
    for (x, was) in places.into_iter().zip(before) {
        let off = f.deep(x) - was;
        assert!(off.abs() < 1e-4, "at {x} it is {off} m deeper");
    }
    #[cfg(not(debug_assertions))]
    assert!(f.worst < 5.0, "{:.2} ms", f.worst);
}

/// Over a cleft narrower than it is, its middle over nothing, a file rubs down both sides.
/// (Its middle line met no wood, and it took none; seen 2026-12-26.)
#[test]
fn a_file_over_a_narrow_cleft_files_both_its_sides() {
    let mut f = Filer::before_the_gap();
    // (Where the cuts cross the gap is a kerf wide: over that it rests on both sides.)
    let from = f.top + f.site.cog.up() * 0.01;
    let before = f.mass();
    for _ in 0..200 {
        #[allow(clippy::cast_precision_loss)]
        let seen = f.w.tick as f64;
        let cog = &f.site.cog;
        let stroke = Stroke {
            target: Target {
                body: Some(f.site.board),
                at: (f.rests(f.site.board, from, -cog.up(), (WIDE, FLAT))).expect("wood there"),
                seen,
            },
            into: -cog.up(),
            along: cog.north,
            travel: 0.015,
            swept: DVec3::ZERO,
            narrow: true,
        };
        f.w.stroke(f.ada, &stroke).expect("filed");
        wait(&mut f.w, f.ada, 1);
    }
    let gone = before - f.mass();
    println!("{:.3} g gone", 1e3 * gone);
    assert!(gone > 1e-4, "it took {gone} kg");
}

/// Over the seam between the board and a wedge sawn out of it that lies there still, the file works
/// on the one it is told, though its middle is over the other or over nothing.
/// (It took nothing, and nothing was said; seen 2026-12-26.)
#[test]
fn a_file_over_a_seam_files_what_is_beside_its_middle() {
    let mut f = Filer::before_the_gap();
    let surface = FaceSurface::CutWood;
    let half = 0.5 * BLANK;
    let block = SolidBase::Box { half, surface };
    let mut blank = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
    for side in [-1.0, 1.0] {
        let (s, c) = det::sin_cos(-side * LEANS);
        let (into, normal) = (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s));
        let point = DVec3::new(side * SIDE, 0.0, half.z);
        blank.apply(SolidCut::Kerf {
            point,
            normal,
            kerf: 0.0022,
            extent: PlaneExtent {
                center: point + into * 0.045,
                along: into,
                half_along: 0.047,
                across: DVec3::Y,
                half_across: 0.013,
            },
            surface,
        });
    }
    f.w.commit_solid(f.site.board, blank, None);
    wait(&mut f.w, f.ada, 60);
    let ids: Vec<EntityId> = f.w.solids.bodies.keys().copied().collect();
    assert_eq!(ids.len(), 2, "no wedge");
    for id in ids {
        let before = f.w.solids.bodies[&id].mass();
        for _ in 0..60 {
            #[allow(clippy::cast_precision_loss)]
            let seen = f.w.tick as f64;
            let cog = &f.site.cog;
            let from = f.top + cog.east * SIDE + cog.up() * 0.01;
            let Some(at) = f.rests(id, from, -cog.up(), (WIDE, FLAT)) else {
                break; // (All of it that was under the file is gone.)
            };
            let stroke = Stroke {
                target: Target {
                    body: Some(id),
                    at,
                    seen,
                },
                into: -cog.up(),
                along: cog.north,
                travel: 0.015,
                swept: DVec3::ZERO,
                narrow: true,
            };
            f.w.stroke(f.ada, &stroke).expect("filed");
            wait(&mut f.w, f.ada, 1);
        }
        let gone = before - f.w.solids.bodies[&id].mass();
        println!("{id:?}: {:.3} g gone", 1e3 * gone);
        if before < 0.1 {
            // (All of the wedge that is under it, its side slanting back below.)
            let wide = 0.5 * WIDE - 0.5 * 0.0022 / det::sin_cos(LEANS).1;
            let under = 0.5 * wide * wide / det::tan(LEANS) * BLANK.y;
            let share = gone / (under * f.w.solids.bodies[&id].density);
            assert!((share - 1.0).abs() < 0.15, "{share} of what is under it");
        }
        assert!(gone > 0.0, "it took none of {id:?}");
    }
}

/// On a slanting floor only the file's corner lies on: however long the strokes, it goes down a bite at
/// a time, so that the hand comes after it. (One stroke went 3 mm down in a notch; the file hung over
/// that and filed no more. Filmed 2026-12-29.)
#[test]
fn on_its_corner_a_file_goes_down_a_bite_at_a_time() {
    /// How deep the gap is and how wide (m), and how its floor slants, across the file and along (rad).
    const DEEP: f64 = 0.030;
    const GAP: f64 = 0.040;
    const SLANTS: (f64, f64) = (0.5, 0.3);
    let mut f = Filer::before_the_gap();
    let surface = FaceSurface::CutWood;
    let half = 0.5 * BLANK;
    let block = SolidBase::Box { half, surface };
    let mut blank = SolidBody::from_base(block, "spruce_c24", 430.0, Some(DVec3::X));
    let slants = DQuat::from_axis_angle(DVec3::Y, SLANTS.0);
    let turn = slants * DQuat::from_axis_angle(DVec3::X, SLANTS.1);
    let center = DVec3::new(0.0, 0.0, half.z);
    blank.apply(SolidCut::Kerf {
        point: center,
        normal: turn * DVec3::X,
        kerf: GAP,
        extent: PlaneExtent {
            center,
            along: turn * DVec3::Z,
            half_along: DEEP,
            across: turn * DVec3::Y,
            half_across: 0.05,
        },
        surface,
    });
    f.w.commit_solid(f.site.board, blank, None);
    wait(&mut f.w, f.ada, 60);
    let cog = f.site.cog.clone();
    let (into, from) = (-cog.up(), f.top + cog.up() * 0.01);
    let lies = |f: &Filer| f.rests(f.site.board, from, into, (WIDE, FLAT));
    let mut was = lies(&f).expect("the floor");
    let first = was;
    let mut most = 0.0_f64;
    for _ in 0..12 {
        #[allow(clippy::cast_precision_loss)]
        let seen = f.w.tick as f64;
        let stroke = Stroke {
            target: Target {
                body: Some(f.site.board),
                at: was,
                seen,
            },
            into,
            along: cog.north,
            travel: 0.068,
            swept: DVec3::ZERO,
            narrow: true,
        };
        f.w.stroke(f.ada, &stroke).expect("filed");
        wait(&mut f.w, f.ada, 1);
        let now = lies(&f).expect("the floor");
        most = most.max((now - was).dot(into));
        was = now;
    }
    let gone = (was - first).dot(into);
    println!(
        "{:.2} mm at once at most, {:.2} mm in all",
        1e3 * most,
        1e3 * gone
    );
    // (The hand comes 2.2 mm after what it is on.)
    assert!(gone > 2.0e-3 && most < 2.0e-3, "{most} m at once, {gone} m");
}

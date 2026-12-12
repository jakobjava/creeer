use super::*;
use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};

fn top() -> BenchTop {
    BenchTop {
        point: DVec3::new(0.0, 0.9, 0.0),
        up: DVec3::Y,
        tangent: DVec3::X,
        area: 0.4,
        span_min: -0.4,
        span_max: 0.4,
    }
}

fn entered() -> BenchCam {
    BenchCam {
        top: Some(top()),
        body: Some(EntityId(3)),
        stance_centre: DVec3::new(0.0, 1.0, -0.55),
        ..BenchCam::default()
    }
}

#[test]
fn the_wheel_slides_the_anchor_along_the_top_and_no_farther() {
    let mut cam = entered();
    assert!(cam.wheel(4.0));
    assert!((cam.anchor().expect("anchored").x - 0.2).abs() < 1e-12);
    assert!(cam.wheel(100.0));
    assert!(
        (cam.anchor().expect("anchored").x - 0.4).abs() < 1e-12,
        "clamped at the top's end"
    );
    assert!(cam.wheel(-100.0));
    assert!((cam.anchor().expect("anchored").x + 0.4).abs() < 1e-12);
    let mut off = BenchCam::default();
    assert!(!off.wheel(1.0), "no slide without a stance");
}

#[test]
fn the_look_slows_to_the_bench_gain_as_it_settles() {
    let mut cam = entered();
    assert!(
        (cam.gain() - 1.0).abs() < 1e-12,
        "walking pace until settled"
    );
    cam.fade = 1.0;
    assert!(
        (cam.gain() - GAIN).abs() < 1e-12,
        "a third of the pace at the bench"
    );
    cam.look(1000.0, 0.0);
    assert!(
        cam.look_yaw <= -0.1 && cam.look_yaw >= -LOOK_MAX.0,
        "turned right, clamped: {}",
        cam.look_yaw
    );
    cam.look(0.0, -1000.0);
    assert!(cam.look_pitch > 0.0, "mouse up looks up about the anchor");
}

#[test]
fn bench_rays_land_on_the_workpiece_where_the_aim_paths_agree() {
    // Aim accuracy at the bench (step 4's gate, at the aim seam): rays
    // from the bench camera pose, pitched down at the workpiece solid on
    // the top, meet the same surface the world-pose raycast (the server
    // aim's own transform) finds — the connection-level median is
    // measured in `creeer_server`'s aim tests.
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.4, 0.05, 0.25),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let piece = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.15, 0.026, 0.15),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    let feet = DVec3::ZERO;
    let measured = bench_top(
        &slab,
        DVec3::new(0.0, 0.85, 0.0),
        DQuat::IDENTITY,
        DVec3::new(0.0, 0.9, 0.0),
        feet,
        DVec3::new(0.0, 1.45, -0.4),
    )
    .expect("the slab is a bench top");
    let mut cam = BenchCam {
        top: Some(measured),
        body: Some(EntityId(1)),
        stance_centre: DVec3::new(0.0, 1.0, -0.55),
        fade: 1.0,
        ..BenchCam::default()
    };
    let avatar = DVec3::new(0.0, 1.0, -0.55);
    let (pos, fwd) = cam.pose(avatar).expect("bench pose");
    assert!(
        fwd.dot(measured.up) < -0.8,
        "pitched down at the anchor: {fwd}"
    );
    // A grid of rays about the bench forward, at the workpiece sitting
    // on the top (its centre at the anchor, top 0.026 over the slab).
    let piece_pos = measured.point + measured.up * 0.026;
    let depth = measured.up.cross(measured.tangent).normalize();
    let mut errors: Vec<f64> = Vec::new();
    for a in [-0.12, -0.06, 0.0, 0.06, 0.12] {
        for b in [-0.1, -0.05, 0.0, 0.05, 0.1] {
            let aim_at = piece_pos + measured.up * 0.026 + depth * a + measured.tangent * b;
            let dir = (aim_at - pos).normalize();
            // Client surface point: the solid raycast in world pose.
            let hit_world = piece
                .raycast(pos - piece_pos, dir, 2.0)
                .map(|h| piece_pos + h.point);
            let err = match hit_world {
                Some(p) => (p - aim_at).length(),
                None => f64::INFINITY,
            };
            if err.is_finite() {
                errors.push(err);
            }
        }
    }
    errors.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(errors.len(), 25, "every grid ray met the workpiece");
    let median = errors[errors.len() / 2];
    let max = *errors.last().expect("nonempty");
    println!(
        "bench ray grid: {} rays, median {median:.4} m, max {max:.4} m",
        errors.len()
    );
    assert!(median <= 0.005, "median {median} m over the 5 mm gate");
    assert!(max <= 0.005, "max {max} m: every ray met where aimed");
    // The entry snapshot blends from the walking pose: unblended until
    // aimed, the fade is what the follow applies (gain checked above).
    cam.fade = 0.0;
    assert!((cam.gain() - 1.0).abs() < 1e-12);
}

use super::*;
use crate::solid::{FaceSurface, SolidBase};

const FEET: DVec3 = DVec3::ZERO;
fn slab(half: DVec3) -> SolidBody {
    let base = SolidBase::Box {
        half,
        surface: FaceSurface::CutWood,
    };
    SolidBody::from_base(base, "spruce_c24", 500.0, Some(DVec3::X))
}
fn shoulders() -> DVec3 {
    DVec3::new(0.1, 1.45, 0.3)
}
fn aim() -> DVec3 {
    DVec3::new(0.1, 0.9, 0.05)
}

#[test]
fn a_level_top_at_bench_height_qualifies() {
    let body = slab(DVec3::new(0.4, 0.05, 0.25));
    let top = bench_top(
        &body,
        DVec3::new(0.0, 0.85, 0.0),
        DQuat::IDENTITY,
        aim(),
        FEET,
        shoulders(),
    )
    .expect("a 0.90 m, 0.4 m2 top is a work surface");
    assert!((top.area - 0.4).abs() < 1e-9, "area {}", top.area);
    assert!((top.point.y - 0.9).abs() < 1e-9, "point {}", top.point);
    assert!((top.up - DVec3::Y).length() < 1e-9, "up {}", top.up);
    assert!(top.tangent.x.abs() > 0.99, "tangent {}", top.tangent);
    assert!(
        top.span_min < 0.0 && top.span_max > 0.0,
        "span {}..{}",
        top.span_min,
        top.span_max
    );
    assert!((top.span_max - top.span_min - 0.8).abs() < 1e-9);
}

#[test]
fn a_slope_past_ten_degrees_is_no_top() {
    let body = slab(DVec3::new(0.4, 0.05, 0.25));
    let tilt = DQuat::from_axis_angle(DVec3::X, 20.0_f64.to_radians());
    assert!(
        bench_top(
            &body,
            DVec3::new(0.0, 0.85, 0.0),
            tilt,
            aim(),
            FEET,
            shoulders()
        )
        .is_none()
    );
}

#[test]
fn a_top_under_a_tenth_of_a_square_metre_is_no_bench() {
    let body = slab(DVec3::new(0.125, 0.05, 0.1));
    assert!(
        bench_top(
            &body,
            DVec3::new(0.0, 0.85, 0.0),
            DQuat::IDENTITY,
            aim(),
            FEET,
            shoulders()
        )
        .is_none()
    );
}

#[test]
fn a_top_outside_bench_height_is_no_bench() {
    let body = slab(DVec3::new(0.4, 0.05, 0.25));
    assert!(
        bench_top(
            &body,
            DVec3::new(0.0, 1.35, 0.0),
            DQuat::IDENTITY,
            DVec3::new(0.1, 1.4, 0.05),
            FEET,
            DVec3::new(0.1, 1.45, 0.3)
        )
        .is_none()
    );
    assert!(
        bench_top(
            &body,
            DVec3::new(0.0, 0.45, 0.0),
            DQuat::IDENTITY,
            DVec3::new(0.1, 0.5, 0.05),
            FEET,
            DVec3::new(0.1, 1.0, 0.3)
        )
        .is_none()
    );
}

#[test]
fn an_aim_beyond_arms_reach_is_no_stance() {
    let body = slab(DVec3::new(0.4, 0.05, 0.25));
    let far = DVec3::new(0.1, 1.45, 1.2);
    assert!(
        bench_top(
            &body,
            DVec3::new(0.0, 0.85, 0.0),
            DQuat::IDENTITY,
            aim(),
            FEET,
            far
        )
        .is_none()
    );
}

#[test]
fn the_pose_turns_the_measurement_and_the_camera_looks_down_sixty_degrees() {
    let body = slab(DVec3::new(0.4, 0.05, 0.25));
    let yaw = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2);
    let top = bench_top(
        &body,
        DVec3::new(0.0, 0.85, 0.0),
        yaw,
        aim(),
        FEET,
        shoulders(),
    )
    .expect("yaw does not unlevel a top");
    assert!(top.tangent.z.abs() > 0.99, "tangent {}", top.tangent);
    let (pos, fwd) = top.view_from(0.0, DVec3::new(0.0, 1.0, -2.0));
    assert!(((pos - top.point).length() - 0.60).abs() < 0.01);
    assert!((-fwd.dot(top.up) - 0.866).abs() < 0.01);
    assert!(pos.z < top.point.z);
}

#[test]
fn slatted_boxes_with_a_small_hook_batten_and_loose_box_qualify() {
    let mut boxes = Vec::new();
    for i in 0u8..10 {
        let x = -0.595 + f64::from(i) * 0.132;
        boxes.push((
            DVec3::new(x, 0.8725, 0.0),
            DQuat::IDENTITY,
            DVec3::new(0.055, 0.0275, 0.28),
        ));
    }
    boxes.push((
        DVec3::new(0.0, 0.91, -0.2675),
        DQuat::IDENTITY,
        DVec3::new(0.225, 0.01, 0.0125),
    ));
    let top = bench_top_boxes(&boxes, aim(), FEET, shoulders()).expect("slatted bench top");
    assert!(
        (top.point.y - 0.90).abs() < 1e-9,
        "ignores 0.92 m batten: {}",
        top.point.y
    );
    assert!(
        (top.area - 0.616).abs() < 1e-6,
        "10 slats area {}",
        top.area
    );
    assert!(top.tangent.x.abs() > 0.99, "runs along X: {}", top.tangent);
    let loose = bench_top_box(
        DVec3::new(0.0, 0.92, 0.0),
        DQuat::IDENTITY,
        DVec3::new(0.175, 0.02, 0.175),
        DVec3::new(0.0, 0.94, 0.0),
        FEET,
        shoulders(),
    )
    .expect("35 cm blank");
    assert!((loose.point.y - 0.94).abs() < 1e-9);
    assert!((loose.area - 0.1225).abs() < 1e-9);
}

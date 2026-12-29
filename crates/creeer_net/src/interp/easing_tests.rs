use super::*;

/// The quintic correction meets its conditions at both ends, numerically: at
/// the anchor it is the offset, velocity and acceleration differences; at the
/// span's end all three are zero — in particular the acceleration, whose basis
/// once returned the full acceleration difference there.
#[test]
fn the_blend_curve_is_c2_at_both_ends() {
    let blend = Blend {
        offset: DVec3::new(0.4, -1.2, 2.0),
        vel: DVec3::new(0.03, 0.05, -0.02),
        accel: DVec3::new(0.001, -0.004, 0.002),
        turn: DQuat::IDENTITY,
        at: 10.0,
        span: 24.0,
        quick: 24.0,
    };
    let (offset, vel, accel) = blend.curve(10.0);
    assert!((offset - blend.offset).length() < 1e-12, "{offset:?}");
    assert!((vel - blend.vel).length() < 1e-12, "{vel:?}");
    assert!((accel - blend.accel).length() < 1e-12, "{accel:?}");
    let (offset, vel, accel) = blend.curve(34.0);
    assert!(offset.length() < 1e-12, "{offset:?}");
    assert!(vel.length() < 1e-12, "{vel:?}");
    assert!(accel.length() < 1e-12, "{accel:?}");
    // The reviewer's case on its own: a pure acceleration difference ends at
    // zero acceleration, not at itself.
    let pure_accel = Blend {
        accel: DVec3::new(0.0, -1.0, 0.0),
        ..blend
    };
    let (_, _, accel) = pure_accel.curve(10.0 + pure_accel.span);
    assert!(accel.length() < 1e-12, "{accel:?}");
}

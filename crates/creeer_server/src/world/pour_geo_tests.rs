use super::*;
use creeer_math::glam::{DQuat, DVec3};

#[test]
fn box_half_cut_volume_is_exact() {
    let corners = box_corners(DVec3::ZERO, DQuat::IDENTITY, DVec3::splat(1.0));
    let n = DVec3::Y;
    let v = volume_below_plane(corners, n, 0.5);
    assert!((v - 6.0).abs() < 1e-9, "{v}");
    let v0 = volume_below_plane(corners, n, 0.0);
    assert!((v0 - 4.0).abs() < 1e-9, "{v0}");
    let vfull = volume_below_plane(corners, n, 5.0);
    assert!((vfull - 8.0).abs() < 1e-9);
    let vnone = volume_below_plane(corners, n, -5.0);
    assert!(vnone.abs() < 1e-9);
}

#[test]
fn tilted_plane_matches_the_independent_reference() {
    let corners = box_corners(DVec3::ZERO, DQuat::IDENTITY, DVec3::splat(1.0));
    let n = DVec3::new(0.3, 0.4, 0.5).normalize();
    let v = volume_below_plane(corners, n, 0.2);
    assert!((v - 5.021376461713902).abs() < 1e-9, "{v}");
    let v2 = volume_below_plane(corners, n, 1.5);
    assert!((v2 - 7.992485098169797).abs() < 1e-9, "{v2}");
}

/// Out on a planet a level pot half full keeps what it holds; tipped onto its side it does not,
/// and it runs away from the pot at the speed of its head.
#[test]
fn half_full_it_holds_level_and_runs_on_its_side_however_far_from_the_middle_of_the_world() {
    let up = DVec3::new(0.36, 0.48, 0.8);
    let at = up * 6.371e6;
    let level = DQuat::from_rotation_arc(DVec3::Y, up);
    let half = DVec3::splat(0.037);
    let held = 0.5 * 8.0 * half.element_product();
    let on = level * DVec3::X;
    let tipped = |tilt: f64| {
        let turn = DQuat::from_axis_angle(on, tilt) * level;
        outflow(box_corners(at, turn, half), held, up, 9.8)
    };
    assert!(tipped(0.0).is_none());
    assert!(tipped(0.75).is_none(), "half full it holds to 45 degrees");
    let runs = tipped(0.85).expect("past that it runs");
    let far = tipped(1.3).expect("and more, farther over");
    assert!(far.m3_s > 5.0 * runs.m3_s, "{} {}", far.m3_s, runs.m3_s);
    assert!(far.velocity.dot(up).abs() < 1e-9);
    assert!((far.lip - at).dot(far.velocity) > 0.0);
    let torricelli = DISCHARGE * (2.0 * 9.8 * far.head_m).sqrt();
    assert!((far.velocity.length() - torricelli).abs() < 1e-9);
}

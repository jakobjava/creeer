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

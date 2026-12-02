use super::{capsule_ray, member_ray};
use creeer_math::glam::DVec3;

#[test]
fn a_ray_hits_a_flat_rectangular_board_at_its_exact_face_not_its_capsule() {
    // 150 × 50 mm flat deck board (hy = 0.075 horizontal along Z, hz = 0.025 vertical along Y).
    let member = (DVec3::new(-0.5, 0.0, 0.0), DVec3::new(0.5, 0.0, 0.0));
    let hit = member_ray(
        DVec3::new(0.0, 2.0, 0.0),
        DVec3::NEG_Y,
        member,
        0.075,
        Some(([0.075, 0.025], DVec3::Z)),
    )
    .expect("hits top face");
    assert!((hit - 1.975).abs() < 1e-9, "expected 1.975 m, got {hit}");
}

#[test]
fn a_ray_meets_a_members_round_side_and_misses_beside_it() {
    let member = (DVec3::new(-1.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0));
    let hit = capsule_ray(DVec3::new(0.3, 5.0, 0.0), DVec3::NEG_Y, member, 0.1);
    assert!((hit.expect("meets it") - 4.9).abs() < 1e-12);
    assert!(capsule_ray(DVec3::new(0.3, 5.0, 0.2), DVec3::NEG_Y, member, 0.1).is_none());
    assert!(capsule_ray(DVec3::new(0.3, -5.0, 0.0), DVec3::NEG_Y, member, 0.1).is_none());
}

//! Which side a thing is set down on.

use super::*;

/// A knife lies, however it is turned: its heavy handle's butt is no side to lie on.
#[test]
fn a_thing_heavy_at_one_end_is_not_stood_on_it() {
    let corners: Vec<DVec3> = [(-0.05, 0.014), (0.06, 0.012), (0.17, 0.002)]
        .iter()
        .flat_map(|(x, r)| {
            (0..8).map(move |k| {
                let a = std::f64::consts::TAU * f64::from(k) / 8.0;
                let round = DVec3::new(0.0, creeer_math::det::cos(a), creeer_math::det::sin(a));
                DVec3::X * *x + round * *r
            })
        })
        .collect();
    let ways = Rests::of(&corners).lying(DQuat::IDENTITY, DVec3::Y);
    assert!(!ways.is_empty());
    for turn in ways {
        assert!(Rests::of(&corners).hangs(turn, DVec3::Y) < 0.03);
        let along = (turn * DVec3::X).y;
        assert!(along.abs() < 0.2, "stands: {along}");
    }
}

/// A brick held 40 degrees over is set on its flat; a post leant 25 degrees is left leaning,
/// one 5 degrees off upright is stood square.
#[test]
fn a_thing_is_set_down_on_its_flat_and_a_leant_post_left_leaning() {
    let block = |h: DVec3| {
        let c: Vec<DVec3> = (0..8)
            .map(|k| {
                let s = |b: u32| if k & b == 0 { -1.0 } else { 1.0 };
                h * DVec3::new(s(1), s(2), s(4))
            })
            .collect();
        Rests::of(&c)
    };
    let over = |deg: f64| DQuat::from_rotation_z(deg.to_radians());
    let brick = block(DVec3::new(0.1, 0.03, 0.05));
    let set = brick.flat(over(40.0), DVec3::Y, true);
    assert!((set * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9, "flat: {set}");
    let post = block(DVec3::new(0.05, 0.8, 0.05));
    let leant = over(25.0);
    assert_eq!(post.flat(leant, DVec3::Y, true), leant);
    let stood = post.flat(over(5.0), DVec3::Y, true);
    assert!(
        (stood * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9,
        "square: {stood}"
    );
    // As it came to hand it is laid along whatever is aimed at: level, or a bed of 60°.
    let slope = DVec3::new(-creeer_math::det::sin(60f64.to_radians()), 0.5, 0.0);
    for (held, floor) in [
        (over(60.0), DVec3::Y),
        (over(75.0), slope),
        (over(90.0), slope),
        (over(90.0), -slope.reflect(DVec3::Y)),
    ] {
        let along = (post.flat(held, floor, false) * DVec3::Y).dot(floor);
        assert!(along.abs() < 1e-9, "flat along {floor}: {along}");
    }
}

/// On a heap's side a small bar is laid on its broad side, not on a narrow one it would tip over
/// from, however it came to hand; and a cloth held on edge is laid flat.
#[test]
fn a_small_thing_is_laid_on_a_slope_so_that_it_stays() {
    let block = |h: DVec3| {
        let c: Vec<DVec3> = (0..8)
            .map(|k| {
                let s = |b: u32| if k & b == 0 { -1.0 } else { 1.0 };
                h * DVec3::new(s(1), s(2), s(4))
            })
            .collect();
        Rests::of(&c)
    };
    let lean = 35f64.to_radians();
    let slope = DVec3::new(
        creeer_math::det::sin(lean),
        creeer_math::det::cos(lean),
        0.0,
    );
    for h in [DVec3::new(0.03, 0.01, 0.018), DVec3::new(0.05, 0.004, 0.05)] {
        for k in 0..36 {
            let held = DQuat::from_rotation_z(f64::from(k) * 0.175) * DQuat::from_rotation_x(0.3);
            let turn = block(h).flat_on(held, (slope, DVec3::Y), false);
            let flat = (turn * DVec3::Y).dot(slope).abs();
            assert!(flat > 1.0 - 1e-9, "{h} held {held}: {flat}");
        }
    }
}

//! A pot carried and tipped with the hands, as a player does it at the forge (ADR-0168).

use super::super::Holding;
use super::super::tests::{eye_aim, pose_of};
use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;

/// Plays `secs` with the crosshair on `spot`, standing still; the most the pot `id` leant (its
/// up along the plumb, at the least).
fn play(view: &mut PlanetView, id: EntityId, spot: DVec3, walk: DVec3, secs: f64) -> f64 {
    let mut least = 1.0f64;
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(secs);
    while std::time::Instant::now() < end {
        let (_, _, camera) = eye_aim(view, spot);
        let walk = view.holding.steps_up(walk);
        view.holding.update(&camera, &mut view.session.connection);
        view.session.update(0.01, (walk, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(10));
        if let Some(p) = pose_of(view, id) {
            least = least.min((p.orientation * DVec3::Y).dot(p.position.normalize()));
        }
    }
    least
}

fn tilt(holding: &Holding) -> Option<f64> {
    holding.tipping.map(|t| t.tilt)
}

/// A pot is carried upright, however it is taken up; tipped, its lip is over what is aimed at,
/// and it is upright again once the key is let go of.
#[test]
fn a_pot_is_carried_upright_and_tipped_over_what_is_aimed_at() {
    let (mut view, site) = crate::forge_site::view().expect("the forge");
    let (pot, mould) = (site.crucible, site.bar_mould);
    for _ in 0..2000 {
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let c = &view.session.connection;
        if c.avatar().is_some() && c.items.contains_key(&pot) && pose_of(&view, pot).is_some() {
            break;
        }
    }
    let at = |view: &PlanetView, id| pose_of(view, id).expect("there").position;
    let up = site.ground.normalize();
    // Up to it, as one walks there.
    let stand = site.at(0.55, 0.0, -0.95);
    for _ in 0..40 {
        let me = view.session.connection.avatar().expect("me").position;
        let way = (stand - me).reject_from(up);
        if way.length() < 0.1 {
            break;
        }
        let on = at(&view, pot);
        play(&mut view, pot, on, way.normalize() * 1.0, 0.1);
    }
    let on = at(&view, pot) + up * 0.03;
    let (_, _, camera) = eye_aim(&view, on);
    view.grab_or_drop(&camera);
    let over = at(&view, mould) + up * 0.02;
    let leant = play(&mut view, pot, over, DVec3::ZERO, 2.0);
    assert_eq!(view.session.connection.own_load(), Some(pot), "taken up");
    // (Taken up it leans a little for a moment, 17 degrees measured: 25 are 17 mm of its rim, and
    // what fills it by four fifths stays in it.)
    assert!(leant > 0.906, "carried upright: {leant}");
    // Tipped, over the mould.
    view.holding.tips(true);
    play(&mut view, pot, over, DVec3::ZERO, 5.0);
    let p = pose_of(&view, pot).expect("the pot");
    let corner = |k: i32| {
        let s = |b: i32| if k & b == 0 { -0.045 } else { 0.045 };
        p.position + p.orientation * DVec3::new(s(1), 0.045, s(2))
    };
    let lip = (0..4)
        .map(corner)
        .min_by(|a, b| a.dot(up).total_cmp(&b.dot(up)))
        .expect("a rim");
    let (aside, high) = ((lip - over).reject_from(up).length(), (lip - over).dot(up));
    let hangs = (p.orientation * DVec3::Y).dot(up);
    println!("PROBE lip {aside:.3} m aside, {high:.3} m up; its up {hangs:.2}");
    assert!(hangs < -0.2, "tipped all the way: {hangs}");
    assert!(
        aside < 0.04 && (0.0..0.12).contains(&high),
        "{aside} {high}"
    );
    // And let go of the key.
    view.holding.tips(false);
    play(&mut view, pot, over, DVec3::ZERO, 2.0);
    let p = pose_of(&view, pot).expect("the pot");
    assert!((p.orientation * DVec3::Y).dot(up) > 0.98, "upright again");
    assert_eq!(tilt(&view.holding), None);
    assert_eq!(view.session.connection.own_load(), Some(pot), "still held");
}

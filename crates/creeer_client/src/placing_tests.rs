//! What a player does with a small thing in the hands, through the whole client and server:
//! taken, held looking about, and put down where it is aimed.

use super::tests::{drop_kit, eye_aim, joined_view, pose_of};
use super::*;
use crate::animate::{Animator, Body};
use crate::planet_view::PlanetView;

/// The frames of 10 ms in `secs`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred
fn frames(secs: f64) -> u32 {
    (secs / 0.01).round() as u32
}

/// Plays `secs` with the camera `way` from the eyes, walking `walk`, drawing the player's body
/// as the game does: the most its feet were set down anew, and how far its body went.
fn hold(
    view: &mut PlanetView,
    animator: &mut Animator,
    way: DVec3,
    walk: DVec3,
    secs: f64,
) -> (u32, f64) {
    let avatar = |v: &PlanetView| v.session.connection.avatar().expect("avatar").position;
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
    let terrain = std::sync::Arc::clone(&view.terrain);
    let start = avatar(view);
    let (mut steps, mut was) = (0, [true; 2]);
    let dt = 0.01;
    for _ in 0..frames(secs) {
        let at = avatar(view);
        let camera = crate::planet_view::place(reach::eye(at, at.normalize()), way);
        view.holding.update(&camera, &mut view.session.connection);
        view.session.update(dt, (walk, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(10));
        let c = &view.session.connection;
        let poses = c.poses();
        let load = match c.kinds.get(&own) {
            Some(creeer_net::entity::Kind::Character {
                carries: Some(h), ..
            }) => crate::held_load::load(h, &c.kinds, &poses),
            _ => None,
        };
        let me = poses[&own];
        let ground = crate::people_ground::PlanetGround::new(&terrain, c);
        animator.holding(own.0, load.as_ref());
        animator.looking(own.0, Some(way));
        animator.bones(
            own.0,
            &Body::Standing(me.position, me.orientation),
            dt,
            &ground,
        );
        if let Some(feet) = animator.feet(own.0) {
            for s in 0..2 {
                steps += u32::from(feet[s].1 && !was[s]);
                was[s] = feet[s].1;
            }
        }
    }
    (steps, (avatar(view) - start).length())
}

fn ground(view: &PlanetView, p: DVec3) -> DVec3 {
    let t = &view.terrain;
    p.normalize() * (t.planet().datum.radius(p) + t.surface_height(p))
}

/// The view, the way ahead on the level and up, and a clay lump taken from the ground ahead.
fn with_a_lump() -> (PlanetView, DVec3, DVec3, EntityId) {
    let mut view = joined_view();
    let (ahead, up, lump) = take_a_lump(&mut view);
    (view, ahead, up, lump)
}

fn take_a_lump(view: &mut PlanetView) -> (DVec3, DVec3, EntityId) {
    let at = view.session.connection.avatar().expect("avatar").position;
    let up = at.normalize();
    let ahead = DVec3::X.reject_from(up).normalize();
    let lies = ground(view, at + ahead * 0.9) + up * 0.1;
    let lump = drop_kit(view, "clay lump", lies);
    let (_, _, camera) = eye_aim(view, pose_of(view, lump).expect("lump").position);
    view.grab_or_drop(&camera);
    look(view, lies, 0.5);
    assert_eq!(view.session.connection.own_load(), Some(lump), "taken");
    (ahead, up, lump)
}

/// Looks at `spot` for `secs`, holding.
fn look(view: &mut PlanetView, spot: DVec3, secs: f64) {
    for _ in 0..frames(secs) {
        let (_, _, camera) = eye_aim(view, spot);
        view.holding.update(&camera, &mut view.session.connection);
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn g_puts_a_thing_down_where_the_crosshair_is() {
    let (mut view, ahead, up, mut lump) = with_a_lump();
    let me = view.session.connection.avatar().expect("avatar").position;
    let side = up.cross(ahead);
    let mut tried = Vec::new();
    for (on, off) in [(0.8, 0.0), (1.2, 0.3), (0.6, -0.3)] {
        let spot = ground(&view, me + ahead * on + side * off);
        look(&mut view, spot, 0.4);
        // Tapped.
        let (_, _, camera) = eye_aim(&view, spot);
        view.grab_or_drop(&camera);
        assert!(view.holding.is_placing(), "it is being put down");
        view.holding.release_placing();
        let (mut from, mut most) = (0.0f64, f64::MIN);
        let mut was = pose_of(&view, lump).expect("lump").position;
        let mut let_go = None;
        for k in 0..220 {
            look(&mut view, spot, 0.01);
            // (Come to rest on the ground, a small thing is told as lying there, no body.)
            let Some(now) = pose_of(&view, lump).map(|p| p.position) else {
                break;
            };
            if view.session.connection.own_load().is_none() {
                if let_go.is_none() {
                    (let_go, from) = (Some(k), now.dot(up));
                }
                most = most.max(now.dot(up));
            }
            was = now;
        }
        let off = (was - spot).reject_from(up).length();
        let (fell, rose) = (from - was.dot(up), most - from);
        tried.push(format!(
            "off {off:.3} m, let go after {let_go:?} frames, fell {fell:.3} m, rose {rose:.3} m"
        ));
        assert!(let_go.is_some(), "let go: {tried:?}");
        assert!(off < 0.05, "where it was aimed: {tried:?}");
        assert!(
            fell < 0.02 && rose < 0.01,
            "set down, not dropped: {tried:?}"
        );
        (_, _, lump) = take_a_lump(&mut view);
    }
    println!("PROBE placed {tried:?}");
}

#[test]
fn g_held_follows_the_crosshair_until_let_go() {
    let (mut view, ahead, up, lump) = with_a_lump();
    let me = view.session.connection.avatar().expect("avatar").position;
    let (first, then) = (
        ground(&view, me + ahead * 0.7),
        ground(&view, me + ahead * 1.0 + up.cross(ahead) * 0.3),
    );
    let (_, _, camera) = eye_aim(&view, first);
    view.grab_or_drop(&camera);
    look(&mut view, first, 0.8);
    look(&mut view, then, 1.0);
    assert_eq!(view.session.connection.own_load(), Some(lump), "still held");
    let at = pose_of(&view, lump).expect("lump").position;
    assert!(
        (at - then).reject_from(up).length() < 0.05,
        "followed the crosshair"
    );
    view.holding.release_placing();
    let mut at = at;
    for _ in 0..150 {
        look(&mut view, first, 0.01);
        at = pose_of(&view, lump).map_or(at, |p| p.position);
    }
    assert_eq!(view.session.connection.own_load(), None, "let go");
    let off = (at - then).reject_from(up).length();
    assert!(
        off < 0.05,
        "stays where it was put, looking away: {off} m off"
    );
}

#[test]
fn held_looking_down_it_stays_clear_of_the_holder() {
    let (mut view, ahead, up, lump) = with_a_lump();
    let mut animator = Animator::default();
    // (Turned to face that way first: up to half a turn on the spot.)
    hold(&mut view, &mut animator, ahead, DVec3::ZERO, 4.0);
    for deg in [0.0f64, 30.0, 50.0, 70.0, 85.0] {
        let (s, c) = creeer_math::det::sin_cos(deg.to_radians());
        let way = ahead * c - up * s;
        hold(&mut view, &mut animator, way, DVec3::ZERO, 0.6);
        let (steps, drift) = hold(&mut view, &mut animator, way, DVec3::ZERO, 0.8);
        let me = view.session.connection.avatar().expect("avatar").position;
        let off = pose_of(&view, lump).expect("lump").position - me;
        let clear = off.reject_from(up).length();
        println!(
            "PROBE down {deg}: steps {steps}, drift {drift:.4}, ahead {clear:.3}, up {:.3}",
            off.dot(up) + creeer_sim::character::heights().0
        );
        assert!(
            clear > 0.34,
            "looking {deg} down it is held {clear} m from the body's axis"
        );
        assert_eq!(steps, 0, "looking {deg} down the feet stand still");
        assert!(
            drift < 0.01,
            "looking {deg} down the body stands still: {drift} m"
        );
    }
}

#[test]
fn feet_rest_on_a_round_pole_stood_on() {
    let mut view = joined_view();
    let mut animator = Animator::default();
    let at = view.session.connection.avatar().expect("avatar").position;
    let up = at.normalize();
    let ahead = DVec3::X.reject_from(up).normalize();
    let side = up.cross(ahead);
    let lies = ground(&view, at + side * 0.8) + up * 0.1;
    let pole = drop_kit(&mut view, "pole", lies);
    let high = |view: &PlanetView| {
        let me = view.session.connection.avatar().expect("avatar").position;
        (me - ground(view, me)).dot(up) - creeer_sim::character::heights().0
    };
    let mut most = 0.0f64;
    for _ in 0..40 {
        hold(&mut view, &mut animator, ahead, side * 0.8, 0.05);
        most = most.max(high(&view));
        let me = view.session.connection.avatar().expect("avatar").position;
        if (me - at).dot(side) > 0.7 {
            break;
        }
    }
    let me = view.session.connection.avatar().expect("avatar").position;
    println!(
        "PROBE walked {:.3}, pole {:?}, highest {most:.3}",
        (me - at).dot(side),
        pose_of(&view, pole).map(|p| ((p.position - at).dot(side), (p.position - at).dot(ahead)))
    );
    hold(&mut view, &mut animator, ahead, DVec3::ZERO, 1.5);
    let high = high(&view);
    let each: Vec<u32> = (0..4)
        .map(|_| hold(&mut view, &mut animator, ahead, DVec3::ZERO, 0.75).0)
        .collect();
    println!("PROBE steps each 0.75 s {each:?}");
    let (steps, drift) = hold(&mut view, &mut animator, ahead, DVec3::ZERO, 3.0);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
    let feet = animator.feet(own.0);
    let over = feet.map(|f| f.map(|(p, down)| ((p - ground(&view, p)).dot(up), down)));
    println!(
        "PROBE on the pole: body {high:.3} m up, steps {steps}, drift {drift:.4}, feet {over:?}"
    );
    assert_eq!(steps, 0, "standing over it the feet are still");
    // And a foot on it stands on it, not through it.
    let on = pose_of(&view, pole).expect("pole").position;
    let g = crate::people_ground::PlanetGround::new(&view.terrain, &view.session.connection);
    let under = crate::animate::feet::Ground::under(&g, on + up * 0.5, up)
        .expect("ground")
        .0;
    let above = (under - on).dot(up);
    assert!(
        (above - 0.06).abs() < 0.005,
        "the pole's top is found under a foot: {above} m"
    );
}

/// (Before, the hand sprang round the thing at 4 to 5 m/s as another side of it came to face
/// it.)
#[test]
fn looking_about_the_hands_move_no_faster_than_a_reach() {
    for what in ["chert flake", "stick", "granite block"] {
        let mut view = joined_view();
        let mut animator = Animator::default();
        let at = view.session.connection.avatar().expect("avatar").position;
        let up = at.normalize();
        let ahead = DVec3::X.reject_from(up).normalize();
        let side = up.cross(ahead);
        let lies = ground(&view, at + ahead * 0.9) + up * 0.1;
        look(&mut view, lies, 0.1);
        let item = drop_kit(&mut view, what, lies);
        let (_, _, camera) = eye_aim(&view, pose_of(&view, item).map_or(lies, |p| p.position));
        view.grab_or_drop(&camera);
        look(&mut view, lies, 0.5);
        assert!(view.session.connection.own_load().is_some(), "{what} taken");
        let own = view
            .session
            .connection
            .welcome
            .as_ref()
            .expect("joined")
            .avatar;
        let terrain = std::sync::Arc::clone(&view.terrain);
        for deg in [10.0f64, 60.0] {
            let (s, c) = creeer_math::det::sin_cos(deg.to_radians());
            let mut most = [0.0f64; 14];
            let mut was: Vec<DVec3> = Vec::new();
            for k in 0..220 {
                // Looking about as a player does: 15 degrees either way, once in 1.2 s.
                let a = 0.26 * creeer_math::det::sin_cos(f64::from(k) * 0.052).0;
                let (sa, ca) = creeer_math::det::sin_cos(a);
                let way = (ahead * ca + side * sa) * c - up * s;
                let me = view.session.connection.avatar().expect("avatar").position;
                let camera = crate::planet_view::place(reach::eye(me, up), way);
                view.holding.update(&camera, &mut view.session.connection);
                view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
                std::thread::sleep(std::time::Duration::from_millis(8));
                let c = &view.session.connection;
                let poses = c.poses();
                let load = match c.kinds.get(&own) {
                    Some(creeer_net::entity::Kind::Character {
                        carries: Some(h), ..
                    }) => crate::held_load::load(h, &c.kinds, &poses),
                    _ => None,
                };
                let me = poses[&own];
                let g = crate::people_ground::PlanetGround::new(&terrain, c);
                animator.holding(own.0, load.as_ref());
                animator.looking(own.0, Some(way));
                let bones = animator.bones(
                    own.0,
                    &Body::Standing(me.position, me.orientation),
                    0.01,
                    &g,
                );
                let centres = creeer_sim::character::bones::centres();
                let now: Vec<DVec3> = bones
                    .iter()
                    .zip(centres)
                    .map(|(b, c)| b.transform_point(c))
                    .collect();
                if k >= 100 && !was.is_empty() {
                    for b in 0..14 {
                        let d = (now[b] - was[b]).length();
                        most[b] = most[b].max(d / 0.01);
                    }
                }
                was = now;
            }
            let fastest = most[5].max(most[11]);
            assert!(
                fastest < 2.5,
                "{what}, looking {deg} down: a hand at {fastest:.2} m/s"
            );
        }
    }
}

#[test]
fn glancing_about_after_a_turn_the_feet_stand() {
    let mut view = joined_view();
    let mut animator = Animator::default();
    let at = view.session.connection.avatar().expect("avatar").position;
    let up = at.normalize();
    let ahead = DVec3::X.reject_from(up).normalize();
    let side = up.cross(ahead);
    let way = |deg: f64| {
        let (s, c) = creeer_math::det::sin_cos(deg.to_radians());
        ahead * c + side * s
    };
    hold(&mut view, &mut animator, way(0.0), DVec3::ZERO, 1.5);
    // Turned a right angle, then looking on a little either way.
    let turned: Vec<u32> = (0..12)
        .map(|_| hold(&mut view, &mut animator, way(90.0), DVec3::ZERO, 0.4).0)
        .collect();
    println!("PROBE turning, each 0.4 s: {turned:?}");
    let turn = turned.iter().sum::<u32>();
    let mut steps = Vec::new();
    for deg in [105.0, 90.0, 110.0, 80.0, 115.0, 95.0] {
        steps.push(hold(&mut view, &mut animator, way(deg), DVec3::ZERO, 0.6).0);
    }
    println!("PROBE turning {turn} steps, then glancing {steps:?}");
    assert!(turn >= 2, "the feet come round with the body: {turn}");
    assert_eq!(steps.iter().sum::<u32>(), 0, "glancing about: {steps:?}");
}

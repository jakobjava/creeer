//! `--build-play hands <dir>` (ADR-0128): small and large things taken up, looked about with,
//! turned about with and walked with, drawn at each as the player sees it and from the side, and
//! measured: how much of the view the thing hides, the wrists, the arms against the trunk, the
//! fingers against the thing; and the steps taken after the walking key is let go.

use crate::build_play::{Player, STEP};
use crate::people::measure::{depth, hull, in_trunk};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::Camera;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// What is taken up.
const THINGS: [&str; 7] = [
    "chert flake",
    "clay lump",
    "cobble",
    "granite block",
    "stick",
    "deck board",
    "pole",
];

/// The share of the screen what is held hides, and whether it hides the crosshair.
fn hides(p: &Player, camera: &Camera) -> (f64, bool) {
    let Some(load) = load(p) else {
        return (0.0, false);
    };
    let hull = hull(&load);
    let t = f64::from((0.5 * camera.fov_y).tan());
    let met = |x: f64, y: f64| {
        let way = camera.rotation() * DVec3::new(x * t * 16.0 / 9.0, y * t, -1.0).normalize();
        (4..150).any(|k| {
            depth(
                &load,
                hull.as_ref(),
                camera.position + way * (0.01 * f64::from(k)),
            ) > 0.0
        })
    };
    let (mut n, mut all) = (0, 0);
    for i in 0..32 {
        for j in 0..18 {
            all += 1;
            n += u32::from(met(
                (f64::from(i) + 0.5) / 16.0 - 1.0,
                (f64::from(j) + 0.5) / 9.0 - 1.0,
            ));
        }
    }
    (f64::from(n) / f64::from(all), met(0.0, 0.0))
}

fn way_of(camera: &Camera) -> DVec3 {
    camera.forward()
}

fn load(p: &Player) -> Option<crate::animate::grasp::Load> {
    let c = &p.view.session.connection;
    let own = c.welcome.as_ref()?.avatar;
    match c.kinds.get(&own)? {
        creeer_net::entity::Kind::Character {
            carries: Some(h), ..
        } => crate::held_load::load(h, &c.kinds, &c.poses()),
        _ => None,
    }
}

/// How deep what is held is in the trunk (m), and its bearing off the way faced (degrees).
fn through(p: &Player) -> (f64, f64) {
    let (Some(load), Some(bones)) = (load(p), p.people.own_bones()) else {
        return (0.0, 0.0);
    };
    let mut deep = 0.0f64;
    for i in 0..125 {
        let at = DVec3::new(f64::from(i % 5), f64::from(i / 5 % 5), f64::from(i / 25)) * 0.5
            - DVec3::ONE;
        let q = load.frame.transform_point(load.centre + load.half * at);
        if depth(&load, hull(&load).as_ref(), q) >= -1e-3 {
            deep = deep.max(in_trunk(bones, q));
        }
    }
    let up = p.up();
    let off = (load.held() - p.me()).reject_from(up);
    let faces = (bones[1].rotation * DVec3::Z).reject_from(up);
    (deep, off.angle_between(faces).to_degrees())
}

/// Plays `secs` as the game does, animated every frame, looking `way`.
fn play(p: &mut Player, secs: f64, way: DVec3, walk: DVec3) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f64() < secs {
        // (From the eyes as drawn, which come forward looking down: from the standing eyes,
        // looking steeply down the way turned round behind.)
        let eye = p.view.session.connection.eyes.unwrap_or_else(|| p.eye());
        p.look = eye + way * 3.0;
        p.hud = true;
        p.frame(walk);
        p.hud = false;
        std::thread::sleep(Duration::from_secs_f64(STEP));
    }
}

/// Plays `secs` looking at `point`, standing.
fn play_at(p: &mut Player, secs: f64, point: DVec3) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f64() < secs {
        p.look = point;
        p.hud = true;
        p.frame(DVec3::ZERO);
        p.hud = false;
        std::thread::sleep(Duration::from_secs_f64(STEP));
    }
}

/// The frame as seen, and from the right and ahead, and what is measured in it.
fn shot(p: &mut Player, name: &str, ahead: DVec3, pictures: bool) -> Result<(), String> {
    let mut camera = p.camera;
    if let Some(eye) = p.people.eye() {
        camera.position = eye;
    }
    let (share, blocked) = hides(p, &camera);
    let (deep, bearing) = through(p);
    let arms = p.people.own_arms(load(p).as_ref()).ok_or("not drawn")?;
    let mut line = format!(
        "MEASURE {name}: hides {:.0} %{}, thing in trunk {:.0} mm, bearing {bearing:.0}",
        share * 100.0,
        if blocked { " AND THE CROSSHAIR" } else { "" },
        deep * 1e3
    );
    for (side, a) in ["R", "L"].iter().zip(arms) {
        line += &format!(
            "; {side} wrist {:.0} turned {:.0} elbow {:.0} arm in trunk {:.0} fingers in {:.0} palm off {:.0} mm",
            a.wrist,
            a.turned,
            a.elbow,
            a.in_trunk * 1e3,
            a.fingers_in * 1e3,
            a.palm_off * 1e3
        );
    }
    p.note(&line);
    if pictures {
        p.shot_from(&format!("{name}-seen"), p.camera, false)?;
        let up = p.up();
        let right = ahead.cross(up);
        let from = p.me() + up * 0.55 + ahead * 1.5 + right * 1.5;
        let to = p.me() + up * 0.35;
        let side = crate::planet_view::place(from, (to - from).normalize());
        p.shot_from(&format!("{name}-side"), side, true)?;
    }
    Ok(())
}

pub(crate) fn hands(p: &mut Player, args: &[String]) -> Result<(), String> {
    p.people.own = (p.view.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
    let pictures = !args.iter().any(|a| a == "--numbers");
    let only = (args.iter().position(|a| a == "--only")).and_then(|i| args.get(i + 1));
    let up = p.up();
    let ahead = p.north;
    let side = up.cross(ahead);
    let look = |deg: f64| {
        let (s, c) = det::sin_cos(deg.to_radians());
        ahead * c + up * s
    };
    for thing in THINGS {
        if only.is_some_and(|o| !thing.contains(o.as_str())) {
            continue;
        }
        let tag = thing.replace(' ', "-");
        let lies = p.ground_at(p.me() + ahead * 0.85, 0.0, 0.0);
        play_at(p, 0.8, lies);
        p.kit(thing, lies + up * 0.15)?;
        play_at(p, 1.2, lies);
        let at = p.nearest(lies).first().map_or(lies, |n| n.1);
        play_at(p, 0.2, at);
        p.key(KeyCode::KeyG);
        play(p, 1.0, look(-20.0), DVec3::ZERO);
        if load(p).is_none() {
            p.note(&format!("MEASURE {tag}: NOT TAKEN"));
            continue;
        }
        for deg in [0.0, 30.0, -35.0, -60.0, -75.0, -85.0] {
            play(p, 1.2, look(deg), DVec3::ZERO);
            shot(p, &format!("{tag}{deg:+}"), ahead, pictures)?;
        }
        // Turned about: a flick of 150 degrees in a quarter of a second.
        play(p, 0.8, look(-10.0), DVec3::ZERO);
        let (mut deepest, mut behind) = (0.0f64, 0.0f64);
        let mut trace = String::from("TRACE view/pelvis/trunk/thing@out,up:");
        for k in 0..150 {
            let a = 150.0 * (f64::from(k) / 25.0).min(1.0);
            let way = DQuat::from_axis_angle(up, a.to_radians()) * look(-10.0);
            let eye = p.view.session.connection.eyes.unwrap_or_else(|| p.eye());
            p.look = eye + way * 3.0;
            p.hud = true;
            p.frame(DVec3::ZERO);
            p.hud = false;
            let (d, b) = through(p);
            (deepest, behind) = (deepest.max(d), behind.max(b));
            if k % 6 == 0 {
                let way = |v: DVec3| {
                    let v = v.reject_from(up);
                    det::atan2(ahead.cross(v).dot(up), ahead.dot(v)).to_degrees()
                };
                let (Some(l), Some(bones)) = (load(p), p.people.own_bones()) else {
                    continue;
                };
                let faces = way(bones[1].rotation * DVec3::Z);
                let (at, pelvis) = (l.held() - p.me(), way(bones[0].rotation * DVec3::Z));
                trace += &format!(
                    " {:.0}/{pelvis:.0}/{faces:.0}/{:.0}@{:.2},{:.2}",
                    way(way_of(&p.camera)),
                    way(at),
                    at.reject_from(up).length(),
                    at.dot(up)
                );
            }
            // (`--stall`: the screen held up for half a second, as by a hitch.)
            if k == 80 && args.iter().any(|a| a == "--stall") {
                std::thread::sleep(Duration::from_millis(500));
            }
            std::thread::sleep(Duration::from_secs_f64(STEP));
        }
        p.note(&format!(
            "MEASURE {tag} turned about: at most {:.0} mm in the trunk, bearing {behind:.0}",
            deepest * 1e3
        ));
        p.note(&trace);
        // (Pictured in a turn of its own: a picture holds the game up.)
        if pictures {
            play(p, 1.5, look(-10.0), DVec3::ZERO);
            for k in 0..30 {
                let a = (150.0 * (f64::from(k) / 25.0).min(1.0)).to_radians();
                play(
                    p,
                    STEP,
                    DQuat::from_axis_angle(up, a) * look(-10.0),
                    DVec3::ZERO,
                );
            }
            shot(p, &format!("{tag}-turning"), ahead, true)?;
        }
        play(p, 1.5, look(-20.0), DVec3::ZERO);
        p.key(KeyCode::KeyG);
        play(p, 1.5, look(-20.0) + side * 0.6, DVec3::ZERO);
    }
    if only.is_none_or(|o| o == "walk") {
        walking(p, ahead);
    }
    Ok(())
}

/// Walks and lets the key go at eight moments of the stride: the steps taken after it.
fn walking(p: &mut Player, ahead: DVec3) {
    let own = p.people.own.unwrap_or(0);
    for n in 0..10 {
        let way = if n % 2 == 0 { ahead } else { -ahead };
        play(p, 2.5, way, DVec3::ZERO);
        play(p, 1.2 + 0.07 * f64::from(n), way, way * 3.0);
        let start = p.me();
        let (mut down, mut steps, mut last) = ([true; 2], Vec::new(), 0.0);
        if let Some(f) = p.people.own_feet(own) {
            down = f.map(|f| f.1);
        }
        let from = std::time::Instant::now();
        let mut stopped = None;
        let mut was = start;
        while from.elapsed().as_secs_f64() < 2.5 {
            play(p, STEP, way, DVec3::ZERO);
            let t = from.elapsed().as_secs_f64();
            if (p.me() - was).length() > 1e-4 {
                stopped = None;
            } else if stopped.is_none() {
                stopped = Some(t);
            }
            was = p.me();
            if let Some(f) = p.people.own_feet(own) {
                for s in 0..2 {
                    if f[s].1 && !down[s] {
                        steps.push(format!("{}{t:.2}", ["R", "L"][s]));
                        last = t;
                    }
                    down[s] = f[s].1;
                }
            }
        }
        let gap = (p.people.own_feet(own)).map_or(0.0, |f| (f[0].0 - f[1].0).dot(way));
        p.note(&format!(
            "MEASURE stop {n}: {:.2} m on, body still at {:.2} s, {} steps after the key ({}), last at {last:.2} s, feet {:.0} mm apart along",
            (p.me() - start).length(),
            stopped.unwrap_or(9.0),
            steps.len(),
            steps.join(" "),
            gap * 1e3
        ));
    }
}

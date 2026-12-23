//! `--build-play strike <dir>` (ADR-0128, decision 7): a stone struck where it lies on the ground
//! with another in the hand, blow after blow, as a player does it; drawn through a swing as seen
//! and from the side, and how far each blow moved it.

use crate::build_play::{Player, STEP};
use creeer_math::glam::DVec3;
use std::time::{Duration, Instant};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// Where the stone nearest `lies` is: a body, or lying there as scenery; not what is held.
fn stone(p: &Player, lies: DVec3) -> Option<DVec3> {
    let c = &p.view.session.connection;
    let held = c.own_carried().map(|h| h.load);
    let bodies = p.nearest(lies);
    (bodies.into_iter().filter(|(id, _)| Some(*id) != held))
        .map(|(_, at)| at)
        .chain(c.laid.values().map(|l| l.centre))
        .min_by(|a, b| (*a - lies).length().total_cmp(&(*b - lies).length()))
}

/// Plays `secs` as the game does, looking at `point`: how far the stone by it was from `from` at
/// most (m).
fn play_at(p: &mut Player, secs: f64, point: DVec3, from: Option<DVec3>) -> f64 {
    let start = Instant::now();
    let mut most = 0.0f64;
    while start.elapsed().as_secs_f64() < secs {
        p.look = point;
        p.hud = true;
        p.frame(DVec3::ZERO);
        p.hud = false;
        if let Some((from, at)) = from.and_then(|f| Some((f, stone(p, f)?))) {
            most = most.max((at - from).length());
        }
        std::thread::sleep(Duration::from_secs_f64(STEP));
    }
    most
}

pub(crate) fn strike(p: &mut Player) -> Result<(), String> {
    p.people.own = (p.view.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
    let (up, ahead) = (p.up(), p.north);
    for (thing, far) in [
        ("chert flake", 0.5),
        ("clay lump", 0.75),
        ("chert flake", 1.0),
    ] {
        let tag = format!("{}-{:.0}", thing.replace(' ', "-"), far * 100.0);
        let lies = p.ground_at(p.me() + ahead * far, 0.0, 0.0);
        play_at(p, 0.6, lies, None);
        // The stone to strike with, taken up; then what is struck.
        if far < 0.6 {
            p.kit("cobble", lies + up * 0.15)?;
            play_at(p, 1.0, lies, None);
            let at = p.nearest(lies).first().map_or(lies, |n| n.1);
            play_at(p, 0.2, at, None);
            p.key(KeyCode::KeyG);
            play_at(p, 1.2, lies, None);
        }
        p.kit(thing, lies + up * 0.03)?;
        play_at(p, 1.5, lies, None);
        let at = stone(p, lies).ok_or(format!("no {thing} there"))?;
        // (The ground here loaded for the pictures, before any swing.)
        let camera = p.camera;
        p.shot_from(&format!("{tag}-before"), camera, false)?;
        // Pictured in one swing; measured in others (a picture holds the game up).
        for (n, wait) in [0.3, 0.5, 0.75].into_iter().enumerate() {
            let from = stone(p, at).unwrap_or(at);
            play_at(p, 1.6, from, None);
            let t = p.view.aimed_now(&p.camera());
            let c = &p.view.session.connection;
            let what = t.map(|t| {
                (
                    t.loose,
                    t.aimed.body,
                    t.in_reach,
                    (t.aimed.point - from).length(),
                )
            });
            let d = from - p.me();
            let line = format!(
                "CLICK {what:?} stone {:.2} ahead {:.2} right {:.2} up; carried {:?} refused {:?}",
                d.dot(ahead),
                d.dot(ahead.cross(up)),
                d.dot(up),
                c.own_carried().map(|h| (h.load, h.one_hand)),
                c.refused.as_ref().map(|r| &r.0)
            );
            p.note(&line);
            p.press(crate::bindings::Input::Mouse(MouseButton::Left));
            let t0 = Instant::now();
            let mut was = None;
            while t0.elapsed().as_secs_f64() < wait {
                let most = play_at(p, 0.03, from, Some(from));
                let c = &p.view.session.connection;
                let now = c.own_carried().and_then(|c| c.steadies);
                if now != was {
                    let line = format!(
                        "  {:.2} s: steadies {now:?}, moved {:.0} mm, refused {:?}",
                        t0.elapsed().as_secs_f64(),
                        most * 1e3,
                        c.refused.as_ref().map(|r| &r.0)
                    );
                    p.note(&line);
                    was = now;
                }
            }
            let mut camera = p.camera;
            if let Some(eye) = p.people.eye() {
                camera.position = eye;
            }
            let steadies = (p.view.session.connection.own_carried()).and_then(|c| c.steadies);
            p.shot_from(&format!("{tag}-{n}-seen"), camera, false)?;
            let right = ahead.cross(up);
            let eye = p.me() - up * 0.1 + ahead * 1.7 - right * 1.5;
            let side = crate::planet_view::place(
                eye,
                (p.me() - up * 0.45 + ahead * 0.3 - eye).normalize(),
            );
            p.shot_from(&format!("{tag}-{n}-side"), side, true)?;
            let most = play_at(p, 1.0, from, Some(from));
            p.note(&format!(
                "MEASURE {tag} blow {n}: {:.2} m before her, moved {:.0} mm at most, held by the free hand: {}",
                (from - p.me()).reject_from(up).length(),
                most * 1e3,
                steadies.is_some()
            ));
        }
        // (Stepped back from it, for the next.)
        play_at(p, 1.0, at + ahead, None);
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < 2.0 {
            p.frame(-ahead * 1.5);
            std::thread::sleep(Duration::from_secs_f64(STEP));
        }
    }
    Ok(())
}

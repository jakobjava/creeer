//! `--build-play saw <dir>` (ADR-0126): the sawmill as one player works it, with the keys the
//! game has and no others: walk to a cant, take it (G), walk to the bed, look at its high end
//! over the blade, put it down there (G held, then let go), and turn the crank (the left button
//! held) until the cant is in two.

use crate::build_play::{Player, STEP};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_server::world::sawmill_preview::SawmillSite;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// The longest anyone is asked to crank (s).
const LONGEST: f64 = 150.0;

fn at(p: &Player, id: EntityId) -> Option<DVec3> {
    (p.view.session.connection.poses().get(&id)).map(|b| b.position)
}

/// Plays `secs` looking at `point`, the left button as `press` says.
fn look_at(p: &mut Player, secs: f64, point: DVec3, press: bool) {
    let start = Instant::now();
    p.view.mech.left_held = press;
    while start.elapsed().as_secs_f64() < secs {
        p.look = point;
        let camera = p.camera();
        let view = &mut p.view;
        (view.mech).update_crank(&camera, &view.session.connection, false);
        for command in std::mem::take(&mut view.mech.queue) {
            view.session.command(command);
        }
        p.frame(DVec3::ZERO);
        std::thread::sleep(Duration::from_secs_f64(STEP));
    }
}

/// A picture of what the player sees, and one from beside.
fn pictures(p: &mut Player, site: &SawmillSite, tag: &str) -> Result<(), String> {
    let camera = p.camera;
    p.shot_from(&format!("{tag}-seen"), camera, false)?;
    let eye = site.at(1.5, 1.9, -1.9);
    let way = (site.saw_centre() - eye).normalize();
    p.shot_from(
        &format!("{tag}-side"),
        crate::planet_view::place(eye, way),
        true,
    )
}

pub(crate) fn saw(p: &mut Player, site: &SawmillSite) -> Result<(), String> {
    p.people.own = (p.view.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
    p.hud = true;
    let cant = site.cant_b;
    p.walk_to(site.at(1.45, 0.0, -1.1), 0.15, 1.2);
    let lies = at(p, cant).ok_or("no cant")?;
    look_at(p, 0.5, lies, false);
    p.key(KeyCode::KeyG);
    look_at(p, 1.5, lies, false);
    let held = p.view.session.connection.own_carried().map(|h| h.load);
    p.note(&format!("the cant taken: {}", held == Some(cant)));
    // Up to the bed, facing it.
    p.walk_to(site.at(1.45, 0.0, 0.08), 0.12, 0.6);
    p.walk_to(site.at(1.15, 0.0, 0.08), 0.1, 0.6);
    let (high, _) = site.on_bed(0.30, 0.0, 0.0);
    look_at(p, 0.6, high, false);
    pictures(p, site, "at-the-bed")?;
    // G held while looking, then let go.
    p.key(KeyCode::KeyG);
    look_at(p, 1.0, high, false);
    pictures(p, site, "aiming")?;
    p.view.holding.release_placing();
    look_at(p, 4.0, high, false);
    let lies = at(p, cant).ok_or("no cant")?;
    let off = lies - site.saw_centre();
    p.note(&format!(
        "laid: {:.2} m from the shaft, {:.2} m over the ground; still held: {}",
        off.length(),
        (lies - site.ground).dot(site.up()),
        p.view.holding.holding()
    ));
    pictures(p, site, "laid")?;
    // To the crank, both hands free.
    p.walk_to(site.at(1.45, 0.0, -1.3), 0.15, 0.6);
    p.walk_to(site.at(-0.32, 0.0, -1.2), 0.15, 0.6);
    p.walk_to(site.at(-0.32, 0.0, -0.95), 0.1, 0.8);
    let crank = site.at(-0.32, 0.80, -0.18);
    let bodies = p.view.session.connection.poses().len();
    let start = Instant::now();
    let mut cut = None;
    let mut turn = 0;
    while cut.is_none() && start.elapsed().as_secs_f64() < LONGEST {
        look_at(p, 1.0, crank, true);
        turn += 1;
        let now = p.view.session.connection.poses().len();
        if turn % 10 == 1 {
            p.note(&format!(
                "cranked {turn} s: {now} bodies, the cant at {:?}",
                at(p, cant).map(|a| (a - site.saw_centre()).length())
            ));
        }
        if turn == 5 {
            pictures(p, site, "cranking")?;
        }
        if now >= bodies + 2 {
            cut = Some(start.elapsed().as_secs_f64());
        }
    }
    look_at(p, 2.0, site.saw_centre(), false);
    p.note(&format!("MEASURE sawn through after {cut:?} s of cranking"));
    pictures(p, site, "after")?;
    cut.map(|_| ()).ok_or("not sawn through".to_owned())
}

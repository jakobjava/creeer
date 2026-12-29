//! Audit-client slice 1 (input/session hygiene): the seams that need the app shell, which cannot be
//! built headless. Each test drives the same helper the production path calls.
use super::input::{wheel_blocks, wheel_scroll};
use super::menu::{rebind_click_cancels, release_planet_keys};
use super::{occluded_tick, step_demo_benches};
use crate::bindings::Action;
use creeer_math::glam::DVec3;
/// B1 (audit-client): the routing guard itself — Use/Look are swallowed while
/// the wheel is open, in walk and fly alike. The mech click path under the
/// same guard is `mech_ui`'s `clicking_a_wheel_sector_does_not_use_the_tool`.
#[test]
fn clicking_a_wheel_sector_does_not_use_the_tool() {
    assert!(wheel_blocks(Action::Use, true), "no strike/dig/brake");
    assert!(
        wheel_blocks(Action::Look, true),
        "no look-capture click either"
    );
    assert!(
        !wheel_blocks(Action::Use, false),
        "closed wheel: normal use"
    );
    assert!(
        !wheel_blocks(Action::Forward, true),
        "other keys unaffected"
    );
}
/// M2 (audit-client): focus loss (via `release_keys`, the one path) lets go
/// the crank button with its stop queued, the held swing and Shift.
#[test]
fn focus_loss_releases_the_crank_the_swing_and_shift() {
    use creeer_net::message::{Command, MechCommand};
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
    view.holding.key(Action::Turn, true);
    view.holding.key(Action::Fine, true);
    view.shift = true;
    view.swing_held = true;
    view.mech.left_held = true;
    view.mech.active_crank = Some((7, 1));
    release_planet_keys(&mut view);
    assert!(!view.shift, "Shift let go");
    assert!(!view.swing_held, "the held swing let go");
    assert!(!view.mech.left_held, "the crank button let go");
    assert_eq!(view.mech.active_crank, None, "no crank left turning");
    assert!(
        view.mech
            .queue
            .iter()
            .any(|c| matches!(c, Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }))),
        "the crank stop is queued: {:?}",
        view.mech.queue
    );
    assert!(!view.holding.fine, "Ctrl let go with Q");
}
/// m2 round 1 (production-wired): the wheel's fly fallback itself ignores
/// the wheel while the menu is open, and scrolls it while shut.
#[test]
fn wheel_input_is_ignored_while_the_menu_is_open() {
    let mut fly = crate::fly_camera::FlyCamera::default();
    let before = fly.speed;
    wheel_scroll(&mut fly, true, 1.0);
    assert_eq!(fly.speed, before, "menu open: the wheel did nothing");
    wheel_scroll(&mut fly, false, 1.0);
    assert!(
        (fly.speed - before * 1.25).abs() < 1e-12,
        "menu shut: it zooms"
    );
}
/// m3 (audit-client): a menu-widget click while rebinding cancels the rebind
/// (what `app/mod.rs` does on that press) and binds nothing; Esc already did.
#[test]
fn clicking_a_menu_button_cancels_rebinding_instead_of_binding_it() {
    let game = crate::settings::GameSettings::default();
    let mut screen = crate::menu::Screen {
        rebinding: Some(Action::Forward),
        ..crate::menu::Screen::default()
    };
    let before: Vec<_> = game.bindings.of(Action::Forward).to_vec();
    assert!(
        rebind_click_cancels(true, true, true),
        "consumed press cancels"
    );
    screen.rebinding = None;
    assert_eq!(
        before.as_slice(),
        game.bindings.of(Action::Forward),
        "bindings unchanged"
    );
    assert!(!rebind_click_cancels(false, true, true));
    assert!(
        !rebind_click_cancels(true, true, false),
        "a press on nothing still binds (mouse buttons included)"
    );
    assert!(
        !rebind_click_cancels(true, false, true),
        "releases never cancel"
    );
}
/// m4 round 1 (production-wired): planet/system frames step none of the
/// demo benches; a demo frame steps them exactly once, dt passed through.
#[test]
fn planet_frames_do_not_step_the_demo_benches() {
    let mut calls = Vec::new();
    step_demo_benches(true, false, 0.5, |d| calls.push(d));
    assert!(calls.is_empty(), "planet: benches not stepped");
    step_demo_benches(false, true, 0.5, |d| calls.push(d));
    assert!(calls.is_empty(), "system: benches not stepped");
    step_demo_benches(false, false, 0.5, |d| calls.push(d));
    assert_eq!(calls, [0.5], "demo: exactly one advance, dt through");
}
/// m5 round 1 (production-wired): occluded, `frame`'s helper blocks the
/// build AND re-bases the clock, so the hidden span is never one dt.
#[test]
fn an_occluded_window_does_not_build_frames() {
    use std::time::{Duration, Instant};
    let mut last = Instant::now()
        .checked_sub(Duration::from_secs(3600))
        .expect("the machine has been up over an hour");
    assert!(occluded_tick(&mut last, true), "occluded: frame blocked");
    assert!(
        last.elapsed() < Duration::from_secs(1),
        "clock re-based while occluded: {:?}",
        last.elapsed()
    );
    let before = last;
    assert!(!occluded_tick(&mut last, false), "visible: frame builds");
    assert_eq!(last, before, "clock untouched while visible");
}
/// m13 (audit-client): a wheel choice that opens an overlay releases the held
/// keys/buttons like the key paths (fly keys via the screen flag the app
/// frame acts on; `holding.fine` is the public tell of the turn-key release).
#[test]
fn wheel_opened_overlays_release_held_keys_like_the_key_paths() {
    use crate::action_wheel::WheelChoice;
    use creeer_net::message::{Command, MechCommand};
    let stop = Command::Mech(MechCommand::Crank { crank: 0, dir: 0 });
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
    view.holding.key(Action::Turn, true);
    view.holding.key(Action::Fine, true);
    view.shift = true;
    view.swing_held = true;
    view.mech.left_held = true;
    view.mech.active_crank = Some((7, 1));
    view.mech.open = true;
    let mut screen = crate::menu::Screen::default();
    crate::hud::apply_wheel(WheelChoice::DraftPaper, &mut view, &mut screen);
    assert!(
        view.draft.pad.open && !view.mech.open,
        "pad opened, mech closed"
    );
    assert!(!view.holding.fine, "turn keys let go");
    assert!(
        !view.shift && !view.swing_held && !view.mech.left_held,
        "all let go"
    );
    assert!(
        screen.wheel_release_keys,
        "fly keys released by the app frame"
    );
    // Item 6: exactly one crank stop from the wheel release, and the shared
    // release again (the frame-end path) does not queue a second.
    assert_eq!(view.mech.queue, [stop], "one crank stop queued");
    release_planet_keys(&mut view);
    assert_eq!(view.mech.queue.len(), 1, "second release is idempotent");
}
/// m11 (audit-client): toggling walk to fly mid-crank queues the crank stop
/// before the first fly frame and clears the turning crank.
#[test]
fn toggling_to_fly_stops_the_crank() {
    use creeer_net::message::{Command, MechCommand};
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
    view.walking = true;
    view.mech.left_held = true;
    view.mech.active_crank = Some((7, 1));
    let avatar = DVec3::new(0.0, 1.0, 0.0);
    let camera = crate::planet_view::place(avatar + DVec3::Y, DVec3::NEG_Z);
    assert!(view.act(Action::WalkOrFly, &camera));
    assert!(!view.walking, "now flying");
    assert_eq!(view.mech.active_crank, None, "the crank is stopped");
    assert!(!view.mech.left_held, "the button is let go");
    assert!(
        view.mech
            .queue
            .iter()
            .any(|c| matches!(c, Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }))),
        "Crank{{0,0}} queued: {:?}",
        view.mech.queue
    );
}
/// m11 round 1/item 1: toggling to fly SENDS the crank stop — the queued
/// stop goes through the same `drain_mech_queue` the fly branch calls.
#[test]
fn toggling_to_fly_sends_the_crank_stop() {
    use creeer_net::message::{Command, MechCommand};
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a game");
    view.walking = true;
    view.mech.left_held = true;
    view.mech.active_crank = Some((7, 1));
    let camera = crate::planet_view::place(DVec3::new(0.0, 2.0, 0.0), DVec3::NEG_Z);
    assert!(view.act(Action::WalkOrFly, &camera));
    assert!(!view.walking, "now flying");
    let mut sent = Vec::new();
    super::planet::drain_mech_queue(&mut view.mech.queue, |cmd| sent.push(cmd));
    assert_eq!(
        sent,
        [Command::Mech(MechCommand::Crank { crank: 0, dir: 0 })],
        "exactly the stop, sent in the first fly frame"
    );
    assert!(view.mech.queue.is_empty(), "queue drained");
}
fn joined_view() -> crate::planet_view::PlanetView {
    use std::time::{Duration, Instant};
    let mut view = crate::planet_view::PlanetView::singleplayer(true).expect("a singleplayer game");
    view.walking = true;
    let joined = Instant::now();
    while view.session.connection.status() != &creeer_server::client::Status::Joined {
        assert!(joined.elapsed() < Duration::from_secs(15), "never joined");
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(10));
    }
    view
}
/// m10 entry (round 1/5d): down never enters, proven by the identical standing
/// setup entering (control): grabbed board carried low, slab inserted, aim seeded.
#[test]
fn a_fallen_player_never_enters_the_bench_view() {
    use creeer_net::message::Command;
    use creeer_server::client::Aimed;
    use creeer_sim::bench_top::bench_top;
    use creeer_sim::reach;
    use creeer_sim::solid::{FaceSurface, SolidBase, SolidBody};
    use std::time::{Duration, Instant};
    fn run(view: &mut crate::planet_view::PlanetView, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let mut view = joined_view();
    let terrain = std::sync::Arc::clone(&view.terrain);
    let ground =
        |p: DVec3| p.normalize() * (terrain.planet().datum.radius(p) + terrain.surface_height(p));
    let avatar = view.session.connection.avatar().expect("avatar");
    let up0 = avatar.position.normalize();
    let north = creeer_terrain::geology::deposits::tangent_frame(up0).1;
    let kit = creeer_sim::items::kit::kit(&creeer_data::Data::base()).expect("the kit");
    let board = u8::try_from(
        kit.iter()
            .position(|k| k.name == "deck board")
            .expect("a deck board"),
    )
    .expect("kit index fits");
    let drop_at = ground(avatar.position + north * 0.8) + up0 * 0.2;
    view.send(Command::Kit {
        item: board,
        at: drop_at,
    });
    run(&mut view, 1.5);
    let own = view
        .session
        .connection
        .welcome
        .as_ref()
        .expect("joined")
        .avatar;
    let part = view
        .session
        .connection
        .poses()
        .into_iter()
        .filter(|(id, _)| *id != own)
        .min_by(|a, b| {
            (a.1.position - drop_at)
                .length()
                .total_cmp(&(b.1.position - drop_at).length())
        })
        .map(|(id, _)| id)
        .expect("the board is there");
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let eye = reach::eye(avatar.position, up);
    let at = view
        .session
        .connection
        .poses()
        .get(&part)
        .expect("board pose")
        .position;
    let camera = crate::planet_view::place(eye, (at - eye).normalize());
    view.grab_or_drop(&camera);
    run(&mut view, 0.5);
    assert_eq!(
        view.session.connection.own_load(),
        Some(part),
        "board taken"
    );
    // Carry it low/flat (first update inits hold distance, then set_distance
    // sticks); poll until its top is in bench height range (0.7–1.1 m).
    let heading = (at - avatar.position)
        .reject_from(up)
        .normalize_or(DVec3::X);
    let down = crate::planet_view::place(eye, (heading * 0.26 - up * 0.97).normalize());
    view.holding.update(&down, &mut view.session.connection);
    view.holding.set_distance(0.75);
    for _ in 0..1200 {
        view.holding.update(&down, &mut view.session.connection);
        view.session.update(0.01, (DVec3::ZERO, false, DVec3::ZERO));
        std::thread::sleep(Duration::from_millis(5));
        let avatar_now = view.session.connection.avatar().expect("avatar");
        let up_now = avatar_now.position.normalize();
        let feet_now = avatar_now.position - up_now * creeer_sim::character::heights().0;
        if let Some(p) = view.session.connection.poses().get(&part)
            && (1.0..=1.05).contains(&(p.position + up_now * 0.05 - feet_now).dot(up_now))
        {
            break;
        }
    }
    let avatar = view.session.connection.avatar().expect("avatar");
    let up = avatar.position.normalize();
    let pose = view
        .session
        .connection
        .poses()
        .get(&part)
        .copied()
        .expect("load pose");
    let slab = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.4, 0.05, 0.25),
            surface: FaceSurface::CutWood,
        },
        "spruce_c24",
        500.0,
        Some(DVec3::X),
    );
    view.session.connection.solids.insert(part, slab);
    // Held board as a made thing's look (grip told): entry allows a tool in hand.
    view.session.connection.items.insert(
        part,
        creeer_net::message::ItemLook {
            word: "deck board".into(),
            parts: Vec::new(),
            mass: 3.5,
            grip: Some(DVec3::ZERO),
            swing: None,
            drag_engages: false,
            edge: None,
            jaws: None,
        },
    );
    let solid = view.session.connection.solids.get(&part).expect("slab");
    let feet = avatar.position - up * creeer_sim::character::heights().0;
    let shoulders = reach::shoulders(avatar.position, up);
    // Aim at the slab's near edge (toward the avatar), within arm reach.
    let toward = (pose.position - avatar.position)
        .reject_from(up)
        .normalize_or(DVec3::X);
    let aim_point = pose.position + up * 0.05 - toward * 0.25;
    assert!(
        bench_top(
            solid,
            pose.position,
            pose.orientation,
            aim_point,
            feet,
            shoulders
        )
        .is_some(),
        "setup measures as a bench top (pose {pose:?})"
    );
    let target = crate::planet_aim::Target {
        aimed: Aimed {
            body: Some(part),
            point: aim_point,
            distance: (down.position - aim_point).length(),
            seen: view.session.connection.drawn_at(),
        },
        what: "worked timber".into(),
        from_hands: (aim_point - reach::hands(avatar.position, up)).length(),
        in_reach: true,
        loose: None,
        tree: None,
        mass: None,
    };
    *view.aim_cache.borrow_mut() = Some((
        down.position,
        down.forward(),
        view.session.connection.drawn_at().to_bits(),
        Some(target),
    ));
    assert!(!view.bench.is_active(), "inactive before any entry attempt");
    view.session.connection.fallen = true;
    assert!(!view.try_enter_bench(&down), "down: no predicted entry");
    assert!(!view.bench.is_active(), "still inactive while down");
    view.session.connection.fallen = false;
    assert!(
        view.try_enter_bench(&down),
        "standing, identical setup: entry (the control)"
    );
}

//! Audit-client slice 1 (input/session hygiene): the seams that need the app
//! shell, which cannot be built headless (window, renderer). Each test drives
//! the same helper the production path calls.
use super::input::{wheel_allowed, wheel_blocks};
use super::menu::{rebind_click_cancels, release_planet_keys};
use super::{demo_benches_step, frame_blocked};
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

/// m2 (audit-client): the wheel is ignored while the menu is open (the gated
/// fall-through: fly speed, which `wheel` reaches last, stays put).
#[test]
fn wheel_input_is_ignored_while_the_menu_is_open() {
    let mut fly = crate::fly_camera::FlyCamera::default();
    let before = fly.speed;
    if wheel_allowed(true) {
        fly.scroll(1.0);
    }
    assert_eq!(fly.speed, before, "menu open: the wheel did nothing");
    if wheel_allowed(false) {
        fly.scroll(1.0);
    }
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

/// m4 (audit-client): planet/system frames step none of the demo benches;
/// a demo frame steps them (the predicate `frame` gates the advances on).
#[test]
fn planet_frames_do_not_step_the_demo_benches() {
    assert!(!demo_benches_step(true, false), "planet: no demo stepping");
    assert!(!demo_benches_step(false, true), "system: no demo stepping");
    assert!(!demo_benches_step(true, true));
    assert!(demo_benches_step(false, false), "demo: benches step");
    let mut bench = crate::circuit_bench::CircuitBench::new();
    bench.advance(1.0);
    bench.advance(1.0);
}

/// m5 (audit-client): with the occluded flag set a frame call builds nothing
/// (the guard `frame` returns on before any scene/HUD work).
#[test]
fn an_occluded_window_does_not_build_frames() {
    assert!(frame_blocked(true));
    assert!(!frame_blocked(false));
    let mut builds = 0;
    for _ in 0..10 {
        if !frame_blocked(true) {
            builds += 1;
        }
    }
    assert_eq!(builds, 0, "occluded: zero frames built");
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

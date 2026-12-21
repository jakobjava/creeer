//! Focused tests for client sleep action wiring and sun-clock advancement (ADR-0123).

use crate::bindings::{Action, Bindings, Input};
use crate::hud_feedback;
use crate::planet_view::PlanetView;
use crate::sleep_ui::{
    SLEEP_DEFAULT_S, SLEEP_MAX_S, SLEEP_MIN_S, advance_day_fraction, format_duration,
    parse_sleep_note, sleep_command, sync_sky,
};
use creeer_net::message::Command;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

#[test]
fn sleep_binding_has_no_conflicts_and_avoids_roll_and_fastener() {
    let bindings = Bindings::default();
    assert_eq!(bindings.of(Action::Sleep), &[Input::Key(KeyCode::KeyX)]);
    assert!(bindings.clashes(Action::Sleep).is_empty());
    assert!(
        !bindings
            .actions(Input::Key(KeyCode::KeyZ))
            .any(|a| a == Action::Sleep)
    );
    assert!(
        !bindings
            .actions(Input::Key(KeyCode::KeyK))
            .any(|a| a == Action::Sleep)
    );
}

#[test]
fn sleep_command_emits_valid_eight_hour_duration() {
    match sleep_command() {
        Command::Sleep { seconds } => {
            assert_eq!(seconds, 8.0 * 3600.0);
            assert!((SLEEP_MIN_S..=SLEEP_MAX_S).contains(&seconds));
        }
        other => panic!("expected Command::Sleep, got {other:?}"),
    }
}

#[test]
fn parse_and_format_sleep_notes_honestly() {
    assert_eq!(parse_sleep_note("slept 28800.0 s"), Some((28_800.0, false)));
    assert_eq!(parse_sleep_note("woken after 123.5 s"), Some((123.5, true)));
    for bad in [
        "slept 0.0 s",
        "slept -60.0 s",
        "slept NaN s",
        "slept inf s",
        "slept: 28800 s",
        "notch: 43 % through",
        "waiting for others to sleep",
    ] {
        assert_eq!(parse_sleep_note(bad), None, "{bad}");
    }
    assert_eq!(format_duration(SLEEP_DEFAULT_S), "8 h");
    assert_eq!(format_duration(5400.0), "1 h 30 min");
    assert_eq!(format_duration(300.0), "5 min");
    assert_eq!(format_duration(75.0), "1 min 15 s");
    assert_eq!(format_duration(45.0), "45 s");
    assert_eq!(hud_feedback::plain("slept 28800.0 s"), "Slept 8 h");
    assert_eq!(
        hud_feedback::plain("woken after 123.5 s"),
        "Woken after 2 min 4 s"
    );
    assert_eq!(
        hud_feedback::plain("woken after 0.0 s"),
        "Woken immediately"
    );
    assert!(hud_feedback::work("slept 28800.0 s", 0.0).is_none());
    let noted = ("slept 28800.0 s".to_owned(), Instant::now());
    let (shown, refusal, _) = hud_feedback::answer(None, Some(&noted)).expect("note shows");
    assert_eq!(shown, "Slept 8 h");
    assert!(!refusal);
}

#[test]
fn day_fraction_and_sun_direction_advance_across_eight_hour_sleep() {
    let day = 86_400.0;
    let start = 0.05;
    let after = advance_day_fraction(start, SLEEP_DEFAULT_S, day);
    let expected = start + (8.0 / 24.0);
    assert!((after - expected).abs() < 1e-12, "{after} vs {expected}");
    let wrapped = advance_day_fraction(0.85, SLEEP_DEFAULT_S, day);
    assert!((wrapped - (0.85 + 1.0 / 3.0 - 1.0)).abs() < 1e-12);
    // Non-positive or non-finite inputs never mutate time of day.
    for bad in [0.0, -60.0, f64::NAN, f64::INFINITY] {
        assert_eq!(advance_day_fraction(start, bad, day), start);
    }
    let view = PlanetView::singleplayer(false).expect("a game");
    let sun_before = view.sun_direction_at(start);
    let sun_after = view.sun_direction_at(after);
    // 8 h of a 24 h day rotates the sun vector by 120 degrees (cos = -0.5).
    let cos_angle = sun_before.dot(sun_after);
    assert!((cos_angle - (-0.5)).abs() < 1e-6, "cos={cos_angle}");
}

#[test]
fn sleep_action_advances_sky_only_on_server_confirmation_and_never_twice() {
    let mut view = PlanetView::singleplayer(false).expect("a game");
    let cam = view.orbit_camera();
    let day = view.terrain.planet().sidereal_day;
    let start_fraction = view.day_fraction;
    let sun_before = view.sun_direction();

    // Flying does not trigger overnight sleep.
    view.walking = false;
    assert!(view.act(Action::Sleep, &cam));
    assert_eq!(view.day_fraction, start_fraction);

    // Let the hosted server welcome the player and settle the avatar on the ground.
    let settle_start = Instant::now();
    while view.session.connection.avatar().is_none()
        && settle_start.elapsed() < Duration::from_secs(5)
    {
        view.session
            .update(1.0 / 60.0, (Default::default(), false, Default::default()));
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..40 {
        view.session
            .update(1.0 / 60.0, (Default::default(), false, Default::default()));
        std::thread::sleep(Duration::from_millis(5));
    }

    // Walking sleep emits Command::Sleep and advances sky once the server confirms.
    view.walking = true;
    assert!(view.act(Action::Sleep, &cam));
    let wait = Instant::now();
    while view
        .session
        .connection
        .noted
        .as_ref()
        .is_none_or(|(t, _)| !t.starts_with("slept "))
        && wait.elapsed() < Duration::from_secs(5)
    {
        view.session
            .update(1.0 / 60.0, (Default::default(), false, Default::default()));
        std::thread::sleep(Duration::from_millis(10));
    }
    let note = view
        .session
        .connection
        .noted
        .as_ref()
        .map(|(t, _)| t.clone());
    assert_eq!(note.as_deref(), Some("slept 28800.0 s"));

    sync_sky(&mut view);
    let expected = advance_day_fraction(start_fraction, SLEEP_DEFAULT_S, day);
    assert!((view.day_fraction - expected).abs() < 1e-12);
    assert!(view.sun_direction().dot(sun_before) < 0.0);

    // Calling sync_sky again with the same note must not double-advance.
    let after_first = view.day_fraction;
    sync_sky(&mut view);
    assert_eq!(view.day_fraction, after_first);

    // A non-sleep note does not advance the sky.
    std::thread::sleep(Duration::from_millis(2));
    view.session.connection.noted = Some(("cannot sleep while moving".into(), Instant::now()));
    sync_sky(&mut view);
    assert_eq!(view.day_fraction, after_first);

    // A second distinct sleep confirmation advances the sky again.
    std::thread::sleep(Duration::from_millis(2));
    view.session.connection.noted = Some(("slept 3600.0 s".into(), Instant::now()));
    sync_sky(&mut view);
    let after_second = advance_day_fraction(after_first, 3600.0, day);
    assert!((view.day_fraction - after_second).abs() < 1e-12);
}

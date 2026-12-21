//! Client-side sleep action and sun-clock sync (ADR-0123).
//!
//! Sleeping sends `Command::Sleep` to the server. The client never guesses or
//! pre-advances time: when the server confirms sleep via `ServerMessage::Note`
//! (`"slept <seconds> s"` or `"woken after <seconds> s"`), [`sync_sky`] moves
//! `PlanetView::day_fraction` by the exact elapsed simulation seconds reported.

use crate::planet_view::PlanetView;
use creeer_net::message::Command;
use std::time::Instant;

/// Default overnight sleep duration sent by the sleep action (s): 8 hours.
pub const SLEEP_DEFAULT_S: f64 = 8.0 * 3600.0;
/// Minimum valid sleep duration accepted by the server (s): 1 minute.
#[cfg(test)]
pub const SLEEP_MIN_S: f64 = 60.0;
/// Maximum valid sleep duration accepted by the server (s): 24 hours.
#[cfg(test)]
pub const SLEEP_MAX_S: f64 = 86_400.0;

/// Tracks the last server note timestamp already applied to `day_fraction`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SleepClock {
    last_note: Option<Instant>,
}

/// Builds the default overnight sleep command (`Command::Sleep`).
pub fn sleep_command() -> Command {
    Command::Sleep {
        seconds: SLEEP_DEFAULT_S,
    }
}

/// Parses a server sleep completion or interruption note.
///
/// Returns `(elapsed_s, interrupted)` for positive finite durations.
pub fn parse_sleep_note(note: &str) -> Option<(f64, bool)> {
    let (rest, interrupted) = if let Some(r) = note.strip_prefix("slept ") {
        (r, false)
    } else {
        (note.strip_prefix("woken after ")?, true)
    };
    let seconds: f64 = rest.strip_suffix(" s")?.parse().ok()?;
    (seconds.is_finite() && seconds > 0.0).then_some((seconds, interrupted))
}

/// Advances `day_fraction` by `elapsed_s` seconds on a planet with `sidereal_day`.
///
/// Returns `day_fraction` unchanged for non-positive or non-finite inputs.
pub fn advance_day_fraction(day_fraction: f64, elapsed_s: f64, sidereal_day: f64) -> f64 {
    if !day_fraction.is_finite()
        || !elapsed_s.is_finite()
        || elapsed_s <= 0.0
        || !sidereal_day.is_finite()
        || sidereal_day <= 0.0
    {
        return day_fraction;
    }
    (day_fraction + elapsed_s / sidereal_day).rem_euclid(1.0)
}

/// Formats a sleep duration in plain words ("8 h", "1 h 30 min", "5 min", "45 s").
pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0 s".to_owned();
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // bounded positive duration
    let total = seconds.round() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    match (hours, mins, secs) {
        (h, 0, _) if h > 0 => format!("{h} h"),
        (h, m, _) if h > 0 => format!("{h} h {m} min"),
        (0, m, 0) if m > 0 => format!("{m} min"),
        (0, m, s) if m > 0 => format!("{m} min {s} s"),
        _ => format!("{secs} s"),
    }
}

/// Applies any new sleep confirmation note from the server to `planet.day_fraction`.
pub fn sync_sky(planet: &mut PlanetView) {
    let Some((text, when)) = planet.session.connection.noted.as_ref() else {
        return;
    };
    if planet.sleep.last_note == Some(*when) {
        return;
    }
    let when = *when;
    let parsed = parse_sleep_note(text);
    planet.sleep.last_note = Some(when);
    if let Some((elapsed_s, _interrupted)) = parsed {
        let day = planet.terrain.planet().sidereal_day;
        planet.day_fraction = advance_day_fraction(planet.day_fraction, elapsed_s, day);
    }
}

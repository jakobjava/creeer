//! Audit minors for the mixer (m11, m17, m18, m20): kept apart so each test file stays
//! under the line limit. The crate and blow helpers are mixer_tests.

use super::tests::{RATE, blow, crate_rub, settings};
use super::*;
use crate::events::Body;
use crate::happenings::rub;
use crate::library::Library;
use crate::modes::Modes;
use crate::voice::{Click, Excite, VoiceSpec};
use creeer_math::glam::{DQuat, DVec3};

/// The crate-rub of [`crate_rub`] at a chosen sliding speed.
fn crate_rub_at(lib: &Library, key: u64, speed: f64) -> VoiceSpec {
    let matter = lib.matter("spruce_green").unwrap();
    let at = DVec3::new(0.0, 0.0, 1.0);
    let body = Body::boxed(
        matter,
        DVec3::splat(0.25),
        (at, DQuat::IDENTITY),
        Some(20.0),
    );
    rub(&body, at, (speed, false), key, 7)
}

/// m20 (a): a rub's peak ignored its speed — the modes path credited a stationary crate
/// with phantom loudness while its real modal excitation collapses as sliding stops.
#[test]
fn rub_at_rest_is_quiet() {
    let lib = Library::base();
    let rest = crate_rub_at(&lib, 1, 0.0);
    let moving = crate_rub_at(&lib, 1, 1.5);
    eprintln!(
        "crate rub peak: at rest {:.6} Pa, sliding {:.6} Pa",
        rest.peak, moving.peak
    );
    assert!(moving.peak > 0.05, "the sliding crate sounds: {}", moving.peak);
    assert!(
        rest.peak < 0.02 * moving.peak,
        "at rest {} Pa against {} Pa sliding",
        rest.peak,
        moving.peak
    );
}

/// m20 (b): victim selection treated diffuse voices as distance-free, but the accept test
/// attenuated the chosen diffuse victim by its nominal position — so a whisper stole the
/// wind's slot from 100 m away.
#[test]
fn diffuse_steal_uses_one_distance() {
    let mut mixer = Mixer::new(
        RATE,
        Settings {
            voices: 2,
            ..settings()
        },
    );
    // The ears are 100 m from the wind's nominal place (the origin).
    mixer.command(Command::Listener(Listener {
        at: DVec3::new(100.0, 0.0, 0.0),
        right: DVec3::X,
    }));
    let wind = VoiceSpec {
        at: DVec3::ZERO,
        bus: Bus::Ambience,
        key: 51,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Wind {
            speed: 5.0,
            level: 0.1,
        },
        peak: 0.1,
        seed: 51,
    };
    let mut modes = Modes::default();
    modes.push(300.0, 10.0, 0.2);
    let resident = VoiceSpec {
        at: DVec3::new(100.0, 0.0, 1.0),
        bus: Bus::Effects,
        key: 52,
        modes,
        click: Click::default(),
        excite: Excite::Rub {
            force: 2.0,
            corner: 500.0,
        },
        peak: 0.2,
        seed: 52,
    };
    mixer.command(Command::Play(wind));
    mixer.command(Command::Play(resident));
    assert_eq!(mixer.stats.started, 2);
    // A 0.05 Pa newcomer at the ears: quieter than both residents, wherever they sit.
    let mut newcomer = blow(1.0, 0.025, 9);
    newcomer.at = DVec3::new(100.0, 0.0, 1.0);
    mixer.command(Command::Play(newcomer));
    eprintln!(
        "diffuse steal: culled {}, stolen {}, playing keys {:?}",
        mixer.stats.culled,
        mixer.stats.stolen,
        mixer.playing.iter().map(|p| p.voice.spec.key).collect::<Vec<_>>()
    );
    assert_eq!(mixer.stats.culled, 1, "the whisper was refused");
    assert_eq!(mixer.stats.stolen, 0, "and nobody gave way to it");
    assert!(
        mixer.playing.iter().any(|p| p.voice.spec.key == 51),
        "the wind kept its slot"
    );
}

/// m11: a `Change` re-driving a rub at ten times the force updated only the drive — peak,
/// window top and loudness kept the first play's values, so the crescendo overshot.
#[test]
fn change_updates_peak_and_top() {
    let lib = Library::base();
    let spec = crate_rub(&lib, 1);
    let (force, corner) = match spec.excite {
        Excite::Rub { force, corner } => (force, corner),
        other => panic!("a rub, not {other:?}"),
    };
    let mut mixer = Mixer::new(
        RATE,
        Settings {
            voices: 4,
            ..settings()
        },
    );
    mixer.command(Command::Play(spec));
    let peak_before = mixer.playing[0].voice.spec.peak;
    assert!((peak_before - spec.peak).abs() < 1e-6);
    let at = mixer.playing[0].voice.spec.at;
    mixer.command(Command::Change {
        key: 1,
        excite: Excite::Rub {
            force: 10.0 * force,
            corner,
        },
        at,
    });
    let peak_after = mixer.playing[0].voice.spec.peak;
    let mut out = vec![[0.0f32; 2]; 64];
    mixer.render(&mut out);
    eprintln!(
        "change 10x force: peak {peak_before:.4} -> {peak_after:.4} Pa, top {:.4} Pa",
        mixer.stats.top
    );
    assert!(
        (0.8..=1.25).contains(&(peak_after / peak_before)),
        "peak ratio {}",
        peak_after / peak_before
    );
    assert!(
        mixer.stats.top >= 8.0 * peak_before,
        "top {:.4} against first peak {peak_before:.4}",
        mixer.stats.top
    );
}

/// m11: wind first played during a blast was culled; a later `Change` (after the window
/// fell back) still did nothing, forever — only a fresh `Play` retried.
#[test]
fn culled_continuous_starts_on_later_change() {
    let mut mixer = Mixer::new(
        RATE,
        Settings {
            voices: 2,
            window: 2.0,
            release: 0.05,
            ..settings()
        },
    );
    let mut modes = Modes::default();
    modes.push(200.0, 50.0, 10.0);
    let blast = VoiceSpec {
        at: DVec3::new(0.0, 0.0, 1.0),
        bus: Bus::Effects,
        key: 0,
        modes,
        click: Click::default(),
        excite: Excite::Blow,
        peak: 10.0,
        seed: 1,
    };
    mixer.command(Command::Play(blast));
    let wind = VoiceSpec {
        at: DVec3::ZERO,
        bus: Bus::Ambience,
        key: 9,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Wind {
            speed: 5.0,
            level: 0.05,
        },
        peak: 0.05,
        seed: 9,
    };
    mixer.command(Command::Play(wind));
    assert_eq!(mixer.stats.culled, 1, "the wind was culled under the blast");
    assert!(!mixer.playing.iter().any(|p| p.voice.spec.key == 9));
    // The blast dies and the window falls back to its floor.
    let mut out = vec![[0.0f32; 2]; 48_000];
    mixer.render(&mut out);
    assert!(mixer.stats.top < 0.2, "top fell back: {}", mixer.stats.top);
    mixer.command(Command::Change {
        key: 9,
        excite: Excite::Wind {
            speed: 5.0,
            level: 0.05,
        },
        at: DVec3::ZERO,
    });
    eprintln!(
        "culled wind after change: playing keys {:?}, started {}",
        mixer.playing.iter().map(|p| p.voice.spec.key).collect::<Vec<_>>(),
        mixer.stats.started
    );
    assert!(
        mixer.playing.iter().any(|p| p.voice.spec.key == 9),
        "the later Change never started the wind"
    );
}

/// m11: re-`Play`ing a key with a different kind of sound silently kept the old sound —
/// kind, place, peak and all.
#[test]
fn kind_change_replaces_voice() {
    let mut mixer = Mixer::new(
        RATE,
        Settings {
            voices: 4,
            ..settings()
        },
    );
    let mut modes = Modes::default();
    modes.push(400.0, 30.0, 0.5);
    let rub_spec = VoiceSpec {
        at: DVec3::new(0.0, 0.0, 1.0),
        bus: Bus::Effects,
        key: 7,
        modes,
        click: Click::default(),
        excite: Excite::Rub {
            force: 5.0,
            corner: 1000.0,
        },
        peak: 0.5,
        seed: 3,
    };
    mixer.command(Command::Play(rub_spec));
    let wind_spec = VoiceSpec {
        at: DVec3::new(0.0, 0.0, 3.0),
        bus: Bus::Ambience,
        key: 7,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Wind {
            speed: 10.0,
            level: 0.05,
        },
        peak: 0.05,
        seed: 4,
    };
    mixer.command(Command::Play(wind_spec));
    let voice = &mixer.playing[0].voice;
    eprintln!(
        "kind change: excite {:?}, at {:?}, peak {}, bus {:?}",
        voice.spec.excite, voice.spec.at, voice.spec.peak, voice.spec.bus
    );
    assert!(
        matches!(voice.spec.excite, Excite::Wind { .. }),
        "the rub kept playing under the wind's key: {:?}",
        voice.spec.excite
    );
    assert_eq!(voice.spec.at, DVec3::new(0.0, 0.0, 3.0), "the new place");
    assert_eq!(voice.spec.bus, Bus::Ambience, "the new bus");
    assert!(
        (voice.spec.peak - 0.05).abs() < 1e-6,
        "the new peak {}",
        voice.spec.peak
    );
}

/// m17: a zero/negative/NaN device rate used to fall back to 48 kHz at construction and
/// then panic in a filter corner clamp at the first play (or play at a invented rate).
/// A degenerate rate makes the mixer silent, never a panic.
#[test]
fn zero_rate_play_is_silent_not_panic() {
    for rate in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut mixer = Mixer::new(rate, settings());
        mixer.command(Command::Play(blow(1.0, 2.5, 1)));
        mixer.command(Command::Change {
            key: 1,
            excite: Excite::Rub {
                force: 5.0,
                corner: 1000.0,
            },
            at: DVec3::new(0.0, 0.0, 1.0),
        });
        let mut out = vec![[0.0f32; 2]; 4800];
        mixer.render(&mut out);
        let most = out
            .iter()
            .fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        assert!(
            out.iter().all(|f| f[0].is_finite() && f[1].is_finite()) && most < 1e-6,
            "rate {rate}: peak {most}"
        );
    }
}

/// m18: a device sample-rate change recreated the mixer from nothing — voices, listener
/// and volumes all lost mid-flight (and a heap allocation on the audio thread).
#[test]
fn rate_change_preserves_voices_volumes_listener() {
    let mut mixer = Mixer::new(RATE, settings());
    mixer.command(Command::Listener(Listener {
        at: DVec3::new(10.0, 0.0, 0.0),
        right: DVec3::X,
    }));
    mixer.command(Command::Volumes(Volumes {
        master: 0.3,
        effects: 0.5,
        ambience: 0.7,
    }));
    let wind = VoiceSpec {
        at: DVec3::ZERO,
        bus: Bus::Ambience,
        key: 41,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Wind {
            speed: 5.0,
            level: 0.2,
        },
        peak: 0.2,
        seed: 41,
    };
    let mut modes = Modes::default();
    modes.push(300.0, 20.0, 0.3);
    let rub_spec = VoiceSpec {
        at: DVec3::new(10.0, 0.0, 1.0),
        bus: Bus::Effects,
        key: 42,
        modes,
        click: Click::default(),
        excite: Excite::Rub {
            force: 3.0,
            corner: 800.0,
        },
        peak: 0.3,
        seed: 42,
    };
    mixer.command(Command::Play(wind));
    mixer.command(Command::Play(rub_spec));
    let started = mixer.stats.started;
    mixer.set_rate(44_100.0);
    eprintln!(
        "rate change: rate {}, volumes {:?}, listener {:?}, keys {:?}",
        mixer.rate(),
        mixer.volumes,
        mixer.listener.at,
        mixer.playing.iter().map(|p| p.voice.spec.key).collect::<Vec<_>>()
    );
    assert_eq!(mixer.rate(), 44_100.0);
    assert_eq!(
        mixer.volumes,
        Volumes {
            master: 0.3,
            effects: 0.5,
            ambience: 0.7
        },
        "the volumes reset"
    );
    assert_eq!(mixer.listener.at, DVec3::new(10.0, 0.0, 0.0), "the ears jumped home");
    for key in [41, 42] {
        assert!(
            mixer.playing.iter().any(|p| p.voice.spec.key == key),
            "voice {key} was discarded"
        );
    }
    // And it still plays: the wind is audible after the change.
    let mut out = vec![[0.0f32; 2]; 44_100];
    mixer.render(&mut out);
    assert_eq!(mixer.stats.started, started);
    assert!(
        out.iter().any(|f| f[0].abs() > 1e-6),
        "silence after the rate change"
    );
}

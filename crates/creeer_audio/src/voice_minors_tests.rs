//! Audit minors for voices (m13, m14, m17 fade, m19, m21): kept apart so each test file
//! stays under the line limit.

use super::*;
use crate::modes::Modes;
use std::f64::consts::PI;

const RATE: f32 = 48_000.0;

/// RMS of `seconds` of voice after `settle` seconds of it (the level eases in first).
#[allow(clippy::cast_possible_truncation)] // sample counts at these rates are exact
fn settled_rms(voice: &mut Voice, rate: f32, settle: f64, seconds: f64) -> f64 {
    for _ in 0..(settle * f64::from(rate)) as usize {
        voice.sample();
    }
    let n = (seconds * f64::from(rate)) as usize;
    let power: f64 = (0..n)
        .map(|_| {
            let x = f64::from(voice.sample());
            x * x
        })
        .sum();
    (power / n as f64).sqrt()
}

fn wind_spec(speed: f32, level: f32, seed: u64) -> VoiceSpec {
    VoiceSpec {
        at: DVec3::ZERO,
        bus: Bus::Ambience,
        key: 0,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Wind { speed, level },
        peak: level,
        seed,
    }
}

/// m13: retuning the wind's filter (corner 200 + 40·speed Hz) kept the old speed's RMS
/// normalisation: 0→20 m/s came out ~2.2× (+7 dB) too loud at the same asked level.
/// The audit check is the rendered RMS against the 1 Pa peak (band [0.5, 2]×; measured
/// 2.28× before the fix over a gustless window) — a before/after ratio over short
/// windows would mostly measure the gust realisation (2 s correlation), not the
/// normalisation, so the normalisation factor itself is asserted exactly as well.
#[test]
fn wind_change_keeps_rms() {
    let mut voice = Voice::new(wind_spec(0.0, 1.0, 3), RATE, 0);
    voice.change(
        Excite::Wind {
            speed: 20.0,
            level: 1.0,
        },
        DVec3::ZERO,
        RATE,
    );
    let want_noisy = super::build::unit_noise(1000.0, RATE);
    eprintln!(
        "wind noisy after 0->20 m/s retune: {} (want {want_noisy:.3}, at 0 m/s {:.3})",
        voice.noisy,
        super::build::unit_noise(200.0, RATE)
    );
    assert!(
        (voice.noisy - want_noisy).abs() < 1e-3,
        "noisy {} kept the old corner's normalisation (want {want_noisy})",
        voice.noisy
    );
    // The gust (m14) is silenced here (norm 0: gusting ≡ 1) so the RMS measures the
    // filter normalisation alone — gusts have their own test; with the stale factor
    // this reads ~2.6x the peak, with the retuned one ~1.1x.
    voice.gust_norm = 0.0;
    let rms = settled_rms(&mut voice, RATE, 0.5, 2.0);
    eprintln!("wind RMS at 20 m/s, level 1 Pa: {rms:.3}");
    assert!(
        (0.5..=2.0).contains(&rms),
        "RMS {rms} against a 1 Pa peak after retune to 20 m/s"
    );
}

/// m14: the gust one-pole was driven unnormalised, crushing its σ to ~0.016 — flat hiss
/// instead of the documented gusting rush. Slow envelope (0.1 Hz LP of |x|) σ/mean over
/// 10 s should sit in the audit band [0.15, 0.6] (today ≈0.005).
#[test]
#[allow(clippy::cast_possible_truncation)] // sample counts at these rates are exact
fn wind_gusts_vary() {
    let mut voice = Voice::new(wind_spec(5.0, 1.0, 11), RATE, 0);
    // A true 0.1 Hz one-pole (bypassing the audio filters' 1 Hz corner floor).
    let mut envelope = OnePole::default();
    #[allow(clippy::cast_possible_truncation)] // a one-pole coefficient
    envelope.set((1.0 - (-2.0 * PI * 0.1 / f64::from(RATE)).exp()) as f32);
    let mut env = Vec::new();
    for k in 0..(10.0 * RATE) as usize {
        let x = voice.sample();
        let e = envelope.run(x.abs());
        if k >= (2.0 * RATE) as usize {
            env.push(f64::from(e));
        }
    }
    let mean = env.iter().sum::<f64>() / env.len() as f64;
    let var = env.iter().map(|e| (e - mean) * (e - mean)).sum::<f64>() / env.len() as f64;
    let sigma_mean = var.sqrt() / mean;
    eprintln!("wind slow-envelope sigma/mean over 10 s: {sigma_mean:.3} (mean env {mean:.3})");
    assert!(
        (0.15..=0.6).contains(&sigma_mean),
        "envelope sigma/mean {sigma_mean} over 10 s"
    );
}

/// m17: the continuous levels eased per sample (0.002/0.0005), so at 8 kHz every fade ran
/// six times long in seconds. Eases are per-second: the wind's stop-fade to −60 dB takes
/// the same time at 8 kHz as at 48 kHz (±20%).
#[test]
#[allow(clippy::cast_possible_truncation)] // sample counts at these rates are exact
fn wind_fade_time_independent_of_rate() {
    let fade = |rate: f32| -> f64 {
        let mut voice = Voice::new(wind_spec(5.0, 1.0, 5), rate, 0);
        for _ in 0..rate as usize {
            voice.sample();
        }
        assert!(voice.level > 0.9, "settled at {}", voice.level);
        voice.stopping = true;
        for k in 0..(3.0 * rate) as usize {
            voice.sample();
            if voice.level < 1e-3 {
                return k as f64 / f64::from(rate);
            }
        }
        panic!("the wind never faded at {rate} Hz (level {})", voice.level);
    };
    let (at_48k, at_8k) = (fade(48_000.0), fade(8_000.0));
    eprintln!("wind stop-fade: {at_48k:.3} s at 48 kHz, {at_8k:.3} s at 8 kHz");
    assert!(
        (0.8..=1.25).contains(&(at_8k / at_48k)),
        "fade ratio {}",
        at_8k / at_48k
    );
}

/// m19: a mode decaying at 6e-4/s made the f32 pole exactly 1.0 at 48 kHz — an eternal
/// sine holding its slot. Simulated analytically from the bank's own pole (its magnitude
/// multiplies by |pole| every tick exactly): it must end (fall to done()'s 1e-4 of peak)
/// within 600 s, and the pole must be < 1.
#[test]
fn tiny_decay_still_ends() {
    let mut modes = Modes::default();
    modes.push(200.0, 6e-4, 1.0);
    let mut bank = Bank::new(&modes, RATE);
    bank.tick(1.0);
    let struck = bank.reach();
    bank.tick(0.0);
    let next = bank.reach();
    let pole = f64::from(next / struck);
    eprintln!("decay 6e-4/s at 48 kHz: bank pole magnitude {pole:.9}");
    assert!(pole < 1.0, "the pole is exactly 1.0: the mode never decays");
    let ends_in = (1e-4f64).ln() / pole.ln() / f64::from(RATE);
    eprintln!("falls to 1e-4 of peak in {ends_in:.1} s");
    assert!(ends_in < 600.0, "ends in {ends_in} s of simulated time");
}

/// m21: modes above 0.45·rate are dropped from the bank, but `spec.peak` still counted
/// them — at 8 kHz the mixer ducked everything for inaudible HF energy. The peak counts
/// only audible modes.
#[test]
fn peak_counts_only_audible_modes_at_rate() {
    let mut modes = Modes::default();
    modes.push(1000.0, 5.0, 1.0);
    modes.push(6000.0, 5.0, 1.0); // above 0.45 * 8000 = 3600 Hz: not in the bank
    let spec = VoiceSpec {
        at: DVec3::new(0.0, 0.0, 1.0),
        bus: Bus::Effects,
        key: 0,
        modes,
        click: Click::default(),
        excite: Excite::Blow,
        peak: 2.0,
        seed: 1,
    };
    let voice = Voice::new(spec, 8000.0, 0);
    let loud = voice.loudness();
    eprintln!("8 kHz peak with one audible (1 Pa) and one inaudible mode: {loud:.3} Pa");
    assert!(
        (0.9..=1.1).contains(&loud),
        "loudness {loud} counts inaudible modes"
    );
    // And the mixer's window rides on the audible peak alone.
    let mut mixer = crate::mixer::Mixer::new(8000.0, crate::library::Library::base().settings());
    mixer.command(crate::mixer::Command::Play(spec));
    let mut out = vec![[0.0f32; 2]; 64];
    mixer.render(&mut out);
    eprintln!("8 kHz mixer top: {:.3} Pa", mixer.stats.top);
    assert!(
        (0.9..=1.1).contains(&mixer.stats.top),
        "top {} counted inaudible modes",
        mixer.stats.top
    );
}

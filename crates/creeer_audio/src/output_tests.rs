//! The game's side of the device: the command queue must not lose control commands to a
//! burst of plays (m10), and the load meter must divide by the device's own rate (m17).

use super::*;
use crate::modes::Modes;
use crate::voice::{Bus, Click, Excite, VoiceSpec};
use creeer_math::glam::DVec3;
use std::sync::atomic::Ordering;

fn play(seed: u64) -> VoiceSpec {
    VoiceSpec {
        at: DVec3::ZERO,
        bus: Bus::Effects,
        key: 0,
        modes: Modes::default(),
        click: Click::default(),
        excite: Excite::Blow,
        peak: 1.0,
        seed,
    }
}

/// m10: a burst of plays fills the 512-queue inside one callback interval; a `Stop` for a
/// playing continuous voice must still get in (the oldest queued play gives way), or that
/// voice loops forever.
#[test]
fn queue_overflow_keeps_stop() {
    let queue = CommandQueue::new();
    // Eighty-eight plays past full (600 answers in one interval, as in the audit).
    for seed in 0..600 {
        queue.push(Command::Play(play(seed)));
    }
    let stopped = queue.push(Command::Stop(7));
    eprintln!("stop push: {stopped:?}, queued {}", queue.len());
    assert_ne!(stopped, QueuePush::Refused, "the Stop was dropped");
    let mut drained = Vec::new();
    queue.drain_into(&mut drained);
    assert!(queue.is_empty());
    assert!(
        drained.contains(&Command::Stop(7)),
        "the Stop never reached the mixer ({} commands drained)",
        drained.len()
    );
    // Drop-oldest under overflow: 600 plays through a 512 queue leave seeds 88..600,
    // and the Stop then evicts seed 88. The newest play and its successors survive.
    let seeds: Vec<u64> = drained
        .iter()
        .filter_map(|c| match c {
            Command::Play(spec) => Some(spec.seed),
            _ => None,
        })
        .collect();
    assert!(
        !seeds.contains(&0),
        "the oldest play should have been dropped"
    );
    assert_eq!(seeds.first(), Some(&89), "seeds kept: {seeds:?}");
    assert_eq!(seeds.last(), Some(&599), "the newest play survives");
}

/// m17: `load` divided by a hard-coded 48 kHz, misstating CPU by the rate ratio (2x at
/// 96 kHz). It divides by the rate the audio thread published.
#[test]
fn load_uses_device_rate() {
    let audio = Audio::null();
    // One second of audio at 96 kHz, half a second spent mixing it: load 0.5. At the old
    // hard-coded 48 kHz this read 1.0.
    audio.shared.mixed.store(96_000, Ordering::Relaxed);
    audio.shared.mixing.store(500_000_000, Ordering::Relaxed);
    audio
        .shared
        .rate
        .store(96_000f32.to_bits(), Ordering::Relaxed);
    let load = audio.load().expect("it has mixed");
    eprintln!("load at a published 96 kHz: {load}");
    assert!((load - 0.5).abs() < 1e-9, "{load}");
}

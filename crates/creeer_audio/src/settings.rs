//! What the mixer is asked for and how it reports (`mixer.rs` re-exports these names
//! so every existing path still resolves): volumes, commands, window settings, stats.

use crate::acoustic::pressure;
use crate::space::Listener;
use crate::voice::{Excite, VoiceSpec};
use creeer_math::glam::DVec3;

/// The volumes, each 0 (silent) to 1 (as the physics has it), under the master.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub effects: f32,
    pub ambience: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 1.0,
            effects: 1.0,
            ambience: 1.0,
        }
    }
}

/// What the game asks of the mixer. (A sound is sent whole, not boxed: a box would be freed on
/// the audio thread, which must not touch the heap.)
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Command {
    /// Play a sound (or, with a key already playing, change it).
    Play(VoiceSpec),
    /// A continuous sound's drive or place changed.
    Change { key: u64, excite: Excite, at: DVec3 },
    /// Stop a continuous sound (it fades).
    Stop(u64),
    /// The listener moved.
    Listener(Listener),
    /// The volumes changed.
    Volumes(Volumes),
}

/// How the mix is made (`data/sound/hearing.ron`): the most sounds at once; the mix's window
/// (Frostbite's "HDR audio"): its top rides on the loudest sound begun, never below `floor` (Pa at
/// the ears), heard `headroom` (a factor) below full scale, falling back over `release` seconds;
/// sounds quieter than the top by more than `window` (a factor) are not begun, nor any below
/// `threshold` (Pa at the ears).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub voices: usize,
    pub floor: f32,
    pub headroom: f32,
    pub window: f32,
    pub release: f32,
    pub threshold: f32,
}

/// What the mixer did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub playing: usize,
    pub started: u64,
    pub culled: u64,
    pub stolen: u64,
    /// The loudest sample out (of full scale) and the lowest gain the limiter applied.
    pub peak: f32,
    pub least_gain: f32,
    /// The window's top now (Pa at the ears).
    pub top: f32,
}

/// The most voices a mixer ever holds for (m17): the shipped hearing validation accepts
/// 1..=128 voices (`library.rs`, the pack ships 32), so capacities are clamped there —
/// an absurd direct caller's count must not abort the game sizing its buffers.
pub(crate) const MAX_VOICES: usize = 128;

/// Culled keyed continuous sounds remembered for a later `Change` (m11), preallocated
/// so admitting one never allocates on the audio thread; beyond this the oldest is
/// forgotten (FIFO). 128 is four shipped mixes' worth of wind/rub/creak keys.
pub(crate) const PENDING_CAP: usize = 128;

/// `settings` with every field finite and in range: a degenerate field (NaN release, a
/// floor that underflows the scale to infinity) falls back to the shipped hearing's value
/// for that field alone, so mixer state can never become NaN. Load-time validation in
/// `library.rs` rejects such packs outright; this is the same guard for direct callers.
#[allow(clippy::cast_possible_truncation)] // Pa and factors as f32
pub(crate) fn sane_settings(settings: Settings) -> Settings {
    let in_range = |v: f32, lo: f32, hi: f32, fallback: f32| {
        if v.is_finite() && (lo..=hi).contains(&v) {
            v
        } else {
            fallback
        }
    };
    Settings {
        voices: settings.voices.clamp(1, MAX_VOICES),
        floor: in_range(settings.floor, 1e-6, 1e6, pressure(70.0) as f32),
        headroom: in_range(settings.headroom, 1.0, 1e6, 10f64.powf(6.0 / 20.0) as f32),
        window: in_range(settings.window, f32::MIN_POSITIVE, 1e12, 1000.0),
        release: in_range(settings.release, f32::MIN_POSITIVE, 3600.0, 2.0),
        threshold: in_range(settings.threshold, 0.0, 1e6, pressure(0.0) as f32),
    }
}

//! A sound ready to play, and how its peak follows a retune (game thread): place, bus,
//! key, modes, click, drive, peak (Pa/m) and seed. Split from `voice.rs` so each file
//! stays under the line limit; `voice` re-exports these names.

use crate::modes::Modes;
use creeer_math::glam::DVec3;

/// Which volume a sound comes under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Effects,
    Ambience,
}

/// A stopped body's click (Koss & Alfredson 1973): Pa/m, contact (s), corner (Hz).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Click {
    pub gain: f32,
    pub contact: f32,
    pub corner: f32,
    pub baffled: bool,
}

impl Click {
    /// Its reach per unit drive (Pa/m): a step through contact LP + radiation HP.
    pub fn reach(&self) -> f32 {
        let r = 1.0 / (std::f32::consts::PI * self.contact.max(1e-7) * self.corner.max(1.0));
        let share = if self.baffled {
            r / (r + 2.2)
        } else {
            r * r / (r * r + 2.0)
        };
        self.gain * share
    }
}

/// How a grain burst's rate runs through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Envelope {
    /// Rising in a tenth of its time, then dying away (a crack).
    Burst,
    /// A footstep: the heel's burst, and the toe's (half as strong) `toe` seconds later.
    Step { toe: f32 },
}

/// What sets a sound going.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Excite {
    /// One blow: an impulse of 1 into the modes and a step of 1 through the click.
    Blow,
    /// Random small blows: `count` over `seconds`, power-law energies (`exponent`).
    Grains {
        count: f32,
        seconds: f32,
        exponent: f32,
        shape: Envelope,
    },
    /// Until stopped: sliding/rolling contact, `force` N RMS noise at `corner` Hz.
    Rub { force: f32, corner: f32 },
    /// Until stopped: stick–slip bursts begun `rate` times a second, each slip `level` N·s.
    Creak { rate: f32, level: f32 },
    /// Until stopped: wind `speed` m/s, pressure `level` Pa at a metre (diffuse).
    Wind { speed: f32, level: f32 },
    /// Until stopped: a toothed thing working a solid: `rate` teeth a second pass it, each
    /// carrying `tooth` N·s, their spacing uneven by `jitter` (a share of the period).
    Teeth {
        rate: f32,
        jitter: f32,
        tooth: f32,
        first_tooth: f32,
    },
    /// Until stopped: an edge severing smoothly: contact noise of `force` N at `corner` Hz, and
    /// `tear_rate` shavings a second tearing away, each `tear_level` N·s of micro-fracture.
    Sever {
        force: f32,
        corner: f32,
        tear_rate: f32,
        tear_level: f32,
        exponent: f32,
    },
    /// Until stopped: fire: `heat` W it gives, its gas `flow` (kg/s), its fuel `moisture`
    /// (a share of dry mass).
    Fire {
        heat: f32,
        flow: f32,
        moisture: f32,
        hiss: f32,
        roar: f32,
        roar_f: f32,
        hiss_f: f32,
        crackle: f32,
    },
}

impl Excite {
    /// Whether it plays until stopped.
    pub fn continuous(&self) -> bool {
        matches!(
            self,
            Self::Rub { .. }
                | Self::Creak { .. }
                | Self::Wind { .. }
                | Self::Teeth { .. }
                | Self::Sever { .. }
                | Self::Fire { .. }
        )
    }
}

/// A sound ready to play: place (m), bus, key, modes, click, drive, peak (Pa/m), seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSpec {
    pub at: DVec3,
    pub bus: Bus,
    pub key: u64,
    pub modes: Modes,
    pub click: Click,
    pub excite: Excite,
    pub peak: f32,
    pub seed: u64,
}

/// The drive a continuous kind's peak is proportional to: rub force (N), creak slip
/// (N·s) or wind level (Pa). `None` for one-shot kinds.
fn asked_of(excite: &Excite) -> Option<f32> {
    match excite {
        Excite::Rub { force, .. } => Some(*force),
        Excite::Creak { level, .. } | Excite::Wind { level, .. } => Some(*level),
        Excite::Teeth { tooth, .. } => Some(*tooth),
        Excite::Sever { force, .. } => Some(*force),
        Excite::Fire { heat, .. } => Some(*heat),
        Excite::Blow | Excite::Grains { .. } => None,
    }
}

/// A peak worked out from the drive kinds' own formulas (the `happenings` calibrations):
/// rub modes at 1% of force plus the click's reach per newton, creak modes per slip,
/// wind its level, a blow modes plus click. Only a fallback for a retune whose old
/// drive was zero (no ratio to ride).
fn formula_peak(modes_peak: f32, click_reach: f32, excite: &Excite) -> f32 {
    match excite {
        Excite::Rub { force, .. } => modes_peak * force * 0.01 + click_reach * force,
        Excite::Creak { level, .. } => modes_peak * level,
        Excite::Wind { level, .. } => *level,
        Excite::Teeth { tooth, .. } => modes_peak * tooth + click_reach * tooth,
        // The rub calibration (happenings): the contact's fluctuation at a hundredth of the force.
        Excite::Sever { force, .. } => modes_peak * force * 0.01 + click_reach * force,
        // Fallback estimate only: 1e-6 Pa per watt at a metre (ADR-0037 addendum, constants).
        Excite::Fire { heat, .. } => *heat * 1e-6,
        Excite::Blow | Excite::Grains { .. } => modes_peak + click_reach,
    }
}

impl VoiceSpec {
    /// This sound retuned to `excite` at `at`, its peak following the drive (m11):
    /// a continuous peak is proportional to its asked drive (force/slip/level), so the
    /// same-kind retune scales the played peak by the drive ratio — the calibration the
    /// first `Play` carried, at the new drive. A kind change (only reachable through a
    /// fresh keyed `Play`, which replaces the voice wholesale) falls back to the kind
    /// formulas above.
    pub fn retuned(&self, excite: Excite, at: DVec3) -> Self {
        #[allow(clippy::cast_possible_truncation)] // Pa at a metre
        let modes_peak = self.modes.peak() as f32;
        let peak = if std::mem::discriminant(&excite) == std::mem::discriminant(&self.excite) {
            match (asked_of(&self.excite), asked_of(&excite)) {
                (Some(old), Some(new)) if old > 0.0 && old.is_finite() && new.is_finite() => {
                    self.peak * (new / old)
                }
                (Some(_), Some(_)) => formula_peak(modes_peak, self.click.reach(), &excite),
                _ => self.peak,
            }
        } else {
            formula_peak(modes_peak, self.click.reach(), &excite)
        };
        Self {
            at,
            excite,
            peak: if peak.is_finite() { peak.max(0.0) } else { 0.0 },
            ..*self
        }
    }
}

/// The peak counting only modes a bank at `rate` samples a second actually runs (m21):
/// modes at or above 0.45·rate are left out of the bank, so their share of the peak —
/// by the same per-kind formulas as [`formula_peak`] — comes off. A non-finite peak
/// counts as silence.
pub(crate) fn audible_peak(spec: &VoiceSpec, rate: f32) -> f32 {
    if !spec.peak.is_finite() {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)] // Pa at a metre
    let total = spec.modes.peak() as f32;
    if total <= 0.0 || rate <= 0.0 {
        return spec.peak.max(0.0);
    }
    let audible: f32 = spec
        .modes
        .as_slice()
        .iter()
        .filter(|m| {
            m.freq.is_finite()
                && m.decay.is_finite()
                && m.amp.is_finite()
                && m.decay >= 0.0
                && m.amp > 0.0
                && m.freq < 0.45 * rate
        })
        .map(|m| m.amp)
        .sum();
    // Pa of peak per Pa of modes.peak, by kind (wind has no modes).
    let per_amp = match spec.excite {
        Excite::Rub { force, corner } => {
            // The happenings rub peak's modes share above the 30 Hz floor (m20).
            let band = ((corner - 30.0) / corner.max(1e-6)).clamp(0.0, 1.0);
            force * 0.01 * band
        }
        Excite::Creak { level, .. } => level,
        Excite::Wind { .. } => 0.0,
        Excite::Teeth { tooth, .. } => tooth,
        Excite::Sever { force, .. } => force * 0.01,
        Excite::Fire { .. } => 0.0,
        Excite::Blow | Excite::Grains { .. } => 1.0,
    };
    (spec.peak - (total - audible).max(0.0) * per_amp).max(0.0)
}

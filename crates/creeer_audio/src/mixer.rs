//! The mixer (audio thread; ADR-0037, decision 6): the sounds playing, each placed for the
//! listener, summed on their bus (effects, ambience) under the volumes, then limited. At most
//! `voices` play: a newcomer too quiet to hear where the listener is is never begun, and when all
//! are taken the quietest gives way to a louder newcomer (Raghuvanshi and Lin 2006's audibility
//! culling). It never allocates once made.

use crate::filters::OnePole;
use crate::limiter::Limiter;
use crate::space::{Listener, place, travel};
use crate::voice::{Bus, Excite, Voice, VoiceSpec, audible_peak};
use creeer_math::glam::DVec3;

pub use crate::settings::{Command, Settings, Stats, Volumes};
pub(crate) use crate::settings::{PENDING_CAP, sane_settings};

#[derive(Clone, Debug)]
struct Playing {
    voice: Voice,
    air: OnePole,
    gains: [f32; 2],
    /// Heard from all round (ambience): neither placed nor delayed.
    diffuse: bool,
}

/// The mixer.
#[derive(Debug)]
pub struct Mixer {
    /// Samples a second, or 0 when the device rate is degenerate (silent, m17).
    rate: f32,
    settings: Settings,
    playing: Vec<Playing>,
    /// Keyed continuous specs culled at `Play`, kept for a later `Change` (m11).
    pending: Vec<VoiceSpec>,
    listener: Listener,
    volumes: Volumes,
    heard: [f32; 3],
    /// The window's top (Pa at the ears) and the scale to full applied now (eased to it).
    top: f32,
    scale: f32,
    limiter: Limiter,
    pub stats: Stats,
}

/// Samples between placements (and the volumes' and gains' steps).
const BLOCK: usize = 64;

impl Mixer {
    /// A mixer at `rate` samples a second. A non-finite or non-positive rate makes a
    /// silent mixer (m17): it renders silence and admits nothing until `set_rate`
    /// brings a usable rate, and never panics on the way.
    pub fn new(rate: f32, settings: Settings) -> Self {
        let rate = if rate.is_finite() && rate > 0.0 {
            rate
        } else {
            0.0
        };
        let settings = sane_settings(settings);
        Self {
            rate,
            settings,
            playing: Vec::with_capacity(settings.voices),
            pending: Vec::with_capacity(PENDING_CAP),
            listener: Listener::default(),
            volumes: Volumes::default(),
            heard: [1.0; 3],
            top: settings.floor,
            scale: 1.0 / (settings.floor * settings.headroom),
            limiter: Limiter::new(rate),
            stats: Stats {
                least_gain: 1.0,
                ..Stats::default()
            },
        }
    }

    /// Its rate (samples a second).
    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// The device changed its sample rate (m18): voices, listener, volumes, pending
    /// specs and the window all carry over — filters and the limiter are rebuilt at
    /// the new rate in place, allocating nothing. A degenerate rate silences the
    /// mixer (state kept) until a usable one arrives.
    #[allow(clippy::float_cmp)] // rate identity is exact: the same f32 the device published
    pub fn set_rate(&mut self, rate: f32) {
        if !(rate.is_finite() && rate > 0.0) {
            self.rate = 0.0;
            return;
        }
        if rate == self.rate {
            return;
        }
        self.rate = rate;
        for p in &mut self.playing {
            p.voice.set_rate(rate);
        }
        self.limiter = self.limiter.retuned(rate);
    }

    /// Does what `command` asks. A silent mixer (degenerate rate) still tracks the
    /// listener and volumes, and admits nothing (m17).
    pub fn command(&mut self, command: Command) {
        match command {
            Command::Play(spec) => {
                if self.rate > 0.0 {
                    self.play(spec);
                } else {
                    self.stats.culled += 1;
                }
            }
            Command::Change { key, excite, at } => {
                if self.rate > 0.0 {
                    self.change(key, excite, at);
                }
            }
            Command::Stop(key) => {
                self.remove_pending(key);
                if let Some(p) = self.keyed(key) {
                    p.voice.stopping = true;
                }
            }
            // A degenerate listener (NaN ears/right) is rejected whole: the previous
            // placement stands rather than every gain going NaN.
            Command::Listener(l) => {
                if l.at.is_finite() && l.right.is_finite() {
                    self.listener = l;
                }
            }
            Command::Volumes(v) => self.volumes = v,
        }
    }

    fn keyed(&mut self, key: u64) -> Option<&mut Playing> {
        (key != 0)
            .then(|| {
                self.playing
                    .iter_mut()
                    .find(|p| p.voice.spec.key == key && !p.voice.stopping)
            })
            .flatten()
    }

    /// How loud a sound of `peak` Pa at a metre is at the ears from `distance` m.
    fn heard(peak: f32, distance: f64) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a gain
        let near = 1.0 / distance.max(0.5) as f32;
        peak * near
    }

    fn play(&mut self, spec: VoiceSpec) {
        if spec.key != 0 {
            if let Some(index) = self.keyed_index(spec.key) {
                let same_kind = std::mem::discriminant(&spec.excite)
                    == std::mem::discriminant(&self.playing[index].voice.spec.excite);
                if same_kind {
                    // Same kind: retune in place (peak and top follow, m11).
                    self.change(spec.key, spec.excite, spec.at);
                    return;
                }
                // A kind-changing keyed Play replaces the voice wholesale (m11).
                self.playing.remove(index);
            } else if self.pending_index(spec.key).is_some() {
                // A fresh Play supersedes the remembered spec either way.
                self.store_pending(spec);
                if self.admit(spec) {
                    self.remove_pending(spec.key);
                }
                return;
            }
        }
        if !self.admit(spec) && spec.key != 0 && spec.excite.continuous() && spec.peak.is_finite() {
            // Culled continuous sounds are remembered: a later Change starts them.
            self.store_pending(spec);
        }
    }

    /// Fills `out` with the next stereo samples (each within ±1). A silent mixer
    /// (degenerate device rate, m17) fills silence and keeps its state.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        if self.rate <= 0.0 {
            for frame in out.iter_mut() {
                *frame = [0.0, 0.0];
            }
            self.stats.playing = self.playing.len();
            self.stats.top = self.top;
            return;
        }
        // Per-second eases (m17): 96/s for the volumes and 24/s for the window's
        // recovery are the old per-sample 0.002/0.0005 at 48 kHz, at any rate.
        let vol_ease = 1.0 - (-96.0 / self.rate).exp();
        let scale_ease = 1.0 - (-24.0 / self.rate).exp();
        let floor = self.settings.floor;
        for block in out.chunks_mut(BLOCK) {
            let n = block.len();
            // The window's top falls back towards the floor.
            #[allow(clippy::cast_precision_loss)] // 64
            let fall = (-(n as f32) / (self.rate * self.settings.release)).exp();
            self.top = floor + (self.top - floor) * fall;
            let full = 1.0 / (self.top * self.settings.headroom);
            let mut buses = [[[0.0f32; 2]; BLOCK]; 2];
            for p in &mut self.playing {
                let target = if p.diffuse {
                    [1.0, 1.0]
                } else {
                    let placed = place(&self.listener, p.voice.spec.at);
                    p.air.set(OnePole::coefficient(placed.air, self.rate));
                    placed.gains
                };
                let bus = &mut buses[usize::from(p.voice.spec.bus == Bus::Ambience)];
                #[allow(clippy::cast_precision_loss)] // 64
                let step = [0, 1].map(|e| (target[e] - p.gains[e]) / n as f32);
                for frame in bus.iter_mut().take(n) {
                    let s = p.air.run(p.voice.sample());
                    p.gains[0] += step[0];
                    p.gains[1] += step[1];
                    frame[0] += s * p.gains[0];
                    frame[1] += s * p.gains[1];
                }
            }
            self.playing.retain(|p| !p.voice.done());
            let want = [
                self.volumes.master,
                self.volumes.effects,
                self.volumes.ambience,
            ];
            for (k, frame) in block.iter_mut().enumerate() {
                for (h, w) in self.heard.iter_mut().zip(want) {
                    // A non-finite volume eases to silence and recovers, never NaN state.
                    let w = if w.is_finite() { w } else { 0.0 };
                    *h += vol_ease * (w.clamp(0.0, 1.0) - *h);
                }
                // Down at once when a louder sound comes (the limiter looks ahead), up gently.
                self.scale = if full < self.scale {
                    full
                } else {
                    self.scale + scale_ease * (full - self.scale)
                };
                let [master, effects, ambience] = self.heard;
                let scale = self.scale;
                let mixed = [0, 1].map(|e| {
                    (buses[0][k][e] * effects + buses[1][k][e] * ambience) * master * scale
                });
                *frame = self.limiter.run(mixed);
                self.stats.peak = self.stats.peak.max(frame[0].abs()).max(frame[1].abs());
            }
        }
        self.stats.playing = self.playing.len();
        self.stats.least_gain = self.limiter.least;
        self.stats.top = self.top;
    }
}

#[path = "mixer_ext.rs"]
mod ext;

#[cfg(test)]
#[path = "mixer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mixer_minors_tests.rs"]
mod minors_tests;

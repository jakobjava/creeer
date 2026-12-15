//! Mixer bookkeeping split out of mixer.rs for the line limit: key index lookups,
//! the pending culled-continuous store (m11) and Change handling.

use super::*;

impl Mixer {
    /// Where the keyed sound `key` sits in `playing` (not stopping), if anywhere.
    pub(super) fn keyed_index(&self, key: u64) -> Option<usize> {
        (key != 0)
            .then(|| {
                self.playing
                    .iter()
                    .position(|p| p.voice.spec.key == key && !p.voice.stopping)
            })
            .flatten()
    }

    pub(super) fn pending_index(&self, key: u64) -> Option<usize> {
        (key != 0)
            .then(|| self.pending.iter().position(|s| s.key == key))
            .flatten()
    }

    /// Remembers a culled keyed continuous spec for a later `Change` (m11), replacing
    /// any earlier spec for its key; beyond [`PENDING_CAP`] the oldest is forgotten.
    pub(super) fn store_pending(&mut self, spec: VoiceSpec) {
        if let Some(i) = self.pending_index(spec.key) {
            self.pending[i] = spec;
        } else {
            if self.pending.len() >= PENDING_CAP {
                self.pending.remove(0);
            }
            self.pending.push(spec);
        }
    }

    pub(super) fn remove_pending(&mut self, key: u64) {
        if let Some(i) = self.pending_index(key) {
            self.pending.remove(i);
        }
    }

    /// Admits `spec` if it is heard at all and a slot can be had (stealing the quietest
    /// by the one distance rule, m20), counting culled/started/stolen and raising `top`
    /// only for a sound actually begun. Returns whether it began; the peak it judges
    /// by counts only modes a bank at this rate runs (m21).
    pub(super) fn admit(&mut self, spec: VoiceSpec) -> bool {
        // A non-finite peak is a garbage spec: culled, never begun, never raising `top`.
        if !spec.peak.is_finite() {
            self.stats.culled += 1;
            return false;
        }
        let peak = audible_peak(&spec, self.rate);
        let diffuse = matches!(spec.excite, Excite::Wind { .. });
        let placed = place(&self.listener, spec.at);
        let loudness = if diffuse {
            peak
        } else {
            Self::heard(peak, placed.distance)
        };
        if loudness < self.settings.threshold || loudness * self.settings.window < self.top {
            self.stats.culled += 1;
            return false;
        }
        let wait = if diffuse {
            0
        } else {
            travel(placed.distance, self.rate)
        };
        let mut air = OnePole::default();
        air.set(OnePole::coefficient(placed.air, self.rate));
        let entry = Playing {
            voice: Voice::new(spec, self.rate, wait),
            air,
            gains: if diffuse { [1.0; 2] } else { placed.gains },
            diffuse,
        };
        if self.playing.len() < self.settings.voices {
            self.playing.push(entry);
        } else {
            let listener = self.listener;
            let quietest = (0..self.playing.len()).min_by(|&a, &b| {
                let level = |p: &Playing| {
                    let d = place(&listener, p.voice.spec.at).distance;
                    Self::heard(p.voice.loudness(), if p.diffuse { 1.0 } else { d })
                };
                level(&self.playing[a]).total_cmp(&level(&self.playing[b]))
            });
            let Some(q) = quietest else {
                return false;
            };
            // One distance rule (m20): diffuse voices are distance-free in the selection
            // above, so the accept test measures the victim the same way.
            let victim = &self.playing[q];
            let d = if victim.diffuse {
                1.0
            } else {
                place(&listener, victim.voice.spec.at).distance
            };
            if Self::heard(victim.voice.loudness(), d) >= loudness {
                self.stats.culled += 1;
                return false;
            }
            self.playing[q] = entry;
            self.stats.stolen += 1;
        }
        self.top = self.top.max(loudness);
        self.stats.started += 1;
        true
    }

    /// A continuous sound's drive or place changed (m11): retunes the playing voice
    /// (its peak follows the drive, a louder retune raises the window), or starts a
    /// voice remembered from its culled Play.
    pub(super) fn change(&mut self, key: u64, excite: Excite, at: DVec3) {
        if let Some(index) = self.keyed_index(key) {
            let rate = self.rate;
            let playing = &mut self.playing[index];
            playing.voice.change(excite, at, rate);
            let (peak, diffuse, at) = (
                playing.voice.spec.peak,
                playing.diffuse,
                playing.voice.spec.at,
            );
            if peak.is_finite() && peak > 0.0 {
                let loudness = if diffuse {
                    peak
                } else {
                    Self::heard(peak, place(&self.listener, at).distance)
                };
                if loudness.is_finite() {
                    self.top = self.top.max(loudness);
                }
            }
        } else if let Some(index) = self.pending_index(key) {
            let candidate = self.pending[index].retuned(excite, at);
            if self.admit(candidate) {
                self.pending.remove(index);
            } else {
                self.pending[index] = candidate;
            }
        }
    }
}

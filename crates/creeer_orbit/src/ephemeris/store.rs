//! Storing samples in the ephemeris, and rewinding it when a push lands inside the span.

use super::{Ephemeris, EphemerisError};
use crate::majors::{MajorForces, Push};
use crate::radau::{Forces, Segment};
use creeer_math::glam::DVec3;

impl Ephemeris {
    /// Stores the integrator's current state as a sample (with the acceleration from below
    /// if `left`).
    ///
    /// # Panics
    /// If the sample's acceleration is not finite: see [`try_record`](Self::try_record).
    pub(super) fn record(&mut self, left: bool) {
        self.try_record(left).expect("Ephemeris::record")
    }

    /// [`record`](Self::record) as a refusal: a non-finite acceleration (singular gravity
    /// manufactures those) is never written into stored state.
    pub(super) fn try_record(&mut self, left: bool) -> Result<(), EphemerisError> {
        let mut forces = MajorForces {
            bodies: &self.bodies,
            pushes: &self.pushes,
            left,
        };
        let mut a = vec![DVec3::ZERO; self.len()];
        if left {
            forces.accelerations(self.radau.t, &self.radau.x, &self.radau.v, &mut a);
        } else {
            a.copy_from_slice(self.radau.accelerations(&mut forces));
        }
        if a.iter().any(|acc| !acc.is_finite()) {
            return Err(EphemerisError(
                "non-finite acceleration: refusing to store a sample \
                 (singular gravity, for instance from coincident bodies, manufactures these)"
                    .into(),
            ));
        }
        self.times.push(self.radau.t);
        for (i, a) in a.into_iter().enumerate() {
            let (cx, cv) = self.radau.compensation(i);
            self.samples.push(Segment {
                x: self.radau.x[i],
                v: self.radau.v[i],
                comp: [cx, cv],
                a,
                b: [DVec3::ZERO; 7],
            });
        }
        Ok(())
    }

    /// Adds a push. If it starts inside the stored span, the forecast after its start is
    /// dropped and recomputed on the next [`extend_to`](Self::extend_to).
    ///
    /// # Panics
    /// If the push starts before the stored span, or ends before it starts.
    pub fn push(&mut self, push: Push) {
        assert!(push.start >= self.start(), "the past cannot be pushed");
        assert!(push.end >= push.start, "a push ends after it starts");
        assert!(push.body < self.len(), "no such body");
        self.pushes.push(push);
        self.truncate(push.start);
    }

    /// Drops every sample after `t` and puts the integrator back to the last one at or
    /// before it.
    fn truncate(&mut self, t: f64) {
        if t >= self.end() {
            return; // the next steps stop at the new edge by themselves
        }
        let n = self.len();
        let keep = self.times.partition_point(|&s| s <= t);
        let at_t = self.times.partition_point(|&s| s < t);
        // Restart from the last sample before t, or from the first one exactly at t.
        let k = if at_t < keep { at_t } else { keep - 1 };
        let states: Vec<[DVec3; 4]> = self.samples[k * n..(k + 1) * n]
            .iter()
            .map(|s| [s.x, s.v, s.comp[0], s.comp[1]])
            .collect();
        self.radau.restore(self.times[k], states);
        if at_t < keep {
            // A sample lies exactly on the new edge: store it again as a pair, the interval
            // before ending with the acceleration from below.
            self.times.truncate(k);
            self.samples.truncate(k * n);
            self.record(true);
            self.record(false);
        } else {
            self.times.truncate(keep);
            self.samples.truncate(keep * n);
        }
    }
}

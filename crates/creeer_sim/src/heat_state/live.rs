//! Live-stepping helpers for [`Lump`] (friction heat's inward migration,
//! `creeer_server`'s `heat_inward.rs`): the internal conduction step and the
//! island wake that keeps the last joule moving. Split from `heat_state.rs`
//! for the 400-line law; the methods stay on [`Lump`].

use super::*;

impl Lump {
    /// Steps only the lump's thermal network by `dt` seconds (backward Euler,
    /// ledgered inside): the internal conduction path, with no refractory
    /// damage hooks (step 7 owns those) and no ambient link on this lump
    /// (the caller builds it isolated). Friction heat's inward migration.
    pub fn conduction_step(&mut self, dt: f64) {
        self.network.step(dt);
    }

    /// Wakes the lump's island sleep before a step (`heat_inward.rs`): a
    /// slowly equilibrating island nothing outside wakes would freeze at its
    /// last gradient, so the caller wakes it to keep the last joule moving.
    pub fn wake(&mut self) {
        self.network.wake();
    }
}

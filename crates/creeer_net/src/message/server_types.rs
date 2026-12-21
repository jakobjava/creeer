//! Small value structs carried by [`super::ServerMessage`].

use creeer_math::glam::DVec3;

/// An entity's age as a client draws it: exposure at tick `at`, its rate, and its wear (0–1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Age {
    pub exposure: f64,
    pub rate: f64,
    pub at: u32,
    pub wear: f64,
}

impl Age {
    /// Its exposure at network tick `tick` of `rate` ticks a second (years).
    pub fn exposure_at(&self, tick: f64, rate: u32) -> f64 {
        let seconds = (tick - f64::from(self.at)) / f64::from(rate);
        self.exposure + self.rate * seconds.max(0.0)
    }
}

/// A machine as a panel shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct MachineView {
    pub id: u32,
    pub at: DVec3,
    /// 0: active, 1: abstract, 2: catching up.
    pub mode: u8,
    /// Its upper tank's water (m³) and the hydrogen it made (mol).
    pub water: f64,
    pub hydrogen: f64,
    /// Its time (s).
    pub time: f64,
}

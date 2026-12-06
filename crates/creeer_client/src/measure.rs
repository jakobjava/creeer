//! Point-to-point site measuring tape (G3.0, ADR-0044): click Point A → aim/click Point B in the
//! world to read exact distance (`m`), horizontal span (`Δh`), and height rise (`Δy`).

use creeer_math::glam::DVec3;
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;

/// Maximum raycast range for site measurements (m).
const MEASURE_REACH: f64 = 25.0;

/// Interactive point-to-point measuring tape state.
#[derive(Debug, Default)]
pub struct MeasureTape {
    pub active: bool,
    pub point_a: Option<DVec3>,
    pub point_b: Option<DVec3>,
    pub locked: bool,
}

/// Current measurement reading in meters.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub total: f64,
    pub horizontal: f64,
    pub vertical: f64,
}

impl MeasureTape {
    /// Toggles the measuring tape on or off (`M`).
    pub fn toggle(&mut self) {
        self.active = !self.active;
        if !self.active {
            self.point_a = None;
            self.point_b = None;
            self.locked = false;
        }
    }

    /// Updates live endpoint B while measuring and not yet locked.
    pub fn update(&mut self, camera: &Camera, connection: &Connection) {
        if !self.active || self.locked {
            return;
        }
        let hit = connection
            .aim(camera.position, camera.forward(), MEASURE_REACH)
            .map(|h| h.point);
        if self.point_a.is_some() {
            self.point_b = hit;
        }
    }

    /// Left-click while measuring: pins Point A, then locks Point B, or starts a new pair.
    pub fn click(&mut self, camera: &Camera, connection: &Connection) -> bool {
        if !self.active {
            return false;
        }
        let Some(hit) = connection.aim(camera.position, camera.forward(), MEASURE_REACH) else {
            return true;
        };
        if self.point_a.is_none() || self.locked {
            self.point_a = Some(hit.point);
            self.point_b = Some(hit.point);
            self.locked = false;
        } else {
            self.point_b = Some(hit.point);
            self.locked = true;
        }
        true
    }

    /// Right-click while measuring clears the current points (or turns off if empty).
    pub fn cancel(&mut self) -> bool {
        if !self.active {
            return false;
        }
        if self.point_a.is_some() {
            self.point_a = None;
            self.point_b = None;
            self.locked = false;
        } else {
            self.active = false;
        }
        true
    }

    /// Computes `(total, horizontal, vertical)` distance in meters on the local planet horizon.
    pub fn reading(&self) -> Option<Reading> {
        let (a, b) = (self.point_a?, self.point_b?);
        let d = b - a;
        let up = a.normalize_or(DVec3::Y);
        let vertical = d.dot(up);
        let horizontal = (d - up * vertical).length();
        Some(Reading {
            total: d.length(),
            horizontal,
            vertical,
        })
    }

    /// Draws the taut chalk/tape measurement line in 3D.
    pub fn draw(&self, lines: &mut DebugLines) {
        if !self.active {
            return;
        }
        let tape = [0.96, 0.86, 0.32, 0.95];
        let end = [0.98, 0.42, 0.28, 1.0];
        if let Some(a) = self.point_a {
            lines.cross(a, 0.06, end);
            if let Some(b) = self.point_b {
                lines.cross(b, 0.06, end);
                lines.line(a, b, tape);
                // Faint horizontal/vertical legs for quick rise/run reading.
                let up = a.normalize_or(DVec3::Y);
                let rise = (b - a).dot(up);
                if rise.abs() > 0.03 {
                    let corner = b - up * rise;
                    let faint = [0.92, 0.91, 0.86, 0.45];
                    lines.line(a, corner, faint);
                    lines.line(corner, b, faint);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_splits_horizontal_and_vertical_on_planet_horizon() {
        let mut tape = MeasureTape {
            active: true,
            point_a: Some(DVec3::new(0.0, 1000.0, 0.0)),
            point_b: Some(DVec3::new(3.0, 1004.0, 0.0)),
            locked: true,
        };
        let r = tape.reading().expect("reading");
        assert!((r.total - 5.0).abs() < 1e-9);
        assert!((r.horizontal - 3.0).abs() < 1e-9);
        assert!((r.vertical - 4.0).abs() < 1e-9);
        tape.toggle();
        assert!(!tape.active && tape.point_a.is_none());
    }
}

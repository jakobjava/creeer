//! An empty hand rubbing a drawing down onto what it lies on (ADR-0148): the palm goes where the
//! mouse does, as a point does (`work_point.rs`), pressed on while the button is held. The
//! server gives off the sheet's lines where it went; here is the hand.

use super::*;

/// The eyes over it (m, as `EYES`): higher than over a point, the whole sheet in view.
pub(crate) const EYES_PALM: DVec3 = DVec3::new(0.40, 0.24, 0.05);
/// How high the hand is held over the sheet until it is pressed on (m).
pub(super) const OVER_PALM: f64 = 0.018;
/// How far a part told of its way may be off it (m): far less than a palm.
pub(super) const OFF_PALM: f64 = 4e-3;
/// How far its middle is behind its knuckles (m), and how much its fingers point away from the
/// player, not along the arm.
const BEHIND: f64 = 0.035;
const AWAY: f64 = 0.4;

/// The palm, as what goes over the work: a point without length, held by nothing.
const PALM: Blade = Blade {
    edge: DrawnEdge {
        at: DVec3::ZERO,
        along: DVec3::X,
        out: DVec3::X,
        length: 0.0,
        pushed: false,
        wide: 0.0,
        thick: 0.0,
        teeth: (0.0, 0.0),
        keen: (0.0, 0.0),
        bit: None,
    },
    grip: DVec3::ZERO,
    radius: 0.0,
    front: 0.0,
    palm: true,
};

/// The empty hands' palm for `body`, if that is a sheet with lines to rub off.
pub(super) fn over(c: &Connection, body: creeer_net::entity::EntityId) -> Option<Blade> {
    let drawn = c.solids.get(&body)?;
    let free = c.own_load().is_none();
    (free && !drawn.marks.is_empty() && drawn.is_sheet()).then_some(PALM)
}

impl At {
    /// The palm flat on the sheet, the left hand holding that down.
    pub(super) fn palm(&self, leant: f64) -> Work {
        let (on, off) = (self.touches(), -self.lie.into);
        Work {
            leans: Some((self.eyes(), leant)),
            rests: self.rests(),
            ..rubbing(on, off, (self.arm(on), self.facing))
        }
    }
}

/// A hand laid flat `on` a face of normal `off`, its arm come so far from the shoulder, by one
/// facing `facing`.
pub(crate) fn rubbing(on: DVec3, off: DVec3, (arm, facing): (DVec3, DVec3)) -> Work {
    let arm = arm.reject_from(off).normalize_or(facing);
    let fingers = (arm + facing * AWAY).normalize();
    Work {
        flat: Some((off, fingers)),
        ..gripped(on + fingers * BEHIND, DQuat::IDENTITY, 0.0)
    }
}

#[cfg(test)]
#[path = "work_palm_tests.rs"]
mod tests;

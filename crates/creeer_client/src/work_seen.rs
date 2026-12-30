//! Work as it is seen (`work_view.rs`): where the eyes are to it and look, and how the tool lies in
//! the hand where its blade is.

use super::*;

impl WorkView {
    /// Whether the blade is in a kerf of its own.
    pub fn cutting(&self) -> bool {
        let deep = |a: &At| a.push.is_none() && a.deep.is_some_and(|d| d > HOLDS);
        (self.at.as_ref()).is_some_and(|a| if a.held { deep(a) } else { a.kerf.holds })
    }

    /// Whether it is a point that draws lines.
    pub fn draws(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.point.is_some())
    }

    /// Whether it is the bare hand.
    pub fn rubs(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.blade.palm)
    }

    /// Whether the blade is pushed over the wood, not drawn along itself.
    pub fn pushed(&self) -> bool {
        self.at.as_ref().is_some_and(|a| a.blade.edge.pushed)
    }
}

impl WorkView {
    /// Whether it is a knife in the hand, which the wheel tilts.
    pub fn tilts(&self) -> bool {
        self.at.as_ref().is_some_and(At::carves)
    }
}

impl At {
    /// Whether it is worked close to the eyes, its handle short: a blade that is pushed, a point.
    pub(super) fn close(&self) -> bool {
        self.push.is_some() || self.point.is_some() || self.bore.is_some()
    }

    /// Whether the wheel turns it where it lies: a point and a bit are the same all round.
    pub(super) fn turns_on_it(&self) -> bool {
        self.point.is_none() && self.bore.is_none()
    }

    /// Where the blade is: on its kerf's floor, or held over the wood.
    pub(super) fn touches(&self) -> DVec3 {
        self.lie.on + self.lie.into * (self.sunk - self.over)
    }

    pub(super) fn right(&self) -> DVec3 {
        if self.stands {
            return self.facing.cross(self.centre.normalize()).normalize();
        }
        self.facing.cross(-self.lie.into)
    }

    /// How far round a handle in line with its blade the hand has it: the arm comes from where the
    /// shoulder is (its way from there `arm`), the tool turned `turn`.
    pub(super) fn round_in_line(&self, turn: DQuat, arm: DVec3) -> f64 {
        if !self.blade.in_line() {
            return 0.0;
        }
        creeer_math::det::atan2(arm.dot(turn * DVec3::Z), arm.dot(turn * DVec3::Y))
    }

    /// The way the right arm comes to `grip`, the shoulders having come along with the eyes; from
    /// a little higher than they are, over the wood.
    pub(super) fn arm(&self, grip: DVec3) -> DVec3 {
        grip - (self.eyes() + self.gone_round(self.right()) * ASIDE)
    }

    /// Where the eyes look: at the work; a little before a bit, so that the hand on its way round is
    /// seen as well; over a point past it on the left, straight the way the
    /// mouse goes, so that a line drawn away from the player runs up the picture.
    pub(super) fn looks_at(&self) -> DVec3 {
        if self.stands {
            return self.looks_down();
        }
        if self.bore.is_some() {
            return self.watched - self.lie.into * bore::BEFORE_IT;
        }
        let past = self.point.as_ref().map_or(0.0, |_| point::EYES_POINT.z);
        self.watched - self.gone_round(self.right()) * past
    }

    /// Where the eyes lean in to.
    pub(super) fn eyes(&self) -> DVec3 {
        if self.stands {
            return self.eyes_before();
        }
        self.watched + self.sees_from(self.eyes_off())
    }

    /// Their own place, off the work.
    pub(super) fn eyes_off(&self) -> DVec3 {
        // (Never below the work: before an upright face, over it.)
        let up = self.centre.normalize();
        let rise = self.facing.dot(up).max(0.0);
        let back = self.facing * (1.0 - rise) - up * rise;
        let from = match (&self.push, &self.point) {
            _ if self.blade.palm => palm::EYES_PALM,
            _ if self.bore.is_some() => bore::eyes(rise),
            (Some(_), _) => EYES_PUSHED.lerp(EYES_UPRIGHT, rise),
            (_, Some(_)) => point::EYES_POINT.lerp(point::EYES_POINT_UPRIGHT, rise),
            _ => EYES,
        };
        -self.lie.into * from.x - back * from.y - self.right() * from.z
    }

    /// The tool where the blade is: its frame's turn and its grip's place.
    pub(super) fn tool(&self) -> (DQuat, DVec3) {
        let e = &self.blade.edge;
        if let Some(b) = &self.bore {
            return self.cranked(b);
        }
        if let Some(f) = &self.file {
            return f.tool(self.place);
        }
        if self.point.is_some() {
            let turn = point::point_turn(e.along, self.lie.into, self.facing);
            return (turn, self.touches() - turn * (e.at - self.blade.grip));
        }
        let across = |along: DVec3, into: DVec3| DMat3::from_cols(along, into, along.cross(into));
        let faces = match self.push {
            Some(p) => p.faces(&self.lie),
            None => self.lie.into,
        };
        let taken = self.push.map_or(0.0, |p| p.taken);
        let round = DMat3::from_quat(DQuat::from_axis_angle(self.lie.into, taken));
        let turn = round * across(self.lie.along, faces) * across(e.along, e.out).transpose();
        let off = e.at + e.along * self.place - self.blade.grip;
        (
            DQuat::from_mat3(&turn).normalize(),
            self.touches() - turn * off,
        )
    }
}

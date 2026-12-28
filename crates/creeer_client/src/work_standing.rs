//! A saw at a piece that stands on its edge, in a vice say (`work_view.rs`, ADR-0149): it is laid
//! level across the piece's top, over the place aimed at on its face, and cuts down, as it does
//! anywhere. The wheel leans the cut to either side, the mouse goes along the edge, and a dashed line
//! down the face shows where it will go. Nothing here knows of a vice or of a drawing: where it cuts
//! is the hand's.

use super::wood::{Lie, hit_from_above};
use super::*;
use creeer_math::det;

/// A piece stands where the wood under the blade is so many times as deep as it is thick, and no
/// thicker than this (m).
const DEEPER: f64 = 2.0;
const THICK: f64 = 0.10;
/// How high over and under the place aimed at its edges are looked for (m), and how far in from its
/// face and its top (m).
const HIGH: f64 = 1.0;
const IN: f64 = 0.003;
/// How thick it is is felt so far up from its lowest place (shares).
const TALL: [f64; 5] = [0.0, 0.2, 0.4, 0.6, 0.8];
/// Its face is toward them (the cosine: 84 degrees; seen from the end of a bench it was at 60 taken
/// for a board on its back, and the saw held flat against it), and a place on it is on its face,
/// not on its edge.
const FACES: f64 = 0.1;
const UPRIGHT: f64 = 0.5;
/// Where the eyes are from the work (m: off it, and back from it), how far round the blade to the
/// left of straight over it (rad), and how far down the face they look (m).
const EYES_BEFORE: (f64, f64) = (0.33, 0.28);
pub(super) const ROUND: f64 = 0.5;
/// A frame leant toward them farther than this (rad) hides the work: they look past it on its other
/// side.
const HIDES: f64 = 0.2;
const LOOKS_DOWN: f64 = 0.04;
/// Where the body stands to it (m: back from it, and to the left).
pub(super) const STANDS_BEFORE: (f64, f64) = (0.62, 0.18);
/// How far the cut may be leant (the cosine: 60 degrees), and the wheel's lean a notch (rad: one
/// degree).
const LEANT: f64 = 0.5;
const NOTCH_LEANT: f64 = 0.0175;
/// So far to either side of the blade are the pieces it parted (m).
const BESIDE: [f64; 4] = [0.0, 0.004, 0.02, 0.06];
/// The left hand lies on the piece's edge so far beside the blade (m), as near its height as this.
const HOLDS: [f64; 6] = [-0.18, -0.16, -0.20, -0.14, -0.22, -0.12];
const LEVEL: f64 = 0.08;
/// The cut is followed with the eyes so far below the edge (m).
const BELOW: f64 = 0.08;
/// With no room there it leans on what is beside the piece, behind its edge: so far beside the blade
/// and past the edge, no farther down than this (m).
const LEANS_ON: [f64; 3] = [-0.20, -0.24, -0.28];
const PAST: f64 = 0.07;
const DOWN: f64 = 0.30;
const PALM: f64 = 0.03;
const FLAT: f64 = 0.004;

/// The blade laid over the place aimed at on the piece `lie` is on, by someone looking `way` with
/// `up` over them, if that stands there. Aimed at a gap's side one that files (`wide`) lies in the
/// gap beside it, on what is under it there.
pub(super) fn over(c: &Connection, lie: &Lie, (way, up): (DVec3, DVec3), wide: f64) -> Option<Lie> {
    let level = way.reject_from(up).try_normalize()?;
    let inside = lie.on + lie.into * IN;
    let (top, _) = lie.own(c, inside + up * HIGH, -up, HIGH + IN)?;
    let (low, _) = lie.own(c, inside - up * HIGH, up, HIGH + IN)?;
    let under = top - up * IN;
    // (Aimed at from above, on its edge: the face they would see there.)
    let faces = if lie.into.dot(up).abs() < UPRIGHT {
        lie.into
    } else {
        -lie.own(c, under - level * THICK, level, 2.0 * THICK)?.1
    };
    // (Felt from outside it: begun in the wood, it met the faces its cuts have within it.)
    let across = |at: DVec3, along: DVec3| {
        let (near, _) = lie.own(c, at - along * HIGH, along, 2.0 * HIGH)?;
        let (far, _) = lie.own(c, at + along * HIGH, -along, 2.0 * HIGH)?;
        Some((near, far, (far - near).dot(along)))
    };
    let mut along = faces.reject_from(up).try_normalize()?;
    // (On a gap's side its breadth was taken for its thickness, and the blade laid along it. As thick
    // as it is anywhere below: over the corner it stands on, it was as thin as that.)
    let low = low + up * IN;
    let thin = |way: DVec3| {
        let thick = |share: &f64| Some(across(low.lerp(under, *share), way)?.2);
        let most = TALL.iter().filter_map(thick).reduce(f64::max);
        most.unwrap_or(f64::INFINITY)
    };
    let side = up.cross(along);
    let (mut top, mut under) = (top, under);
    if thin(side) < thin(along) {
        let beside = inside - along * (IN + 0.5 * wide);
        if wide > 0.0
            && let Some((floor, _)) = lie.own(c, beside, -up, HIGH)
        {
            (top, under) = (floor, floor - up * IN);
        }
        along = side * side.dot(level).signum();
    }
    // (Just under its edge a cut may be open right through: then below that.)
    let mut below = std::iter::once(under).chain(TALL.iter().rev().map(|s| low.lerp(under, *s)));
    let (near, far, thick) = below.find_map(|at| across(at, along))?;
    let stands = thick < THICK && (top - low).dot(up) + IN > DEEPER * thick;
    (stands && along.dot(level) > FACES).then(|| Lie {
        on: top + along * (0.5 * (near + far) - top).dot(along),
        into: -up,
        along,
        ..*lie
    })
}

impl At {
    /// The cut leant by so many notches of the wheel.
    pub(super) fn leans(&mut self, notches: f64) {
        let up = self.centre.normalize();
        let turn = DQuat::from_axis_angle(-self.lie.along, notches * NOTCH_LEANT);
        let into = (turn * self.lie.into).normalize();
        if into.dot(up) < -LEANT {
            self.lie.into = into;
        }
    }

    /// The eyes before the piece and over it, and what of it they look at.
    pub(super) fn eyes_before(&self) -> DVec3 {
        let up = self.centre.normalize();
        let (left, over) = det::sin_cos(self.round);
        let (off, back) = EYES_BEFORE;
        self.watched + (up * over - self.right() * left) * off - self.facing * back
    }

    /// How far round the blade the eyes go to see past what is over it (a bow saw's frame).
    pub(super) fn clears(&self) -> f64 {
        let leant = det::asin(self.lie.into.dot(self.right()).clamp(-1.0, 1.0));
        // (Nothing is over a blade in line with its handle; from the other side the arm is cramped.)
        let hides = leant > HIDES && !self.blade.in_line();
        if hides { leant - ROUND } else { ROUND }
    }

    pub(super) fn looks_down(&self) -> DVec3 {
        self.watched - self.centre.normalize() * LOOKS_DOWN
    }

    /// Sawn in two, the piece is two others: the work is on the heavier one beside the blade, not
    /// on what falls off. (It went down to the ground with a corner, the eyes after it.)
    pub(super) fn stays_with(&mut self, c: &Connection) {
        if c.solids.contains_key(&self.lie.body) {
            return;
        }
        let across = self.right();
        let beside = BESIDE.iter().flat_map(|a| [*a, -*a]).filter_map(|a| {
            let (id, ..) = hit_from_above(c, self.lie.on + across * a, self.lie.into)?;
            Some((id, c.solids.get(&id)?.mass()))
        });
        if let Some((body, _)) = beside.max_by(|a, b| a.1.total_cmp(&b.1)) {
            self.lie.rests_on(body);
        }
    }

    /// Where the left hand holds the piece: on its edge beside the blade, or by it.
    pub(super) fn holds_edge(&self, c: &Connection) -> Option<(DVec3, DVec3, DVec3)> {
        let up = self.centre.normalize();
        // (Farther off where the cut leans that way: the thumb lay over the line it was to follow.)
        let into = self.lie.into;
        let leans = (BELOW * into.dot(self.right()) / -into.dot(up)).min(0.0);
        let on_it = HOLDS.into_iter().find_map(|r| {
            let on = self.lie.on + self.right() * (r + leans);
            let (p, n) = self.lie.own(c, on + up * LEVEL, -up, 2.0 * LEVEL)?;
            (n.dot(up) > 0.7).then_some((p, n, self.facing))
        });
        on_it.or_else(|| {
            LEANS_ON.into_iter().find_map(|r| {
                let from = self.lie.on + self.right() * (r + leans) + self.facing * PAST + up * IN;
                let down = |off: DVec3| c.aim_skipping(from + off, -up, DOWN, c.own_load());
                let met = down(DVec3::ZERO)?;
                // (As level as a palm wants it.)
                let level = [self.right(), -self.right(), self.facing]
                    .into_iter()
                    .all(|way| {
                        down(way * PALM).is_some_and(|m| (m.distance - met.distance).abs() < FLAT)
                    });
                level.then_some((met.point, up, self.facing))
            })
        })
    }
}

#[cfg(test)]
#[path = "work_vice_tests.rs"]
mod tests;

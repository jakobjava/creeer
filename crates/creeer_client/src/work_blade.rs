//! The blade in hand, and a file's own ways (ADR-0151, ADR-0155): it lies flat on the face it is
//! laid on, a gap's side as well as its floor, and goes over that with the hand. A key turns it onto
//! its narrow edge, for where its broad side does not fit.

use super::*;

/// A file off the wood is held so near it (m): in a gap there is no more room.
pub(super) const NEAR_IT: f64 = 2.5e-3;
/// The wood on both its sides is felt so far out (of its width) to lie flat on, no farther off its
/// middle than this (m).
const OUT: f64 = 0.4;
const ROUGH: f64 = 4.0e-3;
/// A face nearer upright than this is a side: the hand goes up and down it (the sine).
const LEVEL: f64 = 0.2;
/// What it could meet on its way is felt for in its middle and so far along it (m).
const ALONG: f64 = 8.0e-3;

impl Blade {
    /// How long it is, and how wide if it is a file (m).
    pub(super) fn size(&self) -> (f64, f64) {
        (self.edge.length, self.edge.wide)
    }

    /// Whether it is a file: it goes over the wood wherever the hand goes, no kerf guiding it.
    pub(super) fn files(&self) -> bool {
        self.edge.wide > 0.0
    }

    /// Whether its handle is in line with it, not across it (its x: `gripped`).
    pub(super) fn in_line(&self) -> bool {
        self.edge.along.x.abs() > 0.9
    }

    /// How far the hand may move it along itself on the work, either way from its middle (m).
    pub(super) fn reaches(&self) -> (f64, f64) {
        let long = self.edge.length;
        let kept = (ENDS.0.min(0.16 * long), ENDS.1.min(0.08 * long));
        (kept.0 - 0.5 * long, 0.5 * long - kept.1)
    }

    /// Whether it is a point: an edge without length.
    pub(super) fn is_point(&self) -> bool {
        self.edge.length <= 0.0 && self.edge.bit.is_none()
    }
}

impl Blade {
    /// A file turned a quarter over about its length, onto its edge or back onto its face.
    fn turned_over(mut self) -> Self {
        let e = &mut self.edge;
        let out = e.along.cross(e.out);
        e.at += out * (0.5 * e.wide) - e.out * (0.5 * e.thick);
        e.out = out;
        std::mem::swap(&mut e.wide, &mut e.thick);
        self
    }
}

/// A file `wide` laid on its wood at `on`, whose face there looks `off`, running `along`: flat, as it
/// comes to lie on what is under both its sides.
pub(super) fn flat(
    c: &Connection,
    lie: &Lie,
    (on, off, along): (DVec3, DVec3, DVec3),
    wide: f64,
) -> Option<Lie> {
    let off = off.reject_from(along).try_normalize()?;
    let aside = along.cross(off);
    let felt = |s: f64| {
        let from = on + aside * (s * OUT * wide) + off * ROUGH;
        Some(lie.own(c, from, -off, 2.0 * ROUGH)?.0)
    };
    let level = match (felt(1.0), felt(-1.0)) {
        (Some(a), Some(b)) => (a - b).reject_from(along).try_normalize(),
        _ => None,
    };
    let into = level.map_or(-off, |level| {
        let off = level.cross(along);
        -off
    });
    Some(
        Lie {
            on,
            into,
            along,
            ..*lie
        }
        .felt_near(),
    )
}

impl WorkView {
    /// Whether it is a file, and whether that is on its edge.
    pub fn files(&self) -> Option<bool> {
        let at = self.at.as_ref().filter(|a| a.blade.files())?;
        Some(at.narrow)
    }

    /// Turns a file onto its edge, or flat again; whether it is one.
    pub fn turns_over(&mut self) -> bool {
        let Some(at) = (self.at.as_mut()).filter(|a| a.blade.files()) else {
            return false;
        };
        if !self.leaving {
            at.blade = at.blade.turned_over();
            at.narrow = !at.narrow;
        }
        true
    }
}

impl At {
    /// How far back the hand draws a file, the mouse gone `x` to the right and `y` down: along the
    /// file as it lies on the screen, slantwise mostly, and straight up and down as with a saw.
    /// Across it does nothing. (Its left and right slid the file over the wood: stroked the way it
    /// points it only wandered; the user, 2026-12-28: "it just continues to move the file around".)
    pub(super) fn strokes(&self, (x, y): (f64, f64)) -> f64 {
        let look = (self.looks_at() - self.eyes()).normalize_or_zero();
        let right = look.cross(self.centre.normalize()).normalize_or_zero();
        let (over, up) = (
            self.lie.along.dot(right),
            self.lie.along.dot(right.cross(look)),
        );
        let slant = if up.abs() > 1e-6 { over / up } else { 0.0 };
        y - x * slant.clamp(-1.0, 1.0)
    }

    /// How far a file on a side goes `by` over it: over what stands no higher than a hand lifts it,
    /// its own groove's edge, up to what does.
    pub(super) fn over_low(&self, c: &Connection, by: DVec3) -> f64 {
        let (far, way) = (by.length(), by.normalize_or_zero());
        let half = 0.5 * self.blade.edge.wide;
        let from = self.lie.on - self.lie.into * kerf::STANDS_BY;
        [-ALONG, 0.0, ALONG]
            .into_iter()
            .filter_map(|k| wood::cast(c, from + self.lie.along * k, way, far + half))
            .map(|(_, p, _)| (p - from).dot(way) - half)
            .fold(far, f64::min)
            .max(0.0)
    }

    /// Whether there is wood of that side under its middle still at `to`. (Taken past the corner it
    /// fell in behind that, and was held there.)
    pub(super) fn stays_on_it(&self, c: &Connection, to: &Lie) -> bool {
        let here = self.deep.unwrap_or(0.0);
        (to.meets(c, to.on))
            .is_some_and(|(_, p, _)| (p - to.on).dot(to.into) - here < kerf::STANDS_BY)
    }

    /// The way over the wood it goes when the hand goes to the right: along the face it is on.
    pub(super) fn goes_aside(&self) -> DVec3 {
        let aside = self.lie.along.cross(self.lie.into).normalize_or_zero();
        let up = self.centre.normalize();
        // (On an upright side there is no right: up it.)
        let right = aside.dot(self.right());
        let sign = if right.abs() > LEVEL {
            right
        } else {
            aside.dot(up)
        };
        aside * sign.signum()
    }

    /// Where on its face the hand takes a file, the mouse gone `x` to the right and `y` down.
    pub(super) fn over_its_face(&self, (x, y): (f64, f64)) -> DVec3 {
        let aside = self.goes_aside();
        let up = aside.dot(self.centre.normalize());
        // (On a level face down is nowhere: that is along it.)
        let down = if up.abs() > LEVEL { y * up } else { 0.0 };
        aside * (x * aside.dot(self.right()) - down)
    }
}

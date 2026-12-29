//! The blade in hand (`work_view.rs`): what is told of it, and what follows from that.

use super::*;

impl Blade {
    /// How long it is (m).
    pub(super) fn long(&self) -> f64 {
        self.edge.length
    }

    /// Whether it is a file: it goes wherever the hand goes, no kerf guiding it.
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

    /// A file with one of its edges for its broad side.
    pub(super) fn turned_over(mut self) -> Self {
        let e = &mut self.edge;
        let out = e.along.cross(e.out);
        e.at += out * (0.5 * e.wide) - e.out * (0.5 * e.thick);
        e.out = out;
        std::mem::swap(&mut e.wide, &mut e.thick);
        self
    }
}

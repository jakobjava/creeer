//! A saw held in the hand at a piece that stands (`work_held.rs`, ADR-0159), as a file is: where the
//! mouse has it, stopped by the wood. Only its teeth cut. A kerf holds it by its walls: pulled aside or
//! up for more than a moment it is lifted out over them, and set down near one it finds it again.

use super::*;

/// The blade as it is felt: so wide it goes in its kerf with some play, so high its walls hold it (m).
const BLADE: DVec2 = DVec2::new(1.6e-3 + 2.0 * HAIR, 0.02);
/// Walls this near to both its sides are a kerf's (m).
const WALLS: f64 = 1.0e-3;
/// The hand has gone so far aside, or up, before it lifts the blade out (m), and how soon less is
/// forgotten (1/s).
const LEAVES: f64 = 4.0e-3;
const LIFTS: f64 = 0.015;
const LETS_BE: f64 = 2.0;
/// Set down so near a kerf the teeth find it, which is at least so deep (m).
pub(super) const FINDS: f64 = 1.5e-3;
/// Pressed on it cuts where it is seen to be, and has no more play than this (m).
pub(super) const PLAYS: f64 = 0.4e-3;
const DEEP: f64 = 1.5e-3;
/// How finely the way out of a kerf is felt for, and how much of it at most (m).
const STEP: f64 = 2.0e-3;
/// The cut is leant no farther than this (rad: 60 degrees), a notch of the wheel one degree.
const LEANT: f64 = 1.047;
pub(super) const NOTCH_LEANT: f64 = 0.0175;

impl Held {
    /// A saw's blade, to be held so.
    pub(super) fn sawn_with(mut blade: Blade) -> Blade {
        (blade.edge.wide, blade.edge.thick) = (BLADE.x, BLADE.y);
        blade
    }

    /// `piece` has come off by it.
    pub(in crate::work_view) fn saws_off(&mut self, piece: EntityId) {
        if !self.off.contains(&Some(piece)) {
            self.off.rotate_right(1);
            self.off[0] = Some(piece);
        }
    }

    /// What has come off is loose: settled on the blade it does not hold it, nor lying over it as it
    /// is lifted out. `round` without that. (No stroke was drawn any more, till the saw was set down
    /// anew; the user, 2026-12-30.)
    pub(super) fn without_loose(&self, mut round: Round) -> Round {
        let bar = self.across();
        let lifted = self.rises > 0.0 || self.goes.dot(-self.way_of(0)) > SKIN;
        for piece in self.off.into_iter().flatten().filter(|_| self.saws) {
            let its = |k: usize| round.whose[k] == piece;
            let of: Vec<Outline> = (0..round.of.len())
                .filter(|k| its(*k))
                .map(|k| round.of[k].clone())
                .collect();
            if lifted || bar.clears(&of, DVec2::Y, 0.0).is_none() {
                let mut keep = round.whose.iter().map(|w| *w != piece);
                round.of.retain(|_| keep.next().unwrap_or(true));
                round.whose.retain(|w| *w != piece);
            }
        }
        round
    }

    /// Whether both its sides are at a kerf's walls.
    pub(super) fn in_kerf(&self, bar: &Across, round: &[Outline]) -> bool {
        let aside = self.way_of(1) * WALLS;
        [aside, -aside]
            .into_iter()
            .all(|way| bar.meets(round, way).is_some())
    }

    /// Whether it is in one where it is.
    pub(super) fn is_in_kerf(&self, round: &Round) -> bool {
        self.saws && self.in_kerf(&self.across(), &round.of)
    }

    /// The wheel's notches, no farther than a saw is leant.
    pub(super) fn leans_by(&mut self, notches: f64) {
        let to = self.angle.rolled + self.rolls + notches * NOTCH_LEANT;
        self.rolls = to.clamp(-LEANT, LEANT) - self.angle.rolled;
    }

    /// How far the hand brings it in a frame of `dt`, meant to go `step`: in a kerf nowhere but down,
    /// till it is pulled out of it.
    pub(super) fn out_of_kerf(
        &mut self,
        dt: f64,
        bar: &Across,
        round: &[Outline],
        step: DVec2,
    ) -> DVec2 {
        let (out, side) = (-self.way_of(0), self.way_of(1));
        if self.rises <= 0.0 {
            if !self.in_kerf(bar, round) {
                return step;
            }
            self.rolls = 0.0;
            let (aside, up) = (self.goes.dot(side), self.goes.dot(out));
            if aside.abs() <= LEAVES && up <= LIFTS {
                let down = out * step.dot(out).min(0.0);
                self.goes *= (1.0 - LETS_BE * dt).max(0.0);
                return down;
            }
            self.rises = self.over_walls(bar, round);
        }
        let up = (MOVED * dt).min(self.rises);
        self.rises -= up;
        // (What the hand went up is in that.)
        self.goes -= out * self.goes.dot(out).clamp(0.0, up);
        out * up
    }

    /// How far up it is out of the kerf it is in (m).
    fn over_walls(&self, bar: &Across, round: &[Outline]) -> f64 {
        let (out, mut high) = (-self.way_of(0), 0.0);
        while high < FELT_SAW {
            high += STEP;
            let over = Across {
                at: bar.at + out * high,
                ..*bar
            };
            if !self.in_kerf(&over, round) {
                break;
            }
        }
        high
    }

    /// Set down beside a kerf that goes its way, its teeth find it, no farther off than `most` (m).
    pub(super) fn finds_kerf(&self, bar: &mut Across, round: &[Outline], most: f64) {
        let (into, side) = (self.way_of(0), self.way_of(1));
        if bar.meets(round, into * DEEP).is_none() {
            return;
        }
        for k in 1..=12 {
            let off = most * f64::from(k) / 12.0;
            for way in [side * off, side * -off] {
                let mut there = Across {
                    at: bar.at + way,
                    ..*bar
                };
                let free = there.clears(round, -into, 0.0).is_some()
                    && there.meets(round, into * DEEP).is_none();
                there.at += into * DEEP;
                if free && self.in_kerf(&there, round) {
                    *bar = there;
                    return;
                }
            }
        }
    }
}

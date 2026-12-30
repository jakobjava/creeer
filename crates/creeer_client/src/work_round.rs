//! What is round a tool held in the hand (`work_held.rs`, ADR-0158), and how it goes along that: it is
//! stopped by what it meets, slides on along it, and gives way to it as it is rolled.

use super::*;

/// What is round it, seen along it from where it is, and whose that is.
pub(super) struct Round {
    pub whose: Vec<EntityId>,
    pub of: Vec<Outline>,
}

impl Held {
    /// What is `near` it (m), seen along it from where it is.
    pub(super) fn feels(&self, c: &Connection, place: f64, near: f64) -> Round {
        let (poses, load) = (c.poses_shared(), c.own_load());
        let half = 0.5 * self.blade.edge.length;
        let mut round = Round {
            whose: Vec::new(),
            of: Vec::new(),
        };
        for (id, solid) in &c.solids {
            let Some(pose) = poses
                .get(id)
                .filter(|_| Some(*id) != load && !solid.is_sheet())
            else {
                continue;
            };
            let Some((lo, hi)) = solid.bounds() else {
                continue;
            };
            let size = lo.abs().max(hi.abs()).length();
            if (pose.position - self.at).length() > size + near + 2.0 * half {
                continue;
            }
            let own = pose.orientation.inverse();
            let seen = Seen {
                from: own * (self.at - pose.position),
                along: own * self.along,
                x: own * self.right,
                y: own * self.up,
                ends: (-half - place, half - place),
            };
            let of = solid.outlines(&seen, near);
            round.whose.extend(of.iter().map(|_| *id));
            round.of.extend(of);
        }
        round
    }

    /// It goes `by`, sliding along what it meets: what it is pushed against is minded.
    pub(super) fn slides(&mut self, bar: &mut Across, round: &[Outline], by: DVec2) {
        let (mut left, mut last) = (by, None::<DVec2>);
        for _ in 0..4 {
            let Some(Stop { share, normal, .. }) = bar.meets(round, left) else {
                bar.at += left;
                return;
            };
            bar.at += left * share + normal * SKIN;
            let kept = left * (1.0 - share);
            let against = kept.dot(normal).min(0.0);
            self.pushed += normal * against;
            left = kept - normal * against;
            if last.is_some_and(|n| left.dot(n) < 0.0) {
                return;
            }
            last = Some(normal);
        }
    }

    /// Rolled by `by` where it is; what is in its way there it gives way to, the shortest way, or it
    /// is not rolled.
    pub(super) fn rolls_by(&mut self, bar: &mut Across, round: &[Outline], by: f64) -> bool {
        let was = self.angle.rolled;
        self.angle.rolled += by;
        bar.out = self.way_of(0);
        let back = -self.way_of(self.side);
        let ways = [back, DVec2::Y, DVec2::X, DVec2::NEG_X, DVec2::NEG_Y];
        let free = (ways.into_iter())
            .filter_map(|way| Some((way, bar.clears(round, way, GIVES)?)))
            .reduce(|a, b| if b.1 < a.1 - SKIN { b } else { a });
        let Some((way, far)) = free else {
            self.angle.rolled = was;
            bar.out = self.way_of(0);
            return false;
        };
        bar.at += way * if far > 0.0 { far + SKIN } else { 0.0 };
        true
    }
}

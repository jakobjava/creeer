//! A blade drawn along itself, a saw's, while the button is up (`work_view.rs`, ADR-0146): it goes
//! where the hand goes and rests on the highest wood there, whatever that has become. A kerf it
//! lies in holds it a little, and takes it in again when it is brought back to it.

use super::wood::Lie;
use super::*;
use creeer_net::entity::EntityId;

/// How far the hand goes aside before the blade is out of its kerf, and how near to it again the
/// kerf has it (m).
const LEAVES: f64 = 4.0e-3;
const ENTERS: f64 = 2.5e-3;
/// A kerf has wood this far to either side of it (m), at least so much higher (`HOLDS`).
const WALLS: f64 = 3.0e-3;
/// A step in the wood that a blade moved over it goes up or down with (m).
const STEP: f64 = 0.03;
/// Turned from its kerf by more than this it does not go in again (the cosine: 1 degree).
const SAME_WAY: f64 = 0.99985;

/// The kerf a blade is in or was in.
#[derive(Clone, Debug, Default)]
pub(super) struct Kerf {
    /// Whether it holds the blade now, and how far aside the hand has gone since (m).
    pub holds: bool,
    aside: f64,
    /// The one it was lifted out of.
    left: Option<Lie>,
}

impl At {
    /// The hand moved the blade `by` over the wood, the button up.
    pub(super) fn lays(&mut self, by: DVec3, c: &Connection) {
        let across = self.lie.along.cross(self.lie.into);
        let mut to = self.lie.on + by;
        if self.kerf.holds {
            self.kerf.aside += by.dot(across);
            to -= across * by.dot(across);
            if self.kerf.aside.abs() > LEAVES {
                to += across * std::mem::take(&mut self.kerf.aside);
                (self.kerf.holds, self.kerf.left) = (false, Some(self.lie));
            }
        }
        let wood = |at: DVec3| hit_from_above(c, at, self.lie.into).is_some();
        let up = self.centre.normalize();
        if (wood(to) || !wood(self.lie.on)) && reach::within(self.centre, up, to) {
            self.lie.on = to;
        }
    }

    /// The blade let go of: held by its kerf, or on the highest wood `under` it (whose, and how
    /// deep below where it lies), the hand back in the middle of its reach.
    pub(super) fn settles(&mut self, under: Option<(EntityId, f64)>, c: &Connection) {
        if self.goes_in_again(c) {
            return;
        }
        let kerf = under.is_some_and(|(id, deep)| {
            deep > HOLDS && id == self.lie.body && self.has_walls(deep, c)
        });
        if !kerf {
            self.kerf.aside = 0.0;
        }
        self.kerf.holds = kerf;
        if kerf {
            return;
        }
        self.meant = 0.0;
        // (A piece sawn off an edge is under the blade still as it falls.)
        let stays = |(id, _): &(EntityId, f64)| !self.stands || *id == self.lie.body;
        let Some((body, deep)) = under.filter(stays) else {
            return;
        };
        self.lie.rests_on(body);
        if deep.abs() < STEP {
            // (Drawn, it goes there from where it is.)
            self.lie.on += self.lie.into * deep;
            self.sunk -= deep;
            self.deep = Some(0.0);
        }
    }

    /// Whether the wood stands higher on both sides of a blade that lies `deep` in it.
    fn has_walls(&self, deep: f64, c: &Connection) -> bool {
        let across = self.lie.along.cross(self.lie.into) * WALLS;
        [across, -across].into_iter().all(|aside| {
            let mut beside = self.lie;
            beside.on += aside;
            let under = beside.under(c, self.blade.edge.length);
            under.is_some_and(|(_, d)| d < deep - HOLDS)
        })
    }

    /// Whether the kerf it was lifted out of has it again just now, the hand having come back.
    fn goes_in_again(&mut self, c: &Connection) -> bool {
        let Some(kerf) = &mut self.kerf.left else {
            return false;
        };
        kerf.follow(c);
        let across = kerf.along.cross(kerf.into);
        let off = (self.lie.on - kerf.on).dot(across);
        if !c.solids.contains_key(&kerf.body) {
            self.kerf.left = None;
            return false;
        }
        if self.kerf.holds || off.abs() > ENTERS || self.lie.along.dot(kerf.along) < SAME_WAY {
            return false;
        }
        let up = (kerf.on - self.lie.on).dot(kerf.into);
        self.lie.on += kerf.into * up - across * off;
        self.lie.rests_on(kerf.body);
        self.sunk -= up;
        // (Its wood may be sawn off since: the next frame says whether it holds the blade.)
        self.kerf = Kerf {
            holds: true,
            aside: off,
            left: None,
        };
        true
    }
}

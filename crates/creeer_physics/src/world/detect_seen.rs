//! What one pass of the detection found, for the next pass of the same step.
//!
//! A contact that reaches a sleeping body wakes it, and the contacts are found again, for it may
//! touch further sleepers (`World::detect_awake`). Nothing has moved between the two: the pairs
//! already looked at have the contacts they had, and so has the ground under what was awake. Only
//! what was asleep on both sides is looked at anew (a blow that woke a bench's board, saw and knife
//! found the bench's 130 pairs twice, ADR-0135).

use super::detect::Found;
use std::collections::BTreeMap;

/// A shape: its body, and which of the body's shapes.
pub(super) type Key = (usize, usize);

/// The contacts one shape was found in.
#[derive(Default)]
pub(super) struct Local {
    /// With each partner in turn, then with the statics and the ground.
    pub found: Vec<Found>,
    /// Each partner, and where its contacts end in `found`.
    pub pairs: Vec<(Key, usize)>,
    /// Whether the statics and the ground were looked at (not for a sleeper).
    pub fixed: bool,
}

impl Local {
    /// The contacts with `partner`, if it was looked at.
    pub fn with(&self, partner: Key) -> Option<&[Found]> {
        let k = self.pairs.iter().position(|(key, _)| *key == partner)?;
        let from = k.checked_sub(1).map_or(0, |k| self.pairs[k].1);
        Some(&self.found[from..self.pairs[k].1])
    }

    /// The contacts with the statics and the ground, if they were looked at.
    pub fn with_fixed(&self) -> Option<&[Found]> {
        let from = self.pairs.last().map_or(0, |p| p.1);
        self.fixed.then(|| &self.found[from..])
    }
}

/// A pass: every shape in the order it was swept, with its contacts.
pub(super) struct Seen(pub Vec<(Key, Local)>);

impl Seen {
    pub fn by_shape(&self) -> BTreeMap<Key, &Local> {
        self.0.iter().map(|(key, local)| (*key, local)).collect()
    }

    pub fn contacts(&self) -> impl Iterator<Item = &Found> {
        self.0.iter().flat_map(|(_, local)| &local.found)
    }

    pub fn into_contacts(self) -> Vec<Found> {
        self.0
            .into_iter()
            .flat_map(|(_, local)| local.found)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::world::shape::{Shape, StaticShape};
    use crate::world::{Body, World};
    use creeer_math::glam::DVec3;

    /// A row of crates asleep on a floor, each touching the next, and a ball that comes at the
    /// first: as they wake one after another, a pass that goes on from the last one finds the
    /// contacts a fresh pass finds, bit for bit and in order.
    #[test]
    fn a_pass_goes_on_from_the_last_as_if_it_were_fresh() {
        let dt = 1.0 / 60.0;
        let mut world = World::new(dt);
        world.statics.push(StaticShape::Plane {
            normal: DVec3::Y,
            offset: 0.0,
        });
        let half = DVec3::splat(0.25);
        for i in 0..6 {
            let at = DVec3::new(0.5 * f64::from(i), 0.25, 0.0);
            let mut body = Body::rigid(Shape::Box { half }, 60.0, at, dt);
            body.sleep_now();
            world.add(body);
        }
        let at = DVec3::new(-0.36, 0.25, 0.0);
        let mut ball = Body::rigid(Shape::Sphere { radius: 0.1 }, 4.0, at, dt);
        ball.structure.velocity[0] = DVec3::X * 2.0;
        world.add(ball);
        let mut before = None;
        let mut most = 0;
        for woken in 0..=6 {
            let (seen, _) = world.detect(before.as_ref());
            let (fresh, _) = world.detect(None);
            let (now, all): (Vec<_>, Vec<_>) =
                (seen.contacts().collect(), fresh.contacts().collect());
            assert_eq!(now, all, "{woken} woken");
            assert!(
                now.len() > most,
                "each that wakes finds the floor and the next"
            );
            most = now.len();
            if let Some(body) = world.bodies.get_mut(woken) {
                body.wake();
            }
            before = Some(seen);
        }
    }
}

//! Friction anchors kept from one step to the next (see `contact.rs`): the stick offset a
//! contact carries, so its next anchor lies that far from the new contact point
//! (`friction.rs`).
//!
//! Every contact carries its tangential spring as an offset (Cundall & Strack 1979; Luding
//! 2008), projected into the next step's tangent plane — never as a material point of the
//! other body: a point anchored at a face's foot, 10 cm off along the normal, is brought
//! millimetres across the tangent plane by every turn of the normal, far past the 0.1 mm
//! stick distance, and the friction so loaded pushes the body as it lets go (a pole rolled
//! about its own axis and walked off its lean, G2.10; ADR-0005, carried springs).

use super::Body;
use super::contact::{Contacts, Side};
use crate::structure::NodeId;
use crate::structure::group::MemberState;
use creeer_math::glam::DVec3;
use std::collections::HashMap;

/// A contact point of A within this distance (m, in A's node frame) of last step's is the
/// same contact.
const SAME_POINT: f64 = 0.02;

/// What a contact keeps for the next step: its stick offset (world), A's friction point
/// minus the anchor, at most the stick distance long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept(pub DVec3);

/// One anchor, with global body indices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub(super) a: (usize, NodeId),
    pub(super) local_a: DVec3,
    pub(super) b: Option<(usize, NodeId)>,
    pub(super) kept: Kept,
    /// A bump of the ground's inset (`ground_rise::bump`), kept for the next step's detection.
    pub(super) bump: Option<f64>,
}

/// The bodies (and nodes) an anchor joins: A's, and B's or none for fixed geometry.
type Pair = ((usize, NodeId), Option<(usize, NodeId)>);

/// Last step's anchors by the pair they join. Scanning all of them for every contact grew
/// as the square of the contacts (0.15 ms a tick for 400, F5).
pub struct Index<'a> {
    anchors: &'a [Anchor],
    by_pair: HashMap<Pair, Vec<(DVec3, usize)>>,
}

impl<'a> Index<'a> {
    /// The index of `anchors` (each pair's in their order).
    pub fn new(anchors: &'a [Anchor]) -> Self {
        let mut by_pair: HashMap<Pair, Vec<(DVec3, usize)>> = HashMap::new();
        for (i, x) in anchors.iter().enumerate() {
            by_pair.entry((x.a, x.b)).or_default().push((x.local_a, i));
        }
        Self { anchors, by_pair }
    }

    /// Last step's anchor for this contact, if it had one.
    pub fn find(
        &self,
        a: (usize, NodeId),
        local_a: DVec3,
        b: Option<(usize, NodeId)>,
    ) -> Option<Kept> {
        // A squared distance can reject a candidate, but only rounded lengths
        // decide the winner. Equal lengths keep the first point in input order.
        let mut best = SAME_POINT;
        let mut best_sq = f64::INFINITY;
        let mut winner = None;
        for &(point, i) in self.by_pair.get(&(a, b))? {
            let sq = (point - local_a).length_squared();
            if sq < best_sq {
                let d = sq.sqrt();
                if d < best {
                    best = d;
                    best_sq = sq;
                    winner = Some(i);
                    if d == 0.0 {
                        break;
                    }
                }
            }
        }
        winner.map(|i| self.anchors[i].kept)
    }
}

/// The bumps of the ground the last step had, by the body and node they are on: each one's
/// point (in the node's frame) and inset (`ground_rise::bump`).
pub fn bumps(anchors: &[Anchor]) -> HashMap<(usize, NodeId), Vec<(DVec3, f64)>> {
    let mut out: HashMap<(usize, NodeId), Vec<(DVec3, f64)>> = HashMap::new();
    for x in anchors.iter().filter(|x| x.b.is_none()) {
        if let Some(inset) = x.bump {
            out.entry(x.a).or_default().push((x.local_a, inset));
        }
    }
    out
}

/// A bump's point found again within this distance (m, in its node's frame) is the same
/// bump: its points lie where a face's or an edge's grid puts them, centimetres apart, and
/// come back to within rounding.
pub const SAME_BUMP: f64 = 1.0e-4;

/// The anchors after a group's step (moved where the contacts slid). `group` lists the
/// global indices of the group's bodies.
pub fn after_step(bodies: &[&mut Body], group: &[usize], contacts: &Contacts) -> Vec<Anchor> {
    let states: Vec<MemberState<'_>> = bodies
        .iter()
        .map(|b| MemberState {
            position: &b.structure.position,
            orientation: &b.structure.orientation,
        })
        .collect();
    contacts
        .list
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let Side::Node {
                member,
                node,
                local,
            } = c.a
            else {
                return None;
            };
            let b = match c.anchor {
                Side::Node {
                    member: mb,
                    node: nb,
                    ..
                } => Some((group[mb], nb)),
                Side::Fixed(_) => None,
            };
            let kept = Kept(contacts.end_slip(i, &states));
            Some(Anchor {
                a: (group[member], node),
                local_a: local,
                b,
                kept,
                bump: c.bump.then_some(c.offset),
            })
        })
        .collect()
}

impl Anchor {
    /// The anchor with its bodies renumbered by `map` (old index to new), or none if one of
    /// them was removed.
    pub fn renumbered(&self, map: &[Option<usize>]) -> Option<Self> {
        let a = (map.get(self.a.0).copied().flatten()?, self.a.1);
        let b = match self.b {
            Some((b, node)) => Some((map.get(b).copied().flatten()?, node)),
            None => None,
        };
        Some(Self { a, b, ..*self })
    }
}

#[test]
fn indexed_lookup_matches_original_scan() {
    let a = (0, 0);
    let mut anchors = Vec::new();
    for (i, x) in [SAME_POINT, -0.01, 0.01, 0.0, 0.0].into_iter().enumerate() {
        anchors.push(Anchor {
            a,
            local_a: DVec3::X * x,
            b: None,
            kept: Kept(DVec3::splat(i as f64)),
            bump: None,
        });
        let index = Index::new(&anchors);
        for j in -40..=40 {
            let at = DVec3::X * (j as f64 * 0.001);
            let expected = anchors
                .iter()
                .map(|x| (x.kept, (x.local_a - at).length()))
                .filter(|(_, d)| *d < SAME_POINT)
                .min_by(|p, q| p.1.total_cmp(&q.1))
                .map(|(kept, _)| kept);
            assert_eq!(index.find(a, at, None), expected);
        }
    }
}

//! Cut trees as clients are told them (ADR-0170): a standing trunk as it was before its first
//! blow, and then each blow's own cut. Told whole after every blow it was 85 kB each time, which
//! a network takes seconds to carry: a tree was long down before anyone saw it go.

use super::ServerWorld;
use super::solids::{encode_cut, encode_solid};
use creeer_net::entity::EntityId;
use creeer_net::message::TreeCut;
use creeer_sim::solid::SolidBody;
use creeer_sim::solid::work::WorkOutcome;
use std::collections::BTreeSet;

/// A standing trunk's shape at a revision of its solid, and the cuts made into it since.
#[derive(Debug)]
pub(crate) struct Trail {
    from: u32,
    shape: Vec<u8>,
    cuts: Vec<Vec<u8>>,
}

impl Trail {
    fn from(solid: &SolidBody) -> Self {
        Self {
            from: solid.revision,
            shape: encode_solid(solid),
            cuts: Vec::new(),
        }
    }

    /// The revision its last cut left.
    fn now(&self) -> u32 {
        u32::try_from(self.cuts.len()).map_or(u32::MAX, |n| self.from.saturating_add(n))
    }
}

impl ServerWorld {
    /// The trunk of standing tree `tree`, the rooted body `root`, is about to be `after`, by what
    /// a blow did.
    pub(super) fn tree_struck(
        &mut self,
        tree: u64,
        root: EntityId,
        after: &SolidBody,
        blow: &WorkOutcome,
    ) {
        if let Some(before) = self.solids.bodies.get(&root) {
            let trail = self.trees.trails.entry(tree);
            let trail = trail.or_insert_with(|| Trail::from(before));
            if trail.now() != before.revision {
                *trail = Trail::from(before);
            }
            trail.cuts.push(encode_cut(&blow.cut));
            trail.cuts.extend(blow.chips.iter().map(encode_cut));
            if blow.reshaped || trail.now() != after.revision {
                *trail = Trail::from(after);
            }
        }
        self.trees.log.push((tree, after.revision));
    }

    /// Tree `tree` is something else than a cut of what it was (over, or parted).
    pub(super) fn tree_changed(&mut self, tree: u64) {
        self.trees.trails.remove(&tree);
        let root = self.trees.rooted.get(&tree);
        let solid = root.and_then(|root| self.solids.bodies.get(root));
        let revision = solid.map_or(0, |s| s.revision);
        self.trees.log.push((tree, revision));
    }

    /// Tree `id`'s cut, for a client that has its trunk as it was at revision `had`, if it has:
    /// a standing stem's solid. They draw the cut by its own faces. (Of one that is down only
    /// that it is: its stump is a body like any other.)
    fn tree_cut(&self, id: u64, had: Option<u32>) -> Option<TreeCut> {
        let stem = (self.trees.rooted.get(&id)).and_then(|root| self.solids.bodies.get(root));
        if let Some(&z) = self.trees.down.get(&id) {
            return Some(TreeCut {
                id,
                z,
                down: true,
                solid: Vec::new(),
                cuts: Vec::new(),
            });
        }
        let stem = stem.filter(|s| s.revision > 1)?;
        let trail = (self.trees.trails.get(&id)).filter(|t| t.now() == stem.revision);
        let (solid, cuts) = match trail {
            None => (encode_solid(stem), Vec::new()),
            Some(t) => match had.filter(|r| (t.from..=t.now()).contains(r)) {
                Some(r) => (Vec::new(), t.cuts[(r - t.from) as usize..].to_vec()),
                None => (t.shape.clone(), t.cuts.clone()),
            },
        };
        Some(TreeCut {
            id,
            z: self.trees.rooted_cut.get(&id).copied().unwrap_or(0.8),
            down: false,
            solid,
            cuts,
        })
    }

    /// The trees changed since the first `told` of the log, as clients are told them (each
    /// once, as it is now), and how long the log is now.
    pub fn trees_since(&self, told: usize) -> (Vec<TreeCut>, usize) {
        let log = &self.trees.log;
        let (before, new) = log.split_at(told.min(log.len()));
        let mut seen = BTreeSet::new();
        let new = (new.iter())
            .filter(|(id, _)| seen.insert(*id))
            .filter_map(|&(id, _)| {
                let had = before.iter().rev().find(|(told, _)| *told == id);
                self.tree_cut(id, had.map(|(_, revision)| *revision))
            })
            .collect();
        (new, log.len())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::trees_tests::{axehand, stand, strike_until, wait};
    use super::*;
    use crate::Connection;
    use creeer_net::message::{ServerMessage, to_bytes};

    /// The trees cut, as one who comes now hears of them.
    pub(in crate::world) fn heard(w: &ServerWorld) -> std::collections::BTreeMap<u64, TreeCut> {
        let mut c = Connection::memory(creeer_net::link::memory().0, "ben", 0);
        (w.trees_since(0).0.into_iter()).for_each(|cut| c.tree_cut(cut));
        c.trees.clone()
    }

    /// Each blow is told in a few hundred bytes, and who hears them has the server's own trunk,
    /// the one who was there from the first as the one who comes late.
    #[test]
    fn a_blow_on_a_tree_is_told_by_its_cut_alone() {
        let (mut w, ada, t, tree, east) = axehand();
        stand(&mut w, ada, &t, east, tree.radius(0.7) + 0.6);
        let mut there = Connection::memory(creeer_net::link::memory().0, "ben", 0);
        let (mut told, mut most) = (0, 0);
        for blow in 1..=9 {
            let upto = w.trees.log.len();
            strike_until(&mut w, ada, &t, 400, |w| w.trees.log.len() > upto);
            wait(&mut w, ada, 120);
            let (cuts, now) = w.trees_since(told);
            told = now;
            if blow > 1 {
                most = most.max(to_bytes(&ServerMessage::Trees(cuts.clone())).len());
            }
            cuts.into_iter().for_each(|c| there.tree_cut(c));
            let truth = encode_solid(&w.solids.bodies[&w.trees.rooted[&t.id]]);
            assert!(there.trees[&t.id].solid == truth, "blow {blow}, there");
            assert!(heard(&w)[&t.id].solid == truth, "blow {blow}, late");
        }
        let first = to_bytes(&ServerMessage::Trees(w.trees_since(0).0)).len();
        println!("{most} bytes a blow at most, {first} all nine with the trunk");
        assert!(most < 1_000, "{most} bytes a blow");
        assert!(first < 12_000, "{first} bytes for nine blows");
    }
}

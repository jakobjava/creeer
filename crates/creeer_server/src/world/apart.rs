//! Built structures falling apart in the world (G2.5, ADR-0033): after each step, a structure
//! whose broken joints or members leave pieces (`World::fall_apart`) is one entity per piece.
//! The first keeps its entity; the others are new, each with its share of the structure's
//! record (its elements' woods; the items it was made of stay with the first, for G2.6).
//! Hands holding a node of the structure as it was follow that node to its piece (and let go
//! if the node was dropped with its piece): the pieces renumber their nodes, so a stale
//! `(load, node)` would grip another node, or none where it stands.

use super::building::Built;
use super::*;

impl ServerWorld {
    /// Gives each piece of the structures that came apart in the last step its entity.
    pub(super) fn come_apart(&mut self) {
        for (i, pieces, moved) in self.world.fall_apart() {
            let Some(&first) = self.ids.get(i) else {
                continue;
            };
            self.surroundings.forget(i);
            let record = self.building.built.remove(&first);
            let mut entity_of: Vec<(usize, EntityId)> = Vec::with_capacity(pieces.len());
            for (k, (at, kept)) in pieces.into_iter().enumerate() {
                let id = if k == 0 {
                    first
                } else {
                    let id = EntityId(self.next_id);
                    self.next_id += 1;
                    self.index.insert(id, self.ids.len());
                    self.ids.push(id);
                    self.players.push(None);
                    debug_assert_eq!(self.ids.len() - 1, at, "pieces come at the world's end");
                    id
                };
                entity_of.push((at, id));
                if let Some(r) = &record {
                    let woods = kept
                        .iter()
                        .map(|&e| r.woods.get(e).cloned().flatten())
                        .collect();
                    let items = if k == 0 { r.items.clone() } else { Vec::new() };
                    self.building.built.insert(id, Built { items, woods });
                }
            }
            // The hands on the structure as it was: onto the held node's piece and place
            // there, or let go where the held node was dropped with its piece.
            let carriers: Vec<EntityId> = self.carrying.keys().copied().collect();
            for by in carriers {
                let Some(node) = self
                    .carrying
                    .get(&by)
                    .filter(|c| c.load == first)
                    .map(|c| c.node)
                else {
                    continue;
                };
                match moved.iter().find(|m| m.0 == node) {
                    Some(&(_, at, node)) => {
                        let Some(&id) = entity_of.iter().find(|(b, _)| *b == at).map(|x| &x.1)
                        else {
                            self.let_go(by);
                            continue;
                        };
                        let c = self.carrying.get_mut(&by).expect("a carrier");
                        c.load = id;
                        c.node = node;
                        self.changed.extend([by, id]);
                        self.items.changed.insert(by);
                    }
                    None => self.let_go(by),
                }
            }
        }
    }
}

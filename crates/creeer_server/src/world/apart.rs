//! Built structures falling apart in the world (G2.5, ADR-0033): after each step, a structure
//! whose broken joints or members leave pieces (`World::fall_apart`) is one entity per piece.
//! The first keeps its entity; the others are new, each with its share of the structure's
//! record (its elements' woods; the items it was made of stay with the first, for G2.6).
//! Hands holding a node of the structure as it was follow that node to its piece (and let go
//! if the node was dropped with its piece): the pieces renumber their nodes, so a stale
//! `(load, node)` would grip another node, or none where it stands. What clients were told
//! of the grip (`Carry::told`) is retaken for the piece, in its node 0's frame.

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
            let solids = self.building.part_solids.remove(&first);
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
                if let Some(parts) = &solids {
                    let mine = super::building_part_solid::split_for_piece(parts, &kept);
                    if !mine.is_empty() {
                        self.building.part_solids.insert(id, mine);
                    }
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
                        {
                            let c = self.carrying.get_mut(&by).expect("a carrier");
                            c.load = id;
                            c.node = node;
                        }
                        // What clients were told names the load in its node 0's frame:
                        // retaken for the piece, as when the grip was first taken (else
                        // `tell_grips`' due-check, which never compares the load, leaves
                        // them drawing the hands on the frame as it was).
                        self.grip_taken(by);
                        self.changed.extend([by, id]);
                        self.items.changed.insert(by);
                    }
                    None => self.let_go(by),
                }
            }
        }
    }

    /// Elements a physics step appended take their first half's wood: a member split by
    /// buckling appends its second half as the last element (`split_member`), past the end
    /// of `woods` as the step found it. Its first half is the element ending at its first
    /// node, of its parent's wood, so the appended half keeps it (and stays sawn and
    /// fastenable, as the parent was).
    pub(super) fn sync_woods(&mut self) {
        // The common tick allocates nothing: bodies whose woods are already in sync (the
        // usual case, every tick) are passed over by length alone; only a body a split
        // left behind collects its members below.
        let mut behind: Vec<EntityId> = Vec::new();
        for (id, record) in &self.building.built {
            if let Some(i) = self.index(*id)
                && record.woods.len() < self.world.bodies[i].structure.element_count()
            {
                behind.push(*id);
            }
        }
        for id in behind {
            let Some(i) = self.index(id) else {
                continue;
            };
            let members: Vec<Option<(usize, usize)>> =
                (0..self.world.bodies[i].structure.element_count())
                    .map(|e| {
                        self.world.bodies[i]
                            .structure
                            .member(e)
                            .map(|(a, b, _)| (a, b))
                    })
                    .collect();
            let Some(record) = self.building.built.get_mut(&id) else {
                continue;
            };
            while record.woods.len() < members.len() {
                let e = record.woods.len();
                let parent = members[e]
                    .and_then(|(a, _)| members.iter().position(|m| m.is_some_and(|(_, b)| b == a)));
                let wood = parent.and_then(|parent| record.woods.get(parent).cloned().flatten());
                record.woods.push(wood);
                // The appended half belongs to its parent's part solid too
                // (the same append `sync_woods` mirrors for the wood cache).
                if let Some(p) = parent
                    && let Some(parts) = self.building.part_solids.get_mut(&id)
                    && let Some(part) = parts.iter_mut().find(|part| part.elements.contains(&p))
                    && !part.elements.contains(&e)
                {
                    part.elements.push(e);
                }
            }
        }
    }
}

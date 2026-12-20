//! Body registry helpers moved out of `world.rs` for the 400-line rule.

use super::*;

impl ServerWorld {
    pub(super) fn add(&mut self, body: Body, player: Option<String>) -> EntityId {
        let id = self.add_unlifted_as(body, player);
        let index = self.index(id).expect("just added");
        self.lift_clear(index);
        id
    }
    pub(super) fn add_unlifted(&mut self, body: Body) -> EntityId {
        self.add_unlifted_as(body, None)
    }
    pub(super) fn alloc_id(&mut self) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        id
    }
    pub(super) fn add_unlifted_with_id(&mut self, body: Body, id: EntityId) -> EntityId {
        let idx = self.ids.len();
        self.world.add(body);
        self.index.insert(id, idx);
        self.ids.push(id);
        self.players.push(None);
        id
    }
    pub(super) fn add_unlifted_as(&mut self, body: Body, player: Option<String>) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        let idx = self.ids.len();
        self.world.add(body);
        self.index.insert(id, idx);
        self.ids.push(id);
        if player.is_some() {
            self.people.insert(id, people::Person::default());
        }
        self.players.push(player);
        id
    }
}

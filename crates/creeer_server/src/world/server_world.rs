//! The world's body registry accessors (split from `world.rs` for the 400-line rule):
//! index/ids/avatars/spawn and adding a body.

use super::*;

impl ServerWorld {
    /// The body of entity `id`, by index.
    pub fn index(&self, id: EntityId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// The entities, in the order of the world's bodies.
    pub fn ids(&self) -> &[EntityId] {
        &self.ids
    }

    /// The player whose avatar body `index` is.
    pub fn player(&self, index: usize) -> Option<&str> {
        self.players[index].as_deref()
    }

    /// The point of the ground under (or over) `p`, along the vertical.
    pub fn ground_under(&self, p: DVec3) -> DVec3 {
        ground_under(&self.terrain, p)
    }

    /// Every avatar.
    pub fn avatars(&self) -> Vec<EntityId> {
        self.ids
            .iter()
            .zip(&self.players)
            .filter(|(_, p)| p.is_some())
            .map(|(id, _)| *id)
            .collect()
    }
    /// Where avatars first appear.
    pub fn spawn(&self) -> DVec3 {
        self.spawn
    }

    /// Adds `body` (lifted clear of the ground), the avatar of `player` if any; returns its id.
    pub fn add_body(&mut self, body: Body, player: Option<String>) -> EntityId {
        self.add(body, player)
    }

    pub(super) fn reindex(&mut self) {
        self.index = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, i))
            .collect();
    }

    /// `player`'s avatar: the one they left, or a new one at the spawn point (its look chosen once, G1.3e).
    pub fn avatar_of(&mut self, player: &str) -> EntityId {
        self.look_of(player);
        // Parked far away while its player was gone: back with its island.
        self.flush();
        if let Some(key) = self.parked.find(|t| t.player.as_deref() == Some(player)) {
            self.unpark(key);
        }
        if let Some(i) = self
            .players
            .iter()
            .position(|p| p.as_deref() == Some(player))
        {
            return self.ids[i];
        }
        let up = self.spawn.normalize();
        let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        // Side by side, two metres apart, a little above the ground.
        #[allow(clippy::cast_precision_loss)] // a few
        let along = self.players.iter().flatten().count() as f64 * 2.0;
        let feet = self.ground_under(self.spawn + east * along) + up * 0.05;
        let id = self.add(character::body(feet, up, DT), Some(player.to_owned()));
        self.equip(id);
        id
    }

    /// Steers avatar `id` by `input` for the next step.
    pub fn steer(&mut self, id: EntityId, input: &AvatarInput) {
        // Any movement key leaves the bench stance (then processed normally below).
        if input.walk.length_squared() > 0.0 || input.jump {
            self.clear_stance(id);
            self.sleeping.remove(&id);
        }
        // A fallen character is its ragdoll: there is nothing to steer.
        if self.people.get(&id).is_some_and(people::Person::fallen) {
            return;
        }
        // Where the player steers what the hands hold (G2.10).
        if let Some(c) = self.carrying.get_mut(&id) {
            c.input = input.hold;
            c.faces = input.facing;
        }
        if let Some(i) = self.index(id) {
            let at = self.world.bodies[i].structure.position[0];
            let water = self.surroundings.sea.as_ref().map(|sea| sea.depth(at));
            let up = character::plumb(&self.world, at);
            let act = character::Intent {
                walk: input.walk,
                jump: input.jump,
                thrust: input.thrust,
                load: self.items.load(id),
                stopping: input.stopping,
                // Brace for the hands' pull, anticipated so a sustained push holds its aim.
                brace: self.carrying.get(&id).map_or(DVec3::ZERO, |c| c.pull),
            };
            let p = self.surroundings.pressed_along(i, up);
            character::steer(&mut self.world, i, act, (up, water), p, &mut self.reactions);
        }
    }
}

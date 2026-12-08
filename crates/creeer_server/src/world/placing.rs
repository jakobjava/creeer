//! Kinematic placement carry (`Command::TakeToPlace` and `Command::Place`):
//!
//! When a player picks up a loose building part (timber, board, pole, block), the server removes
//! it from active physics while keeping its real mass on the avatar (`character::set_load`) and
//! replicating its exact shape and metadata (`PlacingView`) so the client renders a crisp,
//! wobble-free translucent preview (1-click surface placement or 2-click span). The moment the
//! player places it, the exact real physical part spawns at `(at, turn)` with zero velocity and
//! full physics, contacts, FEA bending, and Eurocode 5 fasteners take over immediately.

use super::item_bodies::body_of;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{ItemView, PlacingView, Target};
use creeer_sim::carry;
use creeer_sim::items::Item;

/// Generous builder reach from the avatar's eyes for placing & spanning parts (m).
pub const BUILDER_REACH: f64 = 6.5;

/// A single loose part parked in kinematic placement carry.
#[derive(Clone, Debug)]
pub(super) struct HeldPart {
    pub(super) item: Option<Item>,
    pub(super) body: Option<Body>,
    pub(super) view: PlacingView,
    pub(super) mass: f64,
    pub(super) deadwood: bool,
}

impl ServerWorld {
    /// Total carried mass on avatar `id` (pockets + any part in placement carry, kg).
    pub(super) fn carried_mass(&self, id: EntityId) -> f64 {
        self.items.load(id) + self.placing.get(&id).map_or(0.0, |h| h.mass)
    }

    /// Avatar `by` picks up a loose part into kinematic placement carry.
    pub(super) fn take_to_place(&mut self, by: EntityId, target: &Target) -> Result<(), String> {
        let i = self.index(by).ok_or("no such avatar")?;
        let player = self.players[i].clone().ok_or("only a player takes")?;
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        if self.carrying.contains_key(&by) || self.placing.contains_key(&by) {
            return Err("hands full".into());
        }
        let reached = self.reached(by, target.body, target.at, target.seen)?;
        let (load, _) = reached.body.ok_or("nothing there to pick up")?;
        let id = self.ids[load];
        if self.players[load].is_some() || self.carrying.values().any(|c| c.load == id) {
            return Err("not to be carried".into());
        }
        let body = &self.world.bodies[load];
        if body.structure.node_count() != 1 || body.structure.element_count() != 0 {
            return Err("take it apart before moving".into());
        }
        let mass = self.mass_of(load);
        let centre = self.world.bodies[i].structure.position[0];
        let g = (self.world.planet.as_ref()).map_or(9.806_65, |p| p.acceleration(centre).length());
        if mass * g > 2.0 * carry::STRENGTH {
            return Err(format!("{mass:.0} kg: too heavy to move"));
        }
        let (_, raw_shape) = body.shapes.first().ok_or("no shape")?;
        let shape = crate::replicate::net_shape(raw_shape);
        let orientation = body.structure.orientation[0].normalize();
        let deadwood = self.items.deadwood.contains(&id);
        let mut item_view = self
            .items
            .bodies
            .get(&id)
            .map(|it| super::items::describe_view(it, self.items.densities.as_ref()))
            .unwrap_or_else(|| ItemView {
                text: format!("block ({mass:.0} kg)"),
                word: "block".into(),
                colour: None,
                mass,
                room: 0.0,
                swing: 0.0,
            });
        if deadwood {
            item_view.colour = self.item_colour(id).or(item_view.colour);
        }
        let view = PlacingView {
            item: item_view,
            shape,
            orientation,
        };
        if self.wields.remove(&player).is_some() {
            self.changed.push(by);
        }
        let (item, raw_body) = if self.items.bodies.contains_key(&id) {
            (self.remove_item(id), None)
        } else {
            let parked_body = self.world.bodies[load].clone();
            let at = parked_body.structure.position[0];
            let map = self.world.retain_bodies(|k, _| k != load);
            self.surroundings.retain(&map);
            (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
            self.reindex();
            self.ages.by_entity.remove(&id);
            self.world.wake_near(at, 1.0);
            (None, Some(parked_body))
        };
        let before = self.carried_mass(by);
        self.placing.insert(
            by,
            HeldPart {
                item,
                body: raw_body,
                view,
                mass,
                deadwood,
            },
        );
        let after = self.carried_mass(by);
        if let Some(av) = self.index(by) {
            character::set_load(&mut self.world.bodies[av], before, after);
        }
        self.items.changed.insert(by);
        Ok(())
    }

    /// Avatar `by` places the part currently in kinematic placement carry at exact `(at, turn)`.
    pub(super) fn place_part(
        &mut self,
        by: EntityId,
        at: DVec3,
        turn: DQuat,
    ) -> Result<(), String> {
        if !at.is_finite() || !turn.is_finite() || turn.length_squared() < 1e-6 {
            return Err("invalid placement pose".into());
        }
        let i = self.index(by).ok_or("no such avatar")?;
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        let eye = creeer_sim::reach::eye(centre, up);
        if (at - eye).length() > BUILDER_REACH {
            return Err(format!("too far (>{BUILDER_REACH:.1} m)"));
        }
        let before = self.carried_mass(by);
        let held = self.placing.remove(&by).ok_or("nothing to place")?;
        let after = self.carried_mass(by);
        if let Some(av) = self.index(by) {
            character::set_load(&mut self.world.bodies[av], before, after);
        }
        let turn = turn.normalize();
        self.spawn_placed(held, at, turn);
        self.items.changed.insert(by);
        Ok(())
    }

    /// Drops any part held in kinematic placement carry cleanly on the ground near avatar `by`.
    pub(super) fn drop_placing(&mut self, by: EntityId) -> bool {
        let before = self.carried_mass(by);
        let Some(held) = self.placing.remove(&by) else {
            return false;
        };
        let after = self.carried_mass(by);
        let Some(i) = self.index(by) else {
            return true;
        };
        character::set_load(&mut self.world.bodies[i], before, after);
        let centre = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, centre);
        let fwd = (self.world.bodies[i].structure.orientation[0] * DVec3::Z)
            .reject_from(up)
            .normalize_or(up.any_orthonormal_vector());
        let spot = self.ground_under(centre + fwd * 1.1) + up * 0.25;
        let turn = held.view.orientation.normalize();
        self.spawn_placed(held, spot, turn);
        self.items.changed.insert(by);
        true
    }

    fn spawn_placed(&mut self, held: HeldPart, at: DVec3, turn: DQuat) {
        let deadwood = held.deadwood;
        let id = if let Some(item) = held.item {
            let mut body = body_of(&item, at);
            body.structure.position[0] = at;
            body.structure.orientation[0] = turn;
            body.structure.velocity[0] = DVec3::ZERO;
            body.structure.angular_velocity[0] = DVec3::ZERO;
            body.solver.reset_history(&body.structure);
            let id = self.add_unlifted(body);
            self.items.bodies.insert(id, item);
            if deadwood {
                self.items.deadwood.insert(id);
            }
            Some(id)
        } else if let Some(mut body) = held.body {
            body.structure.position[0] = at;
            body.structure.orientation[0] = turn;
            body.structure.velocity[0] = DVec3::ZERO;
            body.structure.angular_velocity[0] = DVec3::ZERO;
            body.solver.reset_history(&body.structure);
            Some(self.add_unlifted(body))
        } else {
            None
        };
        if let Some(id) = id {
            self.clear_placed_overlap(id);
        }
        self.world.wake_near(at, 1.5);
    }

    /// Gently separates a newly placed rigid body out of any slight initial penetration against
    /// terrain or existing structures/parts (up to 15 cm total), preventing explosive Hertz
    /// contact impulses on brittle built timber.
    pub(super) fn clear_placed_overlap(&mut self, id: EntityId) {
        const CLEARANCE: f64 = 0.0005;
        const MAX_SHIFT: f64 = 0.15;
        let Some(i) = self.index(id) else { return };
        let mut shifted = 0.0;
        for _ in 0..4 {
            let deepest = self
                .world
                .touching(i, 0.0)
                .into_iter()
                .filter(|t| t.gap < -1e-4)
                .min_by(|a, b| a.gap.total_cmp(&b.gap));
            let Some(t) = deepest else { break };
            let push = (-t.gap + CLEARANCE).min(MAX_SHIFT - shifted);
            if push <= 0.0 {
                break;
            }
            let body = &mut self.world.bodies[i];
            body.structure.position[0] += t.normal * push;
            body.solver.reset_history(&body.structure);
            shifted += push;
        }
    }
}

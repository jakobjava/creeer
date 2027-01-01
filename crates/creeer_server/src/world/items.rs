//! Items in the world (G1.6a, ADR-0028): which bodies are items, what each player's pockets
//! hold, and the moves between them. Each move is asked by a player, checked by the server
//! (in reach, it fits, the hands are free) and done whole or not at all: an item is always in
//! exactly one place, a body, a pocket or a container, so mass and matter are conserved. What
//! the pockets hold is carried on the body (`character::set_load`).

mod creative;

use super::item_bodies::body_of;
use super::*;
use creeer_net::message::{Inventory, ItemView, StoreView, Target};
use creeer_sim::carry;
use creeer_sim::items::kit::{self, Densities, KitItem, describe};
use creeer_sim::items::{Item, Store};
use std::collections::{BTreeMap, BTreeSet};

/// The items of a world.
#[derive(Debug, Default)]
pub struct Items {
    /// The bodies that are items.
    pub(super) bodies: BTreeMap<EntityId, Item>,
    /// Each avatar's pockets, in its outfit's order.
    pub(super) pockets: BTreeMap<EntityId, Vec<Store>>,
    /// The container each avatar last looked into.
    pub(super) open: BTreeMap<EntityId, EntityId>,
    /// The avatars whose inventory changed since their players were told.
    pub(super) changed: BTreeSet<EntityId>,
    pub(super) densities: Option<Densities>,
    kit: Vec<KitItem>,
    /// The starting outfit's pockets, empty.
    pub(super) outfit: Vec<Store>,
    /// What lies loose on the ground (G1.6c, `loose.rs`), the rocks it is of, and what of it
    /// was picked up (in order), as a set too.
    pub(super) loose: Option<creeer_sim::scatter::Scatter>,
    pub(super) rocks: creeer_terrain::geology::rocks::RockTable,
    pub(super) taken: Vec<u64>,
    pub(super) taken_set: BTreeSet<u64>,
    /// Items lying at rest on the ground as scenery (G1.6, `laid.rs`), by id: each where it
    /// lies and how it is turned; the ids in the order laid, and the next id's count.
    pub(super) laid: BTreeMap<u64, (Item, DVec3, creeer_math::glam::DQuat)>,
    pub(super) laid_log: Vec<u64>,
    pub(super) next_laid: u64,
    /// Bodies and laid items that came from weathered deadwood branches (kept in bark).
    pub(super) deadwood: BTreeSet<EntityId>,
    pub(super) deadwood_laid: BTreeSet<u64>,
    /// What came of what players did, to tell them (G1.6).
    pub(super) notes: Vec<(EntityId, String)>,
}

impl Items {
    /// From the packs (an item a pack lacks is simply not there to make).
    pub(super) fn from_data(data: &Data, terrain: &Terrain) -> Self {
        let outfit: Vec<String> = character::bones::STARTING_OUTFIT.map(String::from).into();
        Self {
            loose: creeer_sim::scatter::Scatter::from_data(data, terrain).ok(),
            rocks: creeer_terrain::geology::rocks::RockTable::from_data(data).unwrap_or_default(),
            densities: Densities::from_data(data).ok(),
            kit: kit::kit(data).unwrap_or_default(),
            outfit: kit::pockets(data, &outfit).unwrap_or_default(),
            ..Self::default()
        }
    }

    /// What avatar `id`'s pockets hold (kg).
    pub fn load(&self, id: EntityId) -> f64 {
        self.pockets
            .get(&id)
            .map_or(0.0, |p| p.iter().map(Store::mass).sum())
    }
}

/// `i` as a player sees it (a made thing in its head's colour).
fn item_view(i: &Item, densities: Option<&Densities>) -> ItemView {
    ItemView {
        text: describe(i),
        word: creeer_sim::items::kit::word(i).into(),
        colour: densities.and_then(|d| d.colour(&i.head()?.material)),
        mass: i.mass(),
        room: i.room(),
        swing: i.swinging().map_or(0.0, |s| {
            creeer_sim::strike::swing_of(s.mass, s.gyration, s.carry, s.strike).energy
        }),
    }
}

fn view(store: &Store, densities: Option<&Densities>) -> StoreView {
    StoreView {
        name: store.name.clone(),
        volume: store.volume(),
        items: store
            .items
            .iter()
            .map(|i| item_view(i, densities))
            .collect(),
    }
}

impl ServerWorld {
    /// Avatar `id`'s pockets, given the outfit's empty ones the first time.
    fn pockets_of(&mut self, id: EntityId) -> &mut Vec<Store> {
        let outfit = &self.items.outfit;
        self.items
            .pockets
            .entry(id)
            .or_insert_with(|| outfit.clone())
    }

    /// What avatar `id`'s player sees of what they carry.
    pub fn inventory(&self, id: EntityId) -> Inventory {
        let d = self.items.densities.as_ref();
        let pockets = (self.items.pockets.get(&id)).unwrap_or(&self.items.outfit);
        let pockets = pockets.iter().map(|p| view(p, d)).collect();
        let open = (self.items.open.get(&id))
            .and_then(|c| Some((*c, self.items.bodies.get(c)?.store()?)))
            .map(|(c, store)| (c, view(&store, d)));
        // The hands' item: its item body, or the piece a held solid is
        // (a peeled branch promoted to a solid stays in the hands, GS-14).
        let hands = self
            .held_item(id)
            .map(|i| self.in_hand(id, item_view(&i, d)));
        Inventory {
            pockets,
            open,
            hands,
        }
    }

    /// The avatars whose inventories changed since the last call.
    pub fn take_inventories(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.items.changed)
            .into_iter()
            .collect()
    }

    /// Total carried mass on avatar `id` (pockets, kg): its body's load.
    pub(super) fn carried_mass(&self, id: EntityId) -> f64 {
        self.items.load(id)
    }

    /// What avatar `id`'s pockets hold (kg).
    pub fn load(&self, id: EntityId) -> f64 {
        self.carried_mass(id)
    }

    /// Avatar `by`'s pockets changed by `change`: its body carries their mass.
    pub(super) fn change_pockets<T>(
        &mut self,
        by: EntityId,
        change: impl FnOnce(&mut Vec<Store>) -> T,
    ) -> T {
        let before = self.carried_mass(by);
        let out = change(self.pockets_of(by));
        let after = self.carried_mass(by);
        if let Some(i) = self.index(by) {
            character::set_load(&mut self.world.bodies[i], before, after);
        }
        self.items.changed.insert(by);
        out
    }

    /// Adds `item` as a body at `at` (lifted clear of what is there if `lift`).
    pub(crate) fn add_item(&mut self, item: Item, at: DVec3, lift: bool) -> EntityId {
        let body = body_of(&item, at, self.items.densities.as_ref());
        let id = if lift {
            self.add(body, None)
        } else {
            self.add_unlifted(body)
        };
        self.items.bodies.insert(id, item);
        id
    }

    /// Takes item body `id` out of the world, handing back its item.
    pub(crate) fn remove_item(&mut self, id: EntityId) -> Option<Item> {
        let i = self.index(id)?;
        let item = self.items.bodies.remove(&id)?;
        self.items.deadwood.remove(&id);
        let at = self.world.bodies[i].structure.position[0];
        let map = self.world.retain_bodies(|k, _| k != i);
        self.surroundings.retain(&map);
        (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
        self.reindex();
        self.ages.by_entity.remove(&id);
        // What it held up falls.
        self.world.wake_near(at, 1.0);
        Some(item)
    }

    /// Drops creative kit item `index` at `at`.
    pub(super) fn drop_kit(&mut self, index: u8, at: DVec3) -> Result<(), String> {
        let kit = (self.items.kit.get(usize::from(index))).ok_or("no such kit item")?;
        let densities = self.items.densities.as_ref().ok_or("no materials")?;
        let item = densities.make(kit)?;
        self.add_item(item, at, true);
        Ok(())
    }

    /// The creative kit's item named `name`, made (the bridge site lays them, `site.rs`).
    pub(super) fn kit_named(&self, name: &str) -> Option<Item> {
        let kit = self.items.kit.iter().find(|k| k.name == name)?;
        self.items.densities.as_ref()?.make(kit).ok()
    }

    /// The item body `target` names, if avatar `by` reaches it and nobody holds it.
    fn reached_item(&self, by: EntityId, target: &Target) -> Result<EntityId, String> {
        let id = target.body.ok_or("nothing there")?;
        self.reached(by, target.body, target.at, target.seen)?;
        if !self.items.bodies.contains_key(&id) {
            return Err("not an item".into());
        }
        if self
            .carrying
            .iter()
            .any(|(who, c)| c.load == id && *who != by)
        {
            return Err("someone holds it".into());
        }
        Ok(id)
    }

    /// Avatar `by` puts away into its first pocket that fits it what its hands hold (none) or
    /// the item it reaches.
    pub(super) fn stow(&mut self, by: EntityId, target: Option<&Target>) -> Result<(), String> {
        let id = match target {
            Some(t) => self.reached_item(by, t)?,
            None => self.carried(by).ok_or("nothing in hand")?,
        };
        let item = self.items.bodies.get(&id).ok_or("not an item")?;
        let pockets = self.items.pockets.get(&by).unwrap_or(&self.items.outfit);
        let soft = self.is_soft(item);
        let pocket = pockets
            .iter()
            .position(|p| p.refuses_as(item, soft).is_none());
        let pocket = pocket.ok_or_else(|| {
            let why = pockets.first().and_then(|p| p.refuses(item));
            format!("fits no pocket ({})", why.unwrap_or_default())
        })?;
        if self.carried(by) == Some(id) {
            self.let_go(by);
        }
        let item = self.remove_item(id).ok_or("gone")?;
        let at = self.hands_point(by);
        self.change_pockets(by, |p| p[pocket].put_as(item, soft))
            .map_err(|refused| self.give_back(*refused, at))
    }

    /// Avatar `by` takes item `item` of pocket `pocket` into its hands.
    pub(super) fn take_out(&mut self, by: EntityId, pocket: u8, item: u16) -> Result<(), String> {
        self.hands_free(by)?;
        let (p, k) = (usize::from(pocket), usize::from(item));
        let pockets = self.items.pockets.get(&by).ok_or("empty pockets")?;
        pockets
            .get(p)
            .and_then(|s| s.items.get(k))
            .ok_or("no such item")?;
        let taken = self
            .change_pockets(by, |s| s[p].take(k))
            .ok_or("no such item")?;
        self.put_in_hands(by, taken)
    }

    /// Avatar `by` puts what its hands hold into the container it reaches.
    pub(super) fn put_in(&mut self, by: EntityId, target: &Target) -> Result<(), String> {
        let container = self.reached_item(by, target)?;
        let held = self.carried(by).ok_or("nothing in hand")?;
        if held == container {
            return Err("not into itself".into());
        }
        let item = self.items.bodies.get(&held).ok_or("not an item")?;
        let store = (self.items.bodies.get(&container))
            .and_then(Item::store)
            .ok_or("not a container")?;
        if let Some(why) = store.refuses(item) {
            return Err(why);
        }
        self.let_go(by);
        let item = self.remove_item(held).ok_or("gone")?;
        let at = self.hands_point(by);
        self.change_container(container, |inside| inside.put(item))
            .map_err(|refused| self.give_back(*refused, at))?;
        self.items.open.insert(by, container);
        self.items.changed.insert(by);
        Ok(())
    }

    /// Avatar `by` takes item `item` out of the container it reaches, into its hands.
    pub(super) fn take_from(
        &mut self,
        by: EntityId,
        target: &Target,
        item: u16,
    ) -> Result<(), String> {
        let container = self.reached_item(by, target)?;
        self.hands_free(by)?;
        let taken = self.change_container(container, |inside| inside.take(usize::from(item)));
        let taken = taken.ok_or("no such item")?;
        self.items.open.insert(by, container);
        self.items.changed.insert(by);
        self.put_in_hands(by, taken)
    }

    /// Avatar `by` looks into the container it reaches.
    pub(super) fn open(&mut self, by: EntityId, target: &Target) -> Result<(), String> {
        let container = self.reached_item(by, target)?;
        (self.items.bodies.get(&container))
            .and_then(Item::store)
            .ok_or("not a container")?;
        self.items.open.insert(by, container);
        self.items.changed.insert(by);
        Ok(())
    }

    pub(super) fn hands_free(&self, by: EntityId) -> Result<(), String> {
        if self.carrying.contains_key(&by) {
            return Err("hands full".into());
        }
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        Ok(())
    }

    /// Container body `id`'s store changed by `change`: its mass follows, and whoever looks
    /// into it is told.
    fn change_container<T>(&mut self, id: EntityId, change: impl FnOnce(&mut Store) -> T) -> T {
        let Some(Item::Piece(piece, inside)) = self.items.bodies.get_mut(&id) else {
            unreachable!("a container is a piece");
        };
        let mut store = Item::Piece(piece.clone(), std::mem::take(inside))
            .store()
            .expect("a container");
        let out = change(&mut store);
        *inside = store.items;
        let mass = self.items.bodies[&id].mass();
        if let Some(i) = self.index(id) {
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, mass);
        }
        let lookers = (self.items.open.iter())
            .filter(|(_, c)| **c == id)
            .map(|(a, _)| *a);
        self.items.changed.extend(lookers.collect::<Vec<_>>());
        out
    }

    /// `item` into avatar `by`'s hands: a body where the hands hold a load, held, and turned as its
    /// bearer is. (Turned as the world's axes are, on the far side of a planet it came upside down.)
    pub(crate) fn put_in_hands(&mut self, by: EntityId, item: Item) -> Result<(), String> {
        self.index(by).ok_or("no such avatar")?;
        let at = self.hands_point(by);
        let turn = self
            .index(by)
            .map(|i| self.world.bodies[i].structure.orientation[0]);
        let id = self.add_item(item, at, false);
        if let (Some(i), Some(turn)) = (self.index(id), turn) {
            self.world.bodies[i].structure.orientation.fill(turn);
        }
        self.hold_just_made(by, id)
    }

    /// Avatar `by` holds body `id`, made just now where the hands hold a load.
    pub(super) fn hold_just_made(&mut self, by: EntityId, id: EntityId) -> Result<(), String> {
        let load = self.index(id).ok_or("no such body")?;
        // Gripped on its top, as a hand takes it (not at its centre: no lever to turn it by).
        let body = &self.world.bodies[load];
        let at = body.structure.position[0];
        let up = character::plumb(&self.world, at);
        let top = (body.shapes.iter())
            .map(|(_, s)| s.extent(body.structure.orientation[0], up))
            .fold(0.0, f64::max);
        self.take_hold(by, (load, 0), at + up * top)?;
        // (In the hands already, it lies on nothing it has to be lifted off.)
        if let Some(c) = self.carrying.get_mut(&by) {
            c.lift = None;
        }
        Ok(())
    }
}

impl ServerWorld {
    /// Where avatar `by`'s hands hold a load (its centre where it has none).
    pub(super) fn hands_point(&self, by: EntityId) -> DVec3 {
        let Some(i) = self.index(by) else {
            return DVec3::ZERO;
        };
        let s = &self.world.bodies[i].structure;
        let (centre, turn) = (s.position[0], s.orientation[0]);
        let up = character::plumb(&self.world, centre);
        let facing = (turn * DVec3::Z)
            .reject_from(up)
            .normalize_or(up.any_orthonormal_vector());
        carry::held_out(centre, up, facing, carry::forearm())
    }

    /// `item`, refused where it was to go, back in the world at `at` (nothing is lost).
    fn give_back(&mut self, (item, why): (Item, String), at: DVec3) -> String {
        self.add_item(item, at, true);
        why
    }
}

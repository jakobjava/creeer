//! Small things at rest are scenery (G1.6, ADR-0030 amended): an item that lies still on the
//! ground (a flake, a pebble, a stick, the core a blow left) is no physics body but laid where it
//! lies, as the scatter's stones are: no cost per tick, drawn and aimed at by clients, picked up
//! and struck like them. What breaks off in a blow is laid at once, and a small item body that
//! comes to rest is laid. (As bodies, centimetre flakes settling on the terrain took 50–190
//! Newton iterations a tick each, and a few of them froze the game.)

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Laid;
use creeer_sim::items::{Form, Item};

/// The longest an item laid at rest may be (m): larger ones stay bodies, to be walked into.
pub const LAID_LARGEST: f64 = 0.3;
/// Laid items' ids are apart from the scatter's (which use 49 bits).
const LAID: u64 = 1 << 63;

/// An item's box in its own frame: its half extents.
pub(super) fn half(item: &Item) -> DVec3 {
    match item {
        Item::Piece(p, _) => match p.form {
            Form::Block { size } | Form::Lump { size } => size * 0.5,
            Form::Ball { radius } => DVec3::splat(radius),
            Form::Rod { radius, length } => DVec3::new(length * 0.5, radius, radius),
        },
        Item::Made(a) => {
            let (lo, hi) = a.bounds();
            (hi - lo) * 0.5
        }
        Item::Bulk(b) => DVec3::splat(0.5 * creeer_math::det::cbrt(b.volume())),
    }
}

/// How far the middle of its box, that it lies by, is off the middle that `item` is a body about
/// (its own frame, m). (Taken for the same, a knife hopped as it came to rest and as it was taken.)
pub(super) fn off_middle(item: &Item) -> DVec3 {
    let Item::Made(a) = item else {
        return DVec3::ZERO;
    };
    let (lo, hi) = a.bounds();
    (lo + hi) * 0.5 - super::item_bodies::made_hull(a).1
}

impl ServerWorld {
    /// Lays `item` on the ground under `near`, turned by `turn`: its id.
    pub(crate) fn lay(&mut self, item: Item, near: DVec3, turn: DQuat) -> u64 {
        let ground = self.ground_under(near);
        let up = character::plumb(&self.world, ground);
        let h = half(&item);
        let local = turn.conjugate() * up;
        let height = local.abs().dot(h);
        let id = LAID | self.items.next_laid;
        self.items.next_laid += 1;
        self.items
            .laid
            .insert(id, (item, ground + up * height, turn));
        self.items.laid_log.push(id);
        id
    }

    /// Item body `id` laid where it is, as it is turned.
    pub(super) fn lay_body(&mut self, id: EntityId) {
        let Some(i) = self.index(id) else { return };
        let s = &self.world.bodies[i].structure;
        let (at, turn) = (s.position[0], s.orientation[0]);
        let was_deadwood = self.items.deadwood.remove(&id);
        if let Some(item) = self.remove_item(id) {
            let middle = at + turn * off_middle(&item);
            let laid_id = self.lay(item, middle, turn);
            if was_deadwood {
                self.items.deadwood_laid.insert(laid_id);
            }
        }
    }

    /// Whether body `i` rests on another body (not bare planet terrain): laying
    /// unconditionally clamps to bare terrain height (`ground_under`), which
    /// would drop an item resting on a slab, hearth floor, or pad through it.
    fn rests_on_body(&self, i: usize) -> bool {
        let pos = self.world.bodies[i].structure.position[0];
        let up = character::plumb(&self.world, pos);
        self.world
            .touching(i, 0.01)
            .into_iter()
            // A support carries the item: a contact within rest tolerance
            // (overlap, or up to 0.1 mm of solver slack). A near contact
            // with a positive gap exerts no force -- a hover is not rest,
            // and keeping it live loads whatever it leans on (measured:
            // the staged load lump hovered 7.2 mm above the holdfast stub
            // stack and its kept-live body wrecked the jam, bench holding).
            .any(|t| t.other.is_some() && t.normal.dot(up) > 0.5 && t.gap <= 1e-4)
    }

    /// After the step: every small item body that has come to rest on bare
    /// terrain, is not a hollow vessel, and nobody holds, is laid.
    pub(super) fn lay_resting(&mut self) {
        let resting: Vec<EntityId> = (self.items.bodies.iter())
            .filter(|(id, item)| {
                let small = item.extents().is_some_and(|e| e[0] <= LAID_LARGEST);
                let hollow = matches!(item, Item::Piece(p, _) if p.inside().is_some());
                let Some(i) = self.index(**id) else {
                    return false;
                };
                let still = self.world.bodies[i].sleep.asleep;
                // Hollow vessels keep their real body/cavity geometry for pouring
                // and loading; items resting on another body keep their support
                // height instead of clamping to bare terrain.
                small
                    && !hollow
                    && still
                    && !self.in_hands(**id)
                    && !self.is_vice(**id)
                    && !self.aimed_at(**id)
                    && !self.bind_involves(**id)
                    && !self.chamber_matter(**id)
                    && !self.hot_site_member(**id)
                    && !self.casting_member(**id)
                    && !self.rests_on_body(i)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in resting {
            self.lay_body(id);
        }
    }

    /// The items laid since the first `told` the log holds, as clients draw them, and how long
    /// the log is now.
    pub fn laid_since(&self, told: usize) -> (Vec<Laid>, usize) {
        let new = (self.items.laid_log.get(told..).unwrap_or_default().iter())
            .filter_map(|id| {
                let (item, centre, turn) = self.items.laid.get(id)?;
                let colour = if self.items.deadwood_laid.contains(id) {
                    self.items
                        .densities
                        .as_ref()
                        .and_then(|d| d.token_colour("timber_weathered"))
                        .unwrap_or([0x5e, 0x4f, 0x3f])
                } else {
                    (item.head())
                        .and_then(|h| self.items.densities.as_ref()?.colour(&h.material))
                        .unwrap_or([128, 120, 110])
                };
                Some(Laid {
                    id: *id,
                    centre: *centre,
                    turn: *turn,
                    half: half(item),
                    colour,
                    word: creeer_sim::items::kit::word(item).into(),
                    mass: item.mass(),
                    material: item.head().map_or_else(String::new, |h| h.material.clone()),
                    parts: match item {
                        Item::Made(a) => {
                            let (lo, hi) = a.bounds();
                            let d = self.items.densities.as_ref();
                            super::item_bodies::parts(a, (lo + hi) * 0.5, |m| d?.colour(m))
                        }
                        _ => Vec::new(),
                    },
                    grip: match item {
                        Item::Made(a) => {
                            let (lo, hi) = a.bounds();
                            Some(a.grip_offset() - (lo + hi) * 0.5)
                        }
                        _ => None,
                    },
                })
            })
            .collect();
        (new, self.items.laid_log.len())
    }
}

impl ServerWorld {
    /// What item body `id` is, if it is one (`ItemLook`): a made thing's pieces about its centre,
    /// and where a hand holds it there (at its balance on the haft: G1.10).
    pub fn item_look(&self, id: EntityId) -> Option<creeer_net::message::ItemLook> {
        let item = self.items.bodies.get(&id)?;
        let swung = matches!(item, Item::Made(made) if made.is_swung());
        let mut look = creeer_net::message::ItemLook {
            word: creeer_sim::items::kit::word(item).to_owned(),
            parts: Vec::new(),
            mass: item.mass(),
            grip: None,
            swing: None,
            // (An axe is swung at what it is aimed at, lying or standing.)
            drag_engages: !swung
                && item.head().is_some_and(|head| {
                    creeer_sim::items::engages_drag(
                        &head.contact(),
                        head.working.as_ref().and_then(|w| w.mark_style()),
                    )
                }),
            edge: None,
            jaws: self.jaws_of(id),
            head: item.head().map_or_else(String::new, |p| p.material.clone()),
            hollow: self.hollow_look(item),
            called: (self.items.densities.as_ref())
                .and_then(|d| creeer_sim::items::called::item(d, item))
                .unwrap_or_default(),
            grain: 0.0,
            heat: creeer_net::message::Heat::default(),
        };
        if let Item::Bulk(b) = item {
            (look.grain, look.heat) = (b.grain, self.heat_look(id, b));
        }
        if look.hollow.is_some() {
            look.word = "vessel".to_owned();
        }
        // As swung, so clients time a made tool's drawn swing and blow sound by this
        // item's own swing (the server's), never the catalogue axe's.
        look.swing = item.swinging().map(|s| creeer_net::message::SwingParams {
            mass: s.mass,
            gyration: s.gyration,
            carry: s.carry,
            strike: s.strike,
            head: item.head().map_or(s.mass, |p| p.mass()),
        });
        if let Item::Made(a) = item {
            let (_, centroid) = super::item_bodies::made_hull(a);
            let d = self.items.densities.as_ref();
            // Display-only name derived from the assembly's physical parts and
            // working end (never a catalogue match; no game logic reads it, LAWS 7).
            look.word = describe_made(a).to_owned();
            look.parts = super::item_bodies::parts(a, centroid, |m| d?.colour(m));
            look.grip = Some(a.grip_offset() - centroid);
            look.edge = (a.drawn_edge().map(|e| (e, false)))
                .or_else(|| a.pushed_edge().map(|e| (e, true)))
                .or_else(|| a.bit().map(|b| ((b.tip, b.way, b.way, 0.0), false)))
                .or_else(|| (a.line_point()).map(|(at, way)| ((at, way, way, 0.0), false)))
                .map(
                    |((at, along, out, length), pushed)| creeer_net::message::DrawnEdge {
                        at: at - centroid,
                        along,
                        out,
                        length,
                        pushed,
                        wide: a.files().unwrap_or(0.0),
                        thick: a.files_on_edge().unwrap_or(0.0),
                        teeth: item.head().map_or((0.0, 0.0), |h| h.contact().teeth()),
                        keen: item.head().map_or((0.0, 0.0), keen),
                        bit: a.bit().map(told),
                    },
                );
        }
        Some(look)
    }

    /// The pieces item body `id` is drawn as, if it is made of pieces.
    pub fn drawn_parts(&self, id: EntityId) -> Option<Vec<creeer_net::message::Part>> {
        self.item_look(id)
            .map(|l| l.parts)
            .filter(|p| !p.is_empty())
    }

    /// Tells avatar `by`'s player what came of what they did.
    pub(super) fn note(&mut self, by: EntityId, note: String) {
        self.items.notes.push((by, note));
    }

    /// The notes since the last call: for whom, and what.
    pub fn take_notes(&mut self) -> Vec<(EntityId, String)> {
        std::mem::take(&mut self.items.notes)
    }
}

/// A temperature as it is shown (K): told to 10 K, and only from where a thing glows.
pub(super) fn shown(kelvin: f64) -> f64 {
    let told = (kelvin / 10.0).round() * 10.0;
    if told >= 790.0 { told } else { 0.0 }
}

/// How sharp a wedge's edge is (its angle and its radius).
fn keen(head: &creeer_sim::items::Piece) -> (f64, f64) {
    match head.contact() {
        creeer_sim::items::ContactProfile::Wedge(e) => (e.angle, e.radius),
        _ => (0.0, 0.0),
    }
}

fn told(b: creeer_sim::items::Bit) -> creeer_net::message::Bit {
    creeer_net::message::Bit {
        radius: b.radius,
        pitch: b.pitch,
        lead: b.lead,
        back: b.back,
        throw: b.throw,
    }
}

/// Names a made assembly from its physical parts and working end (display only;
/// no game logic reads this string, LAWS 7).
pub(super) fn describe_made(a: &creeer_sim::items::Assembly) -> &'static str {
    use creeer_sim::items::WorkingEnd;
    if a.marking_tips().is_some() {
        return "dividers";
    }
    let Some(head) = a.parts.get(a.swinging().head).map(|p| &p.piece) else {
        return "tool";
    };
    match head.working {
        Some(WorkingEnd::Toothed { .. }) if a.files().is_some() => "file",
        Some(WorkingEnd::Toothed { length, .. }) if length <= 0.75 => "bow saw",
        Some(WorkingEnd::Toothed { length, .. }) if length <= 1.05 => "frame saw",
        Some(WorkingEnd::Toothed { .. }) => "saw",
        Some(WorkingEnd::Auger { .. }) if a.bit().is_some() => "brace",
        Some(WorkingEnd::Auger { .. }) => "auger",
        Some(WorkingEnd::Point { mark: Some(0), .. }) => "scribe",
        Some(WorkingEnd::Point { mark: Some(1), .. }) => "awl",
        Some(WorkingEnd::Point { tip, .. }) if tip >= 0.015 => "maul",
        Some(WorkingEnd::Point { .. }) if head.form.extents()[1] >= 0.15 => "shovel",
        Some(WorkingEnd::Point { .. }) => "pickaxe",
        None => match head.edge {
            Some(e) if a.extents()[0] < 0.42 && e.angle.to_degrees() >= 33.0 => "wedge",
            Some(_) if a.extents()[0] < 0.42 => "knife",
            Some(e) if e.length >= 0.18 => "broad axe",
            Some(_) => "axe",
            None => "tool",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::describe_made;
    use creeer_math::glam::{DQuat, DVec3};
    use creeer_sim::items::{Assembly, Form, Item, Part, Piece, WorkingEnd};

    #[test]
    fn bow_saw_names_fresh_worn_and_custom_toothed_assemblies() {
        let data = creeer_data::Data::base();
        let densities = creeer_sim::items::kit::Densities::from_data(&data).expect("densities");
        let recipe = creeer_sim::tools::Recipe::all(&data)
            .expect("tools")
            .into_iter()
            .find(|r| r.name == "bow_saw")
            .expect("bow_saw recipe");
        let fresh = recipe.item(&densities).expect("fresh bow saw");
        let Item::Made(fresh_asm) = fresh else {
            panic!("bow_saw must be a made assembly");
        };
        assert_eq!(describe_made(&fresh_asm), "bow saw");

        let mut worn = (*fresh_asm).clone();
        let head = worn.swinging().head;
        worn.parts[head].piece.wear = 0.4;
        assert_eq!(describe_made(&worn), "bow saw");

        let haft = Piece::solid(
            "birch_green",
            650.0,
            Form::Rod {
                radius: 0.015,
                length: 0.55,
            },
        );
        let mut blade = Piece::solid(
            "steel_hardened",
            7850.0,
            Form::Block {
                size: DVec3::new(0.05, 0.025, 0.008),
            },
        );
        blade.working = Some(WorkingEnd::Toothed {
            kerf: 0.002,
            pitch: 0.006,
            length: 0.55,
            tip: 0.0005,
        });
        let custom = Assembly {
            parts: vec![
                Part {
                    piece: haft,
                    at: DVec3::ZERO,
                    turn: DQuat::IDENTITY,
                },
                Part {
                    piece: blade,
                    at: DVec3::X * 0.5,
                    turn: DQuat::IDENTITY,
                },
            ],
            bindings: Vec::new(),
            hold: 1000.0,
        };
        assert_eq!(describe_made(&custom), "bow saw");
    }
}

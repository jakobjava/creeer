//! What lies loose about the player, as this client makes it (G1.6c, ADR-0029): the same scatter
//! as the server's, cell by cell near the camera, less what the server says was taken. Drawn as
//! what each is (G2.11, `part_view.rs`: a stone a lump in its rock's colour, a dead branch a
//! stick with its bark), and aimed at as the crosshair's ray meets them; nothing of it is
//! simulated here.

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Laid;
use creeer_sim::scatter::{Cell, Loose, Lying, Scatter};
use creeer_terrain::Terrain;
use std::collections::{BTreeMap, BTreeSet};

/// How far from the camera loose things are made and drawn (m).
const DRAWN: f64 = 40.0;
/// The colour branches are drawn in: the palette's `timber_weathered` (dead wood).
const DEADWOOD: [u8; 3] = [0x5e, 0x4f, 0x3f];

/// The loose things built for one availability fingerprint (m14): cells
/// version, taken/laid fingerprints and the rock table's identity.
#[derive(Debug)]
struct ThingsCache {
    version: u64,
    taken: u64,
    laid: u64,
    rocks: usize,
    things: Vec<Thing>,
}

/// The loose things near the camera.
#[derive(Debug)]
pub struct LooseView {
    scatter: Scatter,
    /// The branches' woods' densities (kg/m³), by the scatter's index.
    woods: Vec<f64>,
    cells: BTreeMap<Cell, Vec<Loose>>,
    /// The terrain's edits the cells were made with (dug ground moves what lies on it).
    edits: (u64, usize),
    /// The things built for the current fingerprint, shared within a frame (m14).
    cache: std::cell::RefCell<Option<ThingsCache>>,
    /// `update` calls so far: the frame stamp the cache keys on.
    version: std::cell::Cell<u64>,
    /// Builds actually taken (tests and benches).
    builds: std::cell::Cell<u64>,
}

impl LooseView {
    /// For `terrain`, from the packs; none if they have no scatter rules.
    pub fn new(terrain: &Terrain) -> Option<Self> {
        let scatter = Scatter::from_data(&crate::content::data(), terrain).ok()?;
        let materials = creeer_materials::MaterialTable::from_data(&crate::content::data()).ok()?;
        let woods = (scatter.woods.iter())
            .map(|w| materials.get(w).map_or(0.0, |m| m.density))
            .collect();
        Some(Self {
            scatter,
            woods,
            cells: BTreeMap::new(),
            edits: (0, 0),
            cache: std::cell::RefCell::new(None),
            version: std::cell::Cell::new(0),
            builds: std::cell::Cell::new(0),
        })
    }

    /// Keeps the cells within reach of the camera at `eye`, made anew where the edits changed
    /// (and advances the frame stamp the cached things key on).
    pub fn update(&mut self, terrain: &Terrain, eye: DVec3, edits: (u64, usize)) {
        self.version.set(self.version.get() + 1);
        if edits != self.edits {
            self.cells.clear();
            self.edits = edits;
        }
        let near = self.scatter.cells_near(eye, DRAWN);
        self.cells.retain(|c, _| near.contains(c));
        for cell in near {
            self.cells
                .entry(cell)
                .or_insert_with(|| self.scatter.in_cell(terrain, cell));
        }
    }

    /// Everything lying about: the scatter's, less what was `taken`, and the items the server
    /// laid at rest (`laid`, G1.6); `rocks` gives a stone's colour. Built once per frame
    /// stamp (m14); a changed stamp, taken or laid set rebuilds, contents identical.
    pub fn things(
        &self,
        taken: &BTreeSet<u64>,
        laid: &BTreeMap<u64, Laid>,
        rocks: &creeer_terrain::geology::rocks::RockTable,
    ) -> Vec<Thing> {
        let key = (
            self.version.get(),
            taken_fingerprint(taken),
            laid_fingerprint(laid),
            std::ptr::from_ref(rocks) as usize,
        );
        {
            let cache = self.cache.borrow();
            if let Some(hit) = cache.as_ref()
                && (hit.version, hit.taken, hit.laid, hit.rocks) == key
            {
                return hit.things.clone();
            }
        }
        self.builds.set(self.builds.get() + 1);
        let things = self.build_things(taken, laid, rocks);
        *self.cache.borrow_mut() = Some(ThingsCache {
            version: key.0,
            taken: key.1,
            laid: key.2,
            rocks: key.3,
            things: things.clone(),
        });
        things
    }

    /// Builds actually taken (tests).
    #[cfg(test)]
    pub(crate) fn things_builds(&self) -> u64 {
        self.builds.get()
    }

    fn build_things(
        &self,
        taken: &BTreeSet<u64>,
        laid: &BTreeMap<u64, Laid>,
        rocks: &creeer_terrain::geology::rocks::RockTable,
    ) -> Vec<Thing> {
        let scattered = (self.cells.values().flatten())
            .filter(|l| !taken.contains(&l.id))
            .map(|l| match l.what {
                Lying::Stone { rock, size } => Thing {
                    id: l.id,
                    centre: l.centre,
                    turn: l.turn,
                    half: size * 0.5,
                    colour: (rocks.rocks.get(usize::from(rock))).map_or([128; 3], |r| r.color),
                    word: "stone",
                    mass: (rocks.rocks.get(usize::from(rock))).map_or(0.0, |r| r.density)
                        * std::f64::consts::PI
                        / 6.0
                        * size.x
                        * size.y
                        * size.z,
                },
                Lying::Branch {
                    wood,
                    length,
                    radius,
                } => Thing {
                    id: l.id,
                    centre: l.centre,
                    turn: l.turn,
                    half: DVec3::new(length * 0.5, radius, radius),
                    colour: DEADWOOD,
                    word: "branch",
                    mass: self.woods.get(wood).copied().unwrap_or(0.0)
                        * std::f64::consts::PI
                        * radius
                        * radius
                        * length,
                },
            });
        let laid = laid.values().map(|l| Thing {
            id: l.id,
            centre: l.centre,
            turn: l.turn,
            half: l.half,
            colour: l.colour,
            mass: l.mass,
            word: match l.word.as_str() {
                "stone" => "stone",
                "flake" => "flake",
                "worked stone" => "worked stone",
                "stick" => "stick",
                "strip" => "strip",
                "tool" => "tool",
                "grit" => "grit",
                "chips" => "chips",
                _ => "thing",
            },
        });
        scattered.chain(laid).collect()
    }
}

/// A cheap fingerprint of a taken set (its ids, FNV-style).
fn taken_fingerprint(taken: &BTreeSet<u64>) -> u64 {
    taken.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &id| {
        (h ^ id).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A cheap fingerprint of the laid things a build reads (id, place, turn, size,
/// colour, mass, word). Pieces are read by `draw` from the connection, not here.
fn laid_fingerprint(laid: &BTreeMap<u64, Laid>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut mix = |v: u64| {
        h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
    };
    for (id, l) in laid {
        mix(*id);
        for v in [
            l.centre.x, l.centre.y, l.centre.z, l.half.x, l.half.y, l.half.z, l.mass, l.turn.x,
            l.turn.y, l.turn.z, l.turn.w,
        ] {
            mix(v.to_bits());
        }
        for c in l.colour {
            mix(u64::from(c));
        }
        for b in l.word.bytes() {
            mix(u64::from(b));
        }
    }
    h
}

/// Something lying on the ground, as drawn and aimed at: a box about an ellipsoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    pub id: u64,
    pub centre: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub colour: [u8; 3],
    pub word: &'static str,
    /// Its mass (kg: what lifting it tells).
    pub mass: f64,
}

impl Thing {
    /// A word for it and its size (never its rock: telling flint from granite is the player's
    /// to learn, `docs/milestones/done/g1-plan.md` principle 9).
    pub fn name(&self) -> String {
        format!("{}, {:.0} cm", self.word, self.half.max_element() * 200.0)
    }
}

/// The first of `things` the ray from `origin` along unit `direction` meets within `length` (m),
/// and how far along: each as the ellipsoid in its box.
pub fn aim(things: &[Thing], origin: DVec3, direction: DVec3, length: f64) -> Option<(Thing, f64)> {
    let mut best: Option<(Thing, f64)> = None;
    for l in things {
        // In the ellipsoid's own frame, scaled to a unit ball.
        let back = l.turn.conjugate();
        let o = (back * (origin - l.centre)) / l.half;
        let d = (back * direction) / l.half;
        let (a, b, c) = (d.dot(d), o.dot(d), o.dot(o) - 1.0);
        let disc = b * b - a * c;
        if disc < 0.0 {
            continue;
        }
        let t = (-b - disc.sqrt()) / a;
        if t >= 0.0 && t <= length && best.is_none_or(|(_, s)| t < s) {
            best = Some((*l, t));
        }
    }
    best
}

impl LooseView {
    /// The member `point` (m, world) is on: the loose thing lying there (its rock or wood,
    /// the part about the point along its longest axis, its radius), so a blow on it
    /// sounds on its matter. The nearest such thing containing the point wins.
    pub fn member_at(
        &self,
        point: DVec3,
        taken: &BTreeSet<u64>,
        laid: &BTreeMap<u64, Laid>,
        rocks: &creeer_terrain::geology::rocks::RockTable,
    ) -> Option<creeer_net::message::StruckMember> {
        use creeer_net::message::StruckMember;
        let mut best: Option<(f64, StruckMember)> = None;
        let mut consider = |centre: DVec3, turn: DQuat, half: DVec3, material: String| {
            let local = turn.conjugate() * (point - centre);
            if (local.abs() - half).max_element() > 0.05 {
                return;
            }
            // Along its longest axis, a member of the other two halves' mean radius.
            let k = if half.x >= half.y && half.x >= half.z {
                0
            } else if half.y >= half.z {
                1
            } else {
                2
            };
            let along = turn * [DVec3::X, DVec3::Y, DVec3::Z][k];
            let reach = half.max_element();
            let radius = (half.x + half.y + half.z - reach) * 0.5;
            let member = StruckMember {
                material,
                a: centre - along * reach,
                b: centre + along * reach,
                radius: radius.max(0.005),
            };
            let d = (point - centre).length();
            if best.as_ref().is_none_or(|(far, _)| d < *far) {
                best = Some((d, member));
            }
        };
        for l in self.cells.values().flatten() {
            if taken.contains(&l.id) {
                continue;
            }
            match l.what {
                Lying::Stone { rock, size } => {
                    let name = rocks
                        .rocks
                        .get(usize::from(rock))
                        .map_or_else(String::new, |r| r.name.clone());
                    consider(l.centre, l.turn, size * 0.5, name);
                }
                Lying::Branch {
                    wood,
                    length,
                    radius,
                } => {
                    let name = self.scatter.woods.get(wood).cloned().unwrap_or_default();
                    consider(
                        l.centre,
                        l.turn,
                        DVec3::new(length * 0.5, radius, radius),
                        name,
                    );
                }
            }
        }
        for l in laid.values() {
            // Its matter, not its word ("stone" rings on no material): the word only
            // where no matter is told (loose matter).
            let material = if l.material.is_empty() {
                l.word.clone()
            } else {
                l.material.clone()
            };
            consider(l.centre, l.turn, l.half, material);
        }
        best.map(|(_, m)| m)
    }
}

impl LooseView {
    /// Everything lying about into `out` as what it is (G2.11, `part_view.rs`): a stone a lump
    /// in its rock's colour, a dead branch a stick with its bark, a made thing its pieces.
    pub fn draw(
        &self,
        out: &mut crate::physics_sandbox::PhysicsSnapshot,
        c: &creeer_server::Connection,
        rocks: &creeer_terrain::geology::rocks::RockTable,
    ) {
        use crate::part_view::{Form, Made, Thing as Drawn};
        for t in self.things(&c.taken, &c.laid, rocks) {
            let parts = (c.laid.get(&t.id))
                .map(|l| l.parts.as_slice())
                .unwrap_or_default();
            let mut drawn = Drawn {
                centre: t.centre,
                turn: t.turn,
                form: Form::Piece(t.half),
                made: Made::Colour(t.colour),
                key: t.id,
                age: (0.0, 0.0),
                mass: t.mass,
            };
            if !parts.is_empty() {
                let at = (t.centre, t.turn);
                let key = u32::try_from(t.id & 0xffff_ffff).unwrap_or(0);
                crate::part_view::item(&mut out.things, at, &[], t.colour, parts, key);
                continue;
            }
            match t.word {
                "branch" => {
                    drawn.form = Form::Rod {
                        radius: t.half.y,
                        length: 2.0 * t.half.x,
                        taper: 1.0,
                    };
                    drawn.made = Made::Deadwood;
                }
                "stone" | "flake" | "worked stone" | "grit" | "chips" => {
                    drawn.form = Form::Lump(t.half);
                }
                _ => {}
            }
            out.things.push(drawn);
        }
    }
}

#[cfg(test)]
#[path = "loose_view_tests.rs"]
mod tests;

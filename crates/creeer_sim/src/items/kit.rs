//! Items from the packs (G1.6a, ADR-0028): the pockets of what a character wears
//! (`wearables.ron`), the creative kit (`kit.ron`: what a creative server hands out to try
//! things with), and a material's density, from the engineering materials or the rocks.

use super::{Form, Item, Piece, Store};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use creeer_materials::MaterialTable;
use creeer_math::glam::DVec3;
use creeer_terrain::geology::rocks::RockTable;
use serde::Deserialize;
use std::sync::Arc;

/// Where the creative kit is kept in a pack.
pub const KIT: &str = "kit.ron";

/// A hollow this many times as long as it is wide is a pipe's, open at its ends, not a vessel's
/// (a mould for a bar: 3; a bellows' pipe: 10).
const BORE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
enum FormDef {
    Block { size: (f64, f64, f64) },
    Ball { radius: f64 },
    Rod { radius: f64, length: f64 },
    Lump { size: (f64, f64, f64) },
}

impl From<FormDef> for Form {
    fn from(f: FormDef) -> Self {
        match f {
            FormDef::Block { size: (x, y, z) } => Self::Block {
                size: DVec3::new(x, y, z),
            },
            FormDef::Ball { radius } => Self::Ball { radius },
            FormDef::Rod { radius, length } => Self::Rod { radius, length },
            FormDef::Lump { size: (x, y, z) } => Self::Lump {
                size: DVec3::new(x, y, z),
            },
        }
    }
}

/// One of the creative kit's items, as the pack has it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitItem {
    pub name: String,
    pub material: String,
    form: FormDef,
    /// Its wall (m) if it is a container.
    #[serde(default)]
    pub wall: f64,
}

#[derive(Deserialize)]
struct PocketDef {
    name: String,
    size: (f64, f64, f64),
}

#[derive(Deserialize)]
struct WearableDef {
    name: String,
    #[serde(default)]
    pockets: Vec<PocketDef>,
}

/// Material densities: the packs' engineering materials, then their rocks.
///
/// A copy shares the tables, which never change: what asks them every tick keeps one beside the world
/// it changes, and copied whole they were a fifth of all the memory a tick asked for (ADR-0164).
#[derive(Clone, Debug, Default)]
pub struct Densities {
    materials: Arc<MaterialTable>,
    rocks: Arc<RockTable>,
    palette: Arc<creeer_art::palette::Palette>,
    friction: Arc<creeer_materials::FrictionTable>,
    rock_law: Option<creeer_materials::RockLaw>,
    alloys: Arc<creeer_materials::AlloyTable>,
    /// What each material is called by sight.
    words: Arc<std::collections::BTreeMap<String, String>>,
}

// The material-law facade (`law`, pair friction, spawn surfaces) over the same
// tables, in its own file to keep this one under the line limit.
#[path = "kit_alloy.rs"]
mod alloy_impl;
#[path = "kit_law.rs"]
mod law_impl;
#[cfg(test)]
#[path = "kit_matter_tests.rs"]
mod matter_tests;

impl Densities {
    /// From the packs `data`.
    ///
    /// # Errors
    /// If the materials or the rocks do not load.
    pub fn from_data(data: &Data) -> Result<Self, String> {
        Ok(Self {
            materials: Arc::new(MaterialTable::from_data(data)?),
            rocks: Arc::new(RockTable::from_data(data).map_err(|e| e.to_string())?),
            palette: Arc::new(creeer_art::palette::Palette::from_data(data)?),
            friction: Arc::new(creeer_materials::FrictionTable::from_data(data)?),
            rock_law: creeer_materials::RockLaw::from_data(data)?,
            alloys: Arc::new(creeer_materials::AlloyTable::from_data(data)?),
            words: Arc::new(super::called::words(data)?),
        })
    }

    /// The density of `material` (kg/m³): an engineering material's id, or a rock's name.
    pub fn of(&self, material: &str) -> Option<f64> {
        (self.materials.get(material).map(|m| m.density)).or_else(|| {
            let rock = self.rocks.rock(material)?;
            Some(self.rocks.rocks[usize::from(rock)].density)
        })
    }

    /// How a rock breaks, if `material` is one that does.
    pub fn breaks(&self, material: &str) -> Option<creeer_terrain::geology::rocks::Breaks> {
        self.rocks.rocks[usize::from(self.rocks.rock(material)?)].breaks
    }

    /// A wood's compressive strength across its grain (Pa): its law's `f_c_perp`,
    /// `None` for everything else. The split-haft wedged hold this feeds
    /// (`making::bind_split`) is a wood phenomenon — a rock or metal haft has
    /// no grain to split along — so rocks and non-woods keep `None` exactly as
    /// before the deleted duplicate field, while seasoned woods (e.g. C24,
    /// 2.5 MPa stated in its law) gain their stated number. One stated number,
    /// in the law (T06 round 1).
    pub fn across(&self, material: &str) -> Option<f64> {
        if self.is_wood(material) {
            self.law(material).map(|l| l.f_c_perp)
        } else {
            None
        }
    }

    /// The inside of `piece` (m) if it is an open vessel: a hollow block of what is shaped or cast
    /// about its hollow (clay, stone, glass, metal), open upward its own y. (What is hollow of
    /// boards or hides is closed, and what is a bore [`BORE`] times as long as it is wide is a
    /// pipe: nothing records where a hollow is open.)
    pub fn cavity(&self, piece: &Piece) -> Option<DVec3> {
        use creeer_materials::engineering::Kind;
        let Form::Block { size } = piece.form else {
            return None;
        };
        piece.inside()?;
        let inner = size - DVec3::splat(2.0 * piece.wall);
        // (The middle one of the three measures.)
        let (least, most) = (inner.min_element(), inner.max_element());
        if most > BORE * (inner.element_sum() - least - most) {
            return None;
        }
        let kind = self.materials.get(&piece.material).map(|m| m.kind);
        let shaped = matches!(
            kind,
            Some(Kind::Rock | Kind::Concrete | Kind::Glass | Kind::Metal)
        );
        (shaped || self.rocks.rock(&piece.material).is_some()).then_some(inner)
    }

    /// Whether `material` is a wood in the engineering material table.
    pub fn is_wood(&self, material: &str) -> bool {
        self.materials
            .get(material)
            .is_some_and(|m| m.kind == creeer_materials::engineering::Kind::Wood)
    }

    /// The tensile strength of engineering material `material` at 20 °C (Pa).
    pub fn strength(&self, material: &str) -> Option<f64> {
        Some(self.materials.get(material)?.ultimate_strength.at(20.0))
    }

    /// The hardness of `material` (Pa, G1.5): a rock's minerals' by their volume fractions;
    /// an engineering material's from its law (Vickers/Janka-derived, pack data;
    /// every shipped row carries one, so no fallback rule remains).
    pub fn hardness(&self, material: &str) -> Option<f64> {
        if let Some(rock) = self.rocks.rock(material) {
            return Some(crate::dig::mean_hardness(self.rocks.hardnesses(rock)));
        }
        self.materials.get(material).map(|m| m.law.hardness)
    }

    /// The colour of `material` (sRGB), as it is drawn: a rock's own, or the palette's token
    /// for an engineering material's kind (`art-style.md` §3).
    pub fn colour(&self, material: &str) -> Option<[u8; 3]> {
        if let Some(rock) = self.rocks.rock(material) {
            return Some(self.rocks.rocks[usize::from(rock)].color);
        }
        self.token_colour(self.token(material)?)
    }

    /// The palette's token engineering material `material` is drawn in: its own, or its kind's.
    pub fn token(&self, material: &str) -> Option<&str> {
        use creeer_materials::engineering::Kind;
        let material = self.materials.get(material)?;
        if let Some(look) = &material.look {
            return Some(look);
        }
        Some(match material.kind {
            Kind::Metal => "steel",
            Kind::Wood => "timber",
            Kind::Concrete | Kind::Rock => "concrete",
            Kind::Glass => "glass",
            Kind::Ice => "ice",
            Kind::Hide => "leather",
        })
    }

    /// What `material` is called by sight (`names.ron`); by its own name if it has no word.
    pub fn called<'a>(&'a self, material: &'a str) -> &'a str {
        self.words.get(material).map_or(material, String::as_str)
    }

    /// Whether `material`'s grains are seen, a millimetre or more across, if it is a rock.
    pub fn coarse_rock(&self, material: &str) -> Option<bool> {
        let rock = &self.rocks.rocks[usize::from(self.rocks.rock(material)?)];
        Some(rock.breaks.is_some_and(|b| b.grain >= 0.001))
    }

    /// The sRGB colour of palette token `name`, if fixed (e.g. `"timber_weathered"`).
    pub fn token_colour(&self, name: &str) -> Option<[u8; 3]> {
        Some(self.palette.token(name)?.shade.fixed()?.0)
    }

    /// `kit` made, as a new empty piece.
    ///
    /// # Errors
    /// If its material is unknown or its shape is not a shape.
    pub fn make(&self, kit: &KitItem) -> Result<Item, String> {
        let density = (self.of(&kit.material))
            .ok_or_else(|| format!("{}: no material {}", kit.name, kit.material))?;
        let form = Form::from(kit.form);
        let valid = form.valid() && kit.wall.is_finite() && kit.wall >= 0.0;
        if !valid {
            return Err(format!("{}: a size that is not positive", kit.name));
        }
        let mut piece = Piece::solid(&kit.material, density, form);
        piece.wall = kit.wall;
        if kit.wall > 0.0 && piece.inside().is_none() {
            return Err(format!(
                "{}: a wall only a block thick enough has",
                kit.name
            ));
        }
        // A solid rock thin enough carries the knapped margin its shape gives
        // it (LAWS 4/7: the face you see is the face that strikes, named by no
        // recipe) — a supplied flake and a knapped one are the same matter.
        if piece.edge.is_none()
            && piece.working.is_none()
            && let Some(breaks) = self.breaks(&kit.material)
        {
            piece.edge = crate::making::stone_margin(form, breaks.grain);
        }
        Ok(Item::Piece(piece, Vec::new()))
    }
}

/// The creative kit, as the packs merge it by name.
///
/// # Errors
/// If a file does not parse, or a name repeats within a pack.
pub fn kit(data: &Data) -> Result<Vec<KitItem>, String> {
    (data.table("kit", KIT))
        .merge(ron_list, |k: &KitItem| &k.name)
        .map_err(|e| e.to_string())
}

/// The pockets of `outfit` (wearables by name), empty, in the outfit's order.
///
/// # Errors
/// If the wearables do not parse, or a pocket's size is not positive.
pub fn pockets(data: &Data, outfit: &[String]) -> Result<Vec<Store>, String> {
    let all: Vec<WearableDef> = (data.table("wearables", creeer_art::wearable::WEARABLES))
        .merge(ron_list, |w: &WearableDef| &w.name)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for name in outfit {
        for w in all.iter().filter(|w| &w.name == name) {
            for p in &w.pockets {
                let (x, y, z) = p.size;
                if ![x, y, z].iter().all(|s| s.is_finite() && *s > 0.0) {
                    return Err(format!(
                        "{}.{}: a size that is not positive",
                        w.name, p.name
                    ));
                }
                out.push(Store::new(&format!("{}.{}", w.name, p.name), [x, y, z]));
            }
        }
    }
    Ok(out)
}

/// What a player sees of `item`: what it is made of, its size, and its mass. A found stone and
/// a bulk show their size, mass and grains, not what they are (ADR-0028: telling the rocks
/// apart is the player's to learn, by their colour, weight and how they break).
pub fn describe(item: &Item) -> String {
    match item {
        Item::Piece(p, inside) => {
            let size = match p.form {
                Form::Block { size } => format!(
                    "{:.0} × {:.0} × {:.0} cm",
                    size.x * 100.0,
                    size.y * 100.0,
                    size.z * 100.0
                ),
                Form::Ball { radius } => format!("{:.0} cm across", radius * 200.0),
                Form::Lump { size } => format!(
                    "a stone of {:.0} × {:.0} × {:.0} cm",
                    size.x * 100.0,
                    size.y * 100.0,
                    size.z * 100.0
                ),
                Form::Rod { radius, length } => {
                    format!(
                        "{:.0} cm long, {:.0} mm thick",
                        length * 100.0,
                        radius * 2000.0
                    )
                }
            };
            let holds = if p.inside().is_some() {
                format!(", holding {}", inside.len())
            } else {
                String::new()
            };
            let edge = p
                .edge
                .map_or_else(String::new, |e| format!("; {}", edge(e)));
            if matches!(p.form, Form::Lump { .. }) {
                return format!("{size}, {:.2} kg{edge}", item.mass());
            }
            format!("{}, {size}, {:.2} kg{holds}{edge}", p.material, item.mass())
        }
        Item::Made(a) => {
            let parts: Vec<String> = (a.parts.iter())
                .map(|p| describe(&Item::Piece(p.piece.clone(), Vec::new())))
                .collect();
            format!("made: {}; {:.2} kg", parts.join(" + "), a.mass())
        }
        Item::Bulk(b) => format!(
            "loose, {:.2} kg, {:.2} l, grains {:.1} mm",
            b.mass,
            b.volume() * 1000.0,
            b.grain * 1000.0
        ),
    }
}

/// An edge as a person sees and feels it: its length, its angle and how keen it is (G1.6).
fn edge(e: crate::items::Edge) -> String {
    let keen = match e.radius {
        r if r < 1e-6 => "razor sharp",
        r if r < 2e-5 => "sharp",
        r if r < 2e-4 => "fairly sharp",
        _ => "blunt",
    };
    format!(
        "an edge {:.0} cm long, {:.0}°, {keen}",
        e.length * 100.0,
        e.angle.to_degrees()
    )
}

/// Whether a block of `size` (m) is a strip: as thin as a sheet, or a thin long ribbon (bast torn
/// off with its bark, 8 mm thick, was called a block; 2027-01-01).
fn is_strip(size: creeer_math::glam::DVec3) -> bool {
    let (long, thin) = (size.max_element(), size.min_element());
    let mid = size.element_sum() - long - thin;
    thin < 0.004 || thin < 0.01 && mid > 2.0 * thin && long > 3.0 * mid
}

/// A word for an item, by its shape (never its material: principle 9).
pub fn word(item: &Item) -> &'static str {
    match item {
        Item::Piece(p, _) => match p.form {
            Form::Lump { .. } | Form::Ball { .. } => match p.edge {
                // A flake's margin is keen (20–45°); a core's or a worked stone's steep.
                Some(e) if e.angle < 45f64.to_radians() => "flake",
                Some(_) => "worked stone",
                None => "stone",
            },
            Form::Rod { .. } => "stick",
            Form::Block { size } if is_strip(size) => "strip",
            Form::Block { .. } => "block",
        },
        Item::Made(_) => "tool",
        // By its grain: crumbs of rock, or chips (G1.7: an axe's, a few centimetres).
        Item::Bulk(b) if b.grain >= 0.01 => "chips",
        Item::Bulk(_) => "grit",
    }
}

#[cfg(test)]
#[path = "cavity_tests.rs"]
mod cavity_tests;

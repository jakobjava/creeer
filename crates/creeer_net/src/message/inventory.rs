//! What a player carries, as their client shows it (G1.6a, ADR-0028): each pocket and what is
//! in it, as the server describes it (`creeer_sim::items::kit::describe`: what can be seen of
//! it, not what only an assay would tell).

use super::{read_text, text};
use crate::entity::{EntityId, Shape};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DQuat;

/// An item as shown: what it looks like, its colour (sRGB, if it has one: G1.6c), its mass (kg)
/// and the room it takes (m³); swung at full effort, its blow's energy (J; 0: it is not
/// swung; G1.9).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemView {
    pub text: String,
    /// A word for it (stone, stick, strip, tool, grit, block: G1.6).
    pub word: String,
    pub colour: Option<[u8; 3]>,
    pub mass: f64,
    pub room: f64,
    pub swing: f64,
}

/// A store as shown: its name, its volume (m³), and what is in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoreView {
    pub name: String,
    pub volume: f64,
    pub items: Vec<ItemView>,
}

/// A building part carried kinematically for crisp surface / 2-click span placement
/// (no active physics spring while carried; becomes a full physics body on [`crate::message::Command::Place`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacingView {
    pub item: ItemView,
    pub shape: Shape,
    /// Original orientation when picked up (preserves flat/on-edge roll).
    pub orientation: DQuat,
}

/// A player's inventory: their pockets, and the container they look into, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    pub pockets: Vec<StoreView>,
    pub open: Option<(EntityId, StoreView)>,
    /// What the hands hold (G1.6), if anything.
    pub hands: Option<ItemView>,
    /// What is currently carried for crisp kinematic placement, if anything.
    pub placing: Option<PlacingView>,
}

impl Encode for ItemView {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.text);
        text(w, &self.word);
        match self.colour {
            Some(c) => {
                w.u8(1);
                w.raw(&c);
            }
            None => w.u8(0),
        }
        w.f64(self.mass);
        w.f64(self.room);
        w.f64(self.swing);
    }
}

impl Decode for ItemView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            text: read_text(r)?,
            word: read_text(r)?,
            colour: match r.u8()? {
                0 => None,
                1 => {
                    let c = r.raw(3)?;
                    Some([c[0], c[1], c[2]])
                }
                _ => return Err(r.error("not a flag")),
            },
            mass: r.finite()?,
            room: r.finite()?,
            swing: r.finite()?,
        })
    }
}

impl Encode for StoreView {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.name);
        w.f64(self.volume);
        w.put(&self.items);
    }
}

impl Decode for StoreView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            name: read_text(r)?,
            volume: r.finite()?,
            items: r.get()?,
        })
    }
}

impl Encode for Shape {
    fn encode(&self, w: &mut Writer) {
        match self {
            Shape::Box(half) => {
                w.u8(0);
                w.put(half);
            }
            Shape::Sphere(radius) => {
                w.u8(1);
                w.f64(*radius);
            }
            Shape::Hull(corners) => {
                w.u8(2);
                w.put(corners);
            }
        }
    }
}

impl Decode for Shape {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Shape::Box(r.get()?),
            1 => Shape::Sphere(r.finite()?),
            2 => Shape::Hull(r.get()?),
            _ => return Err(r.error("unknown shape")),
        })
    }
}

impl Encode for PlacingView {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.item);
        w.put(&self.shape);
        w.put(&self.orientation);
    }
}

impl Decode for PlacingView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            item: r.get()?,
            shape: r.get()?,
            orientation: r.get()?,
        })
    }
}

impl Encode for Inventory {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.pockets);
        match &self.open {
            Some((id, store)) => {
                w.u8(1);
                w.put(id);
                w.put(store);
            }
            None => w.u8(0),
        }
        w.put(&self.hands);
        w.put(&self.placing);
    }
}

impl Decode for Inventory {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let pockets = r.get()?;
        let open = match r.u8()? {
            0 => None,
            1 => Some((r.get()?, r.get()?)),
            _ => return Err(r.error("not a flag")),
        };
        Ok(Self {
            pockets,
            open,
            hands: r.get()?,
            placing: r.get()?,
        })
    }
}

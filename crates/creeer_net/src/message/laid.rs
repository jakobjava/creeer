//! An item lying at rest on the ground, as clients draw and aim at it (G1.6: small things at
//! rest are scenery, not bodies): its id, where it lies and how it is turned, the half extents
//! of its box (in its own frame), its colour, a word for it, and, if it is made of pieces, each
//! piece as drawn (G1.6: a tool is its haft and its head, not one box).

use super::{read_text, text};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub id: u64,
    pub centre: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub colour: [u8; 3],
    pub word: String,
    pub parts: Vec<Part>,
    /// Its mass (kg, G1.9: told as it is lifted).
    pub mass: f64,
    /// Its matter's name in the packs (empty for loose matter): what a blow on it
    /// sounds on, never its word.
    pub material: String,
    /// A made tool: where a hand holds it, about its centre (as `ItemLook::grip`).
    pub grip: Option<DVec3>,
}

/// A piece of a made thing as drawn: where it sits in the thing's frame (about its centre), how
/// it is turned, its box's half extents, its colour, and its mass (kg, W3-4: with the
/// geometry told, a client derives the same swing law the server times by).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub at: DVec3,
    pub turn: DQuat,
    pub half: DVec3,
    pub colour: [u8; 3],
    pub mass: f64,
    /// How often it is twisted over its length (turns): an auger's flat bar (ADR-0157).
    pub twist: f64,
}

impl Encode for Part {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.at);
        w.put(&self.turn);
        w.put(&self.half);
        w.raw(&self.colour);
        w.f64(self.mass);
        w.f64(self.twist);
    }
}

impl Decode for Part {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let (at, turn, half) = (r.get()?, r.get()?, r.get()?);
        let c = r.raw(3)?;
        Ok(Self {
            at,
            turn,
            half,
            colour: [c[0], c[1], c[2]],
            mass: r.finite()?,
            twist: r.finite()?,
        })
    }
}

impl Encode for Laid {
    fn encode(&self, w: &mut Writer) {
        w.u64(self.id);
        w.put(&self.centre);
        w.put(&self.turn);
        w.put(&self.half);
        w.raw(&self.colour);
        text(w, &self.word);
        w.put(&self.parts);
        w.f64(self.mass);
        text(w, &self.material);
        w.put(&self.grip);
    }
}

impl Decode for Laid {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let (id, centre, turn, half) = (r.u64()?, r.get()?, r.get()?, r.get()?);
        let c = r.raw(3)?;
        Ok(Self {
            id,
            centre,
            turn,
            half,
            colour: [c[0], c[1], c[2]],
            word: read_text(r)?,
            parts: r.get()?,
            mass: r.finite()?,
            material: read_text(r)?,
            grip: r.get()?,
        })
    }
}

/// An item as swung about its grip (its mass kg, radius of gyration and striking reach m,
/// and its head piece's mass kg): the numbers `creeer_sim::strike::swing_of` takes, so a
/// client times a made tool's drawn swing and blow sound by the server's own swing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingParams {
    pub mass: f64,
    pub gyration: f64,
    pub carry: f64,
    pub strike: f64,
    pub head: f64,
}

impl Encode for SwingParams {
    fn encode(&self, w: &mut Writer) {
        w.f64(self.mass);
        w.f64(self.gyration);
        w.f64(self.carry);
        w.f64(self.strike);
        w.f64(self.head);
    }
}

impl Decode for SwingParams {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            mass: r.finite()?,
            gyration: r.finite()?,
            carry: r.finite()?,
            strike: r.finite()?,
            head: r.finite()?,
        })
    }
}

/// What an item body is (G1.6, `ServerMessage::Item`): a word for it (by its shape, never its
/// material), the pieces it is drawn as if it is made of them (about its centre), its mass
/// (kg), and, a made tool, where a hand holds it, about its centre (G1.10: carried in one hand
/// at its balance; drawn there in the hand). `swing`: as swung, if it can be swung.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemLook {
    pub word: String,
    pub parts: Vec<Part>,
    pub mass: f64,
    pub grip: Option<DVec3>,
    pub swing: Option<SwingParams>,
    /// Whether this item's head engages a drag stroke (the sim's
    /// `items::engages_drag` on its head piece): the minimum profile
    /// fact the client needs to stream aims only for heads that drag.
    /// Never of a tool that is swung (ADR-0170): it strikes what it is aimed at.
    pub drag_engages: bool,
    /// Its blade, if it has one that is drawn along what it cuts (a saw's).
    pub edge: Option<super::DrawnEdge>,
    /// The jaws it closes, if it is a vice's (ADR-0149).
    pub jaws: Option<Jaws>,
    /// What its working end is made of (its name in the packs; empty: of nothing that works).
    pub head: String,
    /// Its hollow, open upward, if it is a vessel (ADR-0168).
    pub hollow: Option<Hollow>,
    /// What it is called by sight (ADR-0169; empty: its word tells it).
    pub called: String,
    /// Loose matter: its grains' size (m; 0 for anything else), and how it glows.
    pub grain: f64,
    pub heat: Heat,
}

/// How a heap glows, side to side (ADR-0169): how hot each slab of it is (K; 0: too cold to glow),
/// from the side it was lit at, and which side that is (a unit vector in its own x and z). Empty:
/// none of it glows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heat {
    pub slabs: Vec<u16>,
    pub from: [f64; 2],
}

impl Encode for Heat {
    fn encode(&self, w: &mut Writer) {
        #[allow(clippy::cast_possible_truncation)] // a heap is a few dozen lumps across
        w.u16(self.slabs.len() as u16);
        for k in &self.slabs {
            w.u16(*k);
        }
        w.f64(self.from[0]);
        w.f64(self.from[1]);
    }
}

impl Decode for Heat {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let count = r.u16()?;
        Ok(Self {
            slabs: (0..count).map(|_| r.u16()).collect::<Result<_, _>>()?,
            from: [r.finite()?, r.finite()?],
        })
    }
}

/// What a vessel looks like from above: how thick its walls and floor are (m), how high what is
/// in it stands over that floor (m; 0 empty), and what that is: its colour cold, and how hot (K).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hollow {
    pub wall: f64,
    pub full: f64,
    pub colour: [u8; 3],
    pub kelvin: f64,
}

impl Encode for Hollow {
    fn encode(&self, w: &mut Writer) {
        w.f64(self.wall);
        w.f64(self.full);
        w.raw(&self.colour);
        w.f64(self.kelvin);
    }
}

impl Decode for Hollow {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            wall: r.finite()?,
            full: r.finite()?,
            colour: [r.u8()?, r.u8()?, r.u8()?],
            kelvin: r.finite()?,
        })
    }
}

/// A vice's jaw: half its length (x), height (y) and thickness (z, away from the bench's edge),
/// how far from the edge it stands open, how far to either side of its middle there is room between
/// its screws, and how deep there is over them (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jaws {
    pub half: DVec3,
    pub opens: f64,
    pub between: f64,
    pub over: f64,
}

impl Encode for Jaws {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.half);
        w.f64(self.opens);
        w.f64(self.between);
        w.f64(self.over);
    }
}

impl Decode for Jaws {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            half: r.get()?,
            opens: r.finite()?,
            between: r.finite()?,
            over: r.finite()?,
        })
    }
}

impl Encode for ItemLook {
    fn encode(&self, w: &mut Writer) {
        text(w, &self.word);
        w.put(&self.parts);
        w.f64(self.mass);
        w.put(&self.grip.is_some());
        w.put(&self.grip.unwrap_or_default());
        w.put(&self.swing);
        w.put(&self.drag_engages);
        w.put(&self.edge);
        w.put(&self.jaws);
        text(w, &self.head);
        w.put(&self.hollow);
        text(w, &self.called);
        w.f64(self.grain);
        w.put(&self.heat);
    }
}

impl Decode for ItemLook {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let (word, parts, mass) = (read_text(r)?, r.get()?, r.finite()?);
        let (held, grip): (bool, DVec3) = (r.get()?, r.get()?);
        Ok(Self {
            word,
            parts,
            mass,
            grip: held.then_some(grip),
            swing: r.get()?,
            drag_engages: r.get()?,
            edge: r.get()?,
            jaws: r.get()?,
            head: read_text(r)?,
            hollow: r.get()?,
            called: read_text(r)?,
            grain: r.finite()?,
            heat: r.get()?,
        })
    }
}

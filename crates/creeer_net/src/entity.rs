//! What a client is told about an entity once, when it comes into view: its shape, and whose
//! avatar it is. Its state then comes in snapshots (`snapshot.rs`).

use crate::quant::Quantised;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};

/// An entity's id, the same for every client and stable for its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(pub u32);

/// The shape of a rigid body as a client draws it.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A box with these half extents (m).
    Box(DVec3),
    /// A ball of this radius (m).
    Sphere(f64),
    /// A convex hull of these corners (m, about its centroid).
    Hull(Vec<DVec3>),
}

/// A structure (members between nodes) as a client draws it: its nodes as they are, relative
/// to node 0 in node 0's frame, and its members as pairs of nodes, drawn as tubes of
/// `radius`. Its frame is node 0's state in snapshots; its shape changes only where it
/// deforms for good ([`crate::message::ServerMessage::Plastic`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Nodes relative to node 0, in its frame (m).
    pub nodes: Vec<DVec3>,
    /// Members: their two nodes.
    pub members: Vec<[u32; 2]>,
    /// The members' radius as drawn (m).
    pub radius: f64,
    /// Each member's radius as drawn (m; 0 for a fastened joint, G2.3).
    pub radii: Vec<f64>,
    /// Each member's rectangular cross-section, if sawn (`None` for round bars/tubes/joints).
    pub boxes: Vec<Option<crate::message::MemberBox>>,
}

/// How a player's character looks (G1.3e, ADR-0026 decisions 7 and 8): the player's colour,
/// skin tone and hair colour (indices into the palette's lists: `creeer_art::Palette`'s
/// `players`, `skin`, `hair`), and what it wears (wearables by name, `data/wearables.ron`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub colour: u8,
    pub skin: u8,
    pub hair: u8,
    pub outfit: Vec<String>,
}

impl Encode for Look {
    fn encode(&self, w: &mut Writer) {
        w.u8(self.colour);
        w.u8(self.skin);
        w.u8(self.hair);
        w.put(&self.outfit);
    }
}

impl Decode for Look {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            colour: r.u8()?,
            skin: r.u8()?,
            hair: r.u8()?,
            outfit: r.get()?,
        })
    }
}

/// What an entity is.
/// What a rigid body is made of, for a client to predict it (G1.2e, ADR-0025): what the
/// physics needs beyond its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matter {
    /// Its mass (kg; its inertia follows from it and its shape, uniformly dense).
    pub mass: f64,
    /// Its surface's Coulomb friction and restitution.
    pub friction: f64,
    pub restitution: f64,
    /// Its surface: Young's modulus (Pa), Poisson's ratio, its edges' rounding (m).
    pub surface: [f64; 3],
    /// Whether a client may predict it: a lone rigid body, no joint's side.
    pub predicted: bool,
    /// Its material's colour (sRGB), if it is an item (G1.6c): what it is made of shows.
    pub colour: Option<[u8; 3]>,
    /// How it glows, if it does (a carved piece's; protocol 86).
    pub glow: Option<Glow>,
}

/// How a thing glows: so hot (K), and what share of its surface (%: under 100 an ember creeps over
/// it from where the spark fell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glow {
    pub kelvin: u16,
    pub share: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A rigid body, and what it is made of.
    Body(Shape, Matter),
    /// A player's character (its shape is the game's: `creeer_sim::character`), whose, and how
    /// it looks. Fallen, it is its ragdoll's pelvis, the other segments [`Kind::Segment`]s.
    Character {
        /// The player's name.
        player: String,
        look: Look,
        fallen: bool,
        /// What its hands hold, if anything (G1.4f), where and in how many (G2.10).
        carries: Option<Carried>,
    },
    /// A segment of a fallen character's ragdoll (G1.3e): whose (the avatar, its pelvis) and
    /// which (`creeer_sim::character::bones::SEGMENT_NAMES`, 1 to 14), and its shape.
    Segment {
        person: EntityId,
        index: u8,
        shape: Shape,
    },
    /// A structure.
    Structure(Frame),
    /// A compound-convex editable solid (`creeer_sim::solid`, ADR-0046): its
    /// current shape as exact `SolidSpec` bytes (ADR-0057).
    Solid(SolidEntity),
}

/// An editable compound-convex solid replicated to clients (`ADR-0046`).
#[derive(Clone, Debug, PartialEq)]
pub struct SolidEntity {
    /// Deterministic `creeer_sim::solid::codec::SolidSpec` bytes: the
    /// solid's current shape (recipe if untouched, else its tagged cells).
    pub spec: Vec<u8>,
    /// The shape's revision: a client whose revision does not follow the
    /// sender's takes the whole shape above; one that follows may apply
    /// the next `SolidCut` message to its own copy bit-identically.
    pub revision: u32,
    pub matter: Matter,
    /// The seed of the tree this solid grew from, if it is a felled crown's branch:
    /// with it the client hangs the branch's foliage in its own tree's leaf material,
    /// moving with the solid (`None` for every other solid).
    pub foliage_seed: Option<u64>,
    /// The other pieces of this solid when it is one body of several solids (a
    /// felled crown: the stem above is the root piece — `spec`/`revision`/
    /// `foliage_seed` — and its bonded branches ride as pieces, each a solid in
    /// its own right with the pose it sits at in this entity's frame). Empty for
    /// an ordinary single solid.
    pub pieces: Vec<SolidPiece>,
    /// Where this (the root) solid's own origin sits in the entity's frame (m), as its
    /// pieces' do: the entity's pose is at the centre of mass of them all. Zero without pieces.
    pub local_pos: DVec3,
}

/// One non-root piece of a compound solid entity (see [`SolidEntity::pieces`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SolidPiece {
    /// The piece's solid id (the same counter entity ids come from; a piece is
    /// addressed by it in cut messages, never aimed at as an entity).
    pub id: u32,
    /// Its shape as exact `SolidSpec` bytes.
    pub spec: Vec<u8>,
    /// Its shape's revision (see [`SolidEntity::revision`]).
    pub revision: u32,
    /// Its tree's seed if a felled branch (see [`SolidEntity::foliage_seed`]).
    pub foliage_seed: Option<u64>,
    /// Where the piece's solid-local origin sits in the entity's frame (m): the
    /// entity's pose is its physics body's (origin at the compound's centre of
    /// mass), so the piece's world pose is the entity's composed with this one.
    pub local_pos: DVec3,
    /// The piece's turn in the entity's frame.
    pub local_turn: DQuat,
}

/// Steps of a grip's point per metre (about a millimetre, as a hold's offset:
/// [`crate::message::OFFSET_SCALE`]).
pub const GRIP_SCALE: f64 = crate::message::OFFSET_SCALE;

/// What a free hand holds down: a body, or (its hand on the way, the first blow yet to fall) what
/// lies there as scenery, by its id (`Command::StrikeLoose`'s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steadied {
    Body(EntityId),
    Lying(u64),
    /// A body taken up and held before the body (ADR-0170).
    Held(EntityId),
}

/// What a character's hands hold (G1.4f; G2.10, ADR-0036): the thing, the point they hold it
/// at (in the frame the thing is drawn in, its node 0's, to [`GRIP_SCALE`]; told anew as it
/// moves along a pole hand over hand: `creeer_server`'s `grip_told.rs`), and whether in one
/// hand (the right: what is light and levered little, or held while the other fastens) or both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub load: EntityId,
    pub grip: DVec3,
    pub one_hand: bool,
    /// What the free hand holds down while the other strikes it (ADR-0128; in one hand only).
    pub steadies: Option<Steadied>,
}

impl Carried {
    /// `load` held at `grip`, quantised as it is sent (so the same for the server and every
    /// client).
    pub fn new(load: EntityId, grip: DVec3, one_hand: bool) -> Self {
        Self {
            load,
            grip: Quantised::new(grip, GRIP_SCALE).value(GRIP_SCALE),
            one_hand,
            steadies: None,
        }
    }

    /// The same, the free hand on `thing` (none while both hold the load).
    #[must_use]
    pub fn steadying(self, thing: Option<Steadied>) -> Self {
        Self {
            steadies: thing.filter(|_| self.one_hand),
            ..self
        }
    }
}

impl Encode for EntityId {
    fn encode(&self, w: &mut Writer) {
        w.varint(u64::from(self.0));
    }
}

impl Decode for EntityId {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        u32::try_from(r.varint()?)
            .map(Self)
            .map_err(|_| r.error("entity id beyond 32 bits"))
    }
}

/// A radius in tenths of a millimetre (what a member is drawn to).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // under 400 km, not negative
pub(crate) fn tenths(radius: f64) -> u64 {
    (radius.max(0.0) * 1e4).round() as u64
}

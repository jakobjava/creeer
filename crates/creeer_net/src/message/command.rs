//! What a client asks the world for (reliable), and how it is written.

use crate::entity::EntityId;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::DVec3;

/// What a client asks the world for (reliable).
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Drop a 1 m crate at a point, at rest.
    Crate(DVec3),
    /// Drop a ball at a point, at rest.
    Ball(DVec3),
    /// Change the terrain: one edit as `creeer_terrain::edits` writes it.
    Edit(Vec<u8>),
    /// Remove every body but the avatars.
    Clear,
    /// Drop a steel space frame (2 × 2 × 2 cells of 1 m, welded tubes) at a point, at rest.
    Frame(DVec3),
    /// Build a powerhouse (F6.8's machine) at a point.
    Powerhouse(DVec3),
    /// The player's chosen skin tone and hair colour (G1.3e: indices into the palette's
    /// lists; the server keeps their colour and outfit).
    Look { skin: u8, hair: u8 },
    /// Take the catalogue tool `tool` (W3-4: an index into the tools' spawn recipes,
    /// `creeer_sim::tools`) made as a real item into the hands (creative servers only;
    /// putting it away is `Drop`, so the tool lies in the world and never vanishes).
    HandTool { tool: u8 },
    /// Strike what the player aims at with the tool in hand (G1.4e), the swing begun at the
    /// player's own tick `started` (fractional, as snapshots are numbered: its avatar's, ahead).
    Strike { target: Target, started: f64 },
    /// Take what the player aims at in both hands (G1.4f), the tool in hand put away.
    Grab(Target),
    /// Let go of what the hands hold.
    Drop,
    /// Throw what the hands hold along a direction (the world's frame).
    Throw(DVec3),
    /// Drop a box at a point, at rest (G1.4f: 0.4 m of wood, 15 kg, to be carried).
    Box(DVec3),
    /// Drop one of the creative kit's items at a point (G1.6a: an index into `kit.ron`).
    Kit { item: u8, at: DVec3 },
    /// Put away into the first pocket it fits (G1.6a): what the hands hold (none), or an item
    /// the player reaches for.
    Stow(Option<Target>),
    /// Take item `item` of pocket `pocket` out, into the hands.
    TakeOut { pocket: u8, item: u16 },
    /// Put what the hands hold into the container the player reaches for.
    PutIn(Target),
    /// Take item `item` out of the container the player reaches for, into the hands.
    TakeFrom { container: Target, item: u16 },
    /// Look into the container the player reaches for (its contents come with the inventory).
    Open(Target),
    /// Pick up loose thing `loose` from the ground (G1.6c: a stone or a branch the scatter put
    /// there, by its id): into the hands, or into the first pocket it fits.
    Pick { loose: u64, pocket: bool },
    /// Strip bark from the branch in the hands (G1.6d): the strip into a pocket.
    Strip,
    /// Bind the head the player reaches for to the haft in the hands, with a strip from a pocket.
    Bind(Target),
    /// Strike loose thing `loose` on the ground (G1.6: a stone lying there, by its id) with what
    /// the hands hold, the swing begun at the player's own tick `started`.
    StrikeLoose { loose: u64, started: f64 },
    /// Bind the thing lying on the ground at `loose` (by its id) to the haft in the hands.
    BindLying(u64),
    /// Strike standing tree `tree` (G1.7: by its id) at the aimed `target` point on its
    /// stem, along the player's look `look` (unit, the world's frame), with what the hands
    /// hold, the swing begun at the player's own tick `started`: the blow lands where the
    /// crosshair pointed, on the face it pointed at (2026-12-11).
    StrikeTree {
        tree: u64,
        target: Target,
        look: DVec3,
        started: f64,
    },
    /// Fastens the two parts touching nearest the target with one of a fastener (G2.3: its
    /// name in the catalogue, `data/fasteners.ron`); a target on no body is a point on a
    /// standing tree's trunk, and the part touching it there is fastened to the tree (G2.9).
    Fasten { target: Target, fastener: String },
    /// Takes the fasteners out of the joint nearest the target on a built structure (G2.6), or
    /// (on no body) of the joint to the standing tree's trunk there (G2.9).
    Unfasten(Target),
    /// Backfills round the part targeted where it stands in a hole: a post (G2.4).
    SetPost(Target),
    /// Composable mechanical power primitive action (G3.1, ADR-0045).
    Mech(super::MechCommand),
    /// Rotates the player's blade orientation 90° (false: across grain / cross-cut; true: along
    /// grain / cleave or rip, ADR-0046).
    TurnBlade(bool),
    /// Asks for entity `EntityId`'s whole current shape again (ADR-0057
    /// shape-truth, rule e): the client's solid revision did not follow a
    /// `SolidCut` message, so it cannot apply the next one.
    WantSolid(EntityId),
    /// Take (or leave) a working stance at the surface `target` aims at (the
    /// dedicated bench view, ADR 00XX): the server measures the aimed solid's
    /// top as the player saw it and, if it qualifies and the hands hold no
    /// body, records the stance (transient, no physics change) and tells it
    /// back; `on: false` leaves it. Explicit, so a lost race between a
    /// movement-key clear and the client's own exit cannot toggle it back on.
    Stance { target: Target, on: bool },
}

/// A work surface as the server measured it for a player's stance (the bench
/// view's anchor): the solid, the aim projected on its plane and the plane's
/// normal and principal axis (world frame), and how far the surface runs
/// along that axis either way from the point (m). Carried by
/// [`super::ServerMessage::Stance`]; the client aims the bench camera from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StanceView {
    pub body: EntityId,
    pub point: DVec3,
    pub up: DVec3,
    pub tangent: DVec3,
    pub span_min: f64,
    pub span_max: f64,
}

impl Encode for StanceView {
    fn encode(&self, w: &mut Writer) {
        w.put(&self.body);
        w.put(&self.point);
        w.put(&self.up);
        w.put(&self.tangent);
        w.f64(self.span_min);
        w.f64(self.span_max);
    }
}

impl Decode for StanceView {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            body: r.get()?,
            point: r.get()?,
            up: r.get()?,
            tangent: r.get()?,
            span_min: r.f64()?,
            span_max: r.f64()?,
        })
    }
}

/// What a player aims at, as they saw it (G1.4d): a point on a body (none: the ground), in the
/// world's frame, and the server tick it was drawn at (fractional: as snapshots are numbered).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub body: Option<EntityId>,
    pub at: DVec3,
    pub seen: f64,
}

impl Encode for Target {
    fn encode(&self, w: &mut Writer) {
        match self.body {
            Some(id) => {
                w.u8(1);
                w.put(&id);
            }
            None => w.u8(0),
        }
        w.put(&self.at);
        w.f64(self.seen);
    }
}

impl Decode for Target {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let body = match r.u8()? {
            0 => None,
            1 => Some(r.get()?),
            _ => return Err(r.error("not a flag")),
        };
        Ok(Self {
            body,
            at: r.get()?,
            seen: r.f64()?,
        })
    }
}

impl Encode for Command {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Crate(at) => {
                w.u8(0);
                w.put(at);
            }
            Self::Ball(at) => {
                w.u8(1);
                w.put(at);
            }
            Self::Edit(bytes) => {
                w.u8(2);
                w.bytes_with_length(bytes);
            }
            Self::Clear => w.u8(3),
            Self::Powerhouse(at) => {
                w.u8(5);
                w.put(at);
            }
            Self::Frame(at) => {
                w.u8(4);
                w.put(at);
            }
            Self::Look { skin, hair } => {
                w.u8(6);
                w.u8(*skin);
                w.u8(*hair);
            }
            Self::HandTool { tool } => {
                w.u8(7);
                w.u8(*tool);
            }
            Self::Strike { target, started } => {
                w.u8(8);
                w.put(target);
                w.f64(*started);
            }
            Self::Grab(target) => {
                w.u8(9);
                w.put(target);
            }
            Self::Drop => w.u8(10),
            Self::Throw(direction) => {
                w.u8(11);
                w.put(direction);
            }
            Self::Box(at) => {
                w.u8(12);
                w.put(at);
            }
            Self::Kit { item, at } => {
                w.u8(13);
                w.u8(*item);
                w.put(at);
            }
            Self::Stow(target) => {
                w.u8(14);
                w.put(target);
            }
            Self::TakeOut { pocket, item } => {
                w.u8(15);
                w.u8(*pocket);
                w.varint(u64::from(*item));
            }
            Self::PutIn(target) => {
                w.u8(16);
                w.put(target);
            }
            Self::TakeFrom { container, item } => {
                w.u8(17);
                w.put(container);
                w.varint(u64::from(*item));
            }
            Self::Open(target) => {
                w.u8(18);
                w.put(target);
            }
            Self::Pick { loose, pocket } => {
                w.u8(19);
                w.u64(*loose);
                w.put(pocket);
            }
            Self::Strip => w.u8(20),
            Self::Bind(target) => {
                w.u8(21);
                w.put(target);
            }
            Self::StrikeLoose { loose, started } => {
                w.u8(22);
                w.u64(*loose);
                w.f64(*started);
            }
            Self::BindLying(id) => {
                w.u8(23);
                w.u64(*id);
            }
            Self::StrikeTree {
                tree,
                target,
                look,
                started,
            } => {
                w.u8(24);
                w.u64(*tree);
                w.put(target);
                w.put(look);
                w.f64(*started);
            }
            Self::Fasten { target, fastener } => {
                w.u8(25);
                w.put(target);
                w.put(fastener);
            }
            Self::SetPost(target) => {
                w.u8(27);
                w.put(target);
            }
            Self::Unfasten(target) => {
                w.u8(26);
                w.put(target);
            }
            Self::Mech(mech) => {
                w.u8(30);
                w.put(mech);
            }
            Self::TurnBlade(turned) => {
                w.u8(31);
                w.u8(u8::from(*turned));
            }
            Self::WantSolid(id) => {
                w.u8(32);
                w.put(id);
            }
            Self::Stance { target, on } => {
                w.u8(33);
                w.put(target);
                w.u8(u8::from(*on));
            }
        }
    }
}

impl Decode for Command {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Command::Crate(r.get()?),
            1 => Command::Ball(r.get()?),
            2 => Command::Edit(r.bytes_with_length()?.to_vec()),
            3 => Command::Clear,
            4 => Command::Frame(r.get()?),
            5 => Command::Powerhouse(r.get()?),
            6 => Command::Look {
                skin: r.u8()?,
                hair: r.u8()?,
            },
            7 => Command::HandTool { tool: r.u8()? },
            8 => Command::Strike {
                target: r.get()?,
                started: r.f64()?,
            },
            9 => Command::Grab(r.get()?),
            10 => Command::Drop,
            11 => Command::Throw(r.get()?),
            12 => Command::Box(r.get()?),
            13 => Command::Kit {
                item: r.u8()?,
                at: r.get()?,
            },
            14 => Command::Stow(r.get()?),
            15 => Command::TakeOut {
                pocket: r.u8()?,
                item: index(r)?,
            },
            16 => Command::PutIn(r.get()?),
            17 => Command::TakeFrom {
                container: r.get()?,
                item: index(r)?,
            },
            18 => Command::Open(r.get()?),
            19 => Command::Pick {
                loose: r.u64()?,
                pocket: r.get()?,
            },
            20 => Command::Strip,
            21 => Command::Bind(r.get()?),
            22 => Command::StrikeLoose {
                loose: r.u64()?,
                started: r.f64()?,
            },
            23 => Command::BindLying(r.u64()?),
            24 => Self::StrikeTree {
                tree: r.u64()?,
                target: r.get()?,
                look: r.get()?,
                started: r.f64()?,
            },
            25 => Self::Fasten {
                target: r.get()?,
                fastener: r.get()?,
            },
            26 => Self::Unfasten(r.get()?),
            27 => Self::SetPost(r.get()?),
            30 => Self::Mech(r.get()?),
            31 => Self::TurnBlade(r.u8()? != 0),
            32 => Self::WantSolid(r.get()?),
            33 => Self::Stance {
                target: r.get()?,
                on: r.u8()? != 0,
            },
            _ => return Err(r.error("unknown command")),
        })
    }
}

/// An item's index in a store, as written.
fn index(r: &mut Reader<'_>) -> Result<u16, DecodeError> {
    u16::try_from(r.varint()?).map_err(|_| r.error("an item index beyond 16 bits"))
}

//! The messages between a client and the server, and how they are written.
//!
//! Reliable and in order (`channel::RELIABLE`): the handshake, commands, what comes into and
//! out of a client's view, terrain edits and permanent deformation. Unreliable
//! (`channel::UNRELIABLE`): snapshots (`snapshot.rs`, each self-contained against a baseline
//! the client has acknowledged) and the client's inputs (each repeating the last few, so a
//! lost packet loses none).

use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};
pub use inputs::{OFFSET_SCALE, THRUST_SCALE, TURN_SCALE, WALK_SCALE};
pub(crate) use inputs::{as_read, faced};
use inputs::{read_inputs, write_inputs};

/// What an avatar's player asks of it for one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AvatarInput {
    /// The input's number (one per client tick, from 1).
    pub seq: u32,
    /// Where to walk, in the physics world's frame (its length the speed asked for, m/s;
    /// the part along the ground's normal is ignored).
    pub walk: DVec3,
    /// Jump, if standing on something (swim up, in water).
    pub jump: bool,
    /// The thrusters' push asked for (G1.2c), in the physics world's frame, as a fraction of
    /// the most they push (its length at most 1).
    pub thrust: DVec3,
    /// Stopping (G1.10): no walk asked, but one was within the last second: the legs brake at
    /// their most (a body pushed while standing is not braked so).
    pub stopping: bool,
    /// Where the hands mean what they hold (G2.10), if the player steers it; none: as they
    /// hold it by themselves (a script's, a tool by the side).
    pub hold: Option<Hold>,
    /// The way the player's body faces (world), told only while its hands hold something by
    /// themselves (else zero): a tool hangs at that body's side (ADR-0140).
    pub facing: DVec3,
}

/// Where the hands mean what they hold, as the player steers it with the view, the wheel and
/// its turning keys (`creeer_server`'s `holding.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// Where the thing held is meant (its node's centre), from the avatar's centre (world
    /// frame, m): the server holds it at its grip.
    pub offset: DVec3,
    /// Its turn as meant (world).
    pub turn: DQuat,
    /// Held still where it is (H): the view and the other hand free.
    pub steady: bool,
    /// Being put down: with no more force than that takes, whatever is in its way (ADR-0149).
    pub lays: bool,
}

/// From a client to the server.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientMessage {
    /// The first message: the protocol it speaks ([`crate::PROTOCOL_VERSION`]), the
    /// player's name and its data.
    Hello {
        protocol: u32,
        name: String,
        /// The hash of its data packs (`creeer_data::Data::hash`): it must be the server's.
        content: u64,
    },
    /// The latest inputs (the last few, newest last) and the newest snapshot received.
    Inputs {
        /// The newest snapshot's tick the client has (0: none yet).
        ack: u32,
        /// The inputs, oldest first.
        inputs: Vec<AvatarInput>,
    },
    /// A command.
    Command(Command),
    /// Send the server's profile (once a second), or stop (F7.6).
    Profile(bool),
}

pub(crate) fn text(w: &mut Writer, s: &str) {
    w.bytes_with_length(s.as_bytes());
}

pub(crate) fn read_text(r: &mut Reader<'_>) -> Result<String, DecodeError> {
    let bytes = r.bytes_with_length()?;
    String::from_utf8(bytes.to_vec()).map_err(|_| r.error("text not UTF-8"))
}

impl Encode for ClientMessage {
    fn encode(&self, w: &mut Writer) {
        match self {
            Self::Hello {
                protocol,
                name,
                content,
            } => {
                w.u8(0);
                w.u32(*protocol);
                text(w, name);
                w.u64(*content);
            }
            Self::Inputs { ack, inputs } => {
                w.u8(1);
                w.varint(u64::from(*ack));
                write_inputs(w, inputs);
            }
            Self::Command(command) => {
                w.u8(2);
                w.put(command);
            }
            Self::Profile(on) => {
                w.u8(3);
                w.u8(u8::from(*on));
            }
        }
    }
}

impl Decode for ClientMessage {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => Self::Hello {
                protocol: r.u32()?,
                name: read_text(r)?,
                content: r.u64()?,
            },
            1 => Self::Inputs {
                ack: u32::try_from(r.varint()?).map_err(|_| r.error("tick"))?,
                inputs: read_inputs(r)?,
            },
            2 => Self::Command(r.get()?),
            3 => Self::Profile(match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(r.error("not a flag")),
            }),
            _ => return Err(r.error("unknown client message")),
        })
    }
}

/// A message as bytes.
pub fn to_bytes<T: Encode>(message: &T) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(message);
    w.finish()
}

/// A message from bytes.
///
/// # Errors
/// If the bytes are not one whole message.
pub fn from_bytes<T: Decode>(bytes: &[u8]) -> Result<T, DecodeError> {
    let mut r = Reader::new(bytes);
    let message = r.get()?;
    r.end()?;
    Ok(message)
}

mod blow;
mod command;
mod command_pattern;
mod command_stance;
mod inputs;
pub use command::{Command, Target};
pub use command_pattern::PatternPrint;
pub use command_stance::StanceView;
mod flying;
mod inventory;
pub use flying::{Burst, Pouring};
mod knock;
mod laid;
mod marks;
mod stroke;
pub use knock::Knock;
pub use laid::{Heat, Hollow, ItemLook, Jaws, Laid, Part, SwingParams};
pub use marks::Marks;
pub use stroke::{Bit, DrawnEdge, Stroke};
mod mech;
pub use mech::{MechBeltView, MechCommand, MechNetState, MechPartView, MechPitmanView, MechSpec};
pub(crate) mod plastic;
pub(crate) mod profile;
mod server;
mod server_types;
mod trees;
pub use plastic::MemberBox;
pub use profile::ProfileReport;
pub use server::{
    Age, Inventory, ItemView, MachineView, Plastic, RefusalKind, ServerMessage, StoreView,
    StruckMember,
};
pub use trees::TreeCut;

#[cfg(test)]
mod carried_tests;
#[cfg(test)]
mod items_tests;
#[cfg(test)]
mod tests;

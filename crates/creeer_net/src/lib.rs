//! Network protocol, replication and interest management (F5, ADR-0008).
//!
//! The server owns the world; clients are told what is near them ([`interest`]) as snapshots
//! of quantised states ([`quant`], [`snapshot`]) and draw it a little in the past between
//! them ([`interp`]); the player's own avatar is predicted and reconciled ([`predict`]).
//! Everything else that must arrive goes reliably ([`message`]). The messages travel over
//! renet's channels ([`channel`]): in process for a singleplayer game, over UDP
//! ([`udp`]) for a dedicated server, or through a simulated link with latency and loss
//! ([`link`]) in tests.

pub mod channel;
pub mod entity;
mod entity_codec;
pub mod interest;
pub mod interp;
pub mod link;
pub mod message;
pub mod predict;
pub mod quant;
pub mod snapshot;
pub mod udp;

pub use renet;

/// The protocol's version: a client and server speak only if theirs are equal.
/// (44 on g3: struck-member blows and typed refusals. 45, W3-4 on merge:
/// `Command::Wield` becomes `HandTool`, `Kind::Character` drops its catalogue
/// `wields` index, and a drawn `Part` carries its mass. 46, W3-7: `Kind::Tree`
/// and its `TreePart` payload are deleted; a felled tree's stem and branches
/// replicate as ordinary `Kind::Solid` entities. 47, W3-7 foliage: a branch solid
/// carries its tree's seed so the client hangs its foliage in its own material.)
pub const PROTOCOL_VERSION: u32 = 47;

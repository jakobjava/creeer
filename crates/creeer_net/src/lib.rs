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
/// `wields` index, and a drawn `Part` carries its mass. 46, fix-aim 2026-12-11:
/// `Command::StrikeTree` carries the aimed point and look direction, locked with
/// the swing like `Strike`'s target. 47, W3-7: `Kind::Tree` and its `TreePart`
/// payload are deleted; a felled tree's stem and branches replicate as ordinary
/// `Kind::Solid` entities. 48, W3-7 foliage (merged numbering): a branch solid
/// carries its tree's seed so the client hangs its foliage in its own material.
/// 49, W3-7 compound crowns: a felled crown is one compound body, so a
/// `Kind::Solid` may carry its other bonded pieces (shapes and local poses).)
pub const PROTOCOL_VERSION: u32 = 49;

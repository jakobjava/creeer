//! A row's kit parts by name (ADR-0027 addendum): haft, head and binding as
//! kit piece names, the row data that hands a creative key a tool as a player
//! makes it — assembled through the one `bind_split` path, no tool named in
//! code (LAWS 7).

use serde::Deserialize;

/// The kit pieces a row's creative key hands as a player-made tool, by
/// name: haft, head, binding (row data, LAWS 7 — no tool name in code).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct KitMade {
    pub haft: String,
    pub head: String,
    pub binding: String,
}

//! Which channel a mech-state update rides (mech #13): full state streams unreliable
//! while machines exist (losses self-heal next tick), but the one-shot transition to
//! empty rides reliable, or a dropped packet leaves a ghost machine forever.

/// How far a client sees (m).
pub const VIEW: f64 = 600.0;
/// What it has leaves its view only this much farther out.
pub const LEAVE: f64 = 1.1;
/// Edits per message (each at most 59 bytes: a message under 1 kB).
pub const EDITS_PER_MESSAGE: usize = 16;
/// Commands a client may give a second, and at once.
pub const COMMANDS_PER_SECOND: f64 = 5.0;
/// See [`COMMANDS_PER_SECOND`].
pub const COMMAND_BURST: f64 = 10.0;

/// Which channel a mech-state update rides this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MechSend {
    /// Nothing to say (empty world, and this client already has that revision).
    Skip,
    /// The world has machines: full state every tick, unreliable (a loss self-heals).
    Unreliable,
    /// The world just went empty at a new revision: sent once, reliably.
    Reliable,
}

/// Decides the mech-state send for one tick: `sent_rev` is the revision this client
/// was last sent, `rev` the world's current one.
pub(super) fn mech_send(active: bool, sent_rev: u64, rev: u64) -> MechSend {
    if active {
        MechSend::Unreliable
    } else if sent_rev != rev {
        MechSend::Reliable
    } else {
        MechSend::Skip
    }
}

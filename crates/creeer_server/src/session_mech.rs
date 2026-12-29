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
/// Parts of a stroke a client may tell a second, and at once: the hand's motion while it works,
/// told as it goes, no more often than the world steps. (Counted as commands, 5 a second, most
/// of every stroke was refused, and the work came out in random bits: the user, 2026-12-23.)
const STROKES_PER_SECOND: f64 = 60.0;
const STROKE_BURST: f64 = 30.0;

/// What a client may still ask for now.
#[derive(Debug)]
pub struct Allowance {
    commands: f64,
    strokes: f64,
}

impl Default for Allowance {
    fn default() -> Self {
        Self {
            commands: COMMAND_BURST,
            strokes: STROKE_BURST,
        }
    }
}

impl Allowance {
    /// Whether `command` may be given now (and counts it).
    pub fn take(&mut self, command: &creeer_net::message::Command) -> bool {
        use creeer_net::message::Command;
        let left = match command {
            Command::Stroke(_) | Command::DragAim { .. } => &mut self.strokes,
            _ => &mut self.commands,
        };
        let may = *left >= 1.0;
        if may {
            *left -= 1.0;
        }
        may
    }

    /// `seconds` have passed.
    pub fn refill(&mut self, seconds: f64) {
        self.commands = (self.commands + COMMANDS_PER_SECOND * seconds).min(COMMAND_BURST);
        self.strokes = (self.strokes + STROKES_PER_SECOND * seconds).min(STROKE_BURST);
    }
}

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

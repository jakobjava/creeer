//! A script's saved state and its tick-skip flag (`script.rs` runs it; this half keeps it):
//! `memory` as a save keeps it — refusing graphs a save cannot keep (m2, `persist.rs`) —
//! and whether the network tick ceiling skipped it last tick (m7).

use crate::persist;
use crate::script::Script;
use mlua::Value;
use std::sync::PoisonError;

impl Script {
    /// Whether the network's tick instruction ceiling skipped this script last tick (m7):
    /// it did not run, kept its previous outputs, and is not halted for that alone.
    pub fn skipped_last_tick(&self) -> bool {
        self.skipped
    }

    pub(crate) fn set_skipped_last_tick(&mut self, skipped: bool) {
        self.skipped = skipped;
    }

    /// Its `memory` table as a save keeps it (or why it cannot be kept, naming the feature),
    /// and its random generator's state.
    pub(crate) fn saved(&self) -> (Result<Vec<u8>, String>, [u64; 4]) {
        // Writing walks the tables through Lua's own `pairs`/`getmetatable`, which is host
        // save-time work bounded by the memory table's size — not tick work — so it must not
        // inherit the last tick's (possibly exhausted) charge. The next tick recharges anyway.
        self.charge(u64::MAX);
        let memory = self
            .lua
            .globals()
            .get::<Value>("memory")
            .map(|m| persist::write(&self.lua, &m))
            .unwrap_or_else(|e| Err(format!("memory: cannot read the script's memory ({e})")));
        let rng = *self.rng.lock().unwrap_or_else(PoisonError::into_inner);
        (memory, rng)
    }

    /// Starts it again from its source, its `memory` kept (after an edit, or a stop). Memory
    /// a save cannot keep (m2) does not carry over silently: the new script is stopped with
    /// the reason, its top level never run.
    #[must_use]
    pub fn restarted(&self, source: &str) -> Self {
        let (memory, rng) = self.saved();
        match memory {
            Ok(memory) => Self::with_memory(
                source,
                (self.inputs, self.outputs),
                self.limits,
                rng,
                &memory,
            ),
            Err(e) => {
                let mut script = Self::build(
                    source,
                    (self.inputs, self.outputs),
                    self.limits,
                    rng,
                    &[],
                    false,
                );
                script.halted = Some(format!("memory cannot be kept across a restart: {e}"));
                script
            }
        }
    }
}

//! A script's saved state and its tick-skip flag (`script.rs` runs it; this half keeps it):
//! `memory` as a save keeps it — refusing graphs a save cannot keep (m2, `persist.rs`) —
//! and whether the network tick ceiling skipped it last tick (m7).

use crate::persist;
use crate::script::Script;
use crate::signal::Signal;
use mlua::Value;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

impl Script {
    /// The first of the game's globals the script replaced with its own table, if any, as
    /// seen at a tick boundary (m6b; the hook check catches replacements mid-tick too).
    pub(crate) fn reassigned_global(&self) -> Option<&'static str> {
        let globals = self.lua.globals();
        for (name, held) in [
            ("input", &self.input),
            ("output", &self.output),
            ("memory", &self.memory),
        ] {
            match globals.get::<Value>(name) {
                Ok(Value::Table(t)) if t.to_pointer() == held.to_pointer() => {}
                _ => return Some(name),
            }
        }
        None
    }

    /// The first global the instruction hook caught replaced mid-run (m6b round 1), if any.
    pub(crate) fn detached_global(&self) -> Option<&'static str> {
        match self.detached.load(Ordering::Relaxed) {
            1 => Some("input"),
            2 => Some("output"),
            3 => Some("memory"),
            _ => None,
        }
    }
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
            .map(|m| persist::write(&self.getmetatable, &m))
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

    /// Writes this tick's inputs into the game's `input` table.
    pub(crate) fn pass_inputs(&self, inputs: &[Signal]) -> mlua::Result<()> {
        for k in 0..self.inputs {
            let value = match inputs.get(k).copied().unwrap_or_default() {
                Signal::Bool(b) => Value::Boolean(b),
                Signal::Number(x) => Value::Number(x),
            };
            self.input.raw_set(k + 1, value)?;
        }
        Ok(())
    }
}

/// A stop's reason: Lua's message, without the traceback.
pub(crate) fn stop_reason(e: &mlua::Error) -> String {
    let text = e.to_string();
    text.lines().next().unwrap_or("stopped").to_owned()
}

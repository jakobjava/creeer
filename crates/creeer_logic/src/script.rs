//! A Lua microcontroller: a script with numbered inputs and outputs, run once per tick within
//! a budget of instructions and memory (`sandbox.rs` for what it may use).
//!
//! The script defines `function tick(dt)`; each tick it reads `input[1..n]` (numbers or
//! booleans) and sets `output[1..m]` (an output it leaves alone keeps its value). The table
//! `memory` is what a save keeps: on loading, the script runs again from its source with
//! `memory` as it was saved (a Lua state's own insides cannot be saved portably).

use crate::bulk;
use crate::persist;
use crate::sandbox;
use crate::signal::Signal;
use mlua::chunk::ChunkMode;
use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, Table, Value, VmState};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Instructions between checks of the budget.
const STRIDE: u32 = 100;
/// The budget of a script's first run (its definitions), in ticks' budgets.
const START: u64 = 100;
/// The largest instruction budget a save may claim (a hundred times the default): a saved
/// limit above this is refused at load (`save.rs`), so a corrupt save cannot make its budget
/// effectively unlimited through the saturating start budget below.
pub(crate) const MAX_INSTRUCTIONS: u64 = 1_000_000;
/// The largest pin count a save may claim, per side: passing that many inputs to a script
/// must stay a bounded loop, never a RAM-eating one.
pub(crate) const MAX_PINS: usize = 1024;
/// The largest memory limit a save may claim, in bytes. Zero is refused outright: mlua reads
/// it as "no limit", and an unlimited script is exactly what the budget exists to prevent.
pub(crate) const MAX_MEMORY: usize = 16 * 1024 * 1024;

/// What a script may use each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Lua instructions a tick (counted in strides of 100).
    pub instructions: u64,
    /// Bytes of memory in all.
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            instructions: 10_000,
            memory: 256 * 1024,
        }
    }
}

/// A running (or stopped) microcontroller. Its fields are crate-visible so its save/restart
/// and tick-skip halves can live in `script_state.rs` (`script.rs` is capped at 400 lines).
pub struct Script {
    pub(crate) lua: Lua,
    pub(crate) source: String,
    pub(crate) inputs: usize,
    pub(crate) outputs: usize,
    pub(crate) limits: Limits,
    /// Instructions run this tick, and its budget.
    pub(crate) used: Arc<AtomicU64>,
    pub(crate) budget: Arc<AtomicU64>,
    pub(crate) stopped: Arc<AtomicBool>,
    pub(crate) rng: Arc<Mutex<[u64; 4]>>,
    pub(crate) log: Arc<Mutex<Vec<String>>>,
    pub(crate) tick: Option<Function>,
    pub(crate) input: Table,
    pub(crate) output: Table,
    /// The `memory` table handed to the script (its identity is checked, m6b).
    pub(crate) memory: Table,
    /// Lua's builtin `getmetatable`, captured before any script code runs (round 1): the
    /// metatable test in `persist.rs` uses this handle, never the script-visible global.
    pub(crate) getmetatable: Function,
    /// Code of the first game global a hook check caught replaced mid-run (m6b round 1):
    /// 0 none, 1 input, 2 output, 3 memory.
    pub(crate) detached: Arc<AtomicU64>,
    /// Whether the network's tick ceiling skipped this script last tick (m7).
    pub(crate) skipped: bool,
    /// Why it stopped, if it did.
    pub(crate) halted: Option<String>,
}

impl std::fmt::Debug for Script {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Script")
            .field("inputs", &self.inputs)
            .field("outputs", &self.outputs)
            .field("halted", &self.halted)
            .finish_non_exhaustive()
    }
}

impl Script {
    /// A script from `source` with `inputs` and `outputs`, its random numbers seeded by `seed`.
    /// One that does not compile or run is made stopped, with the reason.
    ///
    /// # Panics
    /// If Lua cannot be started at all (out of the process's memory).
    pub fn new(source: &str, inputs: usize, outputs: usize, limits: Limits, seed: u64) -> Self {
        Self::with_memory(
            source,
            (inputs, outputs),
            limits,
            sandbox::seeded(seed),
            &[],
        )
    }

    /// As [`Self::new`], with the random generator's state `rng` and its `memory` as saved
    /// (`persist.rs`).
    pub(crate) fn with_memory(
        source: &str,
        (inputs, outputs): (usize, usize),
        limits: Limits,
        rng: [u64; 4],
        memory: &[u8],
    ) -> Self {
        Self::build(source, (inputs, outputs), limits, rng, memory, true)
    }

    /// Builds the Lua state and its tables; with `execute`, runs the top level, without it
    /// (a halted script from a save, m6c) only restores `memory` and the sandbox, so the
    /// script's top level cannot run a second time.
    pub(crate) fn build(
        source: &str,
        (inputs, outputs): (usize, usize),
        limits: Limits,
        rng: [u64; 4],
        memory: &[u8],
        execute: bool,
    ) -> Self {
        let libs = StdLib::COROUTINE | StdLib::TABLE | StdLib::STRING | StdLib::UTF8 | StdLib::MATH;
        let lua = Lua::new_with(libs, LuaOptions::default()).expect("Lua starts");
        // Captured before the sandbox or any script code runs: a script replacing the
        // `getmetatable` global cannot reach this handle (round 1, as the prelude does).
        let getmetatable: Function = lua
            .globals()
            .get("getmetatable")
            .expect("the builtin getmetatable");
        let (used, budget) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let stopped = Arc::new(AtomicBool::new(false));
        let (rng, log) = (Arc::new(Mutex::new(rng)), Arc::new(Mutex::new(Vec::new())));
        let table = |lua: &Lua| lua.create_table().expect("a table");
        let mut script = Self {
            input: table(&lua),
            output: table(&lua),
            memory: table(&lua),
            lua,
            getmetatable,
            detached: Arc::new(AtomicU64::new(0)),
            source: source.to_owned(),
            inputs,
            outputs,
            limits,
            used,
            budget,
            stopped,
            rng,
            log,
            tick: None,
            skipped: false,
            halted: None,
        };
        if execute {
            if let Err(e) = script.start(memory) {
                script.halted = Some(e.to_string());
            }
        } else if let Err(e) = script.prepare(memory) {
            script.halted = Some(e.to_string());
        }
        script
    }

    /// A script as a save held it (`save.rs`): started again from its source with its `memory`,
    /// or stopped as it was — a stopped one without re-executing its top level (m6c).
    pub(crate) fn loaded(
        source: &str,
        pins: (usize, usize),
        limits: Limits,
        rng: [u64; 4],
        memory: &[u8],
        halted: Option<String>,
    ) -> Self {
        match halted {
            Some(reason) => {
                let mut script = Self::build(source, pins, limits, rng, memory, false);
                script.halted = Some(reason);
                script
            }
            None => Self::with_memory(source, pins, limits, rng, memory),
        }
    }

    /// Installs the sandbox and the game's three tables (with `memory` restored), ready to run.
    fn prepare(&mut self, memory: &[u8]) -> mlua::Result<()> {
        sandbox::install(
            &self.lua,
            Arc::clone(&self.stopped),
            Arc::clone(&self.log),
            Arc::clone(&self.rng),
            &bulk::Budget {
                used: Arc::clone(&self.used),
                budget: Arc::clone(&self.budget),
                stopped: Arc::clone(&self.stopped),
            },
        )?;
        let globals = self.lua.globals();
        globals.set("input", &self.input)?;
        globals.set("output", &self.output)?;
        let memory = persist::read(&self.lua, memory)?;
        globals.set("memory", &memory)?;
        self.memory = memory;
        self.lua.set_memory_limit(self.limits.memory)?;
        Ok(())
    }

    fn start(&mut self, memory: &[u8]) -> mlua::Result<()> {
        self.prepare(memory)?;
        let globals = self.lua.globals();
        let (used, budget, stopped) = (
            Arc::clone(&self.used),
            Arc::clone(&self.budget),
            Arc::clone(&self.stopped),
        );
        // The hook piggyback (m6b round 1): at the budget stride's cadence — every STRIDE
        // instructions, no extra walk — it also checks the three game globals still refer
        // to the captured tables, faulting the run mid-tick if one was replaced (even if
        // the script restores it before returning, and even if pcall catches the error:
        // the detached code survives the catch and `run` faults on it).
        let held = [
            ("input", self.input.to_pointer() as usize),
            ("output", self.output.to_pointer() as usize),
            ("memory", self.memory.to_pointer() as usize),
        ];
        let detached = Arc::clone(&self.detached);
        self.lua.set_global_hook(
            HookTriggers::new().every_nth_instruction(STRIDE),
            move |lua, _| {
                for (i, (name, ptr)) in held.iter().enumerate() {
                    let same = matches!(
                        lua.globals().get::<Value>(*name),
                        Ok(Value::Table(t)) if t.to_pointer() as usize == *ptr
                    );
                    if !same {
                        let code = u64::try_from(i + 1).unwrap_or(u64::MAX);
                        let _ = detached.compare_exchange(
                            0,
                            code,
                            Ordering::Relaxed,
                            Ordering::Relaxed,
                        );
                        return Err(mlua::Error::runtime(format!(
                            "script reassigned global `{name}`; input, output and memory \
                             are the game's tables"
                        )));
                    }
                }
                let now = used.fetch_add(u64::from(STRIDE), Ordering::Relaxed) + u64::from(STRIDE);
                if now > budget.load(Ordering::Relaxed) {
                    stopped.store(true, Ordering::Relaxed);
                    return Err(mlua::Error::runtime("out of its instruction budget"));
                }
                Ok(VmState::Continue)
            },
        )?;
        // A budget below one hook stride cannot be enforced at that granularity (m6d): it
        // does no work at all, at start or in a tick. Zero means zero.
        if self.limits.instructions < u64::from(STRIDE) {
            return Err(mlua::Error::runtime("out of its instruction budget"));
        }
        // The start budget is capped as well as the tick budget: an uncapped saturating
        // multiply would turn a huge limit into "runs forever at load".
        self.charge(
            self.limits
                .instructions
                .min(MAX_INSTRUCTIONS)
                .saturating_mul(START),
        );
        self.lua
            .load(self.source.as_str())
            .set_name("=controller")
            .set_mode(ChunkMode::Text)
            .exec()?;
        match globals.get::<Value>("tick")? {
            Value::Function(f) => self.tick = Some(f),
            _ => {
                return Err(mlua::Error::runtime(
                    "the script defines no function tick(dt)",
                ));
            }
        }
        if let Some(name) = self.detached_global().or_else(|| self.reassigned_global()) {
            return Err(mlua::Error::runtime(format!(
                "script reassigned global `{name}`; input, output and memory are the game's tables"
            )));
        }
        Ok(())
    }

    /// A new budget of `instructions`, with the stopped flag cleared (m6c): a fresh charge
    /// is a fresh start, never still paying for the last run's overrun.
    pub(crate) fn charge(&self, instructions: u64) {
        self.used.store(0, Ordering::Relaxed);
        self.budget.store(instructions, Ordering::Relaxed);
        self.stopped.store(false, Ordering::Relaxed);
        self.detached.store(0, Ordering::Relaxed);
    }

    /// Runs one tick of `dt` seconds on `inputs`: each output as the script left it (`None`
    /// where it left it unset). A stopped script sets nothing.
    pub fn run(&mut self, inputs: &[Signal], dt: f64) -> Vec<Option<Signal>> {
        let none = vec![None; self.outputs];
        let Some(tick) = self.tick.clone().filter(|_| self.halted.is_none()) else {
            return none;
        };
        if self.limits.instructions < u64::from(STRIDE) {
            self.halted = Some("out of its instruction budget".to_owned());
            return none;
        }
        self.skipped = false;
        self.charge(self.limits.instructions);
        let result = self.pass_inputs(inputs).and_then(|()| tick.call::<()>(dt));
        // A hook-caught replacement (round 1) faults the tick even if pcall caught the
        // hook's error and the script restored the global before returning.
        if let Some(name) = self.detached_global() {
            self.halted = Some(format!(
                "script reassigned global `{name}`; input, output and memory are the game's tables"
            ));
            return none;
        }
        if let Err(e) = result {
            self.halted = Some(crate::script_state::stop_reason(&e));
            return none;
        }
        if let Some(name) = self.reassigned_global() {
            self.halted = Some(format!(
                "script reassigned global `{name}`; input, output and memory are the game's tables"
            ));
            return none;
        }
        let mut set = Vec::with_capacity(self.outputs);
        for k in 1..=self.outputs {
            match self.output.raw_get::<Value>(k) {
                Ok(Value::Boolean(b)) => set.push(Some(Signal::Bool(b))),
                Ok(Value::Integer(i)) => {
                    #[allow(clippy::cast_precision_loss)] // Lua's integers as the game's numbers
                    set.push(Some(Signal::Number(i as f64)));
                }
                Ok(Value::Number(x)) => set.push(Some(Signal::Number(x))),
                Ok(Value::Nil) => set.push(None),
                Ok(other) => {
                    self.halted = Some(format!(
                        "output[{k}] is a {}, not a number or boolean",
                        persist::type_name(&other)
                    ));
                    return none;
                }
                Err(_) => set.push(None),
            }
        }
        set
    }

    /// Why it stopped, if it did.
    pub fn halted(&self) -> Option<&str> {
        self.halted.as_deref()
    }

    /// What it printed, the last lines.
    pub fn log(&self) -> Vec<String> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Its source.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Its inputs and outputs.
    pub fn pins(&self) -> (usize, usize) {
        (self.inputs, self.outputs)
    }

    /// Its limits.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// The bytes of memory it uses.
    pub fn memory_used(&self) -> usize {
        self.lua.used_memory()
    }
}

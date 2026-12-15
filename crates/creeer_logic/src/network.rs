//! A logic network: blocks wired output to input, evaluated once per tick (`order.rs`).

use crate::block::{Kind, State};
use crate::run::Compiled;
use crate::script::Script;
use crate::signal::Signal;

/// A block of a network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub usize);

/// An output of a block: the block and which of its outputs (0 but for scripts).
pub type Pin = (BlockId, usize);

/// One block: what it is, where its inputs come from, its state, where its outputs are kept.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub kind: Kind,
    pub inputs: Vec<Option<Pin>>,
    pub state: State,
    /// Its first output's index in `values`.
    pub first: usize,
}

/// The most inputs [`Network::wire`] accepts on one block (m3). Shipped callers wire at
/// most input 2 (a gate chain's third input, a script's second pin; probed in the sim
/// powerhouse, the client panel and the tools bench), and a script's pins are already
/// capped at 1024 per side on load (`script.rs`): the same cap for every block keeps a
/// stray huge index — `usize::MAX` above all — from overflowing `input + 1` or allocating
/// an unbounded input list, while leaving every shipped shape far inside the bound.
pub(crate) const MAX_WIRE_INPUT: usize = 1024;

/// The default tick-total instruction ceiling for a network's scripts (m7): the bench
/// envelope — 100 scripts at 1,200 instructions each (`creeer_tools` logic bench) — as a
/// stated engineering bound, not a measurement. One shipped powerhouse or panel script is
/// far under it; a network that needs more raises it with
/// [`Network::set_tick_instruction_budget`].
pub(crate) const DEFAULT_TICK_INSTRUCTION_BUDGET: u64 = 120_000;

/// A network of logic blocks and microcontrollers.
#[derive(Debug)]
pub struct Network {
    pub(crate) blocks: Vec<Block>,
    pub(crate) scripts: Vec<Script>,
    /// Every output's value, block by block.
    pub(crate) values: Vec<Signal>,
    /// The network compiled (`run.rs`): while it is, its parts hold the values, states and
    /// scripts; any change hands them back first.
    pub(crate) compiled: Option<Compiled>,
    /// The tick-total instruction ceiling for its scripts (m7); not saved.
    pub(crate) tick_budget: u64,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            scripts: Vec::new(),
            values: Vec::new(),
            compiled: None,
            tick_budget: DEFAULT_TICK_INSTRUCTION_BUDGET,
        }
    }
}

impl Network {
    /// An empty network.
    pub fn new() -> Self {
        Self::default()
    }

    /// The tick-total instruction ceiling across all this network's scripts (m7).
    pub fn tick_instruction_budget(&self) -> u64 {
        self.tick_budget
    }

    /// Sets that ceiling. Scripts are admitted to a tick in script order, each reserving
    /// its whole per-script instruction limit against the ceiling; a script that no longer
    /// fits does not run that tick (its outputs keep their previous values, and
    /// [`Script::skipped_last_tick`] / [`Self::skipped_scripts`] say so — a skip is not a
    /// halt). Zero admits nothing. The default is 100 scripts × 1,200 instructions.
    pub fn set_tick_instruction_budget(&mut self, budget: u64) {
        self.tick_budget = budget;
    }

    /// The script blocks the tick ceiling skipped on the last tick (m7).
    pub fn skipped_scripts(&self) -> Vec<BlockId> {
        self.blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b.kind {
                Kind::Script(s) if self.script_of(s).skipped_last_tick() => Some(BlockId(i)),
                _ => None,
            })
            .collect()
    }

    /// The delayed (cycle-closing) edges of the plan (`order.rs`, m5): each as
    /// `(from pin, to pin)` where the wired input reads the tick before's value because
    /// its source is the block itself or runs later in the tick's order. Read-only; an
    /// acyclic network reports none. A self-wired `Not` reports its own edge.
    pub fn delayed_edges(&self) -> Vec<(Pin, Pin)> {
        let sources: Vec<Vec<Option<usize>>> = self
            .blocks
            .iter()
            .map(|b| b.inputs.iter().map(|pin| pin.map(|(s, _)| s.0)).collect())
            .collect();
        let plan = crate::order::plan(&sources);
        let mut edges = Vec::new();
        for (to, block) in self.blocks.iter().enumerate() {
            for (input, pin) in block.inputs.iter().enumerate() {
                if plan.delayed[to][input]
                    && let Some(from) = pin
                {
                    edges.push((*from, (BlockId(to), input)));
                }
            }
        }
        edges
    }

    /// How many outputs block `block` has (1 but for a script's pins).
    fn outputs_of(&self, block: BlockId) -> usize {
        match self.blocks[block.0].kind {
            Kind::Script(i) => self.script_of(i).pins().1,
            _ => 1,
        }
    }

    /// Adds a block of `kind` (a script with [`Self::add_script`]).
    ///
    /// # Panics
    /// For [`Kind::Script`].
    pub fn add(&mut self, kind: Kind) -> BlockId {
        assert!(!matches!(kind, Kind::Script(_)), "scripts with add_script");
        self.decompile();
        self.push(kind, 1)
    }

    /// Adds a microcontroller running `script`.
    pub fn add_script(&mut self, script: Script) -> BlockId {
        self.decompile();
        let (_, outputs) = script.pins();
        self.scripts.push(script);
        self.push(Kind::Script(self.scripts.len() - 1), outputs)
    }

    fn push(&mut self, kind: Kind, outputs: usize) -> BlockId {
        let first = self.values.len();
        let initial = match kind {
            Kind::Constant(s) => s,
            _ => Signal::default(),
        };
        self.values.extend(std::iter::repeat_n(initial, outputs));
        self.blocks.push(Block {
            kind,
            inputs: Vec::new(),
            state: State::default(),
            first,
        });
        self.compiled = None;
        BlockId(self.blocks.len() - 1)
    }

    /// Wires output `from` to input `input` of block `to` (replacing what was wired there).
    ///
    /// # Panics
    /// Naming the offending pin or block (m3), if `to` or `from`'s block does not exist, if
    /// `from`'s output is beyond that block's outputs (it would silently alias the next
    /// block's output), if `input` is at or past [`MAX_WIRE_INPUT`], or if `to` is a script
    /// and `input` is past its input pins. Validation is at this boundary, never at tick
    /// time, and it runs before anything is resized.
    pub fn wire(&mut self, from: Pin, to: BlockId, input: usize) {
        self.decompile();
        if self.blocks.get(to.0).is_none() {
            panic!(
                "wire: block {} does not exist (the network has {} blocks)",
                to.0,
                self.blocks.len()
            );
        }
        if self.blocks.get(from.0.0).is_none() {
            panic!(
                "wire: pin (block {}, output {}) does not exist: block {} is out of range \
                 (the network has {} blocks)",
                from.0.0,
                from.1,
                from.0.0,
                self.blocks.len()
            );
        }
        let outputs = self.outputs_of(from.0);
        if from.1 >= outputs {
            panic!(
                "wire: pin (block {}, output {}) does not exist: block {} has {} output(s)",
                from.0.0, from.1, from.0.0, outputs
            );
        }
        if input >= MAX_WIRE_INPUT {
            panic!(
                "wire: input {} of block {} is out of range (at most {} inputs a block)",
                input, to.0, MAX_WIRE_INPUT
            );
        }
        if let Kind::Script(i) = self.blocks[to.0].kind {
            let pins = self.scripts[i].pins().0;
            if input >= pins {
                panic!(
                    "wire: input {} of block {} is out of range: the script has {} input(s)",
                    input, to.0, pins
                );
            }
        }
        let inputs = &mut self.blocks[to.0].inputs;
        if inputs.len() <= input {
            inputs.resize(input + 1, None);
        }
        inputs[input] = Some(from);
        self.compiled = None;
    }

    /// Sets a sensor's reading for the next tick.
    ///
    /// # Panics
    /// Naming the block (m3), if it does not exist or is not a sensor.
    pub fn set_sensor(&mut self, sensor: BlockId, value: impl Into<Signal>) {
        match self.blocks.get(sensor.0) {
            None => panic!(
                "set_sensor: block {} does not exist (the network has {} blocks)",
                sensor.0,
                self.blocks.len()
            ),
            Some(block) if block.kind != Kind::Sensor => {
                panic!("set_sensor: block {} is not a sensor", sensor.0);
            }
            Some(_) => {}
        }
        let value = value.into();
        match self.compiled.as_mut() {
            Some(c) => c.state_mut(sensor.0).held = value,
            None => self.blocks[sensor.0].state.held = value,
        }
    }

    /// The value of output `pin` as the last tick left it (an actuator's setting).
    ///
    /// # Panics
    /// Naming the pin (m3), if the block does not exist or the output is beyond its outputs.
    pub fn value(&self, (block, k): Pin) -> Signal {
        if self.blocks.get(block.0).is_none() {
            panic!(
                "value: pin (block {}, output {}) does not exist: block {} is out of range \
                 (the network has {} blocks)",
                block.0,
                k,
                block.0,
                self.blocks.len()
            );
        }
        let outputs = self.outputs_of(block);
        if k >= outputs {
            panic!(
                "value: pin (block {}, output {}) does not exist: block {} has {} output(s)",
                block.0, k, block.0, outputs
            );
        }
        self.value_of(self.blocks[block.0].first + k)
    }

    /// The script block `block` runs, if it is one.
    ///
    /// # Panics
    /// Naming the block, if it does not exist (m3).
    pub fn script(&self, block: BlockId) -> Option<&Script> {
        match self.blocks.get(block.0) {
            None => panic!(
                "script: block {} does not exist (the network has {} blocks)",
                block.0,
                self.blocks.len()
            ),
            Some(b) => match b.kind {
                Kind::Script(i) => Some(self.script_of(i)),
                _ => None,
            },
        }
    }

    /// Replaces the script of block `block` (same pins).
    ///
    /// # Panics
    /// If the block is no script, or the new one has other pins.
    pub fn replace_script(&mut self, block: BlockId, script: Script) {
        self.decompile();
        if self.blocks.get(block.0).is_none() {
            panic!(
                "replace_script: block {} does not exist (the network has {} blocks)",
                block.0,
                self.blocks.len()
            );
        }
        let Kind::Script(i) = self.blocks[block.0].kind else {
            panic!("block {} is no script", block.0);
        };
        assert_eq!(script.pins(), self.scripts[i].pins(), "the same pins");
        self.scripts[i] = script;
    }

    /// Each block's first output in `values` again, from the blocks' kinds and the scripts'
    /// output counts (`script_outputs`, from the save before any script is constructed);
    /// `None` where a wire comes from a missing output, the values do not fit, or the script
    /// references are not exactly one block each — every script referenced once, none twice,
    /// none orphaned (a damaged save).
    pub(crate) fn renumber_outputs(&mut self, script_outputs: &[usize]) -> Option<()> {
        let mut seen = vec![false; script_outputs.len()];
        let mut first = 0;
        let mut outputs = Vec::with_capacity(self.blocks.len());
        for b in &mut self.blocks {
            b.first = first;
            let n = match b.kind {
                Kind::Script(i) => {
                    let n = *script_outputs.get(i)?;
                    if seen[i] {
                        return None;
                    }
                    seen[i] = true;
                    n
                }
                _ => 1,
            };
            outputs.push(n);
            first += n;
        }
        if seen.iter().any(|&s| !s) {
            return None;
        }
        let wired = self.blocks.iter().flat_map(|b| b.inputs.iter().flatten());
        for &(s, k) in wired {
            if k >= *outputs.get(s.0)? {
                return None;
            }
        }
        (self.values.len() == first).then_some(())
    }

    /// Output `i`'s value, wherever it is kept.
    pub(crate) fn value_of(&self, i: usize) -> Signal {
        self.compiled
            .as_ref()
            .map_or(self.values[i], |c| c.value(i))
    }

    /// Block `b`'s state, wherever it is kept.
    pub(crate) fn state_of(&self, b: usize) -> State {
        self.compiled
            .as_ref()
            .map_or(self.blocks[b].state, |c| *c.state(b))
    }

    /// Script `i`, wherever it is kept.
    pub(crate) fn script_of(&self, i: usize) -> &Script {
        match &self.compiled {
            Some(c) => c.script(i),
            None => &self.scripts[i],
        }
    }

    /// How many scripts it has.
    pub(crate) fn script_count(&self) -> usize {
        self.compiled
            .as_ref()
            .map_or(self.scripts.len(), Compiled::scripts)
    }

    /// How many blocks it has.
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Whether it has no blocks.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

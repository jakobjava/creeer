//! A network as a save holds it: its blocks, their wiring and state, every output's value, and
//! its scripts by their source, limits, `memory` and random generator (`script.rs`: a script
//! starts again from its source on loading; one that had stopped stays stopped).

use crate::block::{Compare, Kind, Pid, State};
use crate::network::{Block, BlockId, Network};
use crate::persist;
use crate::script::{Limits, MAX_INSTRUCTIONS, MAX_MEMORY, MAX_PINS, Script};
use crate::signal::Signal;
use creeer_math::codec::{DecodeError, Reader, Writer};

const COMPARES: [Compare; 6] = [
    Compare::Greater,
    Compare::Less,
    Compare::AtLeast,
    Compare::AtMost,
    Compare::Equal,
    Compare::NotEqual,
];

fn write_kind(kind: Kind, w: &mut Writer) {
    let simple = |w: &mut Writer, tag: u8| w.u8(tag);
    match kind {
        Kind::Constant(s) => {
            w.u8(0);
            w.put(&s);
        }
        Kind::Sensor => simple(w, 1),
        Kind::Actuator => simple(w, 2),
        Kind::Not => simple(w, 3),
        Kind::And => simple(w, 4),
        Kind::Or => simple(w, 5),
        Kind::Xor => simple(w, 6),
        Kind::Nand => simple(w, 7),
        Kind::Nor => simple(w, 8),
        Kind::SrLatch => simple(w, 9),
        Kind::DFlipFlop => simple(w, 10),
        Kind::OnDelay(t) | Kind::OffDelay(t) | Kind::Pulse(t) => {
            w.u8(match kind {
                Kind::OnDelay(_) => 11,
                Kind::OffDelay(_) => 12,
                _ => 13,
            });
            w.f64(t);
        }
        Kind::Compare(op) => {
            w.u8(14);
            w.u8(u8::try_from(COMPARES.iter().position(|&c| c == op).unwrap_or(0)).unwrap_or(0));
        }
        Kind::Schmitt { low, high } => {
            w.u8(15);
            w.f64(low);
            w.f64(high);
        }
        Kind::Add => simple(w, 16),
        Kind::Sub => simple(w, 17),
        Kind::Mul => simple(w, 18),
        Kind::Div => simple(w, 19),
        Kind::Min => simple(w, 20),
        Kind::Max => simple(w, 21),
        Kind::Select => simple(w, 22),
        Kind::Pid(p) => {
            w.u8(23);
            for x in [p.kp, p.ki, p.kd, p.min, p.max] {
                w.f64(x);
            }
        }
        Kind::Script(i) => {
            w.u8(24);
            w.put(&i);
        }
    }
}

fn read_kind(r: &mut Reader<'_>) -> Result<Kind, DecodeError> {
    Ok(match r.u8()? {
        0 => Kind::Constant(r.get()?),
        1 => Kind::Sensor,
        2 => Kind::Actuator,
        3 => Kind::Not,
        4 => Kind::And,
        5 => Kind::Or,
        6 => Kind::Xor,
        7 => Kind::Nand,
        8 => Kind::Nor,
        9 => Kind::SrLatch,
        10 => Kind::DFlipFlop,
        11 => Kind::OnDelay(r.f64()?),
        12 => Kind::OffDelay(r.f64()?),
        13 => Kind::Pulse(r.f64()?),
        14 => Kind::Compare(
            *COMPARES
                .get(usize::from(r.u8()?))
                .ok_or_else(|| r.error("not a comparison"))?,
        ),
        15 => Kind::Schmitt {
            low: r.f64()?,
            high: r.f64()?,
        },
        16 => Kind::Add,
        17 => Kind::Sub,
        18 => Kind::Mul,
        19 => Kind::Div,
        20 => Kind::Min,
        21 => Kind::Max,
        22 => Kind::Select,
        23 => {
            // Finite gains and an ordered range: `Pid::step` clamps into [min, max], and no
            // writer that could emit a NaN, an infinity or min > max exists — refuse them here
            // rather than panicking (or NaN-poisoning) on the first tick.
            let pid = Pid {
                kp: r.finite()?,
                ki: r.finite()?,
                kd: r.finite()?,
                min: r.finite()?,
                max: r.finite()?,
            };
            if pid.min > pid.max {
                return Err(r.error("a PID's min is over its max"));
            }
            Kind::Pid(pid)
        }
        24 => Kind::Script(r.get()?),
        _ => return Err(r.error("not a block")),
    })
}

impl Network {
    /// The network as bytes, or why they cannot be written: a script whose `memory` a save
    /// cannot keep (m2 — aliased or cyclic tables, functions, metatables, tables past the
    /// depth cap) refuses here, at write, naming the feature. The flat subset every shipped
    /// script uses writes exactly what [`Self::to_bytes`] always wrote.
    pub fn try_to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut w = Writer::new();
        w.varint(self.blocks.len() as u64);
        for (i, b) in self.blocks.iter().enumerate() {
            let state = self.state_of(i);
            write_kind(b.kind, &mut w);
            w.varint(b.inputs.len() as u64);
            for pin in &b.inputs {
                w.put(&pin.map(|(s, _)| s.0));
                w.put(&pin.map(|(_, k)| k));
            }
            w.put(&state.held);
            w.put(&state.last);
            w.f64(state.time);
            w.f64(state.previous);
        }
        let values: Vec<Signal> = (0..self.values.len()).map(|i| self.value_of(i)).collect();
        w.put(&values);
        w.varint(self.script_count() as u64);
        for s in (0..self.script_count()).map(|i| self.script_of(i)) {
            let (memory, rng) = s.saved();
            let memory = memory?;
            let (inputs, outputs) = s.pins();
            w.put(&s.source().to_owned());
            w.put(&inputs);
            w.put(&outputs);
            w.u64(s.limits().instructions);
            w.put(&s.limits().memory);
            w.bytes_with_length(&memory);
            for x in rng {
                w.u64(x);
            }
            w.put(&s.halted().map(str::to_owned));
        }
        Ok(w.finish())
    }

    /// The network as bytes.
    ///
    /// # Panics
    /// If a script's `memory` cannot be kept in a save (m2), naming the refused feature —
    /// the loud refusal [`Self::try_to_bytes`] returns as an `Err` instead.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.try_to_bytes()
            .expect("a network whose scripts' memory can be kept in a save")
    }

    /// A network from bytes written by [`Self::to_bytes`].
    ///
    /// # Errors
    /// If the bytes are not a whole network.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(bytes);
        let mut net = Network::new();
        for _ in 0..r.count(4)? {
            let kind = read_kind(&mut r)?;
            let inputs = (0..r.count(2)?)
                .map(|_| {
                    let (s, k): (Option<usize>, Option<usize>) = (r.get()?, r.get()?);
                    Ok(s.zip(k).map(|(s, k)| (BlockId(s), k)))
                })
                .collect::<Result<Vec<_>, DecodeError>>()?;
            let state = State {
                held: r.get()?,
                last: r.get()?,
                time: r.f64()?,
                previous: r.f64()?,
            };
            net.blocks.push(Block {
                kind,
                inputs,
                state,
                // (Set below, from the blocks' kinds.)
                first: 0,
            });
        }
        net.values = r.get::<Vec<Signal>>()?;
        // Scripts are read and validated first, constructed last: constructing one runs its
        // top level, so nothing a save claims gets to execute (or allocate unboundedly) before
        // its pins, limits and memory are known sane and the wiring checks out.
        struct Saved {
            source: String,
            pins: (usize, usize),
            limits: Limits,
            memory: Vec<u8>,
            rng: [u64; 4],
            halted: Option<String>,
        }
        let mut saved: Vec<Saved> = Vec::new();
        for _ in 0..r.count(8)? {
            let source: String = r.get()?;
            let pins: (usize, usize) = (r.get()?, r.get()?);
            let limits = Limits {
                instructions: r.u64()?,
                memory: r.get()?,
            };
            let memory = r.bytes_with_length()?.to_vec();
            let rng = [r.u64()?, r.u64()?, r.u64()?, r.u64()?];
            let halted: Option<String> = r.get()?;
            if pins.0 > MAX_PINS || pins.1 > MAX_PINS {
                return Err(r.error("a script has too many pins"));
            }
            if limits.instructions > MAX_INSTRUCTIONS {
                return Err(r.error("a script's instruction limit is too large"));
            }
            if limits.memory == 0 || limits.memory > MAX_MEMORY {
                return Err(r.error("a script's memory limit is out of range"));
            }
            persist::check(&memory)?;
            saved.push(Saved {
                source,
                pins,
                limits,
                memory,
                rng,
                halted,
            });
        }
        let script_outputs: Vec<usize> = saved.iter().map(|s| s.pins.1).collect();
        net.renumber_outputs(&script_outputs)
            .ok_or_else(|| r.error("wiring or scripts do not match"))?;
        r.end()?;
        for s in saved {
            net.scripts.push(Script::loaded(
                &s.source, s.pins, s.limits, s.rng, &s.memory, s.halted,
            ));
        }
        Ok(net)
    }
}

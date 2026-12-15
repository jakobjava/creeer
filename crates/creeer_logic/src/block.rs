//! The blocks of a logic network: what each computes from its inputs, and the state it keeps
//! from tick to tick.

use crate::signal::Signal;

/// How a comparator compares its first input with its second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Greater,
    Less,
    AtLeast,
    AtMost,
    Equal,
    NotEqual,
}

/// A PID controller's gains and output range. Inputs: setpoint, measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pid {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub min: f64,
    pub max: f64,
}

/// What a block is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A fixed signal.
    Constant(Signal),
    /// A reading from any domain, set from outside before each tick (`Network::set_sensor`).
    Sensor,
    /// A setting for any domain: its input, read from outside after each tick.
    Actuator,
    Not,
    /// True when all its inputs are (any number of them).
    And,
    Or,
    /// True when an odd number of its inputs are.
    Xor,
    Nand,
    Nor,
    /// Set and reset; reset wins.
    SrLatch,
    /// Data and clock: takes the data on the clock's rising edge.
    DFlipFlop,
    /// True once its input has been true for this long (s).
    OnDelay(f64),
    /// True while its input is, and for this long after (s).
    OffDelay(f64),
    /// True for this long (s) from its input's rising edge.
    Pulse(f64),
    Compare(Compare),
    /// True above `high` until below `low`.
    Schmitt {
        low: f64,
        high: f64,
    },
    /// The sum of its inputs.
    Add,
    /// The first input less the second.
    Sub,
    /// The product of its inputs.
    Mul,
    /// The first input over the second (IEEE: a zero divisor gives ±∞ or NaN).
    Div,
    Min,
    Max,
    /// The second input if the first is true, else the third.
    Select,
    Pid(Pid),
    /// A Lua microcontroller (`Network::add_script`): its index among the scripts.
    Script(usize),
}

/// What a block keeps from tick to tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// The latch's, flip-flop's or Schmitt trigger's output; a sensor's reading.
    pub held: Signal,
    /// The last tick's input (edges: a flip-flop's clock, a pulse's trigger).
    pub last: bool,
    /// A timer's time (s); a PID controller's integral.
    pub time: f64,
    /// A PID controller's last measurement.
    pub previous: f64,
}

/// A block that keeps nothing from tick to tick: its output is its inputs' alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pure {
    Actuator,
    Not,
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Compare(Compare),
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Select,
}

impl Pure {
    /// Its output from `inputs`.
    pub(crate) fn evaluate(self, inputs: &[Signal]) -> Signal {
        let at = |k: usize| inputs.get(k).copied().unwrap_or_default();
        let truths = || inputs.iter().map(|s| s.truth());
        let numbers = || inputs.iter().map(|s| s.number());
        match self {
            Self::Actuator => at(0),
            Self::Not => Signal::Bool(!at(0).truth()),
            Self::And => Signal::Bool(truths().all(|t| t)),
            Self::Or => Signal::Bool(truths().any(|t| t)),
            Self::Xor => Signal::Bool(truths().filter(|&t| t).count() % 2 == 1),
            Self::Nand => Signal::Bool(!truths().all(|t| t)),
            Self::Nor => Signal::Bool(!truths().any(|t| t)),
            Self::Compare(op) => {
                let (a, b) = (at(0).number(), at(1).number());
                #[allow(clippy::float_cmp)] // a comparator compares exactly
                let result = match op {
                    Compare::Greater => a > b,
                    Compare::Less => a < b,
                    Compare::AtLeast => a >= b,
                    Compare::AtMost => a <= b,
                    Compare::Equal => a == b,
                    Compare::NotEqual => a != b,
                };
                Signal::Bool(result)
            }
            Self::Add => Signal::Number(numbers().sum()),
            Self::Sub => Signal::Number(at(0).number() - at(1).number()),
            Self::Mul => Signal::Number(numbers().product()),
            Self::Div => Signal::Number(at(0).number() / at(1).number()),
            // NaN propagates (m4): `f64::min`/`max` silently discard a NaN operand, which
            // would mask a broken sensor by behaving as if that input were absent. Any NaN
            // input makes the result NaN. The empty-input identities (+∞ / −∞, the fold
            // seeds) are unchanged in this slice.
            Self::Min => Signal::Number(numbers().fold(f64::INFINITY, |acc, x| {
                if acc.is_nan() || x.is_nan() {
                    f64::NAN
                } else {
                    acc.min(x)
                }
            })),
            Self::Max => Signal::Number(numbers().fold(f64::NEG_INFINITY, |acc, x| {
                if acc.is_nan() || x.is_nan() {
                    f64::NAN
                } else {
                    acc.max(x)
                }
            })),
            Self::Select => {
                if at(0).truth() {
                    at(1)
                } else {
                    at(2)
                }
            }
        }
    }
}

impl Kind {
    /// It as a block that keeps nothing, if it is one.
    pub(crate) fn pure(&self) -> Option<Pure> {
        Some(match *self {
            Self::Actuator => Pure::Actuator,
            Self::Not => Pure::Not,
            Self::And => Pure::And,
            Self::Or => Pure::Or,
            Self::Xor => Pure::Xor,
            Self::Nand => Pure::Nand,
            Self::Nor => Pure::Nor,
            Self::Compare(op) => Pure::Compare(op),
            Self::Add => Pure::Add,
            Self::Sub => Pure::Sub,
            Self::Mul => Pure::Mul,
            Self::Div => Pure::Div,
            Self::Min => Pure::Min,
            Self::Max => Pure::Max,
            Self::Select => Pure::Select,
            _ => return None,
        })
    }

    /// Its output from `inputs` over a tick of `dt` seconds, `state` updated.
    pub(crate) fn evaluate(&self, inputs: &[Signal], state: &mut State, dt: f64) -> Signal {
        if let Some(pure) = self.pure() {
            return pure.evaluate(inputs);
        }
        let at = |k: usize| inputs.get(k).copied().unwrap_or_default();
        match *self {
            Self::Constant(s) => s,
            Self::Sensor => state.held,
            Self::SrLatch => {
                if at(1).truth() {
                    state.held = Signal::Bool(false);
                } else if at(0).truth() {
                    state.held = Signal::Bool(true);
                }
                state.held
            }
            Self::DFlipFlop => {
                let clock = at(1).truth();
                if clock && !state.last {
                    state.held = at(0);
                }
                state.last = clock;
                state.held
            }
            Self::OnDelay(delay) => {
                state.time = if at(0).truth() { state.time + dt } else { 0.0 };
                Signal::Bool(at(0).truth() && state.time >= delay)
            }
            Self::OffDelay(delay) => {
                state.time = if at(0).truth() { 0.0 } else { state.time + dt };
                Signal::Bool(at(0).truth() || state.time < delay)
            }
            Self::Pulse(length) => pulse(at(0).truth(), state, length, dt),
            Self::Schmitt { low, high } => {
                let x = at(0).number();
                if x > high {
                    state.held = Signal::Bool(true);
                } else if x < low {
                    state.held = Signal::Bool(false);
                }
                state.held
            }
            Self::Pid(pid) => Signal::Number(pid.step(at(0).number(), at(1).number(), state, dt)),
            // Scripts run apart (`run.rs`), pure blocks above.
            _ => Signal::default(),
        }
    }
}

/// A pulse of `length` seconds from the rising edge of `input`, not started again while on.
fn pulse(input: bool, state: &mut State, length: f64, dt: f64) -> Signal {
    let on = state.held.truth();
    if on {
        state.time += dt;
        if state.time >= length {
            state.held = Signal::Bool(false);
        }
    } else if input && !state.last {
        state.held = Signal::Bool(true);
        state.time = 0.0;
    }
    state.last = input;
    state.held
}

impl Pid {
    /// The output range as `step` uses it, whatever was stored: a NaN bound opens that side to
    /// infinity and an inverted pair is swapped, so the pair handed to `f64::clamp` is always
    /// ordered and never NaN (`clamp` panics on either). Saves are refused unless the bounds
    /// are already finite and ordered (`save.rs`); this guards blocks built by hand.
    fn bounds(self) -> (f64, f64) {
        let lo = if self.min.is_nan() {
            f64::NEG_INFINITY
        } else {
            self.min
        };
        let hi = if self.max.is_nan() {
            f64::INFINITY
        } else {
            self.max
        };
        if lo > hi { (hi, lo) } else { (lo, hi) }
    }

    /// The controller's output for `setpoint` and `measurement` over `dt`: proportional on the
    /// error, integral of the error (held while the output is driven past its range, so it does
    /// not wind up), derivative of the measurement (a setpoint's jump gives no kick).
    ///
    /// A non-finite error (a NaN or infinite reading, or a setpoint/measurement pair whose
    /// difference is not finite) is a sensor fault, not a control signal: the integral is held
    /// (never integrated, never poisoned), the stored last measurement is kept for the next
    /// derivative, and the last finite output — clamped into range, or 0 before the first —
    /// is repeated. The tick after the sensor recovers therefore continues exactly as if the
    /// fault tick had repeated the previous setting. An integral found non-finite (a crafted
    /// save) is repaired to zero rather than carried forever.
    pub fn step(self, setpoint: f64, measurement: f64, state: &mut State, dt: f64) -> f64 {
        let (lo, hi) = self.bounds();
        if !state.time.is_finite() {
            state.time = 0.0;
        }
        let held = state.held.number();
        let last_good = if held.is_finite() {
            held.clamp(lo, hi)
        } else {
            0.0_f64.clamp(lo, hi)
        };
        let error = setpoint - measurement;
        if !error.is_finite() {
            return last_good;
        }
        let rate =
            if state.last && state.previous.is_finite() && measurement.is_finite() && dt > 0.0 {
                (measurement - state.previous) / dt
            } else {
                0.0
            };
        let unclamped = self.kp * error + state.time + self.ki * error * dt - self.kd * rate;
        if unclamped.is_nan() {
            // Finite inputs, overflowing gains (inf - inf): hold like a sensor fault.
            return last_good;
        }
        let out = unclamped.clamp(lo, hi);
        // Integrate unless that drives the output further past its range.
        #[allow(clippy::float_cmp)] // clamped exactly to its range
        let saturated = (out == hi && error > 0.0) || (out == lo && error < 0.0);
        if !saturated {
            let integrated = state.time + self.ki * error * dt;
            if integrated.is_finite() {
                state.time = integrated;
            }
        }
        state.held = Signal::Number(out);
        (state.last, state.previous) = (true, measurement);
        out
    }
}

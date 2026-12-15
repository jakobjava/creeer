//! A circuit: its nodes and components, how it is built and driven from outside, and what
//! it holds.

use crate::component::{Component, Kind, Node, Shaft, State};
use crate::devices::{Battery, DcMachine, Diode, SolarModule};
use crate::solve::IslandSolver;
use creeer_network::{Ledger, Sum};

/// A component of a circuit.
pub type ComponentId = usize;

/// A DC or transient circuit (AC grids are [`crate::Grid`]s).
#[derive(Debug)]
pub struct Circuit {
    pub(crate) nodes: usize,
    pub(crate) components: Vec<Component>,
    /// Each node's voltage (V), ground's 0.
    pub(crate) voltage: Vec<f64>,
    pub(crate) ledger: Ledger,
    pub(crate) islands: Option<Vec<IslandSolver>>,
}

impl Default for Circuit {
    fn default() -> Self {
        Self::new()
    }
}

impl Circuit {
    /// A circuit with only its ground node.
    pub fn new() -> Self {
        Self {
            nodes: 1,
            components: Vec::new(),
            voltage: vec![0.0],
            ledger: Ledger::new(0.0),
            islands: None,
        }
    }

    /// A new node.
    pub fn node(&mut self) -> Node {
        self.nodes += 1;
        self.voltage.push(0.0);
        self.islands = None;
        self.nodes - 1
    }

    /// Adds a component of `kind` from `a` to `b`.
    ///
    /// # Panics
    /// If a terminal is no node of the circuit, or both are the same; or if `kind` states
    /// a parameter the stepper divides by as zero (audit M3 — the catalogue refuses the
    /// same zeros for its rows; this is the hand-built-struct path, named, not the LU's).
    pub fn add(&mut self, kind: Kind, a: Node, b: Node) -> ComponentId {
        assert!(
            a < self.nodes && b < self.nodes && a != b,
            "a component joins two nodes"
        );
        let (pos, nonneg) = (
            |x: &f64| x.is_finite() && *x > 0.0,
            |x: &f64| x.is_finite() && *x >= 0.0,
        );
        match &kind {
            Kind::Resistor(r) => assert!(
                pos(r),
                "a resistor needs resistance R > 0 Ω (got {r}); a short circuit is a \
                 switch's contact, not a 0 Ω resistor"
            ),
            Kind::Inductor(l) => assert!(
                pos(l),
                "an inductor needs inductance L > 0 H (got {l}); the stepper stamps h/(a0·L)"
            ),
            Kind::Capacitor(f) => assert!(
                nonneg(f),
                "a capacitor needs capacitance C >= 0 F (got {f}); 0 is the open-circuit \
                 limit, negative capacitance is an active element"
            ),
            Kind::Diode(d) => assert!(
                pos(&d.saturation) && pos(&d.emission) && nonneg(&d.series),
                "a diode needs saturation I_s > 0 A, emission n > 0 and series R_s >= 0 Ω \
                 (got I_s {}, n {}, R_s {}); R_s = 0 is a lawful ideal junction",
                d.saturation,
                d.emission,
                d.series
            ),
            Kind::Solar(m) => assert!(
                pos(&m.series) && pos(&m.parallel) && pos(&m.cells) && pos(&m.ideality),
                "a solar module needs series resistance R_s > 0 Ω, parallel resistance \
                 R_p > 0 Ω, cells > 0 and ideality a > 0 (got R_s {} Ω, R_p {} Ω)",
                m.series,
                m.parallel
            ),
            Kind::Electrolyzer(cell) => assert!(
                pos(&cell.ohmic) && pos(&cell.cells),
                "an electrolyser needs ohmic resistance > 0 Ω and cells > 0 (got {} Ω)",
                cell.ohmic
            ),
            Kind::Battery(b) => assert!(
                pos(&b.capacity)
                    && b.available > 0.0
                    && b.available <= 1.0
                    && nonneg(&b.rate)
                    && nonneg(&b.reconnect),
                "a battery needs capacity Q > 0 C, available share in (0, 1], rate \
                 k >= 0 1/s and reconnect margin >= 0 V (got Q {}, share {}, k {}, \
                 reconnect {} V)",
                b.capacity,
                b.available,
                b.rate,
                b.reconnect
            ),
            Kind::Machine(m) => assert!(
                pos(&m.constant)
                    && nonneg(&m.resistance)
                    && nonneg(&m.inductance)
                    && nonneg(&m.inertia)
                    && nonneg(&m.friction),
                "a machine needs constant k > 0, resistance/inductance/inertia/friction \
                 >= 0 (inertia and friction both 0 is lawful only on a drivetrain shaft)"
            ),
            _ => {}
        }
        let mut state = State {
            closed: true,
            temperature: 293.15,
            ..State::default()
        };
        if let Kind::Battery(_) = kind {
            // Full, its wells level.
            state.level = 1.0;
            state.extra[2] = 1.0;
        }
        let component = Component { kind, a, b, state };
        self.ledger.joined(stored_in(&component));
        self.components.push(component);
        self.islands = None;
        self.components.len() - 1
    }

    /// A resistor.
    pub fn resistor(&mut self, a: Node, b: Node, ohms: f64) -> ComponentId {
        self.add(Kind::Resistor(ohms), a, b)
    }

    /// A capacitor.
    pub fn capacitor(&mut self, a: Node, b: Node, farads: f64) -> ComponentId {
        self.add(Kind::Capacitor(farads), a, b)
    }

    /// An inductor.
    pub fn inductor(&mut self, a: Node, b: Node, henries: f64) -> ComponentId {
        self.add(Kind::Inductor(henries), a, b)
    }

    /// A voltage source, `plus` at `volts` above `minus`.
    pub fn voltage_source(&mut self, plus: Node, minus: Node, volts: f64) -> ComponentId {
        self.add(Kind::VoltageSource(volts), plus, minus)
    }

    /// A diode or LED.
    pub fn diode(&mut self, anode: Node, cathode: Node, model: Diode) -> ComponentId {
        self.add(Kind::Diode(model), anode, cathode)
    }

    /// A battery, full.
    pub fn battery(&mut self, plus: Node, minus: Node, model: Battery) -> ComponentId {
        self.add(Kind::Battery(model), plus, minus)
    }

    /// A solar module in the dark at 25 °C.
    pub fn solar(&mut self, plus: Node, minus: Node, model: SolarModule) -> ComponentId {
        let id = self.add(Kind::Solar(model), plus, minus);
        self.components[id].state.temperature = 298.15;
        id
    }

    /// An electrolysis cell stack, positive at `plus`, at 298.15 K and its row's reversible
    /// voltage per cell (the shipped alkaline row's 1.229 V) until the chemistry sets it
    /// with [`Circuit::set_emf`].
    pub fn electrolyzer(
        &mut self,
        plus: Node,
        minus: Node,
        model: crate::cell::Electrolyzer,
    ) -> ComponentId {
        let reversible = model.reversible;
        let id = self.add(Kind::Electrolyzer(model), plus, minus);
        let s = &mut self.components[id].state;
        (s.temperature, s.extra[0]) = (298.15, reversible);
        id
    }

    /// A DC machine, its rotor at rest.
    pub fn machine(&mut self, a: Node, b: Node, model: DcMachine) -> ComponentId {
        self.add(Kind::Machine(model), a, b)
    }

    /// Opens or closes a switch (or resets a breaker, or replaces a fuse).
    pub fn set_closed(&mut self, id: ComponentId, closed: bool) {
        let c = &mut self.components[id];
        if c.state.closed != closed {
            c.state.closed = closed;
            c.state.level = 0.0;
            self.event(id);
        }
    }

    /// Sets a source's value (V or A).
    ///
    /// # Panics
    /// If the component is no source.
    pub fn set_source(&mut self, id: ComponentId, value: f64) {
        match &mut self.components[id].kind {
            Kind::VoltageSource(v) | Kind::CurrentSource(v) => *v = value,
            _ => panic!("not a source"),
        }
        self.wake(id);
    }

    /// A component's temperature (K), from the thermal network: a wire's resistance, a
    /// solar module's cells follow it.
    pub fn set_temperature(&mut self, id: ComponentId, kelvin: f64) {
        self.components[id].state.temperature = kelvin;
        self.wake(id);
    }

    /// The irradiance on a solar module (W/m²).
    pub fn set_irradiance(&mut self, id: ComponentId, watts: f64) {
        self.components[id].state.extra[0] = watts;
        self.wake(id);
    }

    /// An electrolyser's reversible voltage per cell (V): its reaction's ΔG/zF at its
    /// temperature and its gases' pressures, from the chemistry.
    pub fn set_emf(&mut self, id: ComponentId, volts: f64) {
        self.components[id].state.extra[0] = volts;
        self.stir(id);
    }

    /// The torque braking a machine's rotor (N·m; negative drives it: a generator).
    pub fn set_load(&mut self, id: ComponentId, torque: f64) {
        self.components[id].state.load = torque;
        self.wake(id);
    }

    /// Puts a machine's rotor on a drivetrain (or back on its own, `None`) for the coming step
    /// (`Shaft`, from `creeer_mech`'s `Drivetrain::response`). Set before every step: the
    /// machine's speed then starts where the drivetrain's is and ends where the drivetrain's
    /// will, its torque given to the drivetrain (`torque`) carrying the work both ledgers
    /// book. Its own inertia, friction and load are the drivetrain's then.
    pub fn set_shaft(&mut self, id: ComponentId, shaft: Option<Shaft>) {
        let held = stored_in(&self.components[id]);
        if let Some(s) = shaft {
            self.components[id].state.level = s.speed;
        }
        let shaft = shaft.map(|s| (s.free, s.mobility));
        let old = std::mem::replace(&mut self.components[id].state.shaft, shaft);
        self.ledger.joined(stored_in(&self.components[id]) - held);
        #[allow(clippy::float_cmp)] // whether the matrix entry changes at all
        let same_matrix = old.map(|s| s.1) == shaft.map(|s| s.1);
        if same_matrix {
            // Only its right-hand side changed: no restamp, but no sleeping on it.
            if old != shaft {
                self.stir(id);
            }
        } else {
            self.wake(id);
        }
    }

    /// A node's voltage (V).
    pub fn voltage(&self, node: Node) -> f64 {
        self.voltage[node]
    }

    /// A component's current from its first terminal through it to its second (A).
    pub fn current(&self, id: ComponentId) -> f64 {
        self.components[id].state.i[0]
    }

    /// A component's voltage, first terminal against second (V).
    pub fn across(&self, id: ComponentId) -> f64 {
        let c = &self.components[id];
        self.voltage[c.a] - self.voltage[c.b]
    }

    /// Whether a switch is closed, a fuse whole, a breaker on, a battery connected.
    pub fn closed(&self, id: ComponentId) -> bool {
        self.components[id].state.closed
    }

    /// A machine's rotor speed (rad/s), a battery's state of charge (0–1).
    pub fn level(&self, id: ComponentId) -> f64 {
        let c = &self.components[id];
        match &c.kind {
            Kind::Battery(b) => {
                b.available * c.state.level + (1.0 - b.available) * c.state.extra[2]
            }
            _ => c.state.level,
        }
    }

    /// The irradiance on a solar module (W/m²).
    pub fn irradiance(&self, id: ComponentId) -> f64 {
        self.components[id].state.extra[0]
    }

    /// A machine's torque on its shaft (N·m).
    pub fn torque(&self, id: ComponentId) -> f64 {
        match &self.components[id].kind {
            Kind::Machine(m) => m.constant * self.components[id].state.i[0],
            _ => 0.0,
        }
    }

    /// The heat a component gave off since this was last called (J): for the thermal network.
    pub fn take_heat(&mut self, id: ComponentId) -> f64 {
        std::mem::take(&mut self.components[id].state.heat).value()
    }

    /// The work a component passed on since this was last called (J; negative: taken in): a
    /// machine's on its shaft, an electrolyser's to its reaction.
    pub fn take_work(&mut self, id: ComponentId) -> f64 {
        std::mem::take(&mut self.components[id].state.work).value()
    }

    /// The energy it holds (J): capacitors', inductors', machines' rotors and armatures',
    /// batteries' chemical energy and their RC pairs'.
    pub fn stored(&self) -> f64 {
        let mut total = Sum::default();
        for c in &self.components {
            total.add(stored_in(c));
        }
        total.value()
    }

    /// Where its energy went.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// Something about component `id` changed that its island's matrix depends on.
    fn wake(&mut self, id: ComponentId) {
        if let Some(islands) = &mut self.islands {
            for s in islands.iter_mut().filter(|s| s.has(id)) {
                s.wake();
            }
        }
    }

    /// Something component `id` adds to its island's right-hand side changed: its island must
    /// step (not sleep), its matrix as it was.
    fn stir(&mut self, id: ComponentId) {
        if let Some(islands) = &mut self.islands {
            for s in islands.iter_mut().filter(|s| s.has(id)) {
                s.stir();
            }
        }
    }

    /// Component `id` switched: its island restarts its integration (backward Euler) and
    /// refactorises.
    pub(crate) fn event(&mut self, id: ComponentId) {
        if let Some(islands) = &mut self.islands {
            for s in islands.iter_mut().filter(|s| s.has(id)) {
                s.restart();
            }
        }
    }
}

/// The energy component `c` holds (J).
pub(crate) fn stored_in(c: &Component) -> f64 {
    let s = &c.state;
    match &c.kind {
        Kind::Capacitor(f) => 0.5 * f * s.v[0] * s.v[0],
        Kind::Inductor(h) => 0.5 * h * s.i[0] * s.i[0],
        Kind::Machine(m) => {
            // On a drivetrain its rotor's energy is the drivetrain's.
            let rotor = if s.shaft.is_some() {
                0.0
            } else {
                0.5 * m.inertia * s.level * s.level
            };
            rotor + 0.5 * m.inductance * s.i[0] * s.i[0]
        }
        Kind::Battery(b) => {
            b.energy(b.available, s.level)
                + b.energy(1.0 - b.available, s.extra[2])
                + 0.5 * b.c1 * s.extra[0] * s.extra[0]
        }
        _ => 0.0,
    }
}

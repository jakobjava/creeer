//! A drivetrain: nodes (each a part with its generalised inertia, turning about its axis
//! or sliding along it) joined by elements, held in a housing.
//!
//! Node 0 is the housing itself (at rest in the drivetrain's frame: brakes and bearings act
//! against it). Torques are about each node's axis, positive by its right-hand rule; a
//! prismatic node's efforts are forces along its axis.

use crate::elements::Flow;
use crate::parts::{Part, PartKind};
use creeer_math::glam::DVec3;
use creeer_network::{Ledger, Sum};

/// A node of a drivetrain; [`HOUSING`] is the housing.
pub type Node = usize;
/// The housing: speed zero, every reaction lands on it.
pub const HOUSING: Node = 0;

/// How a friction element is engaged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grip {
    /// Stuck: no relative motion, torque within its capacity.
    #[default]
    Stuck,
    /// Slipping, the first node faster (+1) or slower (−1) than the second.
    Slipping(i8),
    /// A gear with backlash in mesh on its positive flank (+1: `b` as far ahead of `a` as the
    /// play allows) or its negative one (−1).
    Meshed(i8),
    /// A gear with backlash within its play: no torque.
    Free,
}

/// An element between two nodes.
#[derive(Clone, Debug)]
pub enum Element {
    /// A compliant shaft: torque k·φ + c·φ̇ for its twist φ (stiffness G·J_p/L, N·m/rad).
    Shaft {
        a: Node,
        b: Node,
        stiffness: f64,
        damping: f64,
    },
    /// A rigid transmission (gear mesh, chain): ω_b = ratio·ω_a (negative for an external
    /// mesh, which turns the other way), losing (1 − efficiency) of the power through it in
    /// whichever direction it flows. With `backlash` (rad of play, at `b`) it turns free
    /// within its play and meshes, each flank pushing only, at its ends: a reversing load
    /// clunks across it (the impact's loss booked).
    Gear {
        a: Node,
        b: Node,
        ratio: f64,
        efficiency: f64,
        backlash: f64,
    },
    /// A planetary set: sun, ring and carrier, `teeth` = ring's over sun's (> 1), Willis'
    /// ω_s + teeth·ω_r = (1 + teeth)·ω_c; torques 1 : teeth : −(1 + teeth) on sun, ring and
    /// carrier, losing (1 − efficiency) of the power through its meshes (in the carrier's
    /// frame, the direction it flows there). `teeth` = 1 is an open differential (sun and
    /// ring its two side gears, the carrier its cage).
    Planetary {
        sun: Node,
        ring: Node,
        carrier: Node,
        teeth: f64,
        efficiency: f64,
    },
    /// A belt: a transmission by friction, ω_b = ratio·ω_a while it grips; it carries at
    /// most `capacity` N·m on `a` (the capstan law, see [`belt_capacity`]) and slips beyond.
    Belt {
        a: Node,
        b: Node,
        ratio: f64,
        efficiency: f64,
        capacity: f64,
    },
    /// A clutch (or, to the housing, a brake): Coulomb friction of `capacity` N·m between
    /// two nodes, stuck or slipping. Its capacity is set from outside (pedal, actuator).
    Clutch { a: Node, b: Node, capacity: f64 },
    /// A bearing: viscous friction `viscous` (N·m·s/rad, or N·s/m prismatic) and Coulomb
    /// friction `coulomb` (N·m, or N) of a node against the housing.
    Bearing { a: Node, viscous: f64, coulomb: f64 },
    /// A slider-crank: a rigid pitman of pin-to-pin length `pitman_len` (m, longer than
    /// `crank_radius`) joining a crank pin at `crank_radius` (m) on rotary node `a` to
    /// prismatic node `b`, whose place is then x(θ) = r·cosθ + √(L² − r²sin²θ) of the
    /// crank's angle (see `crank`). Its constraint row is (dx/dθ, −1) on (a, b) —
    /// regular at the dead centres, where dx/dθ = 0 — and its torques are by virtual
    /// work: the pitman force λ (N, on the slider) turns the crank by −λ·dx/dθ. What
    /// `carried` reports is that crank torque (N·m), the opposite of its torque on
    /// `a`; the pitman force itself is carried/(dx/dθ) away from a dead centre.
    CrankSlider {
        a: Node,
        b: Node,
        crank_radius: f64,
        pitman_len: f64,
    },
}

// (Part and its constructors live in `parts`: rotary and prismatic alike.)

/// A drivetrain.
#[derive(Clone, Debug)]
pub struct Drivetrain {
    pub(crate) parts: Vec<Part>,
    pub(crate) elements: Vec<Element>,
    /// Each element's state: a shaft's twist (rad), a friction element's grip, the force a
    /// constraint carried last step (N·m), and whether power flowed forward through it.
    pub(crate) twist: Vec<f64>,
    pub(crate) grip: Vec<Grip>,
    pub(crate) carried: Vec<f64>,
    /// Each crank-slider element's Jacobian dx/dθ (m/rad) its last step was solved
    /// with (0 for other elements): recomputed from its crank's place and speed at
    /// every step (`step`), then kept here for the books.
    pub(crate) jac: Vec<f64>,
    /// Which way power flows through each transmission (kept from step to step).
    pub(crate) flow: Vec<Flow>,
    /// What its steps work in (buffers kept: no allocation in a step), and how many times it
    /// was built on (a part or an element added: its matrix is another).
    pub(crate) work: crate::step::Work,
    pub(crate) version: u64,
    /// The heat each element gave off since it was last taken (J): a brake's, a clutch's.
    pub(crate) heat: Vec<Sum>,
    pub(crate) ledger: Ledger,
    /// The torque on the housing from the parts last step (N·m, in its frame).
    pub(crate) reaction: DVec3,
    /// Each part's own share of that torque (N·m, in its frame): what its mount feels.
    pub(crate) reaction_on: Vec<DVec3>,
}

impl Default for Drivetrain {
    fn default() -> Self {
        Self::new()
    }
}

impl Drivetrain {
    /// A drivetrain with only its housing.
    pub fn new() -> Self {
        Self {
            parts: vec![Part {
                inertia: 0.0,
                axis: DVec3::Z,
                kind: PartKind::Rotary,
                coord: 0.0,
                speed: 0.0,
                torque: 0.0,
                load: 0.0,
            }],
            elements: Vec::new(),
            twist: Vec::new(),
            grip: Vec::new(),
            carried: Vec::new(),
            jac: Vec::new(),
            flow: Vec::new(),
            work: crate::step::Work::default(),
            version: 0,
            heat: Vec::new(),
            ledger: Ledger::new(0.0),
            reaction: DVec3::ZERO,
            reaction_on: vec![DVec3::ZERO],
        }
    }

    /// Adds an element.
    ///
    /// # Panics
    /// For a degenerate element — a zero or non-finite ratio, an efficiency outside
    /// (0, 1], a negative or non-finite capacity, backlash, friction, stiffness or
    /// damping, fewer than one planetary tooth, or a crank-slider whose pitman is no
    /// longer than its crank radius (each named in its message, see
    /// `crate::elements::validate`) — or for a crank-slider joining the wrong kinds of
    /// part (its crank must be rotary, its slider prismatic, neither the housing).
    pub fn add(&mut self, element: Element) -> usize {
        crate::elements::validate(&element);
        if let Element::CrankSlider { a, b, .. } = element {
            assert!(
                a != HOUSING
                    && b != HOUSING
                    && self.parts[a].kind == PartKind::Rotary
                    && self.parts[b].kind == PartKind::Prismatic,
                "a crank-slider joins a rotary crank to a prismatic slider"
            );
        }
        self.version += 1;
        self.twist.push(0.0);
        // A gear with backlash starts in the middle of its play, a released clutch slipping.
        self.grip.push(match element {
            Element::Gear { backlash, .. } if backlash > 0.0 => Grip::Free,
            Element::Clutch { capacity, .. } if capacity <= 0.0 => Grip::Slipping(1),
            _ => Grip::Stuck,
        });
        self.elements.push(element);
        self.carried.push(0.0);
        self.jac.push(0.0);
        self.flow.push(Flow::Forward);
        self.heat.push(Sum::default());
        self.elements.len() - 1
    }

    /// A part's generalised speed (rad/s rotary, m/s prismatic).
    pub fn speed(&self, node: Node) -> f64 {
        self.parts[node].speed
    }

    /// Sets a part's speed (rad/s), as it starts.
    pub fn set_speed(&mut self, node: Node, speed: f64) {
        let held = self.stored();
        self.parts[node].speed = speed;
        self.ledger.joined(self.stored() - held);
    }

    /// The generalised effort on a part from the housing (N·m rotary, N prismatic).
    pub fn torque(&self, node: Node) -> f64 {
        self.parts[node].torque
    }

    /// The generalised effort on a part from the housing (a motor's; held until changed).
    pub fn set_torque(&mut self, node: Node, torque: f64) {
        self.parts[node].torque = torque;
    }

    /// The generalised effort on a part from outside the drivetrain (a wheel's from the
    /// ground, a propeller's from the air, a gate's from the wood; held until changed).
    /// Its reaction is not the housing's.
    pub fn set_load(&mut self, node: Node, torque: f64) {
        self.parts[node].load = torque;
    }

    /// A clutch's or a brake's capacity (N·m).
    /// Released (0), it slips from now on: a response asked before the next step (a
    /// machine's) sees it free, not held as it was.
    ///
    /// # Panics
    /// If `newton_metres` is negative or non-finite: a negative capacity would push
    /// along the slip instead of against it.
    pub fn set_capacity(&mut self, element: usize, newton_metres: f64) {
        if let Element::Clutch { a, b, capacity } = &mut self.elements[element] {
            assert!(
                newton_metres.is_finite() && newton_metres >= 0.0,
                "a clutch capacity is a finite non-negative torque (N·m)"
            );
            *capacity = newton_metres;
            // Slipping (or let go), it slips the way it now slips: released, it kept whichever
            // way it was let go (it carried nothing), applied it must pull against the slip.
            let slip = self.parts[*a].speed - self.parts[*b].speed;
            let slipping = Grip::Slipping(if slip >= 0.0 { 1 } else { -1 });
            match self.grip[element] {
                Grip::Stuck if newton_metres <= 0.0 => self.grip[element] = slipping,
                Grip::Slipping(_) if slip != 0.0 => self.grip[element] = slipping,
                _ => {}
            }
        }
    }

    /// A friction element's grip.
    pub fn grip(&self, element: usize) -> Grip {
        self.grip[element]
    }

    /// An element's twist (rad): a shaft's elastic wind-up, a gear's place in its play.
    pub fn twist(&self, element: usize) -> f64 {
        self.twist[element]
    }

    /// Sets an element's twist (rad), as a shaft is rebuilt from kept state: plain
    /// assignment, like [`Drivetrain::set_torque`] (no ledger booking; a rebuilt
    /// drivetrain starts a fresh ledger either way).
    pub fn set_twist(&mut self, element: usize, twist: f64) {
        self.twist[element] = twist;
    }

    /// Sets a friction element's grip, as it is rebuilt from kept state. A grip the
    /// element's kind can never reach (a belt restored `Free`, a brake restored
    /// `Meshed`) resets to the grip a fresh element of that kind starts in; a legal
    /// grip passes unchanged. See `crate::grip::legal_grip` for the table.
    pub fn set_grip(&mut self, element: usize, grip: Grip) {
        let grip = crate::grip::legal_grip(&self.elements[element], grip);
        self.grip[element] = grip;
    }

    /// Which way power flowed through an element last step.
    pub fn flow(&self, element: usize) -> Flow {
        self.flow[element]
    }

    /// Sets which way power flows through an element, as it is rebuilt from kept state.
    pub fn set_flow(&mut self, element: usize, flow: Flow) {
        self.flow[element] = flow;
    }

    /// Sets the torque an element carried last step (N·m), as it is rebuilt from kept state.
    pub fn set_carried(&mut self, element: usize, carried: f64) {
        self.carried[element] = carried;
    }

    /// The torque an element carried last step (N·m): what its first node drove it with (the
    /// opposite of its torque on that node), for a gear, belt, clutch, brake, bearing, shaft
    /// or crank-slider (there, the crank torque: pitman force × dx/dθ).
    pub fn carried(&self, element: usize) -> f64 {
        self.carried[element]
    }

    /// The torque the parts put on the housing last step (N·m, in its frame): Newton's
    /// third law for every element between a part and the housing, and for the gears'
    /// couples (their axes apart). A prismatic part's housing force is a force, not a
    /// torque, and stays out of this vector: it is the crank-slider's pitman force
    /// (see `Element::CrankSlider`) acting along the slider's axis.
    pub fn reaction(&self) -> DVec3 {
        self.reaction
    }

    /// One part's share of the housing torque last step (N·m, in the housing's frame):
    /// the torque felt through its own mount — its bearing and brake against the housing,
    /// its housing-motor torque, and its gyroscopic share. Torque transmitted between
    /// parts (belt, gear, shaft) is not charged to either mount here: it reaches a mount
    /// through that part's housing elements. On one housing the shares sum to
    /// [`Drivetrain::reaction`] but for the couples of crossed-axis meshes, which stay
    /// only in the total.
    pub fn reaction_on(&self, node: Node) -> DVec3 {
        self.reaction_on[node]
    }

    /// The rotary parts' angular momentum (kg·m²/s, in the housing's frame;
    /// prismatic parts carry linear momentum, not this vector, and are absent).
    pub fn momentum(&self) -> DVec3 {
        self.parts
            .iter()
            .filter(|p| p.kind == PartKind::Rotary)
            .map(|p| p.axis * (p.inertia * p.speed))
            .sum()
    }

    /// The energy it holds (J): the parts' kinetic, the shafts' strain.
    pub fn stored(&self) -> f64 {
        let kinetic: f64 = self
            .parts
            .iter()
            .map(|p| 0.5 * p.inertia * p.speed * p.speed)
            .sum();
        let strain: f64 = self
            .elements
            .iter()
            .zip(&self.twist)
            .map(|(e, &phi)| match *e {
                Element::Shaft { stiffness, .. } => 0.5 * stiffness * phi * phi,
                _ => 0.0,
            })
            .sum();
        kinetic + strain
    }

    /// The heat an element gave off since this was last called (J): for the thermal network.
    pub fn take_heat(&mut self, element: usize) -> f64 {
        std::mem::take(&mut self.heat[element]).value()
    }

    /// Where its energy went.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }
}

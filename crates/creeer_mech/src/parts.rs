//! A drivetrain part in its generalised form: a rotary part (angle θ in rad,
//! speed ω in rad/s, effort in N·m, inertia in kg·m²) or a prismatic part
//! (translation x in m along its axis, speed in m/s, effort in N, mass in
//! kg). One solver, both kinds: `inertia`, `speed`, `torque` and `load` are
//! the generalised quantities of whichever kind the part is.

use crate::drivetrain::{Drivetrain, Node};
use creeer_math::glam::DVec3;

/// Whether a part turns about its axis or slides along it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartKind {
    /// Rotates: coord is its angle (rad), inertia kg·m².
    #[default]
    Rotary,
    /// Slides along its axis: coord is its translation from the datum (m),
    /// inertia is its mass (kg).
    Prismatic,
}

/// A part of a drivetrain.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// Its generalised inertia about/along its axis (kg·m² rotary, kg prismatic).
    pub inertia: f64,
    /// Its axis in the housing's frame (unit).
    pub axis: DVec3,
    /// Whether it turns or slides.
    pub kind: PartKind,
    /// Its generalised place (rad rotary, m prismatic): integrated by every
    /// step (trapezoid on its speeds) and overwritten for a crank-slider's
    /// slider, whose place is the crank's function (see `crank`).
    pub coord: f64,
    /// Its generalised speed (rad/s rotary, m/s prismatic); the torque on it
    /// from the housing (N·m rotary, N prismatic: for a motor its stator
    /// takes the opposite) and from outside (a wheel's from the ground, a
    /// gate's from the wood it cuts: not on the housing).
    pub speed: f64,
    pub torque: f64,
    pub load: f64,
}

impl Drivetrain {
    /// A rotating part of `inertia` kg·m² about `axis`, at rest.
    ///
    /// # Panics
    /// If its inertia is not finite and positive.
    pub fn part(&mut self, inertia: f64, axis: DVec3) -> Node {
        self.add_part(inertia, axis, PartKind::Rotary)
    }

    /// A sliding part of `mass` kg along `axis`, at rest.
    ///
    /// # Panics
    /// If its mass is not finite and positive.
    pub fn slider(&mut self, mass: f64, axis: DVec3) -> Node {
        self.add_part(mass, axis, PartKind::Prismatic)
    }

    fn add_part(&mut self, inertia: f64, axis: DVec3, kind: PartKind) -> Node {
        assert!(
            inertia.is_finite() && inertia > 0.0,
            "a part has finite positive inertia (kg·m² rotary, kg prismatic)"
        );
        self.version += 1;
        self.parts.push(Part {
            inertia,
            axis: axis.normalize(),
            kind,
            coord: 0.0,
            speed: 0.0,
            torque: 0.0,
            load: 0.0,
        });
        self.reaction_on.push(DVec3::ZERO);
        self.parts.len() - 1
    }

    /// A part's kind: rotary or prismatic.
    pub fn kind(&self, node: Node) -> PartKind {
        self.parts[node].kind
    }

    /// A part's generalised place (rad rotary, m prismatic from its datum).
    pub fn coord(&self, node: Node) -> f64 {
        self.parts[node].coord
    }

    /// Sets a part's generalised place, as it starts or is rebuilt from kept
    /// state: plain assignment, like [`Drivetrain::set_torque`] (moving a
    /// place changes no speed, so the ledger is untouched).
    pub fn set_coord(&mut self, node: Node, coord: f64) {
        self.parts[node].coord = coord;
    }
}

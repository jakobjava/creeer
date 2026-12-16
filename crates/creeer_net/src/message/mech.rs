//! Mechanical primitive commands and replicated state (G3.1, ADR-0045).

use crate::entity::EntityId;
use creeer_math::glam::DVec3;

#[path = "mech_codec.rs"]
mod codec;
#[cfg(test)]
#[path = "mech_tests.rs"]
mod tests;

/// Compact specification of one of the eight mechanical primitives. GS-13:
/// a saw/cam head's material id rides on the spec (pack data named at
/// mount), so the spec is `Clone` but no longer `Copy`.
#[derive(Clone, Debug, PartialEq)]
pub enum MechSpec {
    Axle {
        radius: f64,
        length: f64,
    },
    Gear {
        radius: f64,
        teeth: u16,
    },
    Pulley {
        radius: f64,
    },
    Crank {
        arm_radius: f64,
    },
    Blades {
        count: u8,
        length: f64,
        chord: f64,
        pitch: f64,
    },
    Winch {
        radius: f64,
        max_rope: f64,
    },
    Cam {
        lift: f64,
        hammer_mass: f64,
        arm_len: f64,
        /// The hammer head's material id (pack data, GS-13).
        head_material: String,
    },
    Saw {
        radius: f64,
        /// The blade's kerf width (m): the material its tooth set removes.
        kerf: f64,
        /// Tooth pitch along the rim (m, GS-13).
        pitch: f64,
        /// The blade teeth's material id (pack data, GS-13).
        head_material: String,
    },
    /// Crank pin on a shaft: pin centre `offset` (m, the crank radius) from
    /// the shaft axis (g3-gate-mount).
    CrankPin {
        offset: f64,
    },
    /// Prismatic slider node on a frame: riding `mass` (kg) and built
    /// pitman datum `pitman_len` (m, pin to pin).
    Slider {
        mass: f64,
        pitman_len: f64,
    },
}

/// Mechanical commands sent from client to server (`Command::Mech`).
#[derive(Clone, Debug, PartialEq)]
pub enum MechCommand {
    /// Mount a prismatic slider node: pin datum point `at`, guide `axis`,
    /// riding `mass` (kg) and pitman datum `pitman_len` (m) onto `host`
    /// (None: world ground) (g3-gate-mount).
    MountSlider {
        host: Option<EntityId>,
        at: DVec3,
        axis: DVec3,
        mass: f64,
        pitman_len: f64,
    },
    /// Mount a bearing/axle at world point `at` with unit `axis` onto `host` (None: world ground).
    MountAxle {
        host: Option<EntityId>,
        at: DVec3,
        axis: DVec3,
        radius: f64,
        length: f64,
    },
    /// Attach a gear, pulley, crank, blades, winch, cam, or saw onto an existing `axle` at `along`.
    Attach {
        axle: u32,
        spec: MechSpec,
        along: f64,
    },
    /// Mount a made gear solid (`solid` entity) onto `axle` at `along`: the
    /// server measures the solid's cells (pitch, teeth, bore) and fits the
    /// bore to the shaft by measurement; a misfit is refused like any mount.
    MountMeasuredGear {
        axle: u32,
        solid: EntityId,
        along: f64,
    },
    /// Link two pulleys `a` and `b` with a friction belt of `pretension` N.
    LinkBelt { a: u32, b: u32, pretension: f64 },
    /// Hook or unhook winch `winch` onto rigid body `target`.
    HookWinch {
        winch: u32,
        target: Option<EntityId>,
    },
    /// Set this player's cranking state (`dir`: `-1`, `0`, `+1`; `crank == 0` stops cranking).
    Crank { crank: u32, dir: i8 },
    /// Toggle brake / ratchet / blade feathering on part `part`.
    ToggleBrake(u32),
    /// Remove a mechanical part or belt.
    Remove { id: u32, is_belt: bool },
    /// Creative: set ambient wind vector (m/s).
    SetWind(DVec3),
}

/// One mounted mechanical part as replicated to clients for rendering and crosshair telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct MechPartView {
    pub id: u32,
    pub spec: MechSpec,
    pub axle: Option<u32>,
    /// For a measured gear: the entity whose solid cells this gear is made
    /// of (drawn from its cells, never from an analytic contour). `None`
    /// for kit parts spawned from numbers (creative/test).
    pub measured_solid: Option<EntityId>,
    pub pos: DVec3,
    pub axis: DVec3,
    /// Spin angle (rad); for a `Slider` spec, pin translation from datum (m).
    pub angle: f64,
    pub speed: f64,
    pub torque: f64,
    pub brake: bool,
    pub rope_out: f64,
    pub hooked: Option<EntityId>,
    pub tension: f64,
    pub cam_lift: f64,
}

/// One belt drive link as replicated to clients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MechBeltView {
    pub id: u32,
    pub a: u32,
    pub b: u32,
    pub a_pos: DVec3,
    pub b_pos: DVec3,
    pub a_radius: f64,
    pub b_radius: f64,
    pub axis: DVec3,
    pub slipping: bool,
}

/// One discovered crank-slider pitman as replicated to clients (g3-gate-mount):
/// crank pin part `pin` drives slider part `slider`; the pitman is drawn
/// pin-to-pin between their solved pin points, and vanishes the tick the
/// server's discovery drops the edge — there is no ghost pitman.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MechPitmanView {
    pub pin: u32,
    pub slider: u32,
}

/// Full replicated mechanical snapshot (sent when parts exist or just cleared).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MechNetState {
    pub parts: Vec<MechPartView>,
    pub belts: Vec<MechBeltView>,
    pub wind: DVec3,
    pub pitmans: Vec<MechPitmanView>,
}

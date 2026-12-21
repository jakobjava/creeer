//! Data types for mounted mechanical primitives and simulation interfaces (G3.1, ADR-0045).

use creeer_math::glam::{DQuat, DVec3};

mod chamber_flow;
pub use chamber_flow::ChamberFlow;

/// Stable identifier of a mounted mechanical part.
pub type MechId = u32;

/// What a primary axle/bearing is bolted onto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MountHost {
    /// Fixed in the world (anchored to terrain/ground).
    World,
    /// Bolted onto a physics entity (G2 structure or rigid body, by raw entity id),
    /// at that body's structure node index: a bending structure's joints move
    /// relative to each other, and the mount tracks its own joint (mech #4).
    Entity(u32, u32),
}

/// The eight composable mechanical primitives (ADR-0045). GS-13: a saw/cam
/// head's material id rides on the kind itself (pack data named at mount,
/// resolved by the server at the contact -- never a code constant, LAWS 2).
#[derive(Clone, Debug, PartialEq)]
pub enum MechKind {
    /// Journal bearing + rotating shaft of `radius` and `length` (m).
    Axle { radius: f64, length: f64 },
    /// Spur gear mounted on a shaft: pitch `radius` (m) and `teeth` count.
    Gear { radius: f64, teeth: u16 },
    /// Flanged pulley mounted on a shaft: `radius` (m).
    Pulley { radius: f64 },
    /// Hand crank mounted on a shaft: lever `arm_radius` (m).
    Crank { arm_radius: f64 },
    /// Radial rotor on a shaft hub: `count` vanes of `length` (m, hub to tip) and
    /// `chord` (m; sail width, or the wheel's axial width for a pocket wheel) at
    /// `pitch` (rad). `rotor` says what the vanes are: cloth sails and flat
    /// floats take their torque from the sampled flow's push on the vanes,
    /// pockets from the weight of the water they retain (see [`RotorGeom`]).
    Blades {
        count: u8,
        length: f64,
        chord: f64,
        pitch: f64,
        rotor: RotorGeom,
    },
    /// Winch drum mounted on a shaft: drum `radius` and total `max_rope` length (m).
    Winch { radius: f64, max_rope: f64 },
    /// Rotating cam driving a pivoted trip hammer (`lift` m, `hammer_mass` kg, `arm_len` m).
    /// `head_material` is the hammer head's own material id (pack data named
    /// at mount, GS-13): strike hardness and head size read that row.
    Cam {
        lift: f64,
        hammer_mass: f64,
        arm_len: f64,
        head_material: String,
    },
    /// Spinning circular saw blade of `radius` (m) mounted on a shaft. `kerf` (m) is the width of
    /// material the tooth set removes: for steel circular blades it runs about 2.2–3.2 mm on a
    /// 254 mm table-saw blade (plate ~2.2 mm, tooth set ~1.4x), up to ~6 mm on large mill blades.
    /// `pitch` (m) is the tooth pitch along the rim (a fine 80T Ø254 mm blade
    /// ~10 mm, a coarse 24T rip blade ~33 mm) and `head_material` the teeth's
    /// material id (pack data named at mount, GS-13).
    Saw {
        radius: f64,
        kerf: f64,
        pitch: f64,
        head_material: String,
    },
    /// Crank pin mounted on a shaft (g3-gate-mount, research g3-sawmill S2):
    /// a pin point `offset` (m, the crank radius r) from the shaft axis. Pure
    /// geometry on the shaft — reciprocation exists only when topology
    /// discovery finds a [`MechKind::Slider`] frame whose datum distance to
    /// this pin fits a pitman (`Element::CrankSlider` in the drivetrain).
    CrankPin { offset: f64 },
    /// Prismatic node mounted on a host frame (g3-gate-mount): the frame's
    /// guide axis is the part's axis, `local_pos` its pin datum point at
    /// mid-stroke (`x = pitman_len` from a crank centre on the guide line),
    /// `mass` (kg) the riding frame's mass and `pitman_len` (m) the built
    /// pitman's pin-to-pin datum length. Defines its own drivetrain node
    /// like an axle defines a rotary one; the frame itself stays ordinary
    /// built matter (there is no gate kind, ADR-0046).
    Slider { mass: f64, pitman_len: f64 },
}

/// What a [`MechKind::Blades`] rotor's vanes are, built geometry only (the flow
/// it works in arrives per tick as a [`RotorFlow`] sample).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RotorGeom {
    /// Cloth sails: pitched flat vanes in an axial stream (wind), torque by the
    /// blade-element law on the sampled flow.
    Sail,
    /// Flat radial floats: paddles dipped in a stream flowing across the wheel
    /// (an undershot wheel), driven by drag on the immersed paddles.
    Float,
    /// Pockets around the rim (an overshot wheel): each pocket retains the
    /// water delivered to it at the top of its fall and discharges it near the
    /// bottom, so the torque is the retained water's weight on its horizontal
    /// arm. `pockets` is the count around the rim, `pocket_volume` one pocket's
    /// capacity (m³), and `spill_angle` (rad) the arc over which a pocket
    /// empties as its lip reaches the tailwater.
    Pocket {
        pockets: u16,
        pocket_volume: f64,
        spill_angle: f64,
    },
}

impl MechKind {
    /// Rotational inertia contribution about the shaft axis (kg·m²), based on timber/iron sizing.
    pub fn inertia(&self) -> f64 {
        const PI: f64 = std::f64::consts::PI;
        match self {
            Self::Axle { radius, length } => {
                // Seasoned timber / iron-banded shaft (~750 kg/m³ effective).
                let mass = PI * radius * radius * length * 750.0;
                (0.5 * mass * radius * radius).max(0.015)
            }
            Self::Gear { radius, .. } => {
                let mass = PI * radius * radius * 0.05 * 800.0;
                (0.5 * mass * radius * radius).max(0.01)
            }
            Self::Pulley { radius } => {
                let mass = PI * radius * radius * 0.06 * 700.0;
                (0.5 * mass * radius * radius).max(0.01)
            }
            Self::Crank { arm_radius } => (0.15 * arm_radius * arm_radius).max(0.01),
            Self::Blades {
                count,
                length,
                chord,
                rotor,
                ..
            } => {
                // Each sail arm + cloth: ~1.8 kg/m² of blade area + spar. A
                // pocket wheel's rim and pocket floors weigh about the same per
                // vane, so the pocket count takes the vane count's place.
                let vanes = match rotor {
                    RotorGeom::Pocket { pockets, .. } => f64::from((*pockets).max(1)),
                    _ => f64::from((*count).max(1)),
                };
                let each = length * chord * 3.0 + length * 0.6;
                (vanes * each * length * length / 3.0).max(0.1)
            }
            Self::Winch { radius, .. } => {
                let mass = PI * radius * radius * 0.28 * 700.0;
                (0.5 * mass * radius * radius).max(0.03)
            }
            Self::Cam { arm_len, .. } => (0.04 + 0.05 * arm_len * arm_len).max(0.04),
            Self::Saw { radius, .. } => {
                let mass = PI * radius * radius * 0.004 * 7850.0;
                (0.5 * mass * radius * radius).max(0.02)
            }
            Self::CrankPin { offset } => {
                // A steel pin (~50 mm dia × 180 mm incl. its crank web) at
                // `offset` (m): inertia is its mass times offset².
                let mass = PI * 0.025 * 0.025 * 0.18 * 7850.0;
                (mass * offset * offset).max(0.005)
            }
            // A prismatic node's generalised inertia is its mass (kg).
            Self::Slider { mass, .. } => mass.max(0.1),
        }
    }

    /// Whether this primitive defines its own drivetrain node (a rotary shaft
    /// or a prismatic slider) rather than riding on a parent axle.
    pub fn is_axle(&self) -> bool {
        matches!(self, Self::Axle { .. } | Self::Slider { .. })
    }

    /// Representative visual/bounding radius for aiming and placement checks (m).
    pub fn radius(&self) -> f64 {
        match self {
            Self::Axle { radius, .. } => radius.max(0.05),
            Self::Gear { radius, .. } | Self::Pulley { radius } | Self::Saw { radius, .. } => {
                *radius
            }
            Self::Crank { arm_radius } => *arm_radius,
            Self::Blades { length, .. } => *length,
            Self::Winch { radius, .. } => *radius,
            Self::Cam { arm_len, .. } => arm_len.max(0.25),
            Self::CrankPin { offset } => offset.max(0.05),
            Self::Slider { pitman_len, .. } => (0.5 * pitman_len).max(0.1),
        }
    }
}

/// One mounted mechanical part in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct MechPart {
    pub id: MechId,
    pub kind: MechKind,
    /// Host entity (for axles; child attachments inherit their parent axle's host).
    pub host: MountHost,
    /// Parent axle this attachment rides on (`None` for `MechKind::Axle`).
    pub axle: Option<MechId>,
    /// Position in host's local frame (or world frame if `MountHost::World`).
    pub local_pos: DVec3,
    /// Unit spin axis in host's local frame (or world frame if `MountHost::World`).
    pub local_axis: DVec3,
    /// Axial offset along the parent axle (m; 0 for axles).
    pub along: f64,
    /// Current world-space centre (updated each tick from host pose).
    pub world_pos: DVec3,
    /// Current world-space unit spin axis (updated each tick from host pose).
    pub world_axis: DVec3,
    /// Current spin angle (rad, `[0, 2π)`); for a [`MechKind::Slider`], the
    /// pin's translation from its datum point along the guide axis (m,
    /// `x(θ) − pitman_len` while driven — derived from the crank angle).
    pub angle: f64,
    /// Current angular speed (rad/s) about `world_axis`.
    pub speed: f64,
    /// Net torque delivered through/onto this part last tick (N·m).
    pub torque: f64,
    /// Brake / ratchet / feathering lock engaged.
    pub brake: bool,
    /// For `Winch`: currently paid-out rope length (m).
    pub rope_out: f64,
    /// For `Winch`: `(entity, structure node)` hooked to the rope end, if
    /// any. The node is the joint the rope actually ties to (audit m4) —
    /// a multi-joint load is hoisted by the hooked joint, not joint 0.
    pub hooked: Option<(u32, u32)>,
    /// For `Winch`: last computed rope tension (N).
    pub tension: f64,
    /// For `Cam`: current hammer lift (0..1) for animation and strike edge detection.
    pub cam_lift: f64,
    /// For `Cam`: highest lift the hammer has been raised to since its last
    /// drop (0..1). The strike at the end of the fall pays `m·g·h·cam_peak`:
    /// the work the shaft spent lifting the hammer there, and no more (M1).
    pub cam_peak: f64,
}

/// A belt/rope drive linking two pulleys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeltLink {
    pub id: u32,
    pub a: MechId,
    pub b: MechId,
    /// Belt pretension `T_0` (N).
    pub pretension: f64,
    /// Belt-on-pulley Coulomb friction coefficient `μ`.
    pub mu: f64,
    /// Whether the belt slipped during the last step.
    pub slipping: bool,
    /// The belt loop's length (m), fixed when linked: it can only drive while the
    /// pulleys' span still fits it (hosts carried apart leave it behind, mech #3).
    pub length: f64,
}

/// The loop length (m) an open belt needs between pulley centres `span` (m) apart with
/// radii `ra`, `rb` (m): two spans plus the half-wraps, `2C + π(ra + rb)` (the exact
/// wrap correction is `(rb − ra)²/C`-sized, millimetres at these sizes).
pub fn belt_loop_length(span: f64, ra: f64, rb: f64) -> f64 {
    2.0 * span + std::f64::consts::PI * (ra + rb)
}

/// Live world pose and velocity of a host entity (supplied by `ServerWorld` each tick).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostPose {
    pub position: DVec3,
    pub orientation: DQuat,
    pub velocity: DVec3,
    pub angular_velocity: DVec3,
}

/// Which element of a rebuilt drivetrain this is, stable across rebuilds and saves:
/// a shaft/gear between two axles (ids in increasing order), a belt by its link id, or
/// an axle's own bearing/brake. Drivetrain state is carried over by this key, so an
/// unrelated edit or a save load never resets a running machine's twists and grips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ElemKey {
    /// Compliant coupling between axles `a` and `b` (`a < b`).
    Shaft(u32, u32),
    /// Gear mesh between axles `a` and `b` (`a < b`).
    Gear(u32, u32),
    /// Friction belt link id.
    Belt(u32),
    /// Bearing of axle.
    Bearing(u32),
    /// Brake clutch of axle.
    Brake(u32),
    /// Crank-slider pitman between crank axle and slider part (g3-gate-mount).
    CrankSlider(u32, u32),
}

/// One element's live drivetrain state, kept across rebuilds and save/load (mech #5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElemState {
    pub key: ElemKey,
    /// Shaft twist / gear place-in-play (rad).
    pub twist: f64,
    /// Torque carried last step (N·m).
    pub carried: f64,
    pub grip: creeer_mech::Grip,
    pub flow: creeer_mech::Flow,
}

/// Live world pose and velocity of one joint of a rigid body hooked to a
/// winch (the hooked node) or beneath a cam/saw (node 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyProbe {
    pub entity: u32,
    /// Structure node this probe answers for (the hooked joint for winches).
    pub node: u32,
    pub position: DVec3,
    pub velocity: DVec3,
    pub mass: f64,
    pub radius: f64,
    pub workable: bool, // workable solid matter (GS-13: no timber gate)
}

/// The flow sampled at one rotor for one tick: what is actually moving past
/// the vanes, measured by the provider (the server: sky wind in air, still
/// water in the sea, a flume link's discharge and fall, a surveyed channel).
/// A rotor with no sample is in still fluid and takes no torque — the sea's
/// radius never decides anything here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RotorFlow {
    /// The `Blades` part this sample belongs to.
    pub part: MechId,
    /// Fluid velocity at the rotor (m/s, world frame): wind for sails, the
    /// stream for floats. Pocket wheels are gravity-driven and ignore it.
    pub velocity: DVec3,
    /// Fluid density (kg/m³): air ≈1.225, water ≈1000.
    pub density: f64,
    /// Discharge delivered to the rotor (m³/s; pocket wheels): the water
    /// falling through the pockets each second. Zero for wind and still water.
    pub discharge: f64,
    /// Available fall (m; pocket wheels): headrace surface over tailwater
    /// surface. A captured kilogramme can gain at most this drop of work.
    pub head: f64,
    /// Fluid depth at the wheel (m above the wheel's lowest point): the stream
    /// depth soaking float paddles, the tailwater depth a pocket wheel
    /// discharges into. Zero in air.
    pub immersion: f64,
}

/// Context passed into [`super::MechWorld::step`] each tick.
#[derive(Clone, Debug, Default)]
pub struct StepContext {
    /// Time step (s).
    pub dt: f64,
    /// Local gravity vector (m/s², pointing down) at the default sample
    /// point, for parts the provider did not sample individually.
    pub gravity: DVec3,
    /// Per-part gravity samples `(part_id, acceleration m/s²)` for this tick:
    /// gravity is a field, and a machine 90° around the planet has a
    /// different down from the first machine mounted (audit m5). Parts
    /// without a sample use [`StepContext::gravity`].
    pub part_gravity: Vec<(MechId, DVec3)>,
    /// Per-rotor flow samples (one per driven rotor the provider reached).
    pub rotor_flow: Vec<RotorFlow>,
    /// Active player hand-cranking requests: `(crank_part_id, direction ∈ {-1.0, +1.0})`.
    pub cranks: Vec<(MechId, f64)>,
    /// Nearby loose rigid bodies (for winch ropes, cam strikes, and saw cutting).
    pub bodies: Vec<BodyProbe>,
}

/// Force/torque reaction to apply onto a physics entity during this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MechReaction {
    pub entity: u32,
    pub force: DVec3,
    pub torque: DVec3,
    pub at: DVec3,
}

/// Downward strike impulse delivered by a trip-hammer cam when its lobe releases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamStrike {
    pub cam_id: MechId,
    pub target: Option<u32>,
    pub at: DVec3,
    pub impulse: DVec3,
    pub energy: f64,
}

/// A spinning blade in contact with a workable body this tick, carrying the blade power (W)
/// the contact loads on the shaft this tick (`|ω|·τ_resist`, the same torque the drivetrain
/// solves against): the server turns it into a toothed contact of `power_w·dt` joules, so the
/// shaft work removed is the cutting energy delivered. How much material the blade has taken
/// is read from the body's own cut geometry, never accumulated here: a blade merely touching
/// matter it is not fed into removes nothing further, however long it spins. The blade's pose
/// is the part's own, so no position rides along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SawHit {
    pub saw_id: MechId,
    pub entity: u32,
    /// Blade power absorbed by this contact this tick (W).
    pub power_w: f64,
}

/// Everything produced by one mechanical step to feed back into physics & server logic.
#[derive(Clone, Debug, Default)]
pub struct StepOutput {
    pub reactions: Vec<MechReaction>,
    pub strikes: Vec<CamStrike>,
    pub saw_hits: Vec<SawHit>,
    pub chamber_flows: Vec<ChamberFlow>,
}

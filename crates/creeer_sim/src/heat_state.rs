//! Temperature, moisture and char state on solids (G3.2 step 1,
//! docs/research/g3-fire-and-heat.md sections 4.2 and 8): the matter itself
//! carries its heat, held in [`SolidBody::heat`](crate::solid::SolidBody::heat)
//! as part of its spec, so a hot log stays hot in saves and replicates for
//! glow (step 9; transport lands with this step's codec). No behaviour is
//! attached yet: nothing in the player loop heats or cools a solid until the
//! reaction volumes of step 2+, when this module's [`Lump`] is stepped beside
//! the tick. Until then every solid sits at the temperature it was born or
//! severed with, which is exact because no heat source reaches one.
//!
//! Units: temperatures in kelvin, moisture as kg of water per kg of dry matter
//! (the forestry dry basis), charred as the fraction of the dry matter already
//! carbonised. All values come from pack data ([`SolidHeat::born`]) or from
//! the thermal step; the code holds no material constants except the modelling
//! choices stated here.

use crate::solid::SolidBody;
use creeer_materials::{Curve, Material, Refractory};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::det;
use creeer_thermal::{Enthalpy, Link, Medium, Network, NodeId, Shape};
use std::sync::Arc;

mod contact;
mod live;
pub use contact::{book_surface_joules, contact_share, effusivity};
mod refractory;
pub(crate) use refractory::service_loss_from;
pub use refractory::{
    RefractoryObs, RefractorySnapshot, RefractoryState, apply_bond_damage, service_loss,
    strength_fraction,
};

/// Room temperature (K) a solid is born at when no one says otherwise: the
/// enthalpy reference of `creeer_thermal` (20 degC, as built everywhere else).
pub const AMBIENT_K: f64 = 293.15;
/// Solids thicker than this (m, smallest extent) carry two thermal nodes
/// (surface shell, core); thinner ones one. A modelling threshold, labelled
/// as such (research step 1: starting value 0.08 m) — geometry, not material.
pub const TWO_NODE_OVER_M: f64 = 0.08;
/// Fraction of a two-node solid's mass in its surface shell: the one
/// shell weighting every enthalpy book uses, exported so the conduction
/// path reads it here instead of duplicating the literal (LAWS 12, one
/// path for each thing).
pub const SHELL_FRACTION: f64 = 0.25;

/// A solid's thermal and reaction state: intensive quantities, so a severed
/// fragment inherits them unchanged and the enthalpy books close by mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidHeat {
    /// Surface shell temperature (K).
    pub surface_k: f64,
    /// Core temperature (K). A stored state may carry a gradient even on a
    /// solid thin enough for one lump node; lumping collapses it by enthalpy
    /// (`Lump::from_solid`) and `sync_into` writes the collapsed value here.
    pub core_k: f64,
    /// Water held, kg per kg of dry matter (0 when dry or not a fuel).
    pub moisture_dry: f64,
    /// Dry matter already carbonised, as a fraction (0 for fresh wood, the
    /// fixed-carbon fraction for charcoal).
    pub charred: f64,
}

impl SolidHeat {
    /// Cold and dry at room temperature, nothing carbonised.
    pub fn cold() -> Self {
        Self {
            surface_k: AMBIENT_K,
            core_k: AMBIENT_K,
            moisture_dry: 0.0,
            charred: 0.0,
        }
    }

    /// Uniform `t` (K), dry, nothing carbonised (test and spawn shorthand).
    pub fn uniform(t: f64) -> Self {
        Self {
            surface_k: t,
            core_k: t,
            moisture_dry: 0.0,
            charred: 0.0,
        }
    }

    /// The state a solid of `material` is born with: room temperature, and the
    /// water and char its pack row states (`None` row: cold and dry).
    pub fn born(material: Option<&Material>) -> Self {
        let mut heat = Self::cold();
        if let Some(reaction) = material.and_then(|m| m.reaction.as_ref()) {
            heat.moisture_dry = reaction.born_moisture;
            heat.charred = reaction.born_char;
        }
        heat
    }

    /// The enthalpy-mean temperature (K) of this state in `material`: the
    /// single temperature whose specific enthalpy equals the mass-weighted
    /// enthalpy (25 % shell over 75 % core), found by inverting the row's
    /// enthalpy curve (`Enthalpy::temperature`, Newton to rounding). The
    /// arithmetic mass mean of the temperatures preserves enthalpy only
    /// where cp is constant; over a varying cp (granite's rises 790 to
    /// 1000 J/(kg K) by 500 degC) it does not, so the curve is inverted
    /// instead. This replaces the old `mean_k(two_node)`, which returned
    /// the surface temperature alone on a one-node solid and dropped the
    /// core's enthalpy from every book that used it.
    pub fn enthalpy_mean_k(&self, material: &Material) -> f64 {
        let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
        let guess = SHELL_FRACTION * self.surface_k + (1.0 - SHELL_FRACTION) * self.core_k;
        enthalpy.temperature(weighted_specific_enthalpy(&enthalpy, self), guess)
    }

    /// Whether every value is finite and in range (a codec trusts nothing).
    pub fn valid(&self) -> bool {
        self.surface_k.is_finite()
            && self.core_k.is_finite()
            && self.surface_k > 0.0
            && self.core_k > 0.0
            && self.moisture_dry.is_finite()
            && self.moisture_dry >= 0.0
            && (0.0..=1.0).contains(&self.charred)
    }
}

impl Default for SolidHeat {
    fn default() -> Self {
        Self::cold()
    }
}

/// Written as the four state values (surface K, core K, moisture kg/kg dry,
/// charred fraction) wherever a solid spec travels (save v25+, protocol 47+).
impl Encode for SolidHeat {
    fn encode(&self, w: &mut Writer) {
        w.f64(self.surface_k);
        w.f64(self.core_k);
        w.f64(self.moisture_dry);
        w.f64(self.charred);
    }
}

impl Decode for SolidHeat {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let heat = Self {
            surface_k: r.finite()?,
            core_k: r.finite()?,
            moisture_dry: r.finite()?,
            charred: r.finite()?,
        };
        if !heat.valid() {
            return Err(r.error("heat state out of range"));
        }
        Ok(heat)
    }
}

/// Exterior surface area (m2) of a solid from its cells: every face's area,
/// less twice each internal shared face (two cells' faces, neither exterior).
pub fn surface_area(solid: &SolidBody) -> f64 {
    let cells = solid.cells();
    let mut total = 0.0;
    for cell in cells.iter() {
        for i in 0..cell.faces.len() {
            total += cell.face_area(i);
        }
    }
    let shared: f64 = solid.shared_face_pairs().iter().map(|f| f.area).sum();
    (total - 2.0 * shared).max(0.0)
}

/// Smallest overall extent (m) of a solid: its thickness for the two-node
/// split (0 for an empty solid).
pub fn min_thickness(solid: &SolidBody) -> f64 {
    solid
        .bounds()
        .map_or(0.0, |(lo, hi)| (hi - lo).min_element())
}

/// How a lump trades heat with the air around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AmbientLink {
    /// Still air: the crate's natural-convection correlation at zero speed,
    /// plus radiation to the surroundings at the surface's emissivity.
    StillAir,
    /// A fixed conductance to the air's temperature (W/K): ground contact and
    /// test rigs, where the path is a stated number, not a correlation.
    Conductance(f64),
}

/// One solid as a small thermal island (research step 1): one enthalpy node,
/// or two (surface shell over core, conduction between) past
/// [`TWO_NODE_OVER_M`], linked to the air and the surroundings. Built from
/// the solid and its material row on demand; stepped beside the tick from
/// step 2 on. The lump's geometry is the stated approximation: links use the
/// exterior area and the shell/core conduction path of a concentric split
/// (interface 0.75^(2/3) of the area, centroids ~0.47x thickness apart:
/// the shell centroid of a 25% concentric shell sits at ~0.94 of the half
/// thickness, the core's at the centre).
#[derive(Debug)]
pub struct Lump {
    network: Network,
    surface: NodeId,
    core: Option<NodeId>,
    air: NodeId,
    surroundings: Option<NodeId>,
    refractory_row: Option<Refractory>,
    ultimate: Arc<Curve>,
    strength_at_ambient: f64,
    refractory_state: RefractoryState,
}

impl Lump {
    /// The lump of `solid` (mass from its cells and density, temperatures from
    /// its [`SolidHeat`]) in air at `air_k`/`pressure_pa`, seeing surroundings
    /// at `surroundings_k`, under `gravity` (m/s2) for natural convection.
    pub fn from_solid(
        solid: &SolidBody,
        material: &Material,
        air_k: f64,
        surroundings_k: f64,
        pressure_pa: f64,
        gravity: f64,
        link: AmbientLink,
    ) -> Self {
        let mass = solid.mass();
        assert!(mass > 0.0, "a lump needs a solid with mass");
        let area = surface_area(solid).max(1e-9);
        let thickness = min_thickness(solid);
        let two = thickness > TWO_NODE_OVER_M;
        let enthalpy = Arc::new(Enthalpy::new(&material.specific_heat, material.melting));
        let mut network = Network::new(gravity);
        let heat = &solid.heat;
        let (surface, core) = if two {
            let shell = network.add_mass(SHELL_FRACTION * mass, enthalpy.clone(), heat.surface_k);
            let core = network.add_mass((1.0 - SHELL_FRACTION) * mass, enthalpy, heat.core_k);
            (shell, Some(core))
        } else {
            // One node holds one temperature: collapse the gradient to its
            // enthalpy mean, inverting H, so the lump is born holding exactly
            // the solid's mass-weighted enthalpy (law 3: nothing invented).
            // `sync_into` then writes that one temperature to both fields —
            // the distribution is intentionally lost, the energy is not.
            let guess = SHELL_FRACTION * heat.surface_k + (1.0 - SHELL_FRACTION) * heat.core_k;
            let collapsed =
                enthalpy.temperature(weighted_specific_enthalpy(&enthalpy, heat), guess);
            (network.add_mass(mass, enthalpy, collapsed), None)
        };
        if let Some(core) = core {
            // Concentric conduction: interface area by the 2/3-power scaling of
            // the shell's mass share, path the centroid distance (~0.47x thickness).
            let interface = area * det::pow(1.0 - SHELL_FRACTION, 2.0 / 3.0);
            network.link(Link::Conduction {
                nodes: (surface, core),
                conductivity: Arc::new(material.conductivity.clone()),
                area: interface,
                length: (0.47 * thickness).max(1e-6),
            });
        }
        let air = network.add_fixed(air_k);
        let mut surroundings = None;
        match link {
            AmbientLink::StillAir => {
                let shape = if solid.grain.is_some() {
                    Shape::Cylinder(thickness.max(1e-6))
                } else {
                    let d = det::cbrt(6.0 * solid.volume() / std::f64::consts::PI);
                    Shape::Sphere(d.max(1e-6))
                };
                network.link(Link::Convection {
                    nodes: (surface, air),
                    medium: Medium::air(),
                    area,
                    shape,
                    speed: 0.0,
                    pressure: pressure_pa,
                });
                let around = network.add_fixed(surroundings_k);
                surroundings = Some(around);
                network.link(Link::Radiation {
                    nodes: (surface, around),
                    factor: material.emissivity * area,
                });
            }
            AmbientLink::Conductance(watts_per_kelvin) => {
                network.link(Link::Conductance {
                    nodes: (surface, air),
                    conductance: watts_per_kelvin,
                });
            }
        }
        let mean0 = SHELL_FRACTION * heat.surface_k + (1.0 - SHELL_FRACTION) * heat.core_k;
        Self {
            network,
            surface,
            core,
            air,
            surroundings,
            refractory_row: material.refractory,
            ultimate: Arc::new(material.ultimate_strength.clone()),
            strength_at_ambient: material.ultimate_strength.at(AMBIENT_K),
            refractory_state: RefractoryState::new(material.refractory, mean0),
        }
    }

    /// Steps the lump by `dt` seconds (backward Euler, ledgered inside),
    /// then advances the refractory damage hooks at the new node
    /// temperatures (step 7; inert without a refractory row).
    pub fn step(&mut self, dt: f64) {
        self.network.step(dt);
        let (surface, core) = (self.surface_k(), self.core_k());
        let hot = surface.max(core);
        let ratio = if self.strength_at_ambient > 0.0 {
            self.ultimate.at(hot) / self.strength_at_ambient
        } else {
            1.0
        };
        let loss = service_loss_from(self.refractory_row, ratio, hot);
        let mean = SHELL_FRACTION * surface + (1.0 - SHELL_FRACTION) * core;
        self.refractory_state.update(RefractoryObs {
            row: self.refractory_row,
            surface_k: surface,
            core_k: core,
            mean_k: mean,
            service_loss: loss,
        });
    }

    /// Sets the air and surroundings the lump trades against (K): a
    /// rig cycling a solid's environment (inversion counting reads
    /// the nodes that follow).
    pub fn set_ambient_k(&mut self, t: f64) {
        self.network.set_fixed(self.air, t);
        if let Some(around) = self.surroundings {
            self.network.set_fixed(around, t);
        }
    }

    /// Whether this lump carries a separate core node.
    pub fn two_node(&self) -> bool {
        self.core.is_some()
    }

    /// Surface shell temperature (K).
    pub fn surface_k(&self) -> f64 {
        self.network.temperature(self.surface)
    }

    /// Core temperature (K); the surface temperature on a one-node lump.
    pub fn core_k(&self) -> f64 {
        self.core.map_or_else(
            || self.network.temperature(self.surface),
            |core| self.network.temperature(core),
        )
    }

    /// Stored heat (J, from 20 degC) in the lump's nodes.
    pub fn stored_joules(&self) -> f64 {
        self.network.stored()
    }

    /// The lump's network (its ledger closes every step; tests read it here).
    pub fn network(&self) -> &Network {
        &self.network
    }

    /// Writes the lump's temperatures back into `solid.heat`, keeping its
    /// moisture and char fractions (chemistry is step 2's, not heat's). On a
    /// one-node lump both fields receive the single node temperature: the
    /// surface/core gradient is intentionally collapsed (it was collapsed
    /// again on the way in, by enthalpy inversion in `from_solid`), so a
    /// thin solid that was lumped and synced forgets its distribution but
    /// never its enthalpy.
    pub fn sync_into(&self, solid: &mut SolidBody) {
        solid.heat.surface_k = self.surface_k();
        solid.heat.core_k = self.core_k();
    }
}

/// Specific enthalpy (J/kg) of a state: the shell/core mass weighting the
/// two-node split uses, whatever the solid's thickness. Thickness decides
/// how many nodes a [`Lump`] carries; it never changes what the matter
/// holds, so bookkeeping has exactly one weighting (the old `two_node`
/// flag booked the surface temperature alone for thin solids and dropped
/// the core — see `SolidHeat::enthalpy_mean_k`).
fn weighted_specific_enthalpy(enthalpy: &Enthalpy, heat: &SolidHeat) -> f64 {
    SHELL_FRACTION * enthalpy.at(heat.surface_k) + (1.0 - SHELL_FRACTION) * enthalpy.at(heat.core_k)
}

/// Stored heat (J, from 20 degC) of `mass` kg of `material` in state `heat`:
/// always the mass-weighted enthalpy above. The moved-away half of a cut
/// books exactly this (removal tests), so severed and cut matter closes to
/// rounding at any thickness.
pub fn enthalpy_joules(material: &Material, mass: f64, heat: &SolidHeat) -> f64 {
    let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
    mass * weighted_specific_enthalpy(&enthalpy, heat)
}

//! Refractory runtime state (G3.2 step 7, research 2.4/5.4): the
//! damage hooks a hot solid accumulates while it is stepped —
//! thermal-gradient shock, quartz-inversion cycling, and strength
//! loss past the row service limit. Runtime state beside a thermal
//! node (on the [`super::Lump`] and on enclosure wall units), never
//! in `SolidHeat`: the persisted spec is unchanged (persistence of
//! this state is step 9's, recorded in `docs/future-improvements.md`).
//!
//! Every limit and increment comes from the material row's
//! `refractory` block (service limit, shock gradient, inversion
//! temperature and volume jump); a material with no row takes no
//! damage. The three stated mappings (ADR-0065 step-7 addendum):
//! gradient damage grows at `(excess/shock_gradient)` per thermal
//! diffusion time `tau = L^2 rho cp / k` of the solid (all row data
//! and its measured thickness); each completed inversion cycle adds
//! the row's fractional volume jump; service damage is the running
//! strength loss at the hottest node, the row strength curve times
//! a linear fall from the service limit to zero at twice the limit.

use super::{AMBIENT_K, SolidBody};
use crate::solid::{BondEnd, SolidCut};
use creeer_materials::{Material, Refractory};

/// Bond scatter ceiling (ADR-0059): `scatter_factor` spreads a
/// uniform factor over `[1-w, 1+w]`, `w = 2 * 0.25 * sqrt(3)`.
const SCATTER_CEILING: f64 = 1.0 + 0.866_025_403_784_438_6;

/// Thermal diffusion time (s) of a solid `thickness` (m) thick:
/// `L^2 / alpha`, `alpha = k / (rho cp)` from the row at ambient
/// (the gradient-relaxation timescale the shock rate divides by).
/// Infinite for a degenerate thickness or conductivity (no rate).
pub(crate) fn diffusion_tau_s(material: &Material, density: f64, thickness: f64) -> f64 {
    let k = material.conductivity.at(AMBIENT_K);
    let cp = material.specific_heat.at(AMBIENT_K);
    if thickness <= 0.0 || k <= 0.0 || density <= 0.0 || cp <= 0.0 {
        return f64::INFINITY;
    }
    thickness * thickness * density * cp / k
}

/// Strength retained (0..1) of `material` at temperature `t` (K):
/// its ultimate-strength curve ratio to the ambient value, and —
/// for a refractory row past its service limit — a linear fall to
/// zero at twice the limit (the row anchors where softening ends:
/// granite's limit is its solidus, clay's its slump onset).
pub fn strength_fraction(material: &Material, t: f64) -> f64 {
    let at_ambient = material.ultimate_strength.at(AMBIENT_K);
    let curve = if at_ambient > 0.0 {
        (material.ultimate_strength.at(t) / at_ambient).clamp(0.0, 1.0)
    } else {
        1.0
    };
    match material.refractory {
        Some(row) if t > row.service_limit => {
            curve * (1.0 - (t - row.service_limit) / row.service_limit).clamp(0.0, 1.0)
        }
        _ => curve,
    }
}

/// Strength loss (0..1) at `t`: one minus [`strength_fraction`].
pub fn service_loss(material: &Material, t: f64) -> f64 {
    1.0 - strength_fraction(material, t)
}

/// Service loss from a stored strength curve (the [`super::Lump`]
/// keeps the curve, not the whole row): the same mapping as
/// [`service_loss`] with the caller-supplied ratio.
pub(crate) fn service_loss_from(row: Option<Refractory>, curve_ratio: f64, t: f64) -> f64 {
    let curve = curve_ratio.clamp(0.0, 1.0);
    let kept = match row {
        Some(row) if t > row.service_limit => {
            curve * (1.0 - (t - row.service_limit) / row.service_limit).clamp(0.0, 1.0)
        }
        _ => curve,
    };
    1.0 - kept
}

/// One step's observation for [`RefractoryState::update`]:
/// `surface_k`/`core_k` the two node temperatures (equal on a
/// one-node solid, so no gradient); `mean_k` the mass-weighted
/// mean the inversion crossing reads; `dt` the step (s); `tau_s`
/// the solid's diffusion time; `service_loss` the caller-computed
/// strength loss at the hottest node (see [`service_loss`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractoryObs {
    pub row: Option<Refractory>,
    pub surface_k: f64,
    pub core_k: f64,
    pub mean_k: f64,
    pub dt: f64,
    pub tau_s: f64,
    pub service_loss: f64,
}

/// One solid's accumulated refractory damage, as three components
/// plus a seeded base (damage a rebuild states from a previous
/// runtime — the leak-port booking of step 7). Total damage is the
/// clamped sum; every component is monotone non-decreasing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractoryState {
    base: f64,
    gradient: f64,
    inversion: f64,
    service: f64,
    cycles: u32,
    armed: bool,
    above: Option<bool>,
}

impl RefractoryState {
    /// Fresh state for a solid whose mass-weighted mean temperature
    /// is `mean_k` (the inversion side starts there, unarmed: a
    /// completed cycle needs a crossing and a crossing back).
    pub fn new(row: Option<Refractory>, mean_k: f64) -> Self {
        Self {
            base: 0.0,
            gradient: 0.0,
            inversion: 0.0,
            service: 0.0,
            cycles: 0,
            armed: false,
            above: row.and_then(|r| r.inversion).map(|(t, _)| mean_k > t),
        }
    }

    /// State seeded with a damaged fraction stated by a rebuild
    /// (0..1, clamped): the leak area follows it from the first step.
    pub fn seeded(damage: f64, row: Option<Refractory>, mean_k: f64) -> Self {
        let mut state = Self::new(row, mean_k);
        state.base = damage.clamp(0.0, 1.0);
        state
    }

    /// Advances the damage by one step at the node's temperatures
    /// (see [`RefractoryObs`]). No refractory row: nothing accumulates.
    pub fn update(&mut self, obs: RefractoryObs) {
        let RefractoryObs {
            row,
            surface_k,
            core_k,
            mean_k,
            dt,
            tau_s,
            service_loss,
        } = obs;
        let Some(row) = row else { return };
        if let Some((t_inv, jump)) = row.inversion {
            let above = mean_k > t_inv;
            match self.above {
                None => self.above = Some(above),
                Some(prev) if prev != above => {
                    if self.armed {
                        self.cycles += 1;
                        self.inversion += jump;
                        self.armed = false;
                    } else {
                        self.armed = true;
                    }
                    self.above = Some(above);
                }
                _ => {}
            }
        }
        let excess = ((surface_k - core_k).abs() - row.shock_gradient).max(0.0);
        if excess > 0.0 && tau_s.is_finite() && tau_s > 0.0 {
            self.gradient += (excess / row.shock_gradient) * (dt / tau_s);
        }
        if service_loss > self.service {
            self.service = service_loss.clamp(0.0, 1.0);
        }
    }

    /// Total damaged fraction (0..1): seeded base plus the three
    /// accumulated components, clamped.
    pub fn damage(&self) -> f64 {
        (self.base + self.gradient + self.inversion + self.service).clamp(0.0, 1.0)
    }

    /// Gradient-shock damage accumulated.
    pub fn gradient_damage(&self) -> f64 {
        self.gradient.clamp(0.0, 1.0)
    }

    /// Quartz-inversion damage accumulated.
    pub fn inversion_damage(&self) -> f64 {
        self.inversion.clamp(0.0, 1.0)
    }

    /// Service-limit strength-loss damage (running maximum).
    pub fn service_damage(&self) -> f64 {
        self.service.clamp(0.0, 1.0)
    }

    /// Completed inversion cycles counted.
    pub fn cycles(&self) -> u32 {
        self.cycles
    }
}

impl super::Lump {
    /// Total refractory damage accumulated (0..1; 0 with no row).
    pub fn damage(&self) -> f64 {
        self.refractory_state.damage()
    }

    /// Gradient-shock damage component.
    pub fn damage_gradient(&self) -> f64 {
        self.refractory_state.gradient_damage()
    }

    /// Quartz-inversion damage component.
    pub fn damage_inversion(&self) -> f64 {
        self.refractory_state.inversion_damage()
    }

    /// Service-limit strength-loss damage component.
    pub fn damage_service(&self) -> f64 {
        self.refractory_state.service_damage()
    }

    /// Completed inversion cycles counted.
    pub fn inversion_cycles(&self) -> u32 {
        self.refractory_state.cycles()
    }
}

/// The bond-damage hook (ADR-0059 machinery, no new damage system):
/// a bond whose scatter tolerance `scatter_factor / (1 + w)` the
/// stated `damage` (0..1) reaches is severed in the solid's bond
/// derivation. Full damage severs every internal bond; zero severs
/// none. Single-cell solids carry no internal bonds (their damage
/// still books leak area at the registry — see ADR-0065 step 7).
pub fn apply_bond_damage(solid: &mut SolidBody, damage: f64) {
    if damage.is_nan() || damage <= 0.0 {
        return;
    }
    for bond in solid.bonds_with_law(None) {
        let (BondEnd::Cell(a), BondEnd::Cell(b)) = (bond.a, bond.b) else {
            continue;
        };
        let tolerance = crate::solid::bonds::scatter_factor((a, b)) / SCATTER_CEILING;
        if damage >= tolerance {
            solid.apply(SolidCut::Sever { a, b });
        }
    }
}

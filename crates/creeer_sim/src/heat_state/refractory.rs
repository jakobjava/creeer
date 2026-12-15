//! Refractory runtime state (G3.2 step 7, research 2.4/5.4): the
//! damage hooks a hot solid accumulates while it is stepped —
//! thermal-gradient shock, quartz-inversion cycling, and strength
//! loss past the row service limit. Runtime state beside a thermal
//! node (on the [`super::Lump`] and on enclosure wall units), never
//! in `SolidHeat`: the persisted spec is unchanged; the books ride
//! the fire step-9 enclosure snapshot instead ([`RefractorySnapshot`]).
//!
//! Every limit and increment comes from the material row's
//! `refractory` block (service limit, shock gradient, inversion
//! temperature and volume jump); a material with no row takes no
//! damage. The three stated mappings (ADR-0065 step-7 addendum):
//! gradient damage is episode-based — while the node-pair gradient
//! exceeds the row `shock_gradient`, the episode's peak excess is
//! tracked and its damage is `C_episode * (peak_excess/shock)^2`
//! (banked when the gradient falls back under the shock level);
//! a wall held at a steady operating gradient therefore stops
//! accumulating once its episode peak is set, while a fast ramp's
//! overshoot peak damages more than a slow ramp's quasi-steady
//! peak. Each completed inversion cycle adds the row's fractional
//! volume jump; service damage is the running strength loss at
//! the hottest node, the row strength curve times a linear fall
//! from the service limit to zero at twice the limit.

use super::{AMBIENT_K, SolidBody};
use crate::solid::bonds::SCATTER_HALF_WIDTH;
use crate::solid::{BondEnd, SolidCut};
use creeer_materials::{Material, Refractory};
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_math::det;

/// Gradient-episode damage scale (dimensionless, universal — not
/// per-material): one episode at peak excess equal to the shock
/// gradient damages this fraction. A labelled modelling constant
/// like step 1's two-node thickness; every material enters through
/// its row shock gradient and its measured node gradient.
const EPISODE_COEFF: f64 = 0.02;

/// Adds two nonnegative raw books, saturating at the largest finite
/// value: the books grow without a physical cap (only the damage()
/// reads clamp), but a saved snapshot must always encode finite.
fn book_add(a: f64, b: f64) -> f64 {
    let v = a + b;
    if v.is_finite() { v } else { f64::MAX }
}

/// Strength retained (0..1): the row strength-curve ratio at `t`
/// times, past the row service limit, a linear fall to zero at
/// twice the limit (the row anchors where softening ends:
/// granite's limit is its solidus, clay's its slump onset). The
/// one shared mapping behind [`strength_fraction`] (whole row)
/// and [`service_loss_from`] (a stored curve).
fn retained_fraction(row: Option<Refractory>, curve_ratio: f64, t: f64) -> f64 {
    let curve = curve_ratio.clamp(0.0, 1.0);
    match row {
        Some(row) if t > row.service_limit => {
            curve * (1.0 - (t - row.service_limit) / row.service_limit).clamp(0.0, 1.0)
        }
        _ => curve,
    }
}

/// Strength retained (0..1) of `material` at temperature `t` (K).
pub fn strength_fraction(material: &Material, t: f64) -> f64 {
    let at_ambient = material.ultimate_strength.at(AMBIENT_K);
    let ratio = if at_ambient > 0.0 {
        material.ultimate_strength.at(t) / at_ambient
    } else {
        1.0
    };
    retained_fraction(material.refractory, ratio, t)
}

/// Strength loss (0..1) at `t`: one minus [`strength_fraction`].
pub fn service_loss(material: &Material, t: f64) -> f64 {
    1.0 - strength_fraction(material, t)
}

/// Service loss from a stored strength curve (the [`super::Lump`]
/// keeps the curve, not the whole row): the same mapping as
/// [`service_loss`] with the caller-supplied ratio.
pub(crate) fn service_loss_from(row: Option<Refractory>, curve_ratio: f64, t: f64) -> f64 {
    1.0 - retained_fraction(row, curve_ratio, t)
}

/// One step's observation for [`RefractoryState::update`]:
/// `surface_k`/`core_k` the two node temperatures (equal on a
/// one-node solid, so no gradient); `mean_k` the mass-weighted
/// mean the inversion crossing reads; `service_loss` the
/// caller-computed strength loss at the hottest node (see
/// [`service_loss`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractoryObs {
    pub row: Option<Refractory>,
    pub surface_k: f64,
    pub core_k: f64,
    pub mean_k: f64,
    pub service_loss: f64,
}

/// One solid's accumulated refractory damage, as three components
/// plus a seeded base (damage a rebuild states from a previous
/// runtime — the leak-port booking of step 7). Total damage is the
/// clamped sum; every component is monotone non-decreasing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractoryState {
    base: f64,
    gradient_banked: f64,
    episode_peak_excess: f64,
    episode_damage: f64,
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
            gradient_banked: 0.0,
            episode_peak_excess: 0.0,
            episode_damage: 0.0,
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
                        // Raw books are unbounded above (clamped only
                        // at the damage() reads) but saturate finite:
                        // a wall cycling for years must still encode.
                        self.inversion = book_add(self.inversion, jump);
                        self.armed = false;
                    } else {
                        self.armed = true;
                    }
                    self.above = Some(above);
                }
                _ => {}
            }
        }
        // Gradient episode: while the gradient exceeds the shock
        // level, track the episode's peak excess; its damage is
        // the quadratic episode mapping, banked when the gradient
        // falls back under the shock level. A steady operating
        // gradient therefore holds a constant damage (its episode
        // peak), never consuming the wall hour by hour.
        let excess = (surface_k - core_k).abs() - row.shock_gradient;
        if excess > 0.0 {
            if excess > self.episode_peak_excess {
                self.episode_peak_excess = excess;
                let ratio = excess / row.shock_gradient;
                let damage = EPISODE_COEFF * det::pow(ratio, 2.0);
                self.episode_damage = if damage.is_finite() { damage } else { f64::MAX };
            }
        } else if self.episode_peak_excess > 0.0 {
            self.gradient_banked = book_add(self.gradient_banked, self.episode_damage);
            self.episode_peak_excess = 0.0;
            self.episode_damage = 0.0;
        }
        if service_loss > self.service {
            self.service = service_loss.clamp(0.0, 1.0);
        }
    }

    /// Total damaged fraction (0..1): seeded base plus the three
    /// accumulated components, clamped.
    pub fn damage(&self) -> f64 {
        (self.base + self.gradient_banked + self.episode_damage + self.inversion + self.service)
            .clamp(0.0, 1.0)
    }

    /// Gradient-shock damage accumulated (banked episodes plus the
    /// open episode's peak damage).
    pub fn gradient_damage(&self) -> f64 {
        (self.gradient_banked + self.episode_damage).clamp(0.0, 1.0)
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

    /// This state's exact continuation snapshot (fire step 9: the
    /// counters are runtime history a rebuild from `SolidHeat`
    /// cannot re-derive, so a saved wall resumes its damage).
    pub fn snapshot(&self) -> RefractorySnapshot {
        RefractorySnapshot {
            base: self.base,
            gradient_banked: self.gradient_banked,
            episode_peak_excess: self.episode_peak_excess,
            episode_damage: self.episode_damage,
            inversion: self.inversion,
            service: self.service,
            cycles: self.cycles,
            armed: self.armed,
            above: self.above,
        }
    }

    /// Replaces this state with a snapshot's exact books.
    pub fn restore(&mut self, s: RefractorySnapshot) {
        self.base = s.base;
        self.gradient_banked = s.gradient_banked;
        self.episode_peak_excess = s.episode_peak_excess;
        self.episode_damage = s.episode_damage;
        self.inversion = s.inversion;
        self.service = s.service;
        self.cycles = s.cycles;
        self.armed = s.armed;
        self.above = s.above;
    }
}

/// One [`RefractoryState`]'s exact books (see [`RefractoryState::snapshot`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractorySnapshot {
    pub base: f64,
    pub gradient_banked: f64,
    pub episode_peak_excess: f64,
    pub episode_damage: f64,
    pub inversion: f64,
    pub service: f64,
    pub cycles: u32,
    pub armed: bool,
    /// Inversion side last seen (`None` before the first observation).
    pub above: Option<bool>,
}

impl Encode for RefractorySnapshot {
    fn encode(&self, w: &mut Writer) {
        for v in [
            self.base,
            self.gradient_banked,
            self.episode_peak_excess,
            self.episode_damage,
            self.inversion,
            self.service,
        ] {
            w.f64(v);
        }
        w.u32(self.cycles);
        w.u8(u8::from(self.armed));
        match self.above {
            None => w.u8(0),
            Some(b) => w.u8(1 + u8::from(b)),
        }
    }
}

impl Decode for RefractorySnapshot {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let mut v = [0.0f64; 6];
        for slot in &mut v {
            *slot = r.finite()?;
        }
        let cycles = r.u32()?;
        let armed = match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(r.error("unknown armed flag")),
        };
        let above = match r.u8()? {
            0 => None,
            1 => Some(false),
            2 => Some(true),
            _ => return Err(r.error("unknown inversion side")),
        };
        let s = Self {
            base: v[0],
            gradient_banked: v[1],
            episode_peak_excess: v[2],
            episode_damage: v[3],
            inversion: v[4],
            service: v[5],
            cycles,
            armed,
            above,
        };
        // Raw books are unbounded above: the producer accumulates
        // inversion cycles and banked episodes without a cap (saturating
        // finite) and only the damage() reads clamp to [0, 1]. The
        // decoder therefore bounds them at finite (the `finite` reads
        // above) and >= 0, exactly as the producer emits them; the
        // episode excess is a temperature difference (K, >= 0).
        let ok = [
            s.base,
            s.gradient_banked,
            s.episode_damage,
            s.inversion,
            s.service,
        ]
        .iter()
        .all(|x| *x >= 0.0)
            && s.episode_peak_excess >= 0.0;
        if !ok {
            return Err(r.error("refractory snapshot out of range"));
        }
        Ok(s)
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

    /// The lump's refractory books, exactly (fire step 9 snapshot).
    pub fn refractory_snapshot(&self) -> RefractorySnapshot {
        self.refractory_state.snapshot()
    }

    /// Restores refractory books from a snapshot.
    pub fn restore_refractory(&mut self, s: RefractorySnapshot) {
        self.refractory_state.restore(s);
    }
}

/// Bond-damage hook (ADR-0059): a bond whose scatter tolerance the stated
/// `damage` (0..1) reaches is severed. Full damage severs all; zero none.
/// Single-cell solids carry no internal bonds (damage still books leak).
pub fn apply_bond_damage(solid: &mut SolidBody, damage: f64) {
    if damage.is_nan() || damage <= 0.0 {
        return;
    }
    for bond in solid.bonds_with_law(None) {
        let (BondEnd::Cell(a), BondEnd::Cell(b)) = (bond.a, bond.b) else {
            continue;
        };
        let tolerance = crate::solid::bonds::scatter_factor((a, b)) / (1.0 + SCATTER_HALF_WIDTH);
        if damage >= tolerance {
            solid.apply(SolidCut::Sever { a, b });
        }
    }
}

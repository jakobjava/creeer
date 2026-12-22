//! A loose heap of fuel burning in the open (ADR-0127): what its own shape
//! gives a [`Hearth`]. The heap is a cone at the angle of repose with voids
//! between its lumps. From its mass now follow the skin that radiates, the
//! floor it stands on, and the air its own heat draws through it:
//!
//! - **Draught:** hot gas in the voids is lighter than the air outside, so
//!   air comes in at the foot of the slope and rises through the lumps. The
//!   buoyancy `(rho_ambient - rho_hot) g h` over the slant path is spent on
//!   the packed bed's resistance (Ergun 1952: viscous plus inertial).
//! - **Spread:** the heap is a row of slabs one lump thick, in lump order,
//!   from the side it was lit. Slabs radiate to their neighbours across the
//!   voids, and lumps within a slab to one another (the radiation term of a
//!   packed bed's effective conductivity, Schotte 1960: `4 F sigma T^3 d`).
//!   Each slab draws its own air, so a heap lit at one side draws little.
//!
//! Everything is a function of the hearth's state now, so nothing here needs
//! saving. Units: m, kg, W, K, m3/s at ambient.

use super::Hearth;
use super::booking::air_transport;
use creeer_materials::species::R;
use creeer_math::det;
use creeer_thermal::STEFAN_BOLTZMANN;
use std::f64::consts::PI;
use std::ops::Range;

/// Ergun's viscous and inertial constants (Ergun 1952, packed columns).
const ERGUN_VISCOUS: f64 = 150.0;
const ERGUN_INERTIAL: f64 = 1.75;
const GRAVITY_M_S2: f64 = 9.806_65;
/// Mean molar mass of air (kg/mol).
const AIR_KG_MOL: f64 = 0.028_96;

/// How a heap lies: its matter's packing and the floor under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heap {
    /// Share of the heap's volume that is gaps between lumps.
    pub voids: f64,
    /// Mass per heap volume, gaps included (kg/m3).
    pub bulk_density: f64,
    /// Lump size (m).
    pub lump_m: f64,
    /// Tangent of the angle of repose.
    pub repose_tan: f64,
    /// Skin that can see the surroundings at most (m2), and floor area at most.
    pub most_skin_m2: f64,
    pub floor_m2: f64,
    /// Conductance of the floor per area (W/(m2 K)).
    pub floor_w_m2_k: f64,
}

/// The cone a heap forms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub radius_m: f64,
    pub height_m: f64,
    pub volume_m3: f64,
}

impl Cone {
    fn slant_m(&self) -> f64 {
        (self.radius_m * self.radius_m + self.height_m * self.height_m).sqrt()
    }

    fn skin_m2(&self) -> f64 {
        PI * self.radius_m * self.slant_m()
    }

    fn foot_m2(&self) -> f64 {
        PI * self.radius_m * self.radius_m
    }
}

impl Heap {
    /// The cone `mass_kg` of it stands as.
    pub fn cone(&self, mass_kg: f64) -> Cone {
        let volume_m3 = mass_kg.max(0.0) / self.bulk_density;
        let radius_m = det::cbrt(3.0 * volume_m3 / (PI * self.repose_tan));
        Cone {
            radius_m,
            height_m: radius_m * self.repose_tan,
            volume_m3,
        }
    }

    fn cone_of(&self, hearth: &Hearth) -> Cone {
        self.cone(hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum())
    }

    /// The slabs of `count` lumps across `cone`, each a run of lump indices.
    fn slabs(&self, count: usize, cone: &Cone) -> Vec<Range<usize>> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = ((2.0 * cone.radius_m / self.lump_m).floor() as usize).clamp(1, count.max(1));
        (0..n).map(|s| s * count / n..(s + 1) * count / n).collect()
    }

    /// The lumps at the side the heap is lit from (its first slab).
    pub fn lit_side(&self, hearth: &Hearth) -> Range<usize> {
        let cone = self.cone_of(hearth);
        self.slabs(hearth.lumps.len(), &cone).swap_remove(0)
    }

    /// States the heap's shape now on `hearth`: the skin shared out over the
    /// lumps, the bed's section, and the floor it conducts into.
    pub fn shape(&self, hearth: &mut Hearth) {
        if hearth.lumps.is_empty() {
            return;
        }
        let cone = self.cone_of(hearth);
        let foot = cone.foot_m2().min(self.floor_m2);
        if foot <= 0.0 {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let skin = cone.skin_m2().min(self.most_skin_m2) / hearth.lumps.len() as f64;
        for h in &mut hearth.lumps {
            h.radiation_area_m2 = skin;
        }
        hearth.cfg.bed_cross_section_m2 = foot;
        hearth.cfg.wall_conductance_w_per_k = self.floor_w_m2_k * foot;
    }

    /// Air the heap's own heat draws through it now (m3/s at ambient).
    pub fn draught_m3_s(&self, hearth: &Hearth) -> f64 {
        if hearth.lumps.is_empty() {
            return 0.0;
        }
        let cone = self.cone_of(hearth);
        let slabs = self.slabs(hearth.lumps.len(), &cone);
        // Air enters over the lower half of the slope.
        #[allow(clippy::cast_precision_loss)]
        let inlet = 0.5 * cone.skin_m2() / slabs.len() as f64;
        let (amb, p) = (hearth.cfg.ambient_k, hearth.cfg.pressure_pa);
        let rho = |t: f64| p * AIR_KG_MOL / (R * t);
        let open = self.voids * self.voids * self.voids;
        let packed = 1.0 - self.voids;
        let d = self.lump_m;
        slabs
            .iter()
            .map(|s| {
                let t = mean_k(hearth, s);
                if t <= amb {
                    return 0.0;
                }
                let drive = (rho(amb) - rho(t)) * GRAVITY_M_S2 * cone.height_m / cone.slant_m();
                let viscosity = air_transport(t).0 * rho(t);
                let a = ERGUN_VISCOUS * viscosity * packed * packed / (open * d * d);
                let b = ERGUN_INERTIAL * rho(t) * packed / (open * d);
                let v = ((a * a + 4.0 * b * drive).sqrt() - a) / (2.0 * b);
                v * inlet * amb / t
            })
            .sum()
    }

    /// Radiation between the heap's lumps over `dt` s: slab to slab
    /// (implicit, so any step is stable) and within each slab. Every joule
    /// one lump loses another gains.
    pub fn spread(&self, hearth: &mut Hearth, dt: f64) {
        if hearth.lumps.is_empty() {
            return;
        }
        let cone = self.cone_of(hearth);
        let slabs = self.slabs(hearth.lumps.len(), &cone);
        let exchange = hearth.emissivity / (2.0 - hearth.emissivity) * STEFAN_BOLTZMANN;
        let section = cone.volume_m3 / (2.0 * cone.radius_m);
        let heat: Vec<f64> = slabs.iter().map(|s| capacity(hearth, s)).collect();
        let t: Vec<f64> = slabs.iter().map(|s| mean_k(hearth, s)).collect();
        if heat.iter().any(|c| *c <= 0.0) {
            return;
        }
        // Within a slab each lump trades with the slab over its own section.
        for (s, slab) in slabs.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let each = heat[s] / slab.len() as f64;
            let r = hearth.lumps[slab.start].radius_m;
            let g = 4.0 * exchange * t[s] * t[s] * t[s] * PI * r * r;
            let share = g * dt / (each + g * dt);
            for h in &mut hearth.lumps[slab.clone()] {
                let q = share * h.lump.heat_capacity_j_k() * (t[s] - h.lump.temperature_k());
                h.lump.add_sensible_j(q);
            }
        }
        // Slab to slab: (C + dt sum G) T' - dt G T'_neighbour = C T.
        let link: Vec<f64> = t
            .windows(2)
            .map(|w| exchange * section * (w[0] * w[0] + w[1] * w[1]) * (w[0] + w[1]) * dt)
            .collect();
        let after = tridiagonal(&heat, &link, &t);
        for (i, g) in link.iter().enumerate() {
            let q = g * (after[i] - after[i + 1]);
            give(hearth, &slabs[i], -q);
            give(hearth, &slabs[i + 1], q);
        }
    }

    /// Gives `joules` to the lit side.
    pub fn light(&self, hearth: &mut Hearth, joules: f64) {
        if !hearth.lumps.is_empty() {
            let side = self.lit_side(hearth);
            give(hearth, &side, joules);
        }
    }

    /// The lit side's temperature (K) and heat capacity (J/K).
    pub fn lit_side_heat(&self, hearth: &Hearth) -> Option<(f64, f64)> {
        (!hearth.lumps.is_empty()).then(|| {
            let side = self.lit_side(hearth);
            (mean_k(hearth, &side), capacity(hearth, &side))
        })
    }
}

fn capacity(hearth: &Hearth, slab: &Range<usize>) -> f64 {
    hearth.lumps[slab.clone()]
        .iter()
        .map(|h| h.lump.heat_capacity_j_k())
        .sum()
}

/// Mean temperature of a slab, by heat capacity.
fn mean_k(hearth: &Hearth, slab: &Range<usize>) -> f64 {
    let (mut c, mut ct) = (0.0, 0.0);
    for h in &hearth.lumps[slab.clone()] {
        let each = h.lump.heat_capacity_j_k();
        c += each;
        ct += each * h.lump.temperature_k();
    }
    if c > 0.0 {
        ct / c
    } else {
        hearth.cfg.ambient_k
    }
}

/// Shares `joules` over a slab by heat capacity.
fn give(hearth: &mut Hearth, slab: &Range<usize>, joules: f64) {
    let c = capacity(hearth, slab);
    if c <= 0.0 {
        return;
    }
    for h in &mut hearth.lumps[slab.clone()] {
        let q = joules * h.lump.heat_capacity_j_k() / c;
        h.lump.add_sensible_j(q);
    }
}

/// Solves the slab chain (Thomas algorithm): `heat[i]` on the diagonal with
/// the links to its neighbours, right side `heat[i] * t[i]`.
fn tridiagonal(heat: &[f64], link: &[f64], t: &[f64]) -> Vec<f64> {
    let n = heat.len();
    let left = |i: usize| if i > 0 { link[i - 1] } else { 0.0 };
    let right = |i: usize| if i + 1 < n { link[i] } else { 0.0 };
    let (mut c, mut x) = (vec![0.0; n], vec![0.0; n]);
    for i in 0..n {
        let (pc, px) = if i > 0 {
            (c[i - 1], x[i - 1])
        } else {
            (0.0, 0.0)
        };
        let m = heat[i] + left(i) + right(i) - left(i) * pc;
        c[i] = right(i) / m;
        x[i] = (heat[i] * t[i] + left(i) * px) / m;
    }
    for i in (0..n.saturating_sub(1)).rev() {
        x[i] += c[i] * x[i + 1];
    }
    x
}

#[cfg(test)]
#[path = "heap_tests.rs"]
mod tests;

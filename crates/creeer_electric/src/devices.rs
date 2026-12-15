//! The nonlinear and stateful devices: diodes and LEDs, batteries, solar modules, DC
//! machines. Each is a parameter set; the shipped parameter sets are pack data
//! (`data/electric/devices.ron`, loaded as [`crate::DeviceTable`]), so a pack can state a new
//! device with no code change (LAWS law 2). The stepping equations are here; the numbers
//! are not.

use creeer_materials::Curve;
use creeer_math::det;
use std::sync::Arc;

/// Boltzmann's constant over the elementary charge (V/K): the thermal voltage per kelvin.
pub const K_OVER_Q: f64 = 8.617_333_262e-5;

/// The temperature (K) entering the exponential laws. At or below 0 K the thermal voltage
/// is 0 and the laws' slopes are 0·inf = NaN (audit M3), so temperatures under 1 K are
/// held at 1 K: a numerical floor far outside any operating range, where the laws stay
/// finite and positive-sloped instead of undefined.
fn kelvin(t: f64) -> f64 {
    t.max(1.0)
}

/// A junction diode (Shockley's law with series resistance), or an LED.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diode {
    /// Saturation current I_s (A) and emission coefficient n.
    pub saturation: f64,
    pub emission: f64,
    /// Series resistance R_s (Ω).
    pub series: f64,
    /// The fraction of its power an LED gives off as light (its wall-plug efficiency); 0 for
    /// a plain diode.
    pub light: f64,
}

impl Diode {
    /// The junction's current (A) and its slope (S) at junction voltage `v` and temperature
    /// `t` (K).
    pub fn junction(&self, v: f64, t: f64) -> (f64, f64) {
        let nvt = self.emission * K_OVER_Q * kelvin(t);
        let e = det::exp(v / nvt);
        (self.saturation * (e - 1.0), self.saturation * e / nvt)
    }

    /// Newton's junction voltage limited (SPICE's pnjlim): above the critical voltage, a
    /// step up of more than 2·n·V_T is taken on the logarithm instead, so the exponential
    /// cannot overflow and Newton converges from any start.
    pub fn limit(&self, new: f64, old: f64, t: f64) -> f64 {
        let nvt = self.emission * K_OVER_Q * kelvin(t);
        let critical = nvt * det::ln(nvt / (std::f64::consts::SQRT_2 * self.saturation));
        if new > critical && (new - old).abs() > 2.0 * nvt {
            if old > 0.0 {
                let arg = 1.0 + (new - old) / nvt;
                if arg > 0.0 {
                    old + nvt * det::ln(arg)
                } else {
                    critical
                }
            } else {
                nvt * det::ln(new / nvt)
            }
        } else {
            new
        }
    }
}

/// A battery: a kinetic battery model (Manwell & McGowan 1993) for its charge, a Thevenin
/// circuit for its voltage.
///
/// - Its charge sits in two wells: what the electrodes can give at once (a fraction `c` of
///   it) and what must first diffuse to them; the bound charge flows to the available as
///   k·(h₂ − h₁), the wells' heights the charge over their size. Drawn hard, the available
///   well empties first and the voltage collapses with charge still inside: the rate effect
///   Peukert's law describes, without losing a coulomb (rested, the battery recovers it).
/// - Its terminal voltage: the open-circuit voltage at the available well's level, less
///   R₀·I and an RC pair's voltage (charge transfer and diffusion, τ = R₁·C₁).
#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    /// Open-circuit voltage (V) against state of charge (0–1).
    pub ocv: Arc<Curve>,
    /// Capacity (C).
    pub capacity: f64,
    /// Series resistance R₀ (Ω), and the RC pair (Ω, F).
    pub r0: f64,
    pub r1: f64,
    pub c1: f64,
    /// The available well's share `c`, and the rate constant k (1/s) between the wells.
    pub available: f64,
    pub rate: f64,
    /// Below this terminal voltage its protection disconnects it (V).
    pub cutoff: f64,
    /// How far above its open-circuit voltage its terminal must rise before its
    /// protection reconnects it (V): the disconnect/reconnect hysteresis, so a battery
    /// hovering at the cutoff does not chatter on and off (pack data, audit m8).
    pub reconnect: f64,
}

impl Battery {
    /// The open-circuit voltage at the available well's level `h1` (0–1).
    pub fn open_circuit(&self, h1: f64) -> f64 {
        self.ocv.at(h1.clamp(0.0, 1.0))
    }

    /// The chemical energy (J) in a well of size `size` (fraction of the capacity) filled to
    /// height `h` (0–1): ∫ OCV dq.
    pub fn energy(&self, size: f64, h: f64) -> f64 {
        size * self.capacity * self.ocv.integral(0.0, h.clamp(0.0, 1.0))
    }
}

/// A solar module: the single-diode model, I = I_pv − I₀·(e^((V + R_s·I)/(a·N_s·V_T)) − 1)
/// − (V + R_s·I)/R_p, with I_pv and I₀ following irradiance and temperature (Villalva,
/// Gazoli & Filho, IEEE Trans. Power Electronics 24(5), 2009, eqs. 3–7).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolarModule {
    /// Cells in series.
    pub cells: f64,
    /// At standard test conditions (1000 W/m², 25 °C): short-circuit current (A), open-circuit
    /// voltage (V), and their temperature coefficients (A/K, V/K).
    pub short_circuit: f64,
    pub open_circuit: f64,
    pub current_coefficient: f64,
    pub voltage_coefficient: f64,
    /// Diode ideality a, series and parallel resistances (Ω).
    pub ideality: f64,
    pub series: f64,
    pub parallel: f64,
    /// Area (m²) and the fraction of light it absorbs (the rest is reflected).
    pub area: f64,
}

/// Standard test conditions: irradiance (W/m²) and cell temperature (K).
pub const STC: (f64, f64) = (1000.0, 298.15);

impl SolarModule {
    /// I_pv (A) and I₀ (A) at irradiance `g` (W/m²) and cell temperature `t` (K)
    /// (Villalva's eqs. 4 and 7; I_pv,n ≈ I_sc,n·(R_p + R_s)/R_p).
    ///
    /// The linear temperature fits are clamped where they leave their valid range, so
    /// extreme temperatures cannot flip I₀'s sign (audit M3): the photocurrent and
    /// short-circuit brackets are held at ≥ 0 A, V_oc(T) is held at ≥ one thermal
    /// voltage (the KC200GT's fit crosses zero near 566 K; beyond it the module
    /// degrades toward a low-voltage device instead of a negative-slope diode), and
    /// the exponent V_oc/(a·N_s·V_T) is held at ≤ 50 (near 0 K the thermal voltage
    /// vanishes, the exponent explodes, and I₀ would underflow to 0 and the law to
    /// 0·inf = NaN). Inside the valid range none of the clamps engage and the values
    /// are Villalva's exactly.
    pub fn sources(&self, g: f64, t: f64) -> (f64, f64) {
        let dt = t - STC.1;
        let ipv_n = self.short_circuit * (self.parallel + self.series) / self.parallel;
        let ipv = (ipv_n + self.current_coefficient * dt).max(0.0) * g / STC.0;
        let avt = self.thermal_voltage(t);
        let isc = (self.short_circuit + self.current_coefficient * dt).max(0.0);
        let voc = (self.open_circuit + self.voltage_coefficient * dt).max(avt);
        let x = (voc / avt).min(50.0);
        let i0 = isc / (det::exp(x) - 1.0);
        (ipv, i0)
    }

    /// The diode's a·N_s·V_T at temperature `t` (V).
    pub fn thermal_voltage(&self, t: f64) -> f64 {
        self.ideality * self.cells * K_OVER_Q * kelvin(t)
    }
}

/// A permanent-magnet DC machine: back-EMF k·ω, torque k·I (k in V·s/rad = N·m/A), its
/// armature R_a and L_a, its rotor's inertia and viscous friction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DcMachine {
    /// Torque (and back-EMF) constant k.
    pub constant: f64,
    /// Armature resistance (Ω) and inductance (H).
    pub resistance: f64,
    pub inductance: f64,
    /// Rotor inertia (kg·m²) and viscous friction (N·m·s/rad).
    pub inertia: f64,
    pub friction: f64,
}

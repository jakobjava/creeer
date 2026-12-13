//! Gases' viscosity and thermal conductivity, pure and mixed, at low pressure.
//!
//! - **Viscosity** by Chapman–Enskog with a Lennard-Jones potential: η = 26.69·√(M·T)/(σ²·Ω)
//!   µP (M in g/mol, σ in Å — the stated `lj_sigma_angstrom`, never metres), the collision
//!   integral Ω(2,2)* by Neufeld, Janzen and Aziz's fit (J. Chem. Phys. 57, 1972, 1100).
//!   Parameters from GRI-Mech 3.0's transport data, carried in pack data
//!   (`data/chemistry/real.ron`). A species stating dilute-gas coefficients (IAPWS 2008)
//!   is transported by those fits instead: its polarity puts plain Lennard-Jones 30 % off.
//! - **Thermal conductivity** by the modified Eucken correction, λ = (η/M)·(1.32·c_v + 1.77·R)
//!   (Poling, Prausnitz and O'Connell, §10-3); a dilute-stating species by IAPWS's 2011 fit.
//!   Measured against reference data: viscosities within 2.5 %; conductivities of monatomic
//!   gases, hydrogen and steam within 1 %, of N₂, O₂, CO₂ and CH₄ 4–8 % high (the modified
//!   Eucken form's known bias for polyatomic gases; Eucken's own is as much low).
//! - **Mixtures** by Wilke's rule for the viscosity and the same weights (Mason and Saxena)
//!   for the conductivity.

use crate::system::System;
use creeer_materials::species::R;
use creeer_math::det;

/// Neufeld et al.'s Ω(2,2)* at reduced temperature `t` (T·k/ε), 0.3 ≤ T* ≤ 100 to 0.1 %.
fn omega22(t: f64) -> f64 {
    1.161_45 * det::pow(t, -0.148_74)
        + 0.524_87 * det::exp(-0.773_20 * t)
        + 2.161_78 * det::exp(-2.437_87 * t)
}

/// A dilute-gas fit's denominator Σ cᵢ/T̄ⁱ at reduced temperature T̄ = t/tc.
fn dilute_sum(coeffs: &[f64], t: f64, tc: f64) -> f64 {
    let tr = t / tc;
    coeffs
        .iter()
        .enumerate()
        .map(|(i, c)| c / det::pow(tr, i as f64))
        .sum()
}

/// Dilute-gas viscosity (Pa·s) from stated IAPWS η₀ coefficients: 100·√T̄/Σ Hᵢ/T̄ⁱ µPa·s.
fn dilute_viscosity(h: &[f64], t: f64, tc: f64) -> f64 {
    100.0 * (t / tc).sqrt() / dilute_sum(h, t, tc) * 1e-6
}

/// Dilute-gas thermal conductivity (W/(m·K)) from stated IAPWS λ₀ coefficients:
/// √T̄/Σ Lᵢ/T̄ⁱ mW/(m·K).
fn dilute_conductivity(l: &[f64], t: f64, tc: f64) -> f64 {
    (t / tc).sqrt() / dilute_sum(l, t, tc) * 1e-3
}

/// Gas `j` of `sys`'s viscosity (Pa·s) and thermal conductivity (W/(m·K)) at `t`, if its
/// parameters are known: its stated dilute-gas fits where it states them (at T over its
/// own `critical_t`), else Chapman–Enskog from its stated Lennard-Jones σ (Å) and ε/k.
pub fn pure(sys: &System, j: usize, t: f64) -> Option<(f64, f64)> {
    let s = &sys.species[j];
    let m = s.molar_mass;
    let cv = s.cp(t) - R;
    if let Some((h, l)) = &s.steam_dilute {
        let tc = s.critical_t?;
        return Some((dilute_viscosity(h, t, tc), dilute_conductivity(l, t, tc)));
    }
    let (sigma, epsilon) = (s.lj_sigma_angstrom?, s.lj_epsilon_k?);
    let eta = 26.69 * (m * 1e3 * t).sqrt() / (sigma * sigma * omega22(t / epsilon)) * 1e-7;
    Some((eta, eta / m * (1.32 * cv + 1.77 * R)))
}

/// A gas mixture's viscosity (Pa·s) and thermal conductivity (W/(m·K)) with `moles` of each
/// species at `t`: Wilke's rule over the gases whose parameters are known (the others, traces
/// at most where this is asked, are left out).
pub fn mixture(sys: &System, moles: &[f64], t: f64) -> (f64, f64) {
    let known: Vec<(f64, f64, f64, f64)> = (0..sys.gases)
        .filter(|&j| moles[j] > 0.0)
        .filter_map(|j| {
            pure(sys, j, t).map(|(eta, lambda)| (moles[j], sys.species[j].molar_mass, eta, lambda))
        })
        .collect();
    let total: f64 = known.iter().map(|k| k.0).sum();
    let phi = |i: &(f64, f64, f64, f64), j: &(f64, f64, f64, f64), a: f64, b: f64| -> f64 {
        let root = 1.0 + (a / b).sqrt() * det::pow(j.1 / i.1, 0.25);
        root * root / (8.0 * (1.0 + i.1 / j.1)).sqrt()
    };
    let (mut eta, mut lambda) = (0.0, 0.0);
    for i in &known {
        let (den_eta, den_lambda) = known.iter().fold((0.0, 0.0), |(e, l), j| {
            (
                e + j.0 / total * phi(i, j, i.2, j.2),
                l + j.0 / total * phi(i, j, i.2, j.2),
            )
        });
        eta += i.0 / total * i.2 / den_eta;
        lambda += i.0 / total * i.3 / den_lambda;
    }
    (eta, lambda)
}

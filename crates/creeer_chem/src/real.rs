//! What makes gases and liquids not ideal, for the species whose pack rows state the
//! constants: a gas's second virial coefficient (its fugacity, ln φ = B·p/RT) by the
//! Tsonopoulos correlation, and a liquid's molar volume (its density, and the Poynting
//! factor on its fugacity) by a stated saturated-density curve where there is one,
//! else by the Rackett equation in the Yamada–Gunn form anchored at a measured density.
//!
//! The constants live in pack data (`data/chemistry/real.ron`, merged onto each
//! species by name in `creeer_materials::species`): critical points, acentric factors
//! and Rackett parameters from B. E. Poling, J. M. Prausnitz and J. P. O'Connell, The
//! Properties of Gases and Liquids, 5th ed. (2001), appendix A (water's critical point
//! IAPWS-95, its density curve IAPWS's auxiliary equation, Wagner & Pruß 1993, sampled
//! into the sidecar's points); Tsonopoulos, AIChE J. 20 (1974) 263, polar terms from
//! C. Tsonopoulos and J. L. Heidman, Fluid Phase Equilibria 57 (1990) 261; densities at
//! 298.15 K from the CRC Handbook. A species stating no constants is ideal here.

use creeer_materials::species::{R, Species};
use creeer_math::det;

/// Saturated liquid density (kg/m³) at `t` (K) from stated (T, density) points:
/// linear in T between points, held at the ends.
fn liquid_density(points: &[(f64, f64)], t: f64) -> Option<f64> {
    let (first_t, first_d) = points.first()?;
    if t <= *first_t {
        return Some(*first_d);
    }
    let &(last_t, last_d) = points.last()?;
    if t >= last_t {
        return Some(last_d);
    }
    let i = points.partition_point(|p| p.0 < t);
    let (t0, d0) = points[i - 1];
    let (t1, d1) = points[i];
    Some(d0 + (d1 - d0) * (t - t0) / (t1 - t0))
}

/// The species' second virial coefficient at `t` (m³/mol): B·p_c/(R·T_c) = f⁰ + ω·f¹ +
/// f² (Tsonopoulos, reduced temperature T_c/T). `None` where its row states no
/// critical constants or the correlation does not hold for it (`virial` not true).
pub fn second_virial(s: &Species, t: f64) -> Option<f64> {
    if s.virial != Some(true) {
        return None;
    }
    let (tc, pc, omega) = (s.critical_t?, s.critical_p?, s.acentric?);
    let (a, b) = (s.polar_a.unwrap_or(0.0), s.polar_b.unwrap_or(0.0));
    let tr = tc / t;
    let (tr2, tr3, tr6) = (tr * tr, tr * tr * tr, det::pow(tr, 6.0));
    let tr8 = tr6 * tr2;
    let f0 = 0.1445 - 0.330 * tr - 0.1385 * tr2 - 0.0121 * tr3 - 0.000_607 * tr8;
    let f1 = 0.0637 + 0.331 * tr2 - 0.423 * tr3 - 0.008 * tr8;
    let f2 = a * tr6 - b * tr8;
    Some((f0 + omega * f1 + f2) * R * tc / pc)
}

/// The species' liquid molar volume at `t` (m³/mol). Stated density points win
/// (molar mass over the interpolated saturated density); otherwise Rackett from its
/// density at 298.15 K: V = V_ref·Z_RA^((1 − T_r)^(2/7) − (1 − T_r,ref)^(2/7)) with
/// T_r = T/T_c, which holds for most liquids to 2 % (water's by its stated curve
/// instead: Rackett is 4 % low for water at 373 K and 9 % at 550 K). `None` at or
/// above its critical temperature, or with no liquid stated.
pub fn liquid_volume(s: &Species, t: f64) -> Option<f64> {
    if s.critical_t.is_some_and(|tc| t >= tc) {
        return None;
    }
    if let Some(points) = &s.liquid_density_points {
        return liquid_density(points, t).map(|d| s.molar_mass / d);
    }
    let density = s.density_298?;
    if density <= 0.0 {
        return None;
    }
    let (z_ra, tc) = (s.rackett_z?, s.critical_t?);
    let tau = |x: f64| det::pow(1.0 - x / tc, 2.0 / 7.0);
    let reference = s.molar_mass / density;
    Some(reference * det::pow(z_ra, tau(t) - tau(298.15)))
}

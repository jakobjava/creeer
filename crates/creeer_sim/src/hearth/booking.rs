//! Booking helpers for the hearth step: packed-bed film correlation
//! and the exact-element volatile booking (step-4 minor 1), split out
//! for the 400-line limit.

use creeer_chem::System;
use creeer_materials::elements::atomic_weight;
use creeer_math::det;

/// Kinematic viscosity and O2-in-air diffusivity at `t` (m2/s), from their
/// 293 K values (1.6e-5 and 2.0e-5, Incropera air tables) scaled by the
/// kinetic-theory exponents (nu ~ T^1.7, D ~ T^1.75): standard property
/// scalings, stated here once.
pub(super) fn air_transport(t: f64) -> (f64, f64) {
    let ratio = t / 293.15;
    (
        1.6e-5 * det::pow(ratio, 1.7),
        2.0e-5 * det::pow(ratio, 1.75),
    )
}

/// Packed-bed film coefficient (m/s) at a particle of diameter `d_p` in a
/// superficial velocity `v` (m/s): Wakao-Kaguei, `Sh = 2 + 1.1 Re^0.6
/// Sc^(1/3)` (Incropera's packed-bed correlation; the `Sh = 2` stagnant
/// sphere limit at no flow). Re on superficial velocity and particle size.
pub(super) fn film_coeff_m_s(v_super: f64, d_p: f64, t_gas: f64) -> f64 {
    let (nu, diff) = air_transport(t_gas);
    let re = v_super * d_p / nu;
    let sc = nu / diff;
    let sh = if re > 0.0 {
        2.0 + 1.1 * det::pow(re, 0.6) * det::pow(sc, 1.0 / 3.0)
    } else {
        2.0
    };
    sh * diff / d_p
}

/// Species mole vector booking one lump's volatile *elements* into the
/// parcel (step-4 minor 1): the lump's exact element book
/// (`volatile_elements` kg C/H/O/N, secondary-loss carbon included) is
/// split over CO/CO2/H2O/H2/CH4/N2/C(gr)/O2 so every element total lands
/// exactly, guided by the row proxy (`volatile_species` kg per species,
/// a rounded fit whose rounding alone broke a 1e-9 carbon ledger).
/// Construction, deterministic: N2 carries all nitrogen; CH4 takes the
/// proxy's methane (clamped to the element totals); H2O takes the
/// proxy's steam (clamped likewise); H2 takes the remaining hydrogen;
/// the remaining carbon and oxygen split over CO/CO2, with any carbon
/// the oxygen cannot carry falling out as graphite (secondary-loss
/// carbon is pure C in the element book) and any oxygen the carbon
/// cannot carry left as O2. Element kg convert at the standard atomic
/// weights; returns (moles, gas-phase volatile moles booked).
#[allow(clippy::too_many_arguments)]
pub(super) fn volatile_parcel(
    sys: &System,
    elements_kg: (f64, f64, f64, f64),
    proxy_kg: (f64, f64, f64, f64, f64, f64),
    i_co: usize,
    i_co2: usize,
    i_h2o: usize,
    i_h2: usize,
    i_ch4: usize,
    i_n2: usize,
    i_o2: usize,
    i_cgr: usize,
) -> (Vec<f64>, f64) {
    let (c_kg, h_kg, o_kg, n_kg) = elements_kg;
    let m_c = atomic_weight(6) * 1e-3;
    let m_h = atomic_weight(1) * 1e-3;
    let m_o = atomic_weight(8) * 1e-3;
    let m_n = atomic_weight(7) * 1e-3;
    let (t_c, t_h, t_o, t_n) = (c_kg / m_c, h_kg / m_h, o_kg / m_o, n_kg / m_n);
    let mol = |kg: f64, j: usize| kg / sys.species[j].molar_mass;
    let n2 = (t_n / 2.0).max(0.0);
    let ch4 = mol(proxy_kg.4, i_ch4)
        .clamp(0.0, t_c.max(0.0))
        .min((t_h.max(0.0)) / 4.0);
    let h_left = (t_h - 4.0 * ch4).max(0.0);
    let h2o = mol(proxy_kg.2, i_h2o)
        .clamp(0.0, t_o.max(0.0))
        .min(h_left / 2.0);
    let h2 = (h_left - 2.0 * h2o) / 2.0;
    let c1 = (t_c - ch4).max(0.0);
    let o1 = (t_o - h2o).max(0.0);
    let (co, co2, cgr, o2) = if o1 < c1 {
        (o1, 0.0, c1 - o1, 0.0)
    } else if o1 <= 2.0 * c1 {
        (2.0 * c1 - o1, o1 - c1, 0.0, 0.0)
    } else {
        (0.0, c1, 0.0, (o1 - 2.0 * c1) / 2.0)
    };
    let mut parcel = vec![0.0; sys.species.len()];
    parcel[i_co] = co;
    parcel[i_co2] = co2;
    parcel[i_h2o] = h2o;
    parcel[i_h2] = h2;
    parcel[i_ch4] = ch4;
    parcel[i_n2] = n2;
    parcel[i_o2] = o2;
    parcel[i_cgr] = cgr;
    let gas_mol = co + co2 + h2o + h2 + ch4 + n2 + o2;
    (parcel, gas_mol)
}

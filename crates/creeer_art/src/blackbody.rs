//! Blackbody glow colour from temperature (G3.2 fire step 8, research
//! section 5.7; art token `hot`, `docs/art-style.md` section 3.5): the
//! Planck spectrum integrated against the CIE 1931 2-degree colour
//! matching functions, converted to sRGB chromaticity. This replaces the
//! sandbox's ad-hoc linear ramp (`physics_view.rs` before step 8): one
//! shared integration, cached in a 2048-entry lookup table by quantized
//! temperature (research 5.7) so a frame's glow costs an interpolation,
//! not an integral. The table holds chromaticity only (brightest
//! linear channel normalized to 1 at each temperature): no caller
//! books an `epsilon * sigma * T^4` strength through it yet — the
//! sandbox keeps its own ad-hoc presentation strength
//! (`physics_view::incandescent`), and planet glow from replicated
//! temperature waits for step 9.
//!
//! The colour matching table is the CIE 1931 2-degree XYZ standard
//! observer at 5 nm steps, 380-780 nm (the colour-vision laboratory
//! values as carried by the colour-science project, BSD-3-Clause;
//! `cvrl.org/database` ciexyz31). Temperatures are kelvin. Below the
//! Draper point (798 K, about 525 degC) a blackbody emits no visible
//! light a player could see, so [`glow_srgb`] returns `None` there and
//! cold matter is pixel-identical (LAWS 4: no pop at the boundary).

use crate::colour::Srgb;
use creeer_math::det;
use std::sync::OnceLock;

/// The Draper point (K): visible glow begins (research 5.7).
pub const DRAPER_K: f64 = 798.0;
/// Top of the lookup table (K): past it the colour holds the last entry
/// (forge beds reach 1623 K; nothing in the game glows hotter).
pub const LUT_TOP_K: f64 = 2400.0;
/// Lookup entries (research 5.7: a 2048-entry LUT by quantized T).
const LUT_ENTRIES: usize = 2048;

/// CIE 1931 2-degree XYZ colour matching functions, 380-780 nm at 5 nm
/// steps (81 rows; see the module docs for the source).
pub(crate) const CMF: [[f64; 3]; 81] = [
    [0.0014, 0.0000, 0.0065],
    [0.0022, 0.0001, 0.0105],
    [0.0042, 0.0001, 0.0201],
    [0.0076, 0.0002, 0.0362],
    [0.0143, 0.0004, 0.0679],
    [0.0232, 0.0006, 0.1102],
    [0.0435, 0.0012, 0.2074],
    [0.0776, 0.0022, 0.3713],
    [0.1344, 0.0040, 0.6456],
    [0.2148, 0.0073, 1.0391],
    [0.2839, 0.0116, 1.3856],
    [0.3285, 0.0168, 1.6230],
    [0.3483, 0.0230, 1.7471],
    [0.3481, 0.0298, 1.7826],
    [0.3362, 0.0380, 1.7721],
    [0.3187, 0.0480, 1.7441],
    [0.2908, 0.0600, 1.6692],
    [0.2511, 0.0739, 1.5281],
    [0.1954, 0.0910, 1.2876],
    [0.1421, 0.1126, 1.0419],
    [0.0956, 0.1390, 0.8130],
    [0.0580, 0.1693, 0.6162],
    [0.0320, 0.2080, 0.4652],
    [0.0147, 0.2586, 0.3533],
    [0.0049, 0.3230, 0.2720],
    [0.0024, 0.4073, 0.2123],
    [0.0093, 0.5030, 0.1582],
    [0.0291, 0.6082, 0.1117],
    [0.0633, 0.7100, 0.0782],
    [0.1096, 0.7932, 0.0573],
    [0.1655, 0.8620, 0.0422],
    [0.2257, 0.9149, 0.0298],
    [0.2904, 0.9540, 0.0203],
    [0.3597, 0.9803, 0.0134],
    [0.4334, 0.9950, 0.0087],
    [0.5121, 1.0000, 0.0057],
    [0.5945, 0.9950, 0.0039],
    [0.6784, 0.9786, 0.0027],
    [0.7621, 0.9520, 0.0021],
    [0.8425, 0.9154, 0.0018],
    [0.9163, 0.8700, 0.0017],
    [0.9786, 0.8163, 0.0014],
    [1.0263, 0.7570, 0.0011],
    [1.0567, 0.6949, 0.0010],
    [1.0622, 0.6310, 0.0008],
    [1.0456, 0.5668, 0.0006],
    [1.0026, 0.5030, 0.0003],
    [0.9384, 0.4412, 0.0002],
    [0.8544, 0.3810, 0.0002],
    [0.7514, 0.3210, 0.0001],
    [0.6424, 0.2650, 0.0000],
    [0.5419, 0.2170, 0.0000],
    [0.4479, 0.1750, 0.0000],
    [0.3608, 0.1382, 0.0000],
    [0.2835, 0.1070, 0.0000],
    [0.2187, 0.0816, 0.0000],
    [0.1649, 0.0610, 0.0000],
    [0.1212, 0.0446, 0.0000],
    [0.0874, 0.0320, 0.0000],
    [0.0636, 0.0232, 0.0000],
    [0.0468, 0.0170, 0.0000],
    [0.0329, 0.0119, 0.0000],
    [0.0227, 0.0082, 0.0000],
    [0.0158, 0.0057, 0.0000],
    [0.0114, 0.0041, 0.0000],
    [0.0081, 0.0029, 0.0000],
    [0.0058, 0.0021, 0.0000],
    [0.0041, 0.0015, 0.0000],
    [0.0029, 0.0010, 0.0000],
    [0.0020, 0.0007, 0.0000],
    [0.0014, 0.0005, 0.0000],
    [0.0010, 0.0004, 0.0000],
    [0.0007, 0.0002, 0.0000],
    [0.0005, 0.0002, 0.0000],
    [0.0003, 0.0001, 0.0000],
    [0.0002, 0.0001, 0.0000],
    [0.0002, 0.0001, 0.0000],
    [0.0001, 0.0000, 0.0000],
    [0.0001, 0.0000, 0.0000],
    [0.0001, 0.0000, 0.0000],
    [0.0000, 0.0000, 0.0000],
];

/// Planck spectral radiance at wavelength `lambda_m` (m) and temperature
/// `kelvin` (K), in the law's own units (the integral's scale cancels in
/// the chromaticity, so the constants' SI values are used verbatim).
fn planck(lambda_m: f64, kelvin: f64) -> f64 {
    // B(lambda) = (2 h c^2 / lambda^5) / (exp(h c / (lambda k T)) - 1).
    const H: f64 = 6.626_070_15e-34;
    const C: f64 = 299_792_458.0;
    const K: f64 = 1.380_649e-23;
    let x = H * C / (lambda_m * K * kelvin);
    2.0 * H * C * C / det::pow(lambda_m, 5.0) / (det::exp(x) - 1.0).max(f64::MIN_POSITIVE)
}

/// CIE XYZ of a blackbody at `kelvin` (K): Simpson's rule over the 5 nm
/// table (80 intervals). The absolute scale is the spectrum's; callers
/// normalize.
fn blackbody_xyz(kelvin: f64) -> [f64; 3] {
    let mut xyz = [0.0; 3];
    for (i, cmf) in CMF.iter().enumerate() {
        let lambda_nm = 380.0 + 5.0 * i as f64;
        let weight = if i == 0 || i == CMF.len() - 1 {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        };
        let radiance = weight * planck(lambda_nm * 1e-9, kelvin);
        xyz[0] += radiance * cmf[0];
        xyz[1] += radiance * cmf[1];
        xyz[2] += radiance * cmf[2];
    }
    xyz
}

/// Linear sRGB chromaticity of a blackbody at `kelvin` (K): XYZ through
/// the IEC 61966-2-1 inverse matrix, negatives clamped (out-of-gamut
/// spectral colours sit on the gamut edge), brightest channel 1.
pub fn blackbody_linear(kelvin: f64) -> [f64; 3] {
    let [x, y, z] = blackbody_xyz(kelvin);
    let rgb = [
        (3.2406 * x - 1.5372 * y - 0.4986 * z).max(0.0),
        (-0.9689 * x + 1.8758 * y + 0.0415 * z).max(0.0),
        (0.0557 * x - 0.2040 * y + 1.0570 * z).max(0.0),
    ];
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    if peak > 0.0 {
        rgb.map(|c| c / peak)
    } else {
        rgb
    }
}

/// The blackbody colour at `kelvin` (K) by direct Planck integration
/// (the reference the lookup table is checked against; `None` below the
/// Draper point or for a non-finite temperature).
pub fn planck_srgb(kelvin: f64) -> Option<Srgb> {
    if !kelvin.is_finite() || kelvin < DRAPER_K {
        return None;
    }
    Some(Srgb::from_linear(blackbody_linear(kelvin)))
}

/// The LUT's linear chromaticities, built once from the integration
/// (2048 entries, `DRAPER_K`..=`LUT_TOP_K`).
fn lut() -> &'static [[f64; 3]; LUT_ENTRIES] {
    static LUT: OnceLock<[[f64; 3]; LUT_ENTRIES]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [[0.0; 3]; LUT_ENTRIES];
        for (i, entry) in table.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)] // 2048 steps
            let kelvin = DRAPER_K + (LUT_TOP_K - DRAPER_K) * i as f64 / (LUT_ENTRIES - 1) as f64;
            *entry = blackbody_linear(kelvin);
        }
        table
    })
}

/// The glow colour at `kelvin` (K) from the lookup table (linear
/// interpolation in linear light between quantized entries; `None`
/// below the Draper point or for a non-finite temperature, the last
/// entry held past `LUT_TOP_K`).
pub fn glow_srgb(kelvin: f64) -> Option<Srgb> {
    if !kelvin.is_finite() || kelvin < DRAPER_K {
        return None;
    }
    let table = lut();
    #[allow(clippy::cast_precision_loss)] // table position
    let at = ((kelvin.min(LUT_TOP_K) - DRAPER_K) / (LUT_TOP_K - DRAPER_K)
        * (LUT_ENTRIES - 1) as f64)
        .clamp(0.0, (LUT_ENTRIES - 1) as f64);
    #[allow(clippy::cast_possible_truncation)] // at is clamped to the table
    let lo = (at.floor() as usize).min(LUT_ENTRIES - 2);
    let frac = at - lo as f64;
    let rgb = core::array::from_fn(|c| table[lo][c] * (1.0 - frac) + table[lo + 1][c] * frac);
    Some(Srgb::from_linear(rgb))
}

/// The ramp's generated values for the style board (fire step 8):
/// (temperature K, colour) every 100 K from 800 K to 2000 K. These are
/// generated values awaiting the user's approval as golden images
/// (art-style section 11.5) — entries, not approvals.
pub fn ramp() -> Vec<(f64, Srgb)> {
    (800..=2000)
        .step_by(100)
        .filter_map(|k| planck_srgb(f64::from(k)).map(|c| (f64::from(k), c)))
        .collect()
}

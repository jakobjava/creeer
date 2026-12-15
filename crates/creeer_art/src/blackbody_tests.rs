//! Fire step 8, T4 (research 5.7, gates in step 8): the glow ramp's
//! lookup table matches a direct Planck integration to ΔE00 < 2 over
//! the stated range (the Draper point to 2000 K), and the integration
//! itself matches the cited Charity blackbody anchors where those
//! anchors are sound (1500 K and 2000 K; at 1000 K Charity's published
//! value sits ΔE00 about 3.3 from the CIE Planck locus — recorded in
//! ADR-0065's step-8 addendum, not used as an oracle). Honesty
//! (fix round 1, R8): the 1 nm reference here shares the CMF table,
//! the XYZ-to-sRGB matrix and the Planck formula with the LUT
//! builder, so the DeltaE00 < 2 assert proves quantisation plus
//! interpolation only (1 nm interpolated sampling + Simpson vs the
//! LUT's quantized-temperature linear interpolation). External
//! agreement is only at the in-repo Charity anchors above.

use super::blackbody::{CMF, DRAPER_K, blackbody_linear, glow_srgb, planck_srgb};
use crate::colour::{Srgb, difference};
use creeer_math::det;

/// One interpolated matching-function value at wavelength `lambda_nm`
/// (the shipped 5 nm nodes, linear between them).
fn cmf_at(lambda_nm: f64) -> [f64; 3] {
    let at = ((lambda_nm - 380.0) / 5.0).clamp(0.0, 80.0);
    #[allow(clippy::cast_possible_truncation)] // at is clamped to the table
    let lo = (at.floor() as usize).min(79);
    let frac = at - lo as f64;
    core::array::from_fn(|c| CMF[lo][c] * (1.0 - frac) + CMF[lo + 1][c] * frac)
}

/// The reference colour: Planck integrated at 1 nm (Simpson over 400
/// intervals) against the interpolated matching functions.
fn reference_srgb(kelvin: f64) -> Srgb {
    const H: f64 = 6.626_070_15e-34;
    const C: f64 = 299_792_458.0;
    const K: f64 = 1.380_649e-23;
    let mut xyz = [0.0; 3];
    for i in 0..=400 {
        let lambda_nm = 380.0 + i as f64;
        let weight = if i == 0 || i == 400 {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        };
        let lambda_m = lambda_nm * 1e-9;
        let x = H * C / (lambda_m * K * kelvin);
        let radiance = weight * 2.0 * H * C * C / det::pow(lambda_m, 5.0) / (det::exp(x) - 1.0);
        let cmf = cmf_at(lambda_nm);
        xyz[0] += radiance * cmf[0];
        xyz[1] += radiance * cmf[1];
        xyz[2] += radiance * cmf[2];
    }
    let [x, y, z] = xyz;
    let rgb = [
        (3.2406 * x - 1.5372 * y - 0.4986 * z).max(0.0),
        (-0.9689 * x + 1.8758 * y + 0.0415 * z).max(0.0),
        (0.0557 * x - 0.2040 * y + 1.0570 * z).max(0.0),
    ];
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    Srgb::from_linear(rgb.map(|c| c / peak))
}

#[test]
fn glow_lut_matches_planck_integration() {
    let mut worst = 0.0f64;
    let mut worst_k = 0.0f64;
    let mut k = DRAPER_K;
    while k <= 2000.0 {
        let lut = glow_srgb(k).expect("above the Draper point glows");
        let reference = reference_srgb(k);
        let de = difference(lut, reference);
        if de > worst {
            (worst, worst_k) = (de, k);
        }
        assert!(
            de < 2.0,
            "LUT vs Planck at {k:.0} K: {lut} vs {reference}, ΔE00 {de:.2} over the 2 gate"
        );
        k += 25.0;
    }
    println!("glow LUT worst ΔE00 {worst:.3} at {worst_k:.0} K over 798-2000 K");
}

#[test]
fn planck_matches_the_sound_charity_anchors() {
    // Charity's blackbody sRGB (cited at physics_view.rs before step 8):
    // 1500 K #ff6d00, 2000 K #ff8912. Measured ΔE00 of the CIE
    // integration against them: about 1.9 and 0.4 (the 1000 K anchor,
    // #ff3800, measures about 3.3 — its green sits off the Planck
    // locus; see ADR-0065 step-8 addendum).
    for (kelvin, anchor) in [(1500.0, "#ff6d00"), (2000.0, "#ff8912")] {
        let mine = planck_srgb(kelvin).expect("glows");
        let want = Srgb::parse(anchor).expect("anchor parses");
        let de = difference(mine, want);
        println!("{kelvin:.0} K: mine {mine}, Charity {want}, ΔE00 {de:.2}");
        assert!(de < 2.0, "{kelvin:.0} K anchor off by ΔE00 {de:.2}");
    }
}

#[test]
fn ramp_is_dark_below_the_draper_point_and_red_first() {
    assert_eq!(glow_srgb(DRAPER_K - 1.0), None, "below Draper: no glow");
    assert_eq!(glow_srgb(f64::NAN), None, "no temperature, no glow");
    // The ramp's shape: red pinned at full, green then blue rising with
    // temperature (the Planck locus through the forge range).
    let mut prev = [0u8; 3];
    let mut k = 800.0;
    while k <= 2000.0 {
        let c = glow_srgb(k).expect("glows").0;
        assert_eq!(c[0], 255, "red is the peak channel at {k:.0} K: {c:?}");
        assert!(
            c[1] >= prev[1] && c[2] >= prev[2],
            "green/blue rise monotonically at {k:.0} K: {c:?} after {prev:?}"
        );
        prev = c;
        k += 50.0;
    }
    // The integration and the table agree on the brightest channel's
    // normalization (chromaticity only, never a brightness).
    assert_eq!(blackbody_linear(1200.0)[0], 1.0);
}

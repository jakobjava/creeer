//! Slider-crank geometry (research g3-sawmill §1.5): a crank of radius `r`
//! (m) turning about its centre, a pitman of pin-to-pin length `l` (m)
//! joining the crank pin to a slider that translates along the axis through
//! the crank centre. θ is measured from that axis at top dead centre.
//!
//! Requires `l > r` (a shorter pitman cannot turn a full revolution); built
//! elements enforce it, these formulas assume it.

use creeer_math::det;

/// The slider's distance from the crank centre along its axis (m) at crank
/// angle `theta` (rad): `r·cosθ + √(l² − r²sin²θ)`. Ranges over
/// `[l − r, l + r]`; the stroke is exactly `2r`, whatever `l`.
pub fn crank_slider_x(theta: f64, crank_radius: f64, pitman_len: f64) -> f64 {
    let (s, c) = det::sin_cos(theta);
    crank_radius * c + (pitman_len * pitman_len - crank_radius * crank_radius * s * s).sqrt()
}

/// dx/dθ (m/rad) at crank angle `theta` (rad):
/// `−r·sinθ·(1 + r·cosθ/√(l² − r²sin²θ))`. Zero at both dead centres
/// (θ = 0, π), peaked near mid-stroke at ≈1.05·r. A force F (N) on the
/// slider reflects to the crank as the torque F·dx/dθ (N·m), by virtual work.
pub fn crank_slider_jacobian(theta: f64, crank_radius: f64, pitman_len: f64) -> f64 {
    let (s, c) = det::sin_cos(theta);
    let d = (pitman_len * pitman_len - crank_radius * crank_radius * s * s).sqrt();
    -crank_radius * s * (1.0 + crank_radius * c / d)
}

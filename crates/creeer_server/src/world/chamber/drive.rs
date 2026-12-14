//! Chamber hinge-drive helpers (split from `world/chamber.rs` for the
//! 400-line limit): equilibrium angle + hinge-joint lookup.

use super::*;

impl ServerWorld {
    /// Board angle whose wedge volume equals the booked moles'
    /// equilibrium volume at ambient pressure (bisection on the
    /// station-gap volume, monotone in angle).
    pub(super) fn equilibrium_theta(&self, assembly: &Assembly) -> f64 {
        let g = &assembly.chamber.geom;
        let v_eq = assembly.chamber.moles() * creeer_materials::species::R * g.air_temperature_k
            / assembly.ambient_pressure_pa;
        let volume_at = |theta: f64| {
            let (sin_t, cos_t) = (creeer_math::det::sin(theta), creeer_math::det::cos(theta));
            let gaps: Vec<f64> = g
                .stations
                .iter()
                .map(|s| (s.along_m * sin_t + assembly.face_offset_m * (cos_t - 1.0)).max(0.0))
                .collect();
            g.volume_from_gaps_m3(&gaps)
        };
        let (mut lo, mut hi) = (-0.05f64, 1.2f64);
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            if volume_at(mid) < v_eq {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }
}

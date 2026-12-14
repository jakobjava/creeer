//! A post in the ground (G2.4, ADR-0033): the soil round its buried length as springs at its
//! nodes, each a joint to the ground beside it (the Winkler model of laterally loaded piles,
//! with Broms' 1964 ultimate pressures; Reese & Van Impe, *Single Piles and Pile Groups under
//! Lateral Loading*, 2011).
//!
//! - **Across:** the soil's subgrade reaction, k_h = n_h·z/d for its friction (Terzaghi 1955)
//!   and 67·c/d for its cohesion (Davisson 1970), up to its ultimate pressure 3·K_p·σ'_v·d
//!   (Broms, cohesionless) plus 9·c·d below 1.5·d (Broms, cohesive; none above), each over
//!   the span Δz the node stands for. A short post's capacity is then Broms' by integration.
//! - **Along:** skin friction β·σ'_v·π·d·Δz with β = (1 − sin φ)·tan(⅔·φ) (Fellenius'
//!   β-method; timber on soil δ = ⅔·φ) plus the adhesion of its cohesion α·c, α = 0.5 (an
//!   estimate); pulled past it the post comes out. Pressed, the foot also bears (`tip`).
//! - **About:** the skin friction's torque round the post.
//!
//! Mixed soils (both c and φ) take both terms summed: Broms treats them apart (a
//! simplification recorded in `docs/future-improvements.md`).

use creeer_math::det;
use creeer_physics::structure::JointLaw;

/// A loose ground, as the geology gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soil {
    /// Bulk density (kg/m³), friction angle (rad), cohesion (Pa).
    pub density: f64,
    pub friction: f64,
    pub cohesion: f64,
    /// Its spring numbers, from its geology row (T08, ADR-0079): slip at the
    /// ultimate pressure as a share of a post's diameter (dimensionless; p–y
    /// curves reach their ultimate at about 3–10 % of d, Reese & Van Impe),
    /// stiffness-proportional damping c (s) and the interaction exponent e
    /// (dimensionless, EN 1995-1-1 §8.3.3's form).
    pub ultimate_slip_share: f64,
    pub soil_damping: f64,
    pub soil_interaction: f64,
}

/// The most friction a soil may state (rad): 55 degrees. Every real soil and
/// rock-fill lies below about 50 degrees (the shipped packs reach 42 degrees),
/// while the bearing factors below (Meyerhof's exp(pi*tan(phi))*K_p, and
/// K_p = tan^2(45 degrees + phi/2)) race to infinity as phi nears 90 degrees.
/// The geology loader refuses rows at or past this bound; this constant is the
/// same bound at the API (the terrain crate has no building dependency, so the
/// loader states the number with a cross-reference, checked by its own tests).
pub const MAX_FRICTION_RAD: f64 = 55.0 * std::f64::consts::PI / 180.0;

/// Terzaghi's n_h (N/m³) for a friction angle φ: loose sand (30°) 2.2 MN/m³ to dense (40°)
/// 7.0 MN/m³, dry (Terzaghi 1955, as Reese & Van Impe tabulate it), straight between.
fn n_h(friction: f64) -> f64 {
    let degrees = friction.to_degrees();
    let t = ((degrees - 30.0) / 10.0).clamp(0.0, 1.0);
    2.2e6 + t * (7.0e6 - 2.2e6)
}

impl Soil {
    /// The shared boundary checks of [`Soil::spring`] and [`Soil::tip`] (audit
    /// M3/M4): named-message asserts, so a caller handing in numbers no packing
    /// loader would admit stops here with the offending input named, instead of
    /// manufacturing an infinite, NaN or negative law downstream. The server's
    /// one caller (`posts.rs`) passes only a real member's thickness and a
    /// depth clamped to >= 0.01 m, so these never fire in play.
    fn check_common(&self, d: f64, z: f64, g: f64) {
        assert!(
            d.is_finite() && d > 0.0,
            "soil spring/tip: post diameter d {d} m is not finite and positive"
        );
        assert!(
            z.is_finite() && z >= 0.0,
            "soil spring/tip: depth z {z} m is not finite and >= 0"
        );
        assert!(
            g.is_finite() && g > 0.0,
            "soil spring/tip: gravity g {g} m/s^2 is not finite and positive"
        );
        assert!(
            self.density.is_finite() && self.density >= 0.0,
            "soil density {} kg/m^3 is not finite and >= 0",
            self.density
        );
        assert!(
            self.cohesion.is_finite() && self.cohesion >= 0.0,
            "soil cohesion {} Pa is not finite and >= 0",
            self.cohesion
        );
        assert!(
            self.friction.is_finite() && self.friction >= 0.0 && self.friction < MAX_FRICTION_RAD,
            "soil friction {} rad is not finite or is at least 55 degrees",
            self.friction
        );
    }

    /// The spring of a post of diameter `d` (m) at depth `z` (m), standing for `span` (m) of
    /// its length, under gravity `g` (m/s²): a joint along the post (its axis the post's).
    pub fn spring(&self, d: f64, z: f64, span: f64, g: f64) -> JointLaw {
        self.check_common(d, z, g);
        assert!(
            span.is_finite() && span > 0.0,
            "soil spring: span {span} m is not finite and positive"
        );
        // The pack-stated spring numbers (T08; the loader already validates
        // them, this is the backstop for a hand-built Soil).
        assert!(
            self.ultimate_slip_share.is_finite() && self.ultimate_slip_share > 0.0,
            "soil ultimate_slip_share {} is not finite and positive",
            self.ultimate_slip_share
        );
        assert!(
            self.soil_damping.is_finite() && self.soil_damping >= 0.0,
            "soil soil_damping {} s is not finite and >= 0",
            self.soil_damping
        );
        assert!(
            self.soil_interaction.is_finite() && self.soil_interaction > 0.0,
            "soil soil_interaction {} is not finite and positive",
            self.soil_interaction
        );
        let sigma = self.density * g * z;
        let kp = passive(self.friction);
        let cohesive = if z > 1.5 * d {
            9.0 * self.cohesion * d
        } else {
            0.0
        };
        let ultimate = ((3.0 * kp * sigma * d + cohesive) * span).max(1.0);
        let stiffness =
            ((n_h(self.friction) * z / d + 67.0 * self.cohesion / d) * d * span).max(1.0);
        let beta = (1.0 - det::sin(self.friction)) * det::tan(2.0 / 3.0 * self.friction);
        let skin =
            ((beta * sigma + 0.5 * self.cohesion) * std::f64::consts::PI * d * span).max(1.0);
        // Along: as stiff as across (t–z springs reach their skin friction at about 1 % of d).
        let slip = self.ultimate_slip_share * d;
        JointLaw {
            axial: (skin / (0.01 * d)).max(stiffness),
            bearing: skin,
            // Pulled along its axis a post slides out against the same skin
            // friction that bears it pressed (Fellenius' β-method, both
            // ways): withdrawal (N) = bearing (N) = skin (N), finite. It
            // lets go drawn by its last slip, `slip_at_failure` below (m) —
            // soil's flow past the peak, not a fastener's brittle snap.
            withdrawal: skin,
            lateral: stiffness.max(ultimate / slip),
            lateral_yield: ultimate,
            lateral_peak: ultimate,
            slip_at_peak: slip,
            slip_at_failure: 100.0 * slip,
            twist: skin * 0.5 * d / (0.01 * d) * 0.5 * d,
            twist_yield: skin * 0.5 * d,
            interaction: self.soil_interaction,
            damping: self.soil_damping,
        }
    }

    /// What a post's foot of diameter `d` bears at depth `z` (N): N_q·σ'_v + N_c·c over its
    /// area (Meyerhof's factors for a deep foundation's tip: N_q = e^{π·tan φ}·K_p,
    /// N_c = (N_q − 1)·cot φ, or 9 without friction).
    pub fn tip(&self, d: f64, z: f64, g: f64) -> f64 {
        self.check_common(d, z, g);
        let area = std::f64::consts::PI * 0.25 * d * d;
        let kp = passive(self.friction);
        let nq = det::exp(std::f64::consts::PI * det::tan(self.friction)) * kp;
        let nc = if self.friction > 1e-3 {
            (nq - 1.0) / det::tan(self.friction)
        } else {
            9.0
        };
        (nq * self.density * g * z + nc * self.cohesion) * area
    }
}

/// Rankine's passive coefficient K_p = tan²(45° + φ/2).
fn passive(friction: f64) -> f64 {
    let t = det::tan(std::f64::consts::FRAC_PI_4 + 0.5 * friction);
    t * t
}

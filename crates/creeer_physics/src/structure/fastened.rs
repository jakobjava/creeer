//! Fastened joints (G2.1, ADR-0033): what nails, pegs, lashings (and later bolts and welds)
//! make of two members that touch.
//!
//! A fastener runs from one member's axis to the other's, across the faces where they touch,
//! and it is a short member itself: an [`Element`] between a node of each, of length L (the
//! distance between the two axes), whose section and material are made equivalent to the
//! fastener's law ([`JointLaw`]):
//!
//! - **slip across the joint** is the short member's shear: a lateral offset δ of its ends
//!   gives the force 12·EI/(L³·(1 + Φ))·δ, which for a member that shear dominates
//!   (Φ = 12·EI/(κ·G·A·L²) = [`SHEAR_DOMINATED`]) is κ·G·A/L·(1 + 1/Φ)⁻¹ ≈ the slip modulus.
//!   Its end moments are F·L/2, so the members' plastic hinges (`plastic.rs`) cap F at the
//!   fastener's yield, harden it to its peak and break it at its last slip: Johansen's
//!   ductile modes (EN 1995-1-1 §8.2) as the members' own plasticity;
//! - **along the fastener** the joint presses on the wood (bearing, stiff and strong) and
//!   pulls the fastener out (withdrawal, G2.11): in tension it yields within the step at its
//!   withdrawal capacity, lessened by its slip force by EN 1995-1-1 §8.3.3's interaction, as
//!   the slip yields across. Once drawn, it slides on at its sliding friction, a fifth of its
//!   peak ([`SLIDING`]), falling as it draws further, and it is out, and lets go, when drawn by
//!   its last slip ([`Element::pull_capacity`], [`Element::pulled`]). Pushed back, a drawn
//!   fastener slides back in at the same friction until the parts bear again;
//! - **turning about the fastener** resists by its stiffness and yields at its torque: one
//!   nail is nearly a pin, a group of n holds Σ K·r².
//!
//! The joint has no mass (a nail's few grams are the members'), never buckles, and draws and
//! collides as nothing (`extent` 0).

use super::element::{Element, MEASURES};
use super::flow::Flow;
use super::section::{Material, RateSensitivity, Section};
use creeer_math::det::pow;
use creeer_math::glam::DQuat;

/// The equivalent member's Φ: shear dominates its lateral stiffness a hundredfold, so it
/// slips as a joint, not as a bent stub (the bending share, 1/Φ, is 1 %).
pub const SHEAR_DOMINATED: f64 = 100.0;

/// The equivalent material's yield stress (Pa): any scale works, the section takes the rest.
const SIGMA: f64 = 1.0e8;

/// What a fastened joint does, from its fasteners (all of them together).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointLaw {
    /// Along the fastener: stiffness (N/m), bearing capacity in compression (N) and
    /// withdrawal capacity in tension (N).
    pub axial: f64,
    pub bearing: f64,
    pub withdrawal: f64,
    /// Across it: slip modulus (N/m), yield, peak (N), slip at the peak and at failure (m).
    pub lateral: f64,
    pub lateral_yield: f64,
    pub lateral_peak: f64,
    pub slip_at_peak: f64,
    pub slip_at_failure: f64,
    /// About it: stiffness (N·m/rad) and the torque it yields at (N·m).
    pub twist: f64,
    pub twist_yield: f64,
    /// Withdrawal and slip interact as (F_ax/R_ax)^e + (F_la/R_la)^e ≤ 1 (EN 1995-1-1
    /// §8.3.3: e = 1 for smooth nails, 2 for others).
    pub interaction: f64,
    /// Stiffness-proportional damping c (s), as members' (`Material::damping`).
    pub damping: f64,
}

/// How many batches of fasteners a joint keeps apart (see [`Fastened::batches`]).
const BATCHES: usize = 4;

/// What a joint member keeps beyond a member's: its withdrawal and slip capacities.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fastened {
    /// Withdrawal capacity (N): all its batches together.
    pub withdrawal: f64,
    /// Peak slip force (N).
    pub lateral: f64,
    /// The interaction exponent e.
    pub interaction: f64,
    /// b's rest frame relative to a's (its node turned apart from a's when the joint was
    /// made, `Structure::join`): the joint's axes at b are these, turned.
    pub to_b: DQuat,
    /// Its fasteners by batch (`Structure::refasten`): each entry the withdrawal (N) a batch
    /// driven at the joint contributes and the joint's drawn plastic (m, its axial measure)
    /// when that batch was driven. A batch holds in full until it too has drawn (then at its
    /// sliding share, [`SLIDING`]): fasteners driven later into a joint already drawn are
    /// undrawn, as a nail driven through slipped parts is. Their withdrawals sum to
    /// `withdrawal`; past [`BATCHES`] batches the newest joins the first (drawn from the
    /// start, the safe side for a handful of nails at one crossing).
    pub batches: [(f64, f64); BATCHES],
}

impl JointLaw {
    /// The section and material of the equivalent member of length `length` (m), and what it
    /// keeps of the law.
    ///
    /// # Panics
    /// If the law is not physical (stiffnesses and capacities positive, the peak at or above
    /// the yield, failure at or past the peak's slip).
    pub fn equivalent(&self, length: f64) -> (Section, Material, Fastened) {
        assert!(
            length > 0.0
                && self.axial > 0.0
                && self.lateral > 0.0
                && self.twist > 0.0
                && self.bearing > 0.0
                && self.withdrawal > 0.0
                && self.lateral_yield > 0.0
                && self.lateral_peak >= self.lateral_yield
                && self.twist_yield > 0.0
                && self.slip_at_failure >= self.slip_at_peak,
            "a joint's law must be physical: {self:?}"
        );
        let area = self.bearing / SIGMA;
        let youngs = self.axial * length / area;
        let shear = self.lateral * length / area * (1.0 + 1.0 / SHEAR_DOMINATED);
        let i = SHEAR_DOMINATED * shear * area * length * length / (12.0 * youngs);
        // Plastic slip δ_p turns both ends' hinges by δ_p/L, each straining by half of that
        // (`Element::per_unit`): δ_p/L in all.
        let plastic = |slip: f64| ((slip - self.lateral_peak / self.lateral) / length).max(0.0);
        let uniform = plastic(self.slip_at_peak);
        let section = Section {
            area,
            i_y: i,
            i_z: i,
            torsion: self.twist * length / shear,
            shear_factor: [1.0; 2],
            extent: [0.0; 2],
            plastic_modulus: [self.lateral_yield * length / (2.0 * SIGMA); 2],
            plastic_torsion: self.twist_yield * 3f64.sqrt() / SIGMA,
            perimeter: 0.0,
        };
        let material = Material {
            youngs_modulus: youngs,
            shear_modulus: shear,
            density: 0.0,
            yield_strength: SIGMA,
            ultimate_strength: SIGMA * self.lateral_peak / self.lateral_yield,
            damping: self.damping,
            elongation: plastic(self.slip_at_failure).max(uniform),
            hardening_start: 0.0,
            uniform_elongation: uniform,
            rate: RateSensitivity::NONE,
        };
        let kept = Fastened {
            withdrawal: self.withdrawal,
            lateral: self.lateral_peak,
            interaction: self.interaction,
            to_b: DQuat::IDENTITY,
            // One batch, driven undrawn where the joint is made.
            batches: [(self.withdrawal, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
        };
        (section, material, kept)
    }
}

/// What a fastener drawn from its hole still holds against pulling, of its peak. A smooth nail
/// holds by the friction of the wood on its shank; once the peak is passed and the shank slides,
/// the load drops by 70–90 % (Zhang et al. 2024, *Eng. Struct.*, smooth-shank nails in
/// southern pine: an elastic rise, a plunge, failure by the shank sliding): a fifth, the middle
/// of that. The same for every fastener (ADR-0033, G2.11: one law).
pub const SLIDING: f64 = 0.2;

impl Element {
    /// Whether the joint's tension is its fasteners' withdrawal: a soil spring's is not (its skin
    /// friction is its bearing both ways, and it never pulls out, G2.4: its withdrawal is
    /// `f64::MAX`).
    fn pulls_out(&self) -> Option<Fastened> {
        self.fastened.filter(|f| f.withdrawal < f64::MAX)
    }

    /// How far the joint's fasteners draw before they are out (m): its last slip, as its
    /// equivalent member keeps it (`JointLaw::equivalent`: its plastic slip at failure over its
    /// length, and its peak's elastic slip). A fastener's own penetration is not kept.
    fn drawn_out(&self, f: &Fastened) -> f64 {
        let length = self.rest_length;
        let slip_modulus = self.material.shear_modulus * self.section.area
            / (length * (1.0 + 1.0 / SHEAR_DOMINATED));
        self.material.elongation * length + f.lateral / slip_modulus
    }

    /// What of its withdrawal the joint's fasteners hold, drawn as far as they are: each
    /// batch all of its own until it is drawn, then its sliding friction ([`SLIDING`]),
    /// falling with what is still in the wood to nothing at its last slip; a batch driven
    /// into an already drawn joint is undrawn (`Fastened::batches`). 1 if its tension is
    /// not a withdrawal.
    pub(crate) fn pull_hold(&self) -> f64 {
        let Some(f) = self.pulls_out() else {
            return 1.0;
        };
        if f.withdrawal <= 0.0 {
            return 0.0;
        }
        let out = self.drawn_out(&f);
        let held: f64 = f
            .batches
            .iter()
            .map(|&(withdrawal, at)| {
                let drawn = (self.plastic[0] - at).max(0.0);
                withdrawal
                    * if drawn <= 0.0 {
                        1.0
                    } else {
                        SLIDING * (1.0 - drawn / out).max(0.0)
                    }
            })
            .sum();
        (held / f.withdrawal).clamp(0.0, 1.0)
    }

    /// How far its fasteners are drawn towards out (0–1; 0 if its tension is not a withdrawal):
    /// the least drawn of its batches, so the joint is out only when every batch has drawn
    /// its last slip (`Fastened::batches`).
    pub(crate) fn drawn_share(&self) -> f64 {
        self.pulls_out().map_or(0.0, |f| {
            let out = self.drawn_out(&f);
            f.batches
                .iter()
                .filter(|&&(withdrawal, _)| withdrawal > 0.0)
                .map(|&(_, at)| (self.plastic[0] - at).max(0.0) / out)
                .fold(f64::INFINITY, f64::min)
                .clamp(0.0, 1.0)
        })
    }

    /// Whether its fasteners are out: drawn by their last slip. It lets go.
    pub(crate) fn drawn_free(&self) -> bool {
        self.drawn_share() >= 1.0
    }

    /// The pull (N) the joint's fasteners hold in a step whose elastic measures at its start
    /// (its velocity reference) are `s_hat`, if its tension is their withdrawal: what they hold
    /// drawn as they are ([`Self::pull_hold`]), lessened by the slip force they carry
    /// (EN 1995-1-1 §8.3.3: (F_ax/R_ax)^e + (F_la/R_la)^e ≤ 1; e = 1 for smooth nails, 2 for
    /// other fasteners). A joint slipping at its peak holds no pull: it draws.
    pub(crate) fn pull_capacity(&self, s_hat: &[f64; MEASURES]) -> Option<f64> {
        let f = self.pulls_out()?;
        let force = self.stiffness.apply(s_hat);
        // Each plane's shear is its end moments' sum over the length.
        let length = self.rest_length;
        let slip = creeer_math::det::hypot(
            (force[2] + force[3]) / length,
            (force[4] + force[5]) / length,
        );
        let ratio = (slip / f.lateral).min(1.0);
        let e = f.interaction;
        #[allow(clippy::float_cmp)] // smooth nails' linear interaction, exactly
        let room = if e == 1.0 {
            1.0 - ratio
        } else {
            pow(1.0 - pow(ratio, e), 1.0 / e)
        };
        Some(f.withdrawal * self.pull_hold() * room)
    }

    /// The plastic increment along a joint whose fasteners hold `pull` (N) in tension, for its
    /// measure `x` and stiffness `k`: past its hold it draws, perfectly plastic within the step
    /// (the hold is the step's start's, as members' capacities are). Pressed, a drawn fastener
    /// slides back in at the same hold until the parts bear again; then, or undrawn, the bearing
    /// flows as before. `pull` and `bearing` scaled alike (the series damper, `plastic.rs`).
    pub(crate) fn pulled(&self, x: f64, k: f64, pull: f64, bearing: &Flow, guess: &mut f64) -> f64 {
        if x >= 0.0 {
            return (x - pull / k).max(0.0);
        }
        let drawn = self.plastic[0].max(0.0);
        if drawn <= 0.0 {
            return bearing.increment_from(x, k, guess);
        }
        let back = (-x - pull / k).max(0.0);
        if back <= drawn {
            return -back;
        }
        -(drawn + bearing.increment_from(-x - drawn, k, guess))
    }

    /// The plastic work (J) of increment `p` along such a joint ([`Self::pulled`]), `pull` and
    /// `bearing` unscaled.
    pub(crate) fn pulled_work(&self, p: f64, pull: f64, bearing: &Flow) -> f64 {
        if p >= 0.0 {
            return pull * p;
        }
        let drawn = self.plastic[0].max(0.0);
        pull * (-p).min(drawn) + bearing.work((-p - drawn).max(0.0))
    }

    /// Whether it is a fastened joint, not a member.
    /// Whether it is a fastened joint, not a member.
    pub(crate) fn is_joint(&self) -> bool {
        self.fastened.is_some()
    }

    /// Its axes at end b for b's node turned by `rb`: a member's rest axes, a joint's turned
    /// into b's rest frame (`Fastened::to_b`).
    pub(crate) fn b_axes(
        &self,
        rb: creeer_math::glam::DMat3,
    ) -> (
        creeer_math::glam::DVec3,
        creeer_math::glam::DVec3,
        creeer_math::glam::DVec3,
    ) {
        match &self.fastened {
            None => (rb * self.axis, rb * self.y, rb * self.z),
            Some(f) => {
                let r = rb * creeer_math::glam::DMat3::from_quat(f.to_b);
                (r * self.axis, r * self.y, r * self.z)
            }
        }
    }
}

//! Hot-flow data (G3.2 S7, ADR-0056 addendum): the pack curves sizing
//! reads to tell a plastic dent from a brittle chip — flow stress against
//! temperature (Pa, K), the knee share of the sound yield where flow
//! begins, a compaction exponent (pore volume closed per unit plastic
//! strain), and the trapped phase a consolidating solid sheds (a slag
//! entry: its name here is identity data like a bark bast id, resolved by
//! the caller, never stored in the Copy law). Entries are keyed by
//! material id or alloy-family id in `data/materials/alloy_curves.ron`;
//! a solid with no entry never consolidates (documented, tested — no
//! silent default knee).

use super::AlloyTable;
use crate::curve::Curve;

impl AlloyTable {
    /// The porosity knockdown factors at porosity fraction `p`: (youngs,
    /// yield, ultimate, elongation, hardness, fracture) multipliers on
    /// the sound property. The weighted-constituent fallback reads these
    /// too, so strength follows measured density on every alloy path.
    pub fn porosity_factors(&self, p: f64) -> (f64, f64, f64, f64, f64, f64) {
        let por = self.porosity_curves();
        (
            por.youngs_factor.at(p),
            por.yield_factor.at(p),
            por.ultimate_factor.at(p),
            por.elongation_factor.at(p),
            por.hardness_factor.at(p),
            por.fracture_factor.at(p),
        )
    }

    /// The family's sound yield (Pa) at a composition's solute percent.
    pub fn family_yield_at(&self, composition: &[(String, f64)]) -> Option<f64> {
        self.family(composition)
            .map(|(f, pct)| f.yield_strength.at(pct))
    }
}

/// One pack hot-flow entry, as built.
#[derive(Clone, Debug, PartialEq)]
pub struct HotEntry {
    /// Material id or alloy-family id (data identity, never a code branch).
    pub id: String,
    /// Flow stress (Pa) against temperature (K) at hammer strain rates.
    pub flow: Curve,
    /// Knee: flow at or below this share of the sound yield is hot work.
    pub knee_fraction: f64,
    /// Pore-volume closure exponent per unit mean plastic strain.
    pub compaction_k: f64,
    /// Trapped phase shed while consolidating (material id), if any.
    pub shed: Option<String>,
    /// Where the numbers come from.
    pub sources: String,
}

/// A solid's hot-work data, resolved for its composition by the caller
/// (the `law_for_solid` companion in the sim facade): the entry's curve
/// and coefficients plus this composition's sound density and sound
/// yield, which sizing derives porosity and the knee from.
#[derive(Clone, Debug, PartialEq)]
pub struct HotWork {
    /// Flow stress (Pa) against temperature (K).
    pub flow: Curve,
    /// Knee share of `ref_yield_pa`.
    pub knee_fraction: f64,
    /// Pore-volume closure exponent per unit plastic strain.
    pub compaction_k: f64,
    /// Sound density (kg/m^3) of this composition (porosity reference).
    pub sound_density: f64,
    /// Sound yield (Pa) the knee share is taken of.
    pub ref_yield_pa: f64,
    /// Trapped phase present in this solid's composition, if it sheds.
    pub shed: Option<String>,
    /// Shed phase's sound density (kg/m^3); 0 when `shed` is `None`.
    pub shed_density: f64,
    /// Where the entry's numbers come from.
    pub sources: String,
}

impl HotWork {
    /// Flow stress (Pa) at `temp_k`.
    pub fn flow_at(&self, temp_k: f64) -> f64 {
        self.flow.at(temp_k)
    }

    /// The knee temperature (K): where the flow curve first falls to
    /// `knee_fraction` of the sound yield (linear between the curve's
    /// points). `+inf` where the curve never falls that far; the first
    /// point's temperature where it is already below at the first point.
    pub fn knee_k(&self) -> f64 {
        let thr = self.knee_fraction * self.ref_yield_pa;
        let pts = self.flow.points();
        let Some(first) = pts.first() else {
            return f64::INFINITY;
        };
        if first.1 <= thr {
            return first.0;
        }
        for w in pts.windows(2) {
            if w[0].1 > thr && w[1].1 <= thr && w[0].1 > w[1].1 {
                let f = (w[0].1 - thr) / (w[0].1 - w[1].1);
                return w[0].0 + f * (w[1].0 - w[0].0);
            }
        }
        f64::INFINITY
    }

    /// Whether metal at `temp_k` flows under a blow (flow stress at or
    /// below the knee), the only gate sizing reads.
    pub fn is_hot(&self, temp_k: f64) -> bool {
        self.flow_at(temp_k) <= self.knee_fraction * self.ref_yield_pa
    }
}

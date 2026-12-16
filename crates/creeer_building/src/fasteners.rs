//! The fasteners' catalogue (`data/fasteners.ron`, G2.2): each entry's kind, material and
//! sizes, and the joint law they make between two parts (`law.rs`).

use crate::law::{self, Dowel, Lashing, Placement, Side};
use creeer_data::Data;
use creeer_data::merge::ron_list;
use creeer_materials::{Material, MaterialTable};
use creeer_physics::structure::JointLaw;
use serde::Deserialize;

pub const TABLE: &str = "fasteners.ron";

/// What a fastener is (sizes in m).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Kind {
    Nail {
        diameter: f64,
        length: f64,
        head: f64,
    },
    Peg {
        diameter: f64,
        length: f64,
    },
    Lashing {
        width: f64,
        thickness: f64,
        wraps: u32,
        /// Of its `wraps`, how many one hand makes while the other holds the part (a tack: G2.10);
        /// 0: it cannot be tacked.
        tack: u32,
        pretension: f64,
        friction: f64,
    },
    /// A hinge: two parts stay two bodies and turn about their contact strip (G3, ADR-0070).
    /// `friction` (N·m) and `damping` (N·m·s/rad) are its turn's; `strip` is the least ratio of
    /// the contact's length to its width along which it hinges.
    Hinge {
        friction: f64,
        damping: f64,
        strip: f64,
    },
}

/// A catalogue entry.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fastener {
    pub name: String,
    pub kind: Kind,
    pub material: String,
    /// A nail wire's own tensile strength (Pa), where it is not its material's.
    #[serde(default)]
    pub strength: Option<f64>,
    pub peak_slip: f64,
    pub failure_slip: f64,
    /// How long fastening one takes by hand (s). None for a nail: its time is the hammer blows
    /// its driving work needs (`hammering.rs`, G2.11).
    #[serde(default)]
    pub seconds: Option<f64>,
}

/// Room temperature (K): the strengths a joint is made with.
const ROOM: f64 = 293.15;

impl Fastener {
    /// Every fastener of `data`'s packs.
    ///
    /// # Errors
    /// If the table does not load.
    pub fn all(data: &Data) -> Result<Vec<Self>, String> {
        (data.table("fasteners", TABLE))
            .merge(ron_list, |f: &Self| &f.name)
            .map_err(|e| e.to_string())
    }

    /// `count` of these, `at` as placed, through part `a` (its side the fasteners go in from)
    /// into `b`, their axes `between` (m) apart: the joint's law, or why they cannot hold.
    ///
    /// # Errors
    /// If its material is unknown or it cannot reach far enough into `b`.
    pub fn law(
        &self,
        materials: &MaterialTable,
        (a, b): (&Side, &Side),
        at: &Placement,
        between: f64,
    ) -> Result<JointLaw, String> {
        let m = materials
            .get(&self.material)
            .ok_or_else(|| format!("no material {}", self.material))?;
        let s = m.structural(ROOM);
        match self.kind {
            Kind::Nail {
                diameter,
                length,
                head,
            } => law::dowels(
                &Dowel {
                    diameter,
                    length,
                    strength: self.strength.unwrap_or(s.ultimate_strength),
                    driven: true,
                    head,
                    peak_slip: self.peak_slip,
                    failure_slip: self.failure_slip,
                },
                a,
                b,
                at,
                between,
            ),
            Kind::Peg { diameter, length } => law::dowels(
                &Dowel {
                    diameter,
                    length,
                    strength: self.strength.unwrap_or(s.yield_strength),
                    driven: false,
                    head: 0.0,
                    peak_slip: self.peak_slip,
                    failure_slip: self.failure_slip,
                },
                a,
                b,
                at,
                between,
            ),
            Kind::Lashing {
                width,
                thickness,
                wraps,
                tack: _,
                pretension,
                friction,
            } => law::lashing(
                &Lashing {
                    area: width * thickness,
                    strength: self.strength.unwrap_or(s.ultimate_strength),
                    stiffness: s.youngs_modulus,
                    wraps,
                    pretension,
                    friction,
                    peak_slip: self.peak_slip,
                    failure_slip: self.failure_slip,
                },
                a,
                b,
                at,
                between,
            ),
            Kind::Hinge { .. } => Err(format!("fastener {}: a hinge has no slip law", self.name)),
        }
    }

    /// Whether this is a hinge: two parts turning about their contact's line (`building_hinge.rs`).
    pub fn is_hinge(&self) -> bool {
        matches!(self.kind, Kind::Hinge { .. })
    }

    /// This fastener tacked (G2.10): a lashing's first turns, made by one hand while the other
    /// holds the part in place, in their share of its time. None for what is not tacked (a nail
    /// or a peg is driven whole by one hand; a lashing of `tack` 0).
    pub fn tacked(&self) -> Option<Self> {
        let Kind::Lashing { wraps, tack, .. } = self.kind else {
            return None;
        };
        let mut tacked = self.clone();
        if let Kind::Lashing { wraps: w, .. } = &mut tacked.kind {
            *w = tack;
        }
        tacked.seconds = (self.seconds).map(|s| s * f64::from(tack) / f64::from(wraps));
        (tack > 0).then_some(tacked)
    }

    /// What a lashing's turns hold together across its parts (N: each turn's two strands at
    /// their breaking strength), as its joint keeps it: how a joint made by its tack is told
    /// from one made whole. None for a nail or a peg.
    ///
    /// # Errors
    /// If its material is unknown.
    pub fn lashing_withdrawal(&self, materials: &MaterialTable) -> Result<Option<f64>, String> {
        let Kind::Lashing {
            width,
            thickness,
            wraps,
            ..
        } = self.kind
        else {
            return Ok(None);
        };
        let m = materials
            .get(&self.material)
            .ok_or_else(|| format!("no material {}", self.material))?;
        let strength = self
            .strength
            .unwrap_or(m.structural(ROOM).ultimate_strength);
        Ok(Some(2.0 * f64::from(wraps) * strength * width * thickness))
    }
}

/// A part of `wood` where fasteners meet it, `thickness` (m) along them: EN 1995-1-1's
/// density at 12 % moisture (a green wood's seasoned one), and its strength and stiffness
/// across the grain as its pack law states them — its law's across-grain compressive
/// strength (Pa) and its law's across-grain modulus (Pa). Nothing is derived from the
/// along-grain values: a gap is refused, never filled in.
///
/// # Errors
/// If `wood` states no strength or no stiffness across its grain (it is no wood).
pub fn side(wood: &Material, thickness: f64) -> Result<Side, String> {
    let no_grain = || format!("{} has no grain to fasten into", wood.id);
    let stated = |v: f64| v.is_finite() && v > 0.0;
    let across = match wood.law.f_c_perp {
        v if stated(v) => v,
        _ => return Err(no_grain()),
    };
    let across_stiffness = match wood.law.e_perp {
        Some(e) if stated(e) => e,
        _ => return Err(no_grain()),
    };
    Ok(Side {
        density: wood.seasoned.unwrap_or(wood.density),
        across,
        across_stiffness,
        thickness,
        damping: wood.damping,
    })
}

/// What is wrong with the catalogue: unknown materials, sizes and slips out of reason.
pub fn problems(fasteners: &[Fastener], materials: &MaterialTable) -> Vec<String> {
    let mut out = Vec::new();
    for f in fasteners {
        let at = &f.name;
        if materials.get(&f.material).is_none() {
            out.push(format!("fastener {at}: no material {}", f.material));
        }
        let sizes_ok = match f.kind {
            Kind::Nail {
                diameter,
                length,
                head,
            } => (0.001..0.02).contains(&diameter) && length > 10.0 * diameter && head > diameter,
            Kind::Peg { diameter, length } => {
                (0.005..0.06).contains(&diameter) && length > 4.0 * diameter
            }
            Kind::Lashing {
                width,
                thickness,
                wraps,
                tack,
                pretension,
                friction,
            } => {
                width > 0.0
                    && thickness > 0.0
                    && wraps > 0
                    && tack < wraps
                    && (0.0..=1.0).contains(&pretension)
                    && (0.0..=1.5).contains(&friction)
            }
            Kind::Hinge {
                friction,
                damping,
                strip,
            } => {
                (0.0..=100.0).contains(&friction)
                    && (0.0..=100.0).contains(&damping)
                    && (1.0..=1000.0).contains(&strip)
            }
        };
        if !sizes_ok {
            out.push(format!("fastener {at}: sizes out of reason: {:?}", f.kind));
        }
        if !(f.peak_slip > 0.0 && f.failure_slip >= f.peak_slip && f.failure_slip < 0.2) {
            out.push(format!(
                "fastener {at}: slips {} m at its peak, {} m at failure",
                f.peak_slip, f.failure_slip
            ));
        }
        // A nail's time is its blows'; anything else's is written down.
        let timed = match (f.kind, f.seconds) {
            (Kind::Nail { .. }, None) => true,
            (_, Some(s)) => s > 0.0 && s < 600.0,
            (_, None) => false,
        };
        if !timed {
            out.push(format!("fastener {at}: takes {:?} s", f.seconds));
        }
        if f.strength.is_some_and(|s| !(1e6..5e9).contains(&s)) {
            out.push(format!("fastener {at}: strength {:?} Pa", f.strength));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_materials::Kind;

    /// An invented wood (LAWS 2's made-up-material test): the shipped green spruce
    /// row with its id and (per test) its across-grain fields restated. Its
    /// along-grain facts stay the shipped spruce's.
    fn invented() -> Material {
        let table = MaterialTable::from_data(&Data::base()).expect("the shipped materials load");
        let mut wood = table
            .get("spruce_green")
            .expect("shipped green spruce")
            .clone();
        wood.id = "invented_testwood".to_string();
        wood
    }

    /// No usable stated strength across the grain (Pa): the law's across-grain
    /// compressive strength is 0 (invalid), though a compressive strength along
    /// the grain is stated. Refused by name, not quietly given a tenth of the
    /// along-grain one.
    #[test]
    fn side_refuses_a_wood_with_no_across_grain_data() {
        let mut wood = invented();
        wood.law.f_c_perp = 0.0;
        assert!(
            wood.compressive_strength.is_some(),
            "along-grain strength stated"
        );
        let err = side(&wood, 0.05).expect_err("no stated across-grain strength: refused");
        assert!(err.contains("invented_testwood"), "{err}");
        assert!(err.contains("has no grain to fasten into"), "{err}");
    }

    /// The law's stated across-grain strength (Pa) and modulus (Pa) come back
    /// exactly as stated when the row field is absent: 2.5 MPa stated, not
    /// compressive/10 (2.1 MPa from the stated 21 MPa along the grain), and
    /// the stated modulus, not E/30.
    #[test]
    fn side_uses_the_laws_stated_across_values_exactly() {
        let mut wood = invented();
        wood.compressive_strength = Some(21_000_000.0);
        wood.law.f_c_perp = 2_500_000.0;
        wood.law.e_perp = Some(123_456_789.0);
        let s = side(&wood, 0.05).expect("stated across-grain data");
        assert_eq!(s.across, 2_500_000.0, "Pa");
        assert_eq!(s.across_stiffness, 123_456_789.0, "Pa");
    }

    /// Stated across-grain strength but no across-grain modulus: refused by name,
    /// not quietly given a thirtieth of the along-grain modulus.
    #[test]
    fn side_refuses_a_wood_with_no_across_grain_modulus() {
        let mut wood = invented();
        wood.law.f_c_perp = 1_800_000.0;
        wood.law.e_perp = None;
        let err = side(&wood, 0.05).expect_err("no stated across-grain modulus: refused");
        assert!(err.contains("invented_testwood"), "{err}");
    }

    /// A stated across-grain strength that is no strength (0, negative, NaN or
    /// infinite, Pa) is refused by name: a bad law value refuses outright
    /// (the row `across` field this once read was deleted by T06/ADR-0101;
    /// the law is now the only source).
    #[test]
    fn side_refuses_a_nonfinite_or_nonpositive_across_source() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut wood = invented();
            wood.law.f_c_perp = bad;
            let err = side(&wood, 0.05).expect_err("bad law f_c_perp: refused");
            assert!(err.contains("invented_testwood"), "{err} ({bad})");
        }
    }

    /// A stated across-grain modulus that is no modulus (0, negative, NaN or
    /// infinite, Pa) is refused by name.
    #[test]
    fn side_refuses_a_nonfinite_or_nonpositive_e_perp() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut wood = invented();
            wood.law.e_perp = Some(bad);
            let err = side(&wood, 0.05).expect_err("bad e_perp: refused");
            assert!(err.contains("invented_testwood"), "{err} ({bad})");
        }
    }

    /// Every shipped wood (each `Kind::Wood` row of the base pack) is accepted:
    /// every row's law states its across-grain strength and modulus.
    #[test]
    fn shipped_woods_all_carry_across_grain_data() {
        let table = MaterialTable::from_data(&Data::base()).expect("the shipped materials load");
        let refused: Vec<String> = table
            .all()
            .iter()
            .filter(|m| m.kind == Kind::Wood)
            .filter_map(|m| side(m, 0.05).err().map(|e| format!("{}: {e}", m.id)))
            .collect();
        assert!(
            refused.is_empty(),
            "shipped woods side() refuses: {refused:?}"
        );
    }
}

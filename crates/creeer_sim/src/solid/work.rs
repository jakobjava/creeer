//! One contact-work entry point (ARCHITECTURE §2, ADR-0046 addendum): a
//! [`Contact`] — what touches the matter, with what energy — turned by
//! [`apply_contact`] into a cut in a [`SolidBody`] through its material law.
//! Shared by server and client: given a solid, its law and a [`SolidHit`],
//! derives the exact [`SolidCut`] and applies it — zero mode menus, zero
//! tool-name switches. The sizing itself lives in `sizing` (ADR-0048's
//! calibrated integrals, unchanged); the only cut planner is here, so no
//! client ever plans one (LAWS 8).

use super::{SolidBody, SolidCut, SolidHit};
use crate::items::ContactProfile;
use creeer_materials::{HotWork, MatterLaw};
use creeer_math::glam::DVec3;
pub use kerf::{KerfBite, apply_kerf, sawing_energy};
pub use shave::{Bite, THICKEST};
pub use snap::{Snap, bears, breaks, weakest};

/// What touches the matter in one contact (ARCHITECTURE §2): the striking
/// profile, the head's hardness (Pa) and the pair friction (dimensionless,
/// resolved by the caller from the pack table on the head's and workpiece's
/// materials), the aim and blade-edge directions (body-local unit vectors),
/// the stroke's energy (J) and impulse (N·s). Powered contacts (W3-6) fill
/// the same struct from blade power; sizing reads energy today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub profile: ContactProfile,
    /// Vickers hardness of the striking head (Pa).
    pub hardness_pa: f64,
    /// Coulomb friction of the head's material on the workpiece's.
    pub friction: f64,
    /// Where the blow travels (body-local) and how its edge lies across it.
    pub aim_dir: DVec3,
    pub edge_dir: DVec3,
    /// Available kinetic/mechanical work energy for this stroke (J).
    pub energy_j: f64,
    /// The stroke's impulse (N·s): carried for powered contacts; the sizing
    /// reads energy, as the former `plan_cut` did.
    pub impulse_n_s: f64,
}

/// What one contact did: the cut it applied (the change message,
/// ARCHITECTURE §1.1 rule e), whether the solid changed, the volume it
/// removed (m³, conserved into chips/flake/bark by the caller) and the
/// head wear it cost (m³ of head, the one Archard law below). There is
/// deliberately no outcome label (LAWS 7, GS-2): what came off is read
/// by callers from the applied `cut` and the hit — a [`SolidCut::Peel`]
/// lays bark, a plane cut whose surface is `Flaked` lays a flake or
/// grit, any other removal lays bulk chips.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkOutcome {
    pub cut: SolidCut,
    /// Whether applying the cut changed the solid (its cells moved).
    pub changed: bool,
    pub removed_m3: f64,
    pub wear_m3: f64,
    /// Chips split off between this notch and a cut beside it along the grain, applied after
    /// `cut` (`chip_out`): a receiver needs these too (or the whole shape).
    pub chips: Vec<SolidCut>,
    /// Trapped phase shed by a hot blow's compaction (`hot::compact`):
    /// (constituent name, kg) that left the solid as droplets, mass
    /// booked against the slag share the solid lost. Empty on every
    /// non-hot contact.
    pub shed: Vec<(String, f64)>,
    /// Whether compaction reshaped the solid beyond `cut` (pores closed,
    /// cells shrunk): a receiver cannot follow from `cut` alone and
    /// needs the whole shape.
    pub reshaped: bool,
}

mod calibration;
mod chip_out;
mod flake_geom;
mod hot;
mod kerf;
mod patch;
mod shave;
mod sizing;
mod snap;
mod snap_section;
mod stroke;

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "work_tests10.rs"]
mod tests10;
#[cfg(test)]
#[path = "work_tests2.rs"]
mod tests2;
#[cfg(test)]
#[path = "work_tests3.rs"]
mod tests3;
#[cfg(test)]
#[path = "work_tests4.rs"]
mod tests4;
#[cfg(test)]
#[path = "work_tests5.rs"]
mod tests5;
#[cfg(test)]
#[path = "work_tests6.rs"]
mod tests6;
#[cfg(test)]
#[path = "work_tests7.rs"]
mod tests7;
#[cfg(test)]
#[path = "work_tests8.rs"]
mod tests8;
#[cfg(test)]
#[path = "work_tests9.rs"]
mod tests9;

/// One tick of a dragged/pushed stroke's delivered energy (J): see
/// `stroke::stroke_energy` (ADR-00XX). The motion source (a hand
/// dragging a saw or pushing a wedge) prices its tick here and emits
/// the resulting [`Contact`] into [`apply_contact`] exactly as a
/// powered source does — one cut path, priced at the source.
pub fn stroke_energy(
    law: &MatterLaw,
    profile: crate::items::ContactProfile,
    friction: f64,
    engaged_m: f64,
    edge_span_m: f64,
    travel_m: f64,
    arm_n: f64,
) -> f64 {
    stroke::stroke_energy(
        law,
        profile,
        friction,
        engaged_m,
        edge_span_m,
        travel_m,
        arm_n,
    )
}

/// The one head-wear law (Archard 1953, GS-2 audit row 44): the volume
/// (m³) a head of hardness `hardness_pa` (Pa) loses to a blow of
/// `energy_j` (J) is K · multiplier · energy / hardness — pure Archard
/// on the hardness it is given, with K stated once in
/// `calibration::HEAD_WEAR_K`. Clean severing (wood, stone flaking)
/// passes multiplier 1.0; digging passes its abrasive multiplier
/// (`dig::wear`: its calibrated rate × each mineral's abrasion against
/// the head, scaled by the ground's specific energy over its
/// reference) — ground abrasion genuinely differs, the law does not.
/// The same head and energy at the same multiplier therefore wear
/// identically whatever the path (the pinned GS-2 tests). The former
/// severing path's 0.1 GPa hardness floor is *not* in this law
/// (round-1 blocker): `apply_contact` applies it at its call site
/// (see `calibration::SEVERING_MIN_HARDNESS_PA`), while digging
/// passes its raw head hardness so soft digging heads keep their
/// former rate. Zero or non-finite inputs wear nothing.
pub fn head_wear(energy_j: f64, hardness_pa: f64, multiplier: f64) -> f64 {
    let gt_zero = |v: f64| v.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater);
    if !gt_zero(energy_j) || !gt_zero(hardness_pa) || !gt_zero(multiplier) {
        return 0.0;
    }
    calibration::HEAD_WEAR_K * multiplier * energy_j / hardness_pa
}

/// One contact on one solid (ARCHITECTURE §2 steps 3–4): size the cut from
/// the workpiece's law and the contact, apply it to the solid's cells, and
/// charge the head its wear by [`head_wear`] (multiplier 1.0: clean
/// severing), only where matter actually moved. A wedge groove whose
/// fracture budget pays then splits off the strip standing beside it
/// (`chip_out::release`, keyed on the applied wedge geometry and the
/// law's `g_split`, never on an outcome label).
///
/// Returns `Err(reason)` if the contact cannot work the material (a blunt
/// stick on wood, a soft head on flint, a glance off a fresh face).
pub fn apply_contact(
    solid: &mut SolidBody,
    law: &MatterLaw,
    hit: SolidHit,
    c: &Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact_inner(solid, law, None, hit, c)
}

/// [`apply_contact`] with the solid's resolved hot-work data (S7): a
/// blunt blow above the flow-stress knee dents and compacts through the
/// same sizing, shed phase included in the outcome. Hand and powered
/// (Cam) callers both resolve it the same way (`hot_for_solid` beside
/// `law_for_solid`); `None` is exactly [`apply_contact`]'s behaviour.
pub fn apply_contact_hot(
    solid: &mut SolidBody,
    law: &MatterLaw,
    hot: Option<&HotWork>,
    hit: SolidHit,
    c: &Contact,
) -> Result<WorkOutcome, &'static str> {
    apply_contact_inner(solid, law, hot, hit, c)
}

fn apply_contact_inner(
    solid: &mut SolidBody,
    law: &MatterLaw,
    hot: Option<&HotWork>,
    hit: SolidHit,
    c: &Contact,
) -> Result<WorkOutcome, &'static str> {
    let cut = sizing::plan(solid, law, hot, hit, c)?;
    let res = solid.apply(cut.clone());
    let (chips, chipped) = if res.changed && matches!(cut, SolidCut::Wedge { .. }) {
        chip_out::release(solid, law, &cut, c.energy_j)
    } else {
        (Vec::new(), 0.0)
    };
    // Hot compaction: the dent volume this blow removed is the plastic
    // strain that closes pores (`hot::compact`). Only the hot branch's
    // own dent cut reaches here — a cold chip or any other cut under
    // hot data compacts nothing, exactly as without it.
    let hot_dent = matches!(
        cut,
        SolidCut::Plane {
            surface: super::FaceSurface::Natural,
            ..
        }
    ) && hot.is_some_and(|h| h.is_hot(solid.heat.surface_k));
    let (shed, reshaped, dropped_m3) = match (hot, res.changed && hot_dent) {
        (Some(hot), true) => hot::compact(solid, hot, res.removed_volume),
        _ => (Vec::new(), false, 0.0),
    };
    // The severing path's former 0.1 GPa hardness floor lives here, at
    // this call site only — not in the law (round-1 blocker fix).
    let wear_m3 = if res.removed_volume > 0.0 {
        head_wear(
            c.energy_j,
            c.hardness_pa.max(calibration::SEVERING_MIN_HARDNESS_PA),
            1.0,
        )
    } else {
        0.0
    };
    Ok(WorkOutcome {
        cut,
        changed: res.changed,
        removed_m3: res.removed_volume + chipped + dropped_m3,
        wear_m3,
        chips,
        shed,
        reshaped,
    })
}

trait VecFallback {
    fn max_or_any(self, fallback: DVec3) -> DVec3;
}

impl VecFallback for DVec3 {
    fn max_or_any(self, fallback: DVec3) -> DVec3 {
        if self.length_squared() > 1e-12 {
            self
        } else {
            fallback
        }
    }
}

#[cfg(test)]
#[path = "work_bite_flake_tests.rs"]
mod bite_flake_tests;

#[cfg(test)]
#[path = "work_snap_tests.rs"]
mod snap_tests;

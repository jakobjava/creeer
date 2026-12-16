//! Mounting a measured gear on a shaft (research §3.5): the fit is judged by
//! the measured bore against the shaft's radius, the pitch radius and teeth
//! ride the ordinary `MechKind::Gear` fields, and the runtime link to the
//! solid is kept beside the part. A refusal leaves the solid ordinary matter
//! in the world — nothing is half-mounted (LAWS 1, 5).

use super::gear_link::{FitBand, MeasuredGear, MeasuredLink};
use super::solver::MechWorld;
use super::types::{MechId, MechKind};

/// Why a measured gear did not mount. Fit refusals carry the measured bore
/// and the shaft radius, so the reason is a measurement either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeasuredMountError {
    /// No such axle (or the part is not an axle).
    NoAxle,
    /// Bore smaller than the shaft by more than the tight fit band.
    FitTight { shaft_radius: f64, bore_radius: f64 },
    /// Bore larger than the shaft by more than the loose fit band.
    FitLoose { shaft_radius: f64, bore_radius: f64 },
    /// This solid is already mounted as a gear.
    AlreadyMounted { entity: u32 },
    /// The mount would double-mesh this shaft pair (the ordinary attach rule).
    DuplicateMesh,
    /// Measured numbers outside the gear part's sane range.
    InvalidMeasured,
}

impl MeasuredMountError {
    /// One plain sentence with the measured numbers, for mount refusals.
    pub fn reason(&self) -> String {
        match *self {
            Self::NoAxle => "that shaft is gone".into(),
            Self::FitTight {
                shaft_radius,
                bore_radius,
            } => format!(
                "bore {:.1} mm will not go on a {:.1} mm shaft",
                bore_radius * 2000.0,
                shaft_radius * 2000.0
            ),
            Self::FitLoose {
                shaft_radius,
                bore_radius,
            } => format!(
                "bore {:.1} mm is too loose on a {:.1} mm shaft",
                bore_radius * 2000.0,
                shaft_radius * 2000.0
            ),
            Self::AlreadyMounted { .. } => "that gear is already mounted".into(),
            Self::DuplicateMesh => "a gear already meshes those shafts".into(),
            Self::InvalidMeasured => "the measured gear is out of range".into(),
        }
    }
}

/// The fit verdict for a measured bore on a shaft of radius `shaft_radius`
/// against the gear material's `band` (see `gear_measure::fit_band_for`).
fn fit_check(shaft_radius: f64, bore_radius: f64, band: FitBand) -> Result<(), MeasuredMountError> {
    let clearance = bore_radius - shaft_radius;
    if clearance < -band.tight_max_m {
        Err(MeasuredMountError::FitTight {
            shaft_radius,
            bore_radius,
        })
    } else if clearance > band.loose_max_m {
        Err(MeasuredMountError::FitLoose {
            shaft_radius,
            bore_radius,
        })
    } else {
        Ok(())
    }
}

fn measured_sane(m: &MeasuredGear) -> bool {
    m.pitch_radius.is_finite()
        && (0.01..=1.0).contains(&m.pitch_radius)
        && (1..=1000).contains(&m.teeth)
        && m.bore_radius.is_finite()
        && m.bore_radius > 0.0
        && m.inertia_bore.is_finite()
        && m.inertia_bore > 0.0
        && m.bore_centre.is_finite()
        && m.bore_axis.length_squared() > 0.5
}

impl MechWorld {
    /// Mounts the measured gear `measured` (from solid `entity` at
    /// `revision`, bore-basis phase `phase` in the shaft frame) on `axle_id`
    /// at axial offset `along`. Fit is by measurement: a bore that does not
    /// fit the shaft is refused with the measured reason and nothing is
    /// mounted. On success the part is an ordinary `MechKind::Gear` at the
    /// measured pitch radius and teeth, linked to its solid.
    #[allow(clippy::too_many_arguments)]
    pub fn mount_measured_gear(
        &mut self,
        axle_id: MechId,
        measured: &MeasuredGear,
        entity: u32,
        revision: u32,
        band: FitBand,
        along: f64,
        phase: f64,
    ) -> Result<MechId, MeasuredMountError> {
        if !phase.is_finite() || entity == 0 || !along.is_finite() || !measured_sane(measured) {
            return Err(MeasuredMountError::InvalidMeasured);
        }
        let shaft_radius = match self.parts.get(&axle_id).map(|p| &p.kind) {
            Some(MechKind::Axle { radius, .. }) => *radius,
            _ => return Err(MeasuredMountError::NoAxle),
        };
        fit_check(shaft_radius, measured.bore_radius, band)?;
        if self.measured.values().any(|l| l.entity == entity) {
            return Err(MeasuredMountError::AlreadyMounted { entity });
        }
        let id = self
            .attach_impl(
                axle_id,
                MechKind::Gear {
                    radius: measured.pitch_radius,
                    teeth: measured.teeth,
                },
                along,
                true,
            )
            .ok_or(MeasuredMountError::DuplicateMesh)?;
        self.measured.insert(
            id,
            MeasuredLink {
                entity,
                revision,
                bore_axis: measured.bore_axis,
                bore_centre: measured.bore_centre,
                phase,
                inertia: measured.inertia_bore,
            },
        );
        Ok(id)
    }

    /// Re-reads a mounted measured gear after its solid changed (a cut
    /// through it): the part's pitch/teeth and the link follow the new
    /// measure. Returns `false` — the caller unmounts the gear back to
    /// ordinary matter — when the part or link is gone, the new measure is
    /// out of range, or the recut bore no longer fits its shaft.
    pub fn refresh_measured_gear(
        &mut self,
        part_id: MechId,
        measured: &MeasuredGear,
        revision: u32,
        band: FitBand,
    ) -> bool {
        if !measured_sane(measured) || !self.measured.contains_key(&part_id) {
            return false;
        }
        let Some(part) = self.parts.get(&part_id) else {
            return false;
        };
        if !matches!(part.kind, MechKind::Gear { .. }) {
            return false;
        }
        let Some(axle_id) = part.axle else {
            return false;
        };
        let shaft_radius = match self.parts.get(&axle_id).map(|p| &p.kind) {
            Some(MechKind::Axle { radius, .. }) => *radius,
            _ => return false,
        };
        if fit_check(shaft_radius, measured.bore_radius, band).is_err() {
            return false;
        }
        if let Some(p) = self.parts.get_mut(&part_id) {
            p.kind = MechKind::Gear {
                radius: measured.pitch_radius,
                teeth: measured.teeth,
            };
        }
        if let Some(link) = self.measured.get_mut(&part_id) {
            link.revision = revision;
            link.bore_axis = measured.bore_axis;
            link.bore_centre = measured.bore_centre;
            link.inertia = measured.inertia_bore;
        }
        self.dirty = true;
        self.revision += 1;
        true
    }

    /// Links an existing gear part to its solid (a save load re-discovers the
    /// link from the persisted matter; see the server's load path). Refuses
    /// a missing/non-gear part or an entity already linked elsewhere.
    pub fn link_measured_gear(&mut self, part_id: MechId, link: MeasuredLink) -> bool {
        let is_gear = matches!(
            self.parts.get(&part_id).map(|p| &p.kind),
            Some(MechKind::Gear { .. })
        );
        if !is_gear
            || link.entity == 0
            || self.measured.contains_key(&part_id)
            || self.measured.values().any(|l| l.entity == link.entity)
        {
            return false;
        }
        self.measured.insert(part_id, link);
        self.dirty = true;
        self.revision += 1;
        true
    }

    /// The measured link of one part, if it is a mounted made-solid gear.
    pub fn measured_link(&self, part_id: MechId) -> Option<MeasuredLink> {
        self.measured.get(&part_id).copied()
    }

    /// The part a solid entity is mounted as, if any.
    pub fn measured_link_of_entity(&self, entity: u32) -> Option<MechId> {
        self.measured
            .iter()
            .find(|(_, l)| l.entity == entity)
            .map(|(&id, _)| id)
    }

    /// Every mounted measured gear's `(part, link)`, in part order.
    pub fn measured_links(&self) -> Vec<(MechId, MeasuredLink)> {
        self.measured.iter().map(|(&id, l)| (id, *l)).collect()
    }
}

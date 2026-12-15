//! Enclosure registry (G3.2 step 4, research 5.1/5.4/5.5/7.2): fuel lumps
//! in mutual contact on a non-fuel support share one hearth; cover
//! geometry sets leak/vent port areas and wall/radiation links; draft
//! from buoyancy at rebuild. Derived state only — rebuilt from stated
//! solids on revision events by a future server hook (this slice is
//! rig-driven, no tick caller), droppable, nothing persists. No code
//! asks what kind of pile this is (LAWS 7): contact, support and
//! coverage decide everything. Units m, m2, Pa, K, s.

use crate::fuel::FuelLump;
use crate::hearth::{Hearth, HearthOutput, Port};
use creeer_materials::reaction::Reaction;
use creeer_math::det;
use creeer_math::glam::DVec3;

mod hollow;
mod registry;
mod state;
mod wall;
pub use hollow::{HollowLink, HollowLinkSpec};
pub use registry::EnclosureRegistry;
pub use state::{EnclosureState, WallState};
pub use wall::{WallBuild, WallIsland, WallSolid, WallUnitState, wall_face_area_m2};

/// A sample on a lump surface counts as covered when a cover surface
/// lies within this distance outside it (research 7.2: 10 cm).
pub const COVER_DISTANCE_M: f64 = 0.10;
/// Surface samples per lump for the coverage query (rebuild only).
const SAMPLES_PER_LUMP: usize = 42;
/// Discharge coefficient of an irregular leak gap (sharp hole ~0.6,
/// research 5.5/B.4 — the vent openings state their own).
const LEAK_DISCHARGE_COEFF: f64 = 0.6;
/// Standard gravity (m/s2), for the buoyancy draft column.
const GRAVITY: f64 = 9.81;

/// One fuel lump in the world as the registry sees it: its centre and
/// char-particle radius (geometry), its chemistry state, and whether
/// what it rests on is non-fuel matter (ground, stone — research 5.1:
/// a pile on a non-fuel support forms one gas volume).
#[derive(Debug)]
pub struct StackLump {
    pub centre: DVec3,
    pub lump: FuelLump,
    pub radius_m: f64,
    pub on_nonfuel_support: bool,
}

/// One cover piece as a sphere of earth/sod matter (centre, radius):
/// the cheap solid query of research 7.2 at rig scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverPiece {
    pub centre: DVec3,
    pub radius_m: f64,
}

/// One deliberately open patch (a vent): a disc opening of stated
/// centre and radius at the stated discharge coefficient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VentOpening {
    pub centre: DVec3,
    pub radius_m: f64,
    pub discharge_coeff: f64,
}

impl VentOpening {
    /// Opening area (m2) from its radius.
    pub fn area_m2(&self) -> f64 {
        std::f64::consts::PI * self.radius_m * self.radius_m
    }
}

/// Rig/server inputs for one rebuild: the matter, the cover, the
/// deliberately open vents, the cover's thermal data (conductivity
/// k (W/(m K)) over a stated thickness (m) — earth cover conduction
/// kA/L, research 2.4/B.3) and the single bed material's reaction row
/// and emissivity (one material per enclosure in this slice).
#[derive(Debug)]
pub struct EnclosureSpec {
    pub lumps: Vec<StackLump>,
    pub cover: Vec<CoverPiece>,
    pub inlet_vents: Vec<VentOpening>,
    pub outlet_vents: Vec<VentOpening>,
    pub cover_thickness_m: f64,
    pub cover_conductivity_w_per_m_k: f64,
    pub ambient_k: f64,
    pub pressure_pa: f64,
    pub oxygen_mole_fraction: f64,
    pub reaction: Reaction,
    pub emissivity: f64,
    /// Bounding wall solids (step 7; empty states none). Where
    /// stated, their measured links replace the stated cover
    /// conductance and the bed-to-ambient radiation shortcut on
    /// the same hearth path (registry rebuild); where empty, the
    /// step-4 stated path runs bit-identically.
    pub walls: Vec<WallSolid>,
}

/// Coverage measured from geometry (research 7.2 sample method): the
/// uncovered share of stack surface, and the leak area it makes
/// (uncovered fraction x stack surface, research 5.5), split by the
/// pile mid-height — lower leaks admit air, upper leaks exhaust.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coverage {
    /// Uncovered share of stack surface (0..1).
    pub uncovered_fraction: f64,
    /// Stack surface (m2): sum of lump hemispheres (2 pi r^2), the
    /// exposed upper surface at rig scale.
    pub stack_surface_m2: f64,
    /// Leak area admitting air (m2, lower uncovered samples).
    pub leak_inlet_area_m2: f64,
    /// Leak area exhausting (m2, upper uncovered samples).
    pub leak_outlet_area_m2: f64,
    /// Per-lump uncovered shares (index-aligned, caller-sliced).
    pub lump_count: usize,
}

/// Deterministic surface directions (fibonacci sphere), the exposed
/// upper part only (dir.y >= -0.35: the support-buried underside is
/// not stack surface).
fn sample_dirs() -> Vec<DVec3> {
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    let mut dirs = Vec::with_capacity(SAMPLES_PER_LUMP);
    for i in 0..SAMPLES_PER_LUMP {
        let y = 1.0 - (2.0 * i as f64 + 1.0) / SAMPLES_PER_LUMP as f64;
        if y < -0.35 {
            continue;
        }
        let ring = det::pow((1.0 - y * y).max(0.0), 0.5);
        let theta = golden * i as f64;
        dirs.push(DVec3::new(
            det::cos(theta) * ring,
            y,
            det::sin(theta) * ring,
        ));
    }
    dirs
}

/// Measures coverage of `centres`/`radii` lumps under `cover` pieces
/// by the sample method (research 7.2): a surface sample is covered
/// when a cover sphere's surface lies within [`COVER_DISTANCE_M`]
/// outside it. Returns the report plus per-lump uncovered shares.
pub fn measure_coverage(
    centres: &[DVec3],
    radii: &[f64],
    cover: &[CoverPiece],
) -> (Coverage, Vec<f64>) {
    assert_eq!(centres.len(), radii.len(), "centres and radii align");
    let dirs = sample_dirs();
    let (mut y_lo, mut y_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (c, r) in centres.iter().zip(radii) {
        y_lo = y_lo.min(c.y - r);
        y_hi = y_hi.max(c.y + r);
    }
    let mid_y = 0.5 * (y_lo + y_hi);
    let (mut stack, mut uncovered_area, mut leak_in, mut leak_out) = (0.0, 0.0, 0.0, 0.0);
    let mut per_lump = Vec::with_capacity(centres.len());
    for (c, r) in centres.iter().zip(radii) {
        let hemi = 2.0 * std::f64::consts::PI * r * r;
        stack += hemi;
        let (mut kept, mut open, mut open_lo) = (0usize, 0usize, 0usize);
        for d in &dirs {
            let p = *c + *d * *r;
            kept += 1;
            let covered = cover
                .iter()
                .any(|w| p.distance(w.centre) <= w.radius_m + COVER_DISTANCE_M);
            if !covered {
                open += 1;
                if p.y <= mid_y {
                    open_lo += 1;
                }
            }
        }
        let frac = if kept > 0 {
            open as f64 / kept as f64
        } else {
            1.0
        };
        per_lump.push(frac);
        uncovered_area += frac * hemi;
        if kept > 0 {
            leak_in += open_lo as f64 / kept as f64 * hemi;
            leak_out += (open - open_lo) as f64 / kept as f64 * hemi;
        }
    }
    let coverage = Coverage {
        uncovered_fraction: if stack > 0.0 {
            uncovered_area / stack
        } else {
            0.0
        },
        stack_surface_m2: stack,
        leak_inlet_area_m2: leak_in,
        leak_outlet_area_m2: leak_out,
        lump_count: centres.len(),
    };
    (coverage, per_lump)
}

/// Port set of one enclosure, fixed at rebuild (research 5.5: ports
/// are recomputed when geometry changes, not per tick).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortSet {
    /// Combined inlet (vents + lower leaks) as one orifice.
    pub inlet: Port,
    /// Combined outlet (vents + upper leaks) as one orifice.
    pub outlet: Port,
    /// Total leak area (m2) from coverage.
    pub leak_area_m2: f64,
    /// Buoyancy draft (Pa): vent height x density difference, the hot
    /// column at the bed mean temperature of rebuild time (v1 stated).
    pub draft_pressure_pa: f64,
    /// Port height difference driving the draft (m).
    pub vent_height_m: f64,
}

fn combine_port(vent_area: f64, vent_cd: f64, leak_area: f64) -> Port {
    let total = vent_area + leak_area;
    let cd = if total > 0.0 {
        (vent_area * vent_cd + leak_area * LEAK_DISCHARGE_COEFF) / total
    } else {
        LEAK_DISCHARGE_COEFF
    };
    Port {
        area_m2: total,
        discharge_coeff: cd,
    }
}

/// One enclosure's step output (research 5.7 scene-local rates; ship
/// replication is a later step): the hearth book plus smoke/steam
/// presentation rates in mol/s.
#[derive(Clone, Debug)]
pub struct EnclosureOutput {
    pub hearth: HearthOutput,
    /// Exhaust + unburned rate from the hearth (mol/s).
    pub smoke_mol_s: f64,
    /// Steam leaving the bed (mol/s).
    pub steam_mol_s: f64,
    /// True when the enclosure slept this step (cold and sealed).
    pub sleeping: bool,
    /// Cavity radiation booked bed->wall this step (J; 0 with no
    /// walls stated — the step-4 radiation book rides inside the
    /// hearth output then).
    pub cavity_to_wall_j: f64,
    /// Wall-node loss to the surroundings this step (J; 0 with no
    /// walls stated — the hearth's wall loss rides in its output).
    pub wall_to_ambient_j: f64,
}

/// One formed enclosure: a hearth over a contact component, its
/// rebuild-fixed ports, and the lump centres it formed from.
#[derive(Debug)]
pub struct Enclosure {
    hearth: Hearth,
    ports: PortSet,
    centres: Vec<DVec3>,
    ambient_k: f64,
    walls: Option<WallIsland>,
}

impl Enclosure {
    /// The enclosure's hearth (state, lumps, gas parcel).
    pub fn hearth(&self) -> &Hearth {
        &self.hearth
    }

    /// The enclosure's hearth, mutably (rig stepping in tests).
    pub fn hearth_mut(&mut self) -> &mut Hearth {
        &mut self.hearth
    }

    /// Ports fixed at rebuild.
    pub fn ports(&self) -> &PortSet {
        &self.ports
    }

    /// Lump centres the enclosure formed from (rebuild order).
    pub fn centres(&self) -> &[DVec3] {
        &self.centres
    }

    /// The wall island when the rebuild stated wall solids (step
    /// 7); `None` on the step-4 stated-conductance path.
    pub fn walls(&self) -> Option<&WallIsland> {
        self.walls.as_ref()
    }

    /// Cold and sealed: no port through which matter or draft can
    /// move, and nothing hot enough to react or radiate above noise.
    /// Such an enclosure sleeps (bookkeeping only, research 5.6).
    pub fn sleeping(&self) -> bool {
        if self.ports.inlet.area_m2 > 0.0 || self.ports.outlet.area_m2 > 0.0 {
            return false;
        }
        let hot = self
            .hearth
            .lumps
            .iter()
            .any(|h| h.lump.temperature_k() > self.ambient_k + 1.0);
        let walls_hot = self
            .walls
            .as_ref()
            .is_some_and(|w| w.hottest_k() > self.ambient_k + 1.0);
        !hot && !walls_hot && self.hearth.gas.temperature_k <= self.ambient_k + 1.0
    }
}

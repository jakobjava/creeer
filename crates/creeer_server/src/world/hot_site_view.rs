//! Where a vessel stands on the hearth decides how the bed heats it
//! (task: radiation falls with distance and with what faces what; pushed
//! into the coals it takes contact and buried-surface heat). View factors
//! between the bed's cone skin and the vessel's box faces by the
//! differential form (Incropera Eq. 13.2: dF = cos t1 cos t2 / (pi r^2) dA,
//! summed over bed-skin patches from each face centre), reciprocity
//! (Incropera Eq. 13.3) and the two-grey-surface exchange network
//! (Incropera Ch. 13.4.2: 1/((1-e1)/(e1 A1) + 1/(A1 F12) + (1-e2)/(e2 A2))).
//! Contact heat through a touching lump is conduction q = k A dT / L over
//! one lump size (k the bed row's conductivity, L the lump size); buried
//! faces sit inside the bed's own effective conductivity (Schotte 1960 as
//! ADR-0127 states it: k_solid + 4 F sigma T^3 d).

use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_thermal::STEFAN_BOLTZMANN;
use creeer_thermal::environment::grey_exchange;
use std::f64::consts::PI;

/// One surface: its centre, outward normal, area.
pub(super) struct Face {
    pub centre: DVec3,
    pub normal: DVec3,
    pub area_m2: f64,
}

/// The vessel's six box faces about `centre` with half extents `half`,
/// turned by `turn`.
pub(super) fn box_faces(centre: DVec3, half: DVec3, turn: DQuat) -> Vec<Face> {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let mut out = Vec::with_capacity(6);
    for a in 0..3 {
        for s in [-1.0, 1.0] {
            let axis = turn * axes[a];
            let normal = axis * s;
            let centre_f = centre + normal * half[a];
            let mut area = 1.0;
            for b in 0..3 {
                if b != a {
                    area *= half[b] * 2.0;
                }
            }
            out.push(Face {
                centre: centre_f,
                normal,
                area_m2: area,
            });
        }
    }
    out
}

/// Bed-skin patches of the cone standing on base `base` along `up`, base
/// radius `r`, height `h`: `rings` rings by `sectors` sectors.
pub(super) fn cone_patches(
    base: DVec3,
    up: DVec3,
    r: f64,
    h: f64,
    rings: usize,
    sectors: usize,
) -> Vec<Face> {
    let mut out = Vec::new();
    let e1 = if up.dot(DVec3::X).abs() < 0.9 {
        up.cross(DVec3::X)
    } else {
        up.cross(DVec3::Y)
    }
    .normalize();
    let e2 = up.cross(e1);
    for i in 0..rings {
        let z0 = h * i as f64 / rings as f64;
        let z1 = h * (i + 1) as f64 / rings as f64;
        let r0 = r * (1.0 - z0 / h);
        let r1 = r * (1.0 - z1 / h);
        let zm = 0.5 * (z0 + z1);
        let rm = r * (1.0 - zm / h);
        let slant = ((r0 - r1) * (r0 - r1) + (z1 - z0) * (z1 - z0)).sqrt();
        let band = PI * (r0 + r1) * slant / sectors as f64;
        for k in 0..sectors {
            let a0 = k as f64 / sectors as f64 * 2.0 * PI;
            let a1 = (k + 1) as f64 / sectors as f64 * 2.0 * PI;
            let am = 0.5 * (a0 + a1);
            let dir = e1 * det::cos(am) + e2 * det::sin(am);
            let centre = base + up * zm + dir * rm;
            let dr = r0 - r1;
            let dz = z1 - z0;
            let len = (dr * dr + dz * dz).sqrt();
            let normal = (dir * (dz / len) + up * (dr / len)).normalize();
            out.push(Face {
                centre,
                normal,
                area_m2: band,
            });
        }
    }
    out
}

/// View factor from face `f` to the bed patches (Incropera Eq. 13.2 summed
/// over the patches from the face's centre; a face small beside the bed).
pub(super) fn face_to_bed(f: &Face, patches: &[Face]) -> f64 {
    let mut fv = 0.0;
    for p in patches {
        let d = p.centre - f.centre;
        let r2 = d.length_squared();
        if r2 <= 0.0 {
            continue;
        }
        let r = r2.sqrt();
        let cos_f = f.normal.dot(d) / r;
        if cos_f <= 0.0 {
            continue;
        }
        let cos_p = (-d).dot(p.normal) / r;
        if cos_p <= 0.0 {
            continue;
        }
        fv += cos_f * cos_p * p.area_m2 / (PI * r2);
    }
    fv
}

/// Whether `point` lies inside the cone on `base` along `up`, base radius
/// `r`, height `h` (buried among the lumps).
pub(super) fn inside_cone(point: DVec3, base: DVec3, up: DVec3, r: f64, h: f64) -> bool {
    let rel = point - base;
    let z = rel.dot(up).clamp(0.0, h);
    let radial = (rel - up * z).length();
    radial <= r * (1.0 - z / h) * (1.0 + 1e-9)
}

use super::hot_site::HotSite;
use creeer_materials::MaterialTable;

/// The vessel as the bed sees it: its box centre, half extents and turn.
#[derive(Clone, Debug)]
pub(super) struct VesselView {
    pub centre: DVec3,
    pub half: DVec3,
    pub turn: DQuat,
}

/// The bed's cone as the vessel sees it: the heap body's centre, the plumb
/// up, and the bed material's name for its conductivity.
#[derive(Clone, Debug)]
pub(super) struct BedView {
    pub centre: DVec3,
    pub up: DVec3,
    pub row: String,
}

impl HotSite {
    /// States where the vessel stands and where the bed's cone stands.
    pub(super) fn set_views(&mut self, vessel: Option<VesselView>, bed: Option<BedView>) {
        self.vessel_view = vessel;
        self.bed_view = bed;
    }

    /// Radiation watts from the bed's cone skin to the vessel's faces by
    /// view factor, and contact watts through touching or buried faces.
    pub(super) fn view_exchange(
        &self,
        vv: &VesselView,
        bv: &BedView,
        bed_k: f64,
        charge_k: f64,
        table: &MaterialTable,
    ) -> (f64, f64) {
        let Some(heap) = self.heap.as_ref() else {
            return (0.0, 0.0);
        };
        let mass: f64 = self.hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum();
        let cone = heap.cone(mass);
        let up = bv.up.normalize();
        let base = bv.centre - up * (cone.height_m * 0.25);
        let patches = cone_patches(base, up, cone.radius_m, cone.height_m, 8, 12);
        let faces = box_faces(vv.centre, vv.half, vv.turn);
        let a_bed: f64 = patches.iter().map(|p| p.area_m2).sum();
        let e_bed = self.hearth.emissivity;
        let e_c = self.crucible_emissivity;
        let mut q_rad = 0.0;
        let mut contact_area = 0.0;
        let mut buried_area = 0.0;
        for f in &faces {
            let fvb = face_to_bed(f, &patches);
            let f_bed_face = if a_bed > 0.0 {
                f.area_m2 * fvb / a_bed
            } else {
                0.0
            };
            let ex = grey_exchange(a_bed, e_bed, f.area_m2, e_c, f_bed_face);
            q_rad += ex * STEFAN_BOLTZMANN * (det::pow(bed_k, 4.0) - det::pow(charge_k, 4.0));
            if inside_cone(f.centre, base, up, cone.radius_m, cone.height_m) {
                buried_area += f.area_m2;
            } else {
                let rel = f.centre - base;
                let z = rel.dot(up).clamp(0.0, cone.height_m);
                let radial = (rel - up * z).length();
                let rs = cone.radius_m * (1.0 - z / cone.height_m);
                if (radial - rs).abs() <= heap.lump_m {
                    contact_area += f.area_m2;
                }
            }
        }
        let k_bed = table
            .get(&bv.row)
            .map(|r| r.conductivity.at(bed_k))
            .unwrap_or(0.0);
        let lump_m = heap.lump_m.max(1e-6);
        let between = e_bed / (2.0 - e_bed);
        let k_eff = k_bed + 4.0 * between * STEFAN_BOLTZMANN * det::pow(bed_k, 3.0) * lump_m;
        let q_contact =
            (contact_area * k_bed / lump_m + buried_area * k_eff / lump_m) * (bed_k - charge_k);
        (q_rad, q_contact)
    }
}

//! Hinge wood strength (the strip of uncut fibres between notch and back
//! cut that a falling stem turns on): the standing solid's horizontal
//! section through the hinge line, measured before the sever parts it —
//! after the sever the strip is in neither solid (the joint stands for
//! it). The hinge tears by load in `release_hinges` from the joint's
//! actual reaction force (axial tension/compression, eccentric bending
//! about the section centroid, and shear along the grain) against the
//! material law (`f_t_par`, `f_c_par`, `f_m_par`, `f_v`).

use super::*;
use creeer_math::glam::DVec2;

impl ServerWorld {
    /// Hinge wood section of `solid` at hinge line point `pivot_local`
    /// (its frame): `(area (m²), centroidal section modulus W_c about the
    /// hinge-parallel axis (m³), centroid eccentricity from the hinge line
    /// (m))`. The section is the horizontal slice through the pivot: the
    /// uncut wood between notch and back cut. `None` where no section or no
    /// material law exists (legacy fallback only, never invented).
    pub(in crate::world) fn hinge_strength(
        &self,
        solid: &SolidBody,
        pivot_local: DVec3,
        across_local: DVec3,
    ) -> Option<(f64, f64, f64)> {
        self.strip_strength(solid, (pivot_local, DVec3::Z), across_local)
    }

    /// As `hinge_strength`, of the section through `pivot_local` across `normal`.
    pub(super) fn strip_strength(
        &self,
        solid: &SolidBody,
        (pivot_local, normal): (DVec3, DVec3),
        across_local: DVec3,
    ) -> Option<(f64, f64, f64)> {
        let law = self.workpiece_law_solid(solid)?;
        if !law.f_m_par.is_finite() || law.f_m_par <= 0.0 || !law.f_v.is_finite() || law.f_v <= 0.0
        {
            return None;
        }
        let sec = solid.slice_section(pivot_local, normal)?;
        if sec.polygons.is_empty() {
            return None;
        }
        // Hinge axis direction in the section plane, and the pivot in it.
        let d = DVec2::new(across_local.dot(sec.u), across_local.dot(sec.v));
        let dlen = d.length();
        if dlen < 1e-9 {
            return None;
        }
        let d = d / dlen;
        let pivot_uv = DVec2::new(
            (pivot_local - sec.origin).dot(sec.u),
            (pivot_local - sec.origin).dot(sec.v),
        );
        // Area, centroid and second moments about the centroid (Green).
        let (mut area, mut mu, mut mv) = (0.0, 0.0, 0.0);
        for poly in &sec.polygons {
            let (a, cu, cv) = polygon_moments(poly);
            area += a.abs();
            mu += cu * a.abs();
            mv += cv * a.abs();
        }
        if area <= 0.0 || !area.is_finite() {
            return None;
        }
        let centroid = DVec2::new(mu / area, mv / area);
        let (mut i_uu, mut i_vv, mut i_uv) = (0.0, 0.0, 0.0);
        for poly in &sec.polygons {
            let (pu, pv, p3) = polygon_second(poly, centroid);
            i_uu += pu;
            i_vv += pv;
            i_uv += p3;
        }
        // Second moment about the hinge-parallel centroidal axis, section
        // modulus W_c = I_c / c_max_c, and perpendicular offset from the
        // hinge line (pivot) to the section centroid (eccentricity).
        let i_centroid = d.y * d.y * i_vv - 2.0 * d.x * d.y * i_uv + d.x * d.x * i_uu;
        let rel = centroid - pivot_uv;
        let ecc = (rel.x * d.y - rel.y * d.x).abs();
        let c_max_c = sec
            .vertices
            .iter()
            .map(|v| {
                let r = *v - centroid;
                (r.x * d.y - r.y * d.x).abs()
            })
            .fold(0.0, f64::max);
        if i_centroid <= 0.0 || c_max_c <= 0.0 {
            return None;
        }
        Some((area, i_centroid / c_max_c, ecc))
    }

    /// Releases hinged bodies whose remaining wood section tears under the
    /// hinge joint's actual reaction load (axial tension/compression,
    /// eccentric bending about the section centroid, and shear along the
    /// grain, against the material law). While the notch is open the tree
    /// accelerates freely under gravity and joint stresses stay low; when
    /// the notch closes or the falling stem levers against contact, the
    /// joint reaction spikes across the real section and tears the fibres.
    /// Legacy hinges saved without section data fall back to the 45° opening.
    pub(in crate::world) fn release_hinges(&mut self) {
        let hinged: Vec<EntityId> = self.trees.hinged.iter().copied().collect();
        for id in hinged {
            let Some(i) = self.index(id) else {
                self.trees.hinged.remove(&id);
                self.trees.hinged_pivots.remove(&id);
                self.trees.hinged_strength.remove(&id);
                continue;
            };
            let torn = match self.trees.hinged_strength.get(&id).copied() {
                Some((area, w_c, ecc)) => self.hinge_overloaded(id, i, area, w_c, ecc),
                None => {
                    let s = &self.world.bodies[i].structure;
                    let along = s.orientation[0] * DVec3::Z;
                    let up = character::plumb(&self.world, s.position[0]);
                    along.dot(up) <= creeer_math::det::cos(std::f64::consts::FRAC_PI_4)
                }
            };
            if !torn {
                continue;
            }
            let joint = (self.world.joints().iter()).position(|j| j.a.0 == i && j.b.is_none());
            if let Some(k) = joint {
                self.world.remove_joint(k);
            }
            // The severed pair collides again from here (GS-9 let-pass at
            // the fall; whoever loads a world re-lets hinged pairs pass).
            if let Some(tree) = self.solids.stems.get(&id).copied()
                && let Some(stump) = self.rooted_of(tree)
                && let Some(si) = self.index(stump)
            {
                self.world.let_collide(i, si);
                self.trees.severed_pairs.remove(&(id, stump));
            }
            self.trees.hinged.remove(&id);
            self.trees.hinged_pivots.remove(&id);
            self.trees.hinged_strength.remove(&id);
        }
    }

    /// Whether hinged solid `id`'s remaining wood section (`area`,
    /// centroidal modulus `w_c`, pivot eccentricity `ecc`) is overloaded by
    /// the hinge joint's reaction force `F`: axial tension/compression +
    /// eccentric bending moment `|F_ax|·ecc` about the centroid, combined
    /// with shear `F_sh` against the material law (Eurocode 5 §6.1.7/§6.2).
    fn hinge_overloaded(&self, id: EntityId, idx: usize, area: f64, w_c: f64, ecc: f64) -> bool {
        let Some(solid) = self.solids.bodies.get(&id) else {
            return false;
        };
        let Some(law) = self.workpiece_law_solid(solid) else {
            return false;
        };
        let Some(joint) = (self.world.joints().iter()).find(|j| j.a.0 == idx && j.b.is_none())
        else {
            return false;
        };
        let along = self.world.bodies[idx].structure.orientation[0] * DVec3::Z;
        let force = joint.force();
        let f_ax = force.dot(along);
        let f_sh = (force - along * f_ax).length();
        // When the carved notch closes on the hinge's physical angular stop
        // (`chop::OPENING`), the stop torque `m_stop` levers the fibres in
        // bending alongside the eccentric axial reaction `|F_ax|·ecc`.
        let m_stop = joint.stop_torque(0).abs().max(joint.stop_torque(1).abs());
        // Legacy v25 entries saved `f_m_par` (~41e6) in slot 2 before eccentricity
        // replaced it: clamp absurd legacy values to 0 eccentricity cleanly.
        let ecc = if ecc < 10.0 { ecc } else { 0.0 };
        let f_ax_lim = if f_ax < 0.0 { law.f_t_par } else { law.f_c_par };
        let u_ax = f_ax.abs() / (area * f_ax_lim);
        let u_bend = (m_stop + f_ax.abs() * ecc) / (w_c * law.f_m_par);
        let u_sh = f_sh / (area * law.f_v);
        creeer_math::det::hypot(u_ax + u_bend, u_sh) >= 1.0
    }
}

/// The notch's own opening (rad) read from the played solid's cells (GS-8): the
/// area-weighted tilt of its cut-wood faces on the notch side near the cut height,
/// doubled — a wedge groove's two walls meet at twice the angle each wall's normal
/// tilts from the stem axis (measured on a played spruce notch: walls at 22.6° from
/// vertical, opening 45.2°). The fall's sever plane and hinge stop take this angle,
/// never a constant: a notch carved by a different edge closes at its own angle.
/// Faces counted are those on the fall side (`toward`, tree frame, horizontal unit),
/// beside the cut (within 1.5 radii of `cut_z`), whose plane contains the hinge
/// (across) direction; horizontal ring faces (tilt ~0) are not walls. Zero where the
/// cells carry no such face (no measured opening, hence no angular stop).
pub(in crate::world) fn notch_opening_from_cells(
    solid: &SolidBody,
    grown: &creeer_sim::trees::Tree,
    cut_z: f64,
    toward: DVec3,
    origin: DVec3,
) -> f64 {
    let radius = grown.surface_radius(cut_z).max(0.02);
    let across = DVec3::Z.cross(toward);
    let (mut tilt_sum, mut weight) = (0.0_f64, 0.0_f64);
    for cell in solid.cells().iter() {
        for (fi, face) in cell.faces.iter().enumerate() {
            if face.surface != FaceSurface::CutWood || cell.face_area(fi) <= 1e-6 {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let cen = face.ring.iter().map(|&vi| cell.vertices[vi]).sum::<DVec3>()
                / face.ring.len() as f64
                + origin;
            if (cen.z - cut_z).abs() > 1.5 * radius + 0.05 {
                continue;
            }
            let off = cen - grown.centreline_at(cen.z.clamp(0.0, grown.height));
            if off.dot(toward) <= 0.25 * radius || face.normal.dot(across).abs() > 0.6 {
                continue;
            }
            let nz = face.normal.z.abs();
            let tilt = creeer_math::det::atan2(face.normal.dot(toward).abs(), nz);
            if tilt < 0.05 || nz < 0.2 {
                continue;
            }
            let area = cell.face_area(fi);
            tilt_sum += area * tilt;
            weight += area;
        }
    }
    if weight <= 0.0 {
        return 0.0;
    }
    (2.0 * tilt_sum / weight).min(std::f64::consts::FRAC_PI_2)
}

/// Signed area and centroid ((u, v)) of a polygon (Green's theorem).
fn polygon_moments(poly: &[DVec2]) -> (f64, f64, f64) {
    let (mut a2, mut cu, mut cv) = (0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let cross = p.x * q.y - q.x * p.y;
        a2 += cross;
        cu += (p.x + q.x) * cross;
        cv += (p.y + q.y) * cross;
    }
    if a2.abs() < 1e-18 {
        return (0.0, 0.0, 0.0);
    }
    let area = 0.5 * a2;
    (area.abs(), cu / (6.0 * area), cv / (6.0 * area))
}

/// Second moments (I_uu = integral of (v-cv)^2, I_vv = integral of (u-cu)^2,
/// I_uv = integral of (u-cu)(v-cv)) of a polygon about `centroid` (Green's
/// theorem on vertices shifted to `centroid`, winding-invariant).
fn polygon_second(poly: &[DVec2], centroid: DVec2) -> (f64, f64, f64) {
    let (mut a2, mut suu, mut svv, mut suv) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..poly.len() {
        let p = poly[i] - centroid;
        let q = poly[(i + 1) % poly.len()] - centroid;
        let cross = p.x * q.y - q.x * p.y;
        a2 += cross;
        suu += cross * (p.y * p.y + p.y * q.y + q.y * q.y);
        svv += cross * (p.x * p.x + p.x * q.x + q.x * q.x);
        suv += cross * (2.0 * p.x * p.y + p.x * q.y + q.x * p.y + 2.0 * q.x * q.y);
    }
    let sign = if a2 < 0.0 { -1.0 } else { 1.0 };
    (sign * suu / 12.0, sign * svv / 12.0, sign * suv / 24.0)
}

//! Live chamber formation from matter (G3.2 live hook, research 6.1):
//! a hinge joint between two board solids, a membrane bag piece
//! touching both boards, and a hollow nozzle piece touching the
//! fixed board at the hinge end measure a chamber assembly — the
//! scan the step-5 rig registered by hand. Derived state only: the
//! scan re-runs every tick in the hands path (the measured-gear
//! relink cadence), a formed assembly whose matter stops measuring
//! is dropped (and its hinge drive cleared), and nothing persists
//! (save/load re-forms from the same matter). No code asks what kind
//! of build this is (LAWS 7): hinge, slabs, skin and bore decide.
//!
//! Touch rule (stated v1, the registry's contact form): two bodies
//! touch when their centre distance is within the sum of their
//! bounding radii plus the 0.03 m resting-contact band the hot-site
//! seat rule uses (`hot_site_seat.rs`). Proximity beyond that band
//! is not a touch and forms nothing.

use super::heat_live::{AMBIENT_K, AMBIENT_PA, CONTACT_BAND_M};
use super::*;
use creeer_math::glam::DVec3;
use creeer_physics::world::joint::Kind as JointKind;
use creeer_sim::chamber::ChamberGeom;
use creeer_sim::chamber::form::{BORE_CD, BagMeasure, measure_bag, measure_board, measure_bore_area_m2};
use creeer_sim::hearth::Port;
use creeer_sim::items::Item;

/// One formed candidate measured from matter this tick.
struct Candidate {
    free: EntityId,
    fixed: EntityId,
    nozzle: EntityId,
    bag: EntityId,
    geom: ChamberGeom,
    hinge: DVec3,
    along: DVec3,
    normal: DVec3,
    hinge_axis: DVec3,
    face_offset_m: f64,
}

fn axis_coord(v: DVec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

fn axis_unit(axis: usize, sign: f64) -> DVec3 {
    match axis {
        0 => DVec3::new(sign, 0.0, 0.0),
        1 => DVec3::new(0.0, sign, 0.0),
        _ => DVec3::new(0.0, 0.0, sign),
    }
}

impl ServerWorld {
    /// Bounding radius of `entity`'s body shapes (the probe fold).
    fn body_radius(&self, entity: EntityId) -> Option<f64> {
        let i = self.index(entity)?;
        Some(
            self.world.bodies[i]
                .shapes
                .iter()
                .map(|(_, s)| s.bounding_radius())
                .fold(0.1, f64::max),
        )
    }

    /// Exact bounding radius (no 0.1 m floor): the mouth rule reads
    /// a piece's own size, where the probe floor would blur it.
    fn body_radius_exact(&self, entity: EntityId) -> Option<f64> {
        let i = self.index(entity)?;
        Some(
            self.world.bodies[i]
                .shapes
                .iter()
                .map(|(_, s)| s.bounding_radius())
                .fold(0.0, f64::max),
        )
    }

    /// The stated touch rule: centres within bounding radii + band.
    pub(super) fn bodies_touch(&self, a: EntityId, b: EntityId) -> bool {
        let (Some((pa, _)), Some((pb, _)), Some(ra), Some(rb)) = (
            self.pose(a),
            self.pose(b),
            self.body_radius(a),
            self.body_radius(b),
        ) else {
            return false;
        };
        (pa - pb).length() <= ra + rb + CONTACT_BAND_M
    }

    /// Board axis sign pointing from the hinge toward the board tip,
    /// in the board's local frame (the assembly's `along` sense).
    fn tip_sign(turn: creeer_math::glam::DQuat, pos: DVec3, hinge: DVec3, centroid_local: DVec3, axis: usize) -> f64 {
        let hinge_local = turn.conjugate() * (hinge - pos);
        if axis_coord(hinge_local, axis) < axis_coord(centroid_local, axis) {
            1.0
        } else {
            -1.0
        }
    }

    /// Scans hinge joints between board solids for a chamber build.
    fn scan_formations(&self) -> Vec<Candidate> {
        let Some(densities) = self.items.densities.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for joint in self.world.joints() {
            if !matches!(joint.kind, JointKind::Hinge { .. }) {
                continue;
            }
            let Some(b_side) = joint.b else { continue };
            let (ea, eb) = (self.ids[joint.a.0], self.ids[b_side.0]);
            if self.players[joint.a.0].is_some() || self.players[b_side.0].is_some() {
                continue;
            }
            let (Some(sa), Some(sb)) = (self.solids.bodies.get(&ea), self.solids.bodies.get(&eb)) else {
                continue;
            };
            let (Some(ma), Some(mb)) = (measure_board(sa), measure_board(sb)) else {
                continue;
            };
            let body_a = &self.world.bodies[joint.a.0];
            let body_b = &self.world.bodies[b_side.0];
            let (pa, ta) = (body_a.structure.position[joint.a.1], body_a.structure.orientation[joint.a.1]);
            let hinge = pa + ta * joint.at_a;
            let (ca, cb) = (sa.mass_properties().1, sb.mass_properties().1);
            let (wa, wb) = (body_a.structure.position[0], body_b.structure.position[0]);
            let (ta0, tb0) = (body_a.structure.orientation[0], body_b.structure.orientation[0]);
            let centre_a = wa + ta0 * ca;
            let centre_b = wb + tb0 * cb;
            // Fixed board: the anchored one, else the lower (radial
            // height at the pair, deterministic on ties).
            let (anch_a, anch_b) = (body_a.structure.is_anchored(), body_b.structure.is_anchored());
            let up = (centre_a + centre_b).normalize_or(DVec3::Y);
            let free_is_a = if anch_a != anch_b {
                !anch_a
            } else {
                centre_a.dot(up) >= centre_b.dot(up)
            };
            let (free_id, fixed_id, fm, xm, fpos, fturn, fcent, xpos, xturn, xcent) = if free_is_a {
                (ea, eb, &ma, &mb, wa, ta0, ca, wb, tb0, cb)
            } else {
                (eb, ea, &mb, &ma, wb, tb0, cb, wa, ta0, ca)
            };
            // Board spans must match (one bag between two boards).
            if (fm.board_length_m - xm.board_length_m).abs() > 0.10 * fm.board_length_m {
                continue;
            }
            let along = axis_unit(
                fm.along_axis,
                Self::tip_sign(fturn, fpos, hinge, fcent, fm.along_axis),
            );
            let along_x = axis_unit(
                xm.along_axis,
                Self::tip_sign(xturn, xpos, hinge, xcent, xm.along_axis),
            );
            if (fturn * along).dot(xturn * along_x) <= 0.5 {
                continue;
            }
            // Normal points fixed -> free (the opening sense).
            let free_minus_fixed = if free_is_a {
                centre_a - centre_b
            } else {
                centre_b - centre_a
            };
            let n_sign = if (fturn * axis_unit(fm.thickness_axis, 1.0)).dot(free_minus_fixed) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let normal = axis_unit(fm.thickness_axis, n_sign);
            let hinge_axis = along.cross(normal);
            let face_offset_m = 0.5 * (fm.thickness_m + xm.thickness_m);
            // Bag: first membrane hollow piece touching both boards.
            let mut bag: Option<(EntityId, BagMeasure)> = None;
            let mut seam_per_m = 0.0f64;
            for (iid, item) in &self.items.bodies {
                let Item::Piece(p, _) = item else { continue };
                let Some(row) = densities.material(&p.material) else { continue };
                let Some(mem) = &row.membrane else { continue };
                let Some(bm) = measure_bag(&p.form, p.wall) else { continue };
                if self.bodies_touch(*iid, ea) && self.bodies_touch(*iid, eb) {
                    bag = Some((*iid, bm));
                    seam_per_m = mem.seam_conductance_per_m;
                    break;
                }
            }
            let Some((bag_id, bag)) = bag else { continue };
            // Nozzle: first hollow piece at the bag mouth — touching
            // the fixed board and the bag, its centre at the hinge
            // end of the fixed board (along-board position from the
            // hinge toward the tip at most its radius + band inside
            // the span; a piece under the span is not at the mouth,
            // however its bounding sphere reaches).
            let x_sign = Self::tip_sign(xturn, xpos, hinge, xcent, xm.along_axis);
            let hinge_local = axis_coord(xturn.conjugate() * (hinge - xpos), xm.along_axis);
            let mut nozzle: Option<(EntityId, f64)> = None;
            for (iid, item) in &self.items.bodies {
                if *iid == bag_id {
                    continue; // the bag is not its own nozzle
                }
                let Item::Piece(p, _) = item else { continue };
                let Some(area) = measure_bore_area_m2(&p.form, p.wall) else { continue };
                let Some((npos, _)) = self.pose(*iid) else { continue };
                let Some(rn) = self.body_radius_exact(*iid) else { continue };
                let near_hinge =
                    (npos - hinge).length() <= 0.35 * fm.board_length_m + rn + CONTACT_BAND_M;
                let n_local = axis_coord(xturn.conjugate() * (npos - xpos), xm.along_axis);
                let at_mouth = (n_local - hinge_local) * x_sign <= rn + CONTACT_BAND_M;
                if near_hinge
                    && at_mouth
                    && self.bodies_touch(*iid, fixed_id)
                    && self.bodies_touch(*iid, bag_id)
                {
                    nozzle = Some((*iid, area));
                    break;
                }
            }
            let Some((nozzle_id, nozzle_area)) = nozzle else { continue };
            let port = |area_m2: f64| Port {
                area_m2,
                discharge_coeff: BORE_CD,
            };
            let geom = ChamberGeom::wedge(
                fm.stations.clone(),
                fm.board_length_m,
                0.9 * fm.board_length_m,
                bag.dead_volume_m3,
                port(nozzle_area),
                port(bag.mouth_area_m2),
                seam_per_m,
                AMBIENT_K,
            );
            out.push(Candidate {
                free: free_id,
                fixed: fixed_id,
                nozzle: nozzle_id,
                bag: bag_id,
                geom,
                hinge,
                along,
                normal,
                hinge_axis,
                face_offset_m,
            });
        }
        out
    }

    /// Re-forms/drops live assemblies from the matter now (the
    /// measured-gear relink cadence: every hands tick, cheap scans,
    /// geometry replaced only when the measured numbers move).
    pub(super) fn refresh_formations(&mut self) {
        let scans = self.scan_formations();
        // Drop formed assemblies whose matter no longer measures.
        let mut slot = self.chambers.len();
        while slot > 0 {
            slot -= 1;
            let drop_it = {
                let a = &self.chambers[slot];
                a.formed
                    && !scans.iter().any(|s| {
                        s.free == a.free_board && s.fixed == a.fixed_board && a.nozzle == Some(s.nozzle)
                    })
            };
            if drop_it {
                let a = self.chambers.remove(slot);
                if let Some(j) = self.hinge_joint(&a) {
                    let joint = self.world.joint_mut(j);
                    joint.drive = None;
                    joint.damping = 0.0;
                }
            }
        }
        for scan in scans {
            let existing = self
                .chambers
                .iter()
                .position(|a| a.free_board == scan.free && a.fixed_board == scan.fixed);
            match existing {
                // A rig-registered assembly on this pair stands.
                Some(i) if !self.chambers[i].formed => continue,
                Some(i) if self.chambers[i].nozzle == Some(scan.nozzle) => {
                    let (fpos, fturn) = self
                        .pose(scan.fixed)
                        .unwrap_or((DVec3::ZERO, creeer_math::glam::DQuat::IDENTITY));
                    let free_pos = self.pose(scan.free).map_or(DVec3::ZERO, |(p, _)| p);
                    let a = &mut self.chambers[i];
                    if a.chamber.geom != scan.geom {
                        a.chamber.geom = scan.geom.clone();
                    }
                    a.along = scan.along;
                    a.normal = scan.normal;
                    a.hinge_axis = scan.hinge_axis;
                    a.face_offset_m = scan.face_offset_m;
                    a.bag = Some(scan.bag);
                    a.hinge_in_fixed = fturn.conjugate() * (scan.hinge - fpos);
                    if free_pos != DVec3::ZERO {
                        a.prev_centre = free_pos;
                    }
                }
                Some(i) => {
                    // Same boards, different nozzle matter: re-form.
                    let a = self.chambers.remove(i);
                    if let Some(j) = self.hinge_joint(&a) {
                        let joint = self.world.joint_mut(j);
                        joint.drive = None;
                        joint.damping = 0.0;
                    }
                    self.register_formed(scan);
                }
                None => self.register_formed(scan),
            }
        }
    }

    fn register_formed(&mut self, scan: Candidate) {
        self.register_chamber(
            scan.free,
            scan.fixed,
            scan.geom,
            scan.hinge,
            scan.along,
            scan.normal,
            scan.hinge_axis,
            scan.face_offset_m,
            AMBIENT_PA,
        );
        if let Some(a) = self.chambers.last_mut() {
            a.nozzle = Some(scan.nozzle);
            a.bag = Some(scan.bag);
            a.formed = true;
        }
    }
}

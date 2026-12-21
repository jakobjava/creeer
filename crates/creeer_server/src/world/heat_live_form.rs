//! Live chamber formation from matter (research 6.1): hinge + board
//! slabs + bag + hollow nozzle measure a chamber, re-scanned each
//! hands tick; dropped matter unforms. Touch: shape contact sets.

use super::heat_live::{AMBIENT_K, AMBIENT_PA, CONTACT_BAND_M};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::joint::Kind as JointKind;
use creeer_sim::chamber::ChamberGeom;
use creeer_sim::chamber::form::{BORE_CD, BagMeasure, measure_bag, measure_bore_area_m2};
use creeer_sim::hearth::Port;
use creeer_sim::items::Item;

/// One formed candidate measured from matter this tick.
struct Candidate {
    free: EntityId,
    fixed: EntityId,
    nozzle: EntityId,
    bag: EntityId,
    load_mass_kg: f64,
    load: Option<EntityId>,
    geom: ChamberGeom,
    hinge: DVec3,
    along: DVec3,
    normal: DVec3,
    hinge_axis: DVec3,
    face_offset_m: f64,
}

impl ServerWorld {
    /// Bounding radius of `entity`'s body shapes above `floor`.
    fn body_radius(&self, entity: EntityId, floor: f64) -> Option<f64> {
        let b = &self.world.bodies[self.index(entity)?];
        Some(
            b.shapes
                .iter()
                .map(|(_, s)| s.bounding_radius())
                .fold(floor, f64::max),
        )
    }

    /// Cached shape-contact check for one scan.
    pub(super) fn touches(
        &self,
        cache: &mut std::collections::HashMap<EntityId, Vec<EntityId>>,
        a: EntityId,
        b: EntityId,
    ) -> bool {
        cache
            .entry(a)
            .or_insert_with(|| self.touch_set(a))
            .contains(&b)
    }

    /// Board axis sign pointing from the hinge toward the board tip.
    fn tip_sign(turn: DQuat, pos: DVec3, hinge: DVec3, centroid_local: DVec3, axis: DVec3) -> f64 {
        let hinge_local = turn.conjugate() * (hinge - pos);
        if hinge_local.dot(axis) < centroid_local.dot(axis) {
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
        let mut touch_cache: std::collections::HashMap<EntityId, Vec<EntityId>> =
            std::collections::HashMap::new();
        let prior: Vec<(EntityId, EntityId)> = self
            .chambers
            .iter()
            .filter(|a| a.formed)
            .map(|a| (a.free_board, a.fixed_board))
            .collect();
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
            let (Some(va), Some(vb)) = (self.board_view(ea), self.board_view(eb)) else {
                continue;
            };
            let body_a = &self.world.bodies[joint.a.0];
            let body_b = &self.world.bodies[b_side.0];
            let (pa, ta) = (
                body_a.structure.position[joint.a.1],
                body_a.structure.orientation[joint.a.1],
            );
            let hinge = pa + ta * joint.at_a;
            let (ca, cb) = (va.centroid, vb.centroid);
            let (wa, wb) = (body_a.structure.position[0], body_b.structure.position[0]);
            let ta0 = body_a.structure.orientation[0];
            let tb0 = body_b.structure.orientation[0];
            let centre_a = wa + ta0 * ca;
            let centre_b = wb + tb0 * cb;
            let aa = body_a.structure.is_anchored();
            let ab = body_b.structure.is_anchored();
            let up = (centre_a + centre_b).normalize_or(DVec3::Y);
            let free_is_a = if aa != ab {
                !aa
            } else {
                centre_a.dot(up) >= centre_b.dot(up)
            };
            let (free_id, fixed_id, fm, xm, fpos, fturn, fcent, xpos, xturn, xcent) = if free_is_a {
                (ea, eb, &va, &vb, wa, ta0, ca, wb, tb0, cb)
            } else {
                (eb, ea, &vb, &va, wb, tb0, cb, wa, ta0, ca)
            };
            if (fm.board_length_m - xm.board_length_m).abs() > 0.10 * fm.board_length_m {
                continue;
            }
            let along = fm.along * Self::tip_sign(fturn, fpos, hinge, fcent, fm.along);
            let along_x = xm.along * Self::tip_sign(xturn, xpos, hinge, xcent, xm.along);
            if (fturn * along).dot(xturn * along_x) <= 0.5 {
                continue;
            }
            let free_minus_fixed = (if free_is_a { 1.0 } else { -1.0 }) * (centre_a - centre_b);
            let n_sign = if (fturn * fm.thickness_dir).dot(free_minus_fixed) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let normal = fm.thickness_dir * n_sign;
            let hinge_axis = along.cross(normal);
            let face_offset_m = 0.5 * (fm.thickness_m + xm.thickness_m);
            let mut bag: Option<(EntityId, BagMeasure)> = None;
            let mut seam_per_m = 0.0f64;
            for (iid, item) in &self.items.bodies {
                let Item::Piece(p, _) = item else { continue };
                let Some(row) = densities.material(&p.material) else {
                    continue;
                };
                let Some(mem) = &row.membrane else { continue };
                let Some(bm) = measure_bag(&p.form, p.wall) else {
                    continue;
                };
                if self.touches(&mut touch_cache, *iid, fixed_id)
                    && (self.touches(&mut touch_cache, *iid, free_id)
                        || prior.contains(&(free_id, fixed_id)))
                {
                    bag = Some((*iid, bm));
                    seam_per_m = mem.seam_conductance_per_m;
                    break;
                }
            }
            let Some((bag_id, bag)) = bag else {
                continue;
            };
            let x_sign = Self::tip_sign(xturn, xpos, hinge, xcent, xm.along);
            let hinge_local = (xturn.conjugate() * (hinge - xpos)).dot(xm.along);
            let mut nozzle: Option<(EntityId, f64)> = None;
            for (iid, item) in &self.items.bodies {
                if *iid == bag_id {
                    continue; // the bag is not its own nozzle
                }
                let Item::Piece(p, _) = item else { continue };
                let Some(area) = measure_bore_area_m2(&p.form, p.wall) else {
                    continue;
                };
                let Some((npos, _)) = self.pose(*iid) else {
                    continue;
                };
                let Some(rn) = self.body_radius(*iid, 0.0) else {
                    continue;
                };
                let near_hinge =
                    (npos - hinge).length() <= 0.35 * fm.board_length_m + rn + CONTACT_BAND_M;
                let n_local = (xturn.conjugate() * (npos - xpos)).dot(xm.along);
                let at_mouth = (n_local - hinge_local) * x_sign <= rn + CONTACT_BAND_M;
                if near_hinge
                    && at_mouth
                    && self.touches(&mut touch_cache, *iid, fixed_id)
                    && self.touches(&mut touch_cache, *iid, bag_id)
                {
                    nozzle = Some((*iid, area));
                    break;
                }
            }
            let Some((nozzle_id, nozzle_area)) = nozzle else {
                continue;
            };
            let free_centre = if free_is_a { centre_a } else { centre_b };
            let n_world = fturn * normal;
            let (mut load_mass, mut load_entity, mut heaviest) = (0.0f64, None, 0.0f64);
            for (eid, solid) in &self.solids.bodies {
                if *eid == ea || *eid == eb {
                    continue;
                }
                let Some((spos, sturn)) = self.pose(*eid) else {
                    continue;
                };
                let scentre = spos + sturn * solid.mass_properties().1;
                let offset = scentre - free_centre;
                if offset.dot(n_world) <= 0.5 * offset.length() {
                    continue;
                }
                if !self.touches(&mut touch_cache, *eid, free_id) {
                    continue;
                }
                let m = solid.mass_properties().0;
                load_mass += m;
                if m > heaviest {
                    heaviest = m;
                    load_entity = Some(*eid);
                }
            }
            for eid in self.building.part_solids.keys() {
                if *eid == ea || *eid == eb {
                    continue;
                }
                let Some((m, scentre)) = self.load_matter(*eid) else {
                    continue;
                };
                let offset = scentre - free_centre;
                if offset.dot(n_world) <= 0.5 * offset.length() {
                    continue;
                }
                if !self.touches(&mut touch_cache, *eid, free_id) {
                    continue;
                }
                load_mass += m;
                if m > heaviest {
                    heaviest = m;
                    load_entity = Some(*eid);
                }
            }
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
                load_mass_kg: load_mass,
                load: load_entity,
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

    /// Re-forms/drops live assemblies from the matter now.
    pub(super) fn refresh_formations(&mut self) {
        let scans = self.scan_formations();
        let mut slot = self.chambers.len();
        while slot > 0 {
            slot -= 1;
            let drop_it = {
                let a = &self.chambers[slot];
                a.formed
                    && !scans.iter().any(|s| {
                        s.free == a.free_board
                            && s.fixed == a.fixed_board
                            && a.nozzle == Some(s.nozzle)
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
                Some(i) if !self.chambers[i].formed => continue,
                Some(i) if self.chambers[i].nozzle == Some(scan.nozzle) => {
                    let (fpos, fturn) = self
                        .pose(scan.fixed)
                        .unwrap_or((DVec3::ZERO, DQuat::IDENTITY));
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
                    a.load_mass_kg = scan.load_mass_kg;
                    a.load = scan.load;
                    a.hinge_in_fixed = fturn.conjugate() * (scan.hinge - fpos);
                    if free_pos != DVec3::ZERO {
                        a.prev_centre = free_pos;
                    }
                }
                Some(i) => {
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
        let formed: Vec<(usize, EntityId, EntityId, EntityId)> = self
            .chambers
            .iter()
            .enumerate()
            .filter(|(_, a)| a.formed)
            .filter_map(|(i, a)| Some((i, a.free_board, a.nozzle?, a.bag?)))
            .collect();
        let mut links: Vec<(usize, EntityId, Option<EntityId>)> = Vec::new();
        for &(i, free_i, nozzle_i, _) in &formed {
            for &(_, free_j, _, bag_j) in &formed {
                if free_j != free_i && self.bodies_contact(nozzle_i, bag_j) {
                    let mut flap = None;
                    if let Some(densities) = self.items.densities.as_ref() {
                        for (fid, item) in &self.items.bodies {
                            if *fid == nozzle_i || *fid == bag_j {
                                continue;
                            }
                            let Item::Piece(p, _) = item else { continue };
                            let has_membrane = densities
                                .material(&p.material)
                                .and_then(|r| r.membrane.as_ref())
                                .is_some();
                            if has_membrane
                                && self.bodies_contact(*fid, nozzle_i)
                                && self.bodies_contact(*fid, bag_j)
                            {
                                flap = Some(*fid);
                                break;
                            }
                        }
                    }
                    links.push((i, free_j, flap));
                    break;
                }
            }
        }
        for a in &mut self.chambers {
            a.transfer_target = None;
            a.flap = None;
        }
        for (i, target, flap) in links {
            self.chambers[i].transfer_target = Some(target);
            self.chambers[i].flap = flap;
        }
        self.form_shaft_chambers();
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
            a.load_mass_kg = scan.load_mass_kg;
            a.load = scan.load;
            a.formed = true;
        }
    }
}

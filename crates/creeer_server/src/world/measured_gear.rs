//! Mounting a made gear solid on a shaft (research g3-drafting-jig §3.5):
//! the server measures the solid's cells in the shaft's bore frame, fits the
//! measured bore to the shaft, and drives the solid body's pose from the
//! drivetrain angle each tick — the solid stays ordinary matter (saved in
//! SOLI/WRLD, replicated as a solid), its collision shapes rest while
//! mounted (the drivetrain, not body contact, is its constraint), and
//! removing the gear part lays it back as a loose solid at its shaft pose.

use super::ServerWorld;
use super::solids::{body_for_solid, compound_pieces};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::{MechBeltView, MechNetState, MechPartView, MechPitmanView, MechSpec};
use creeer_sim::mech_world::{MeasuredLink, MechKind, bore_phase, measure_gear};

impl ServerWorld {
    /// Mounts solid `entity` (a made gear) on shaft `axle_id` at `along`,
    /// measured: bore axis in the solid's frame is the shaft axis turned by
    /// the solid body's own orientation — geometry, never a part name.
    pub(super) fn mount_measured_gear(
        &mut self,
        axle_id: u32,
        entity: EntityId,
        along: f64,
    ) -> Result<(), String> {
        if !along.is_finite() {
            return Err("offset not finite".into());
        }
        self.refresh_mech_poses();
        let axle = self
            .mech
            .world
            .part(axle_id)
            .ok_or("no such shaft")?
            .clone();
        if !matches!(axle.kind, MechKind::Axle { .. }) {
            return Err("that is not a shaft".into());
        }
        let solid = self
            .solids
            .bodies
            .get(&entity)
            .ok_or("no such solid gear")?
            .clone();
        let i = self.index(entity).ok_or("that gear is gone")?;
        if compound_pieces(&self.solids, entity).len() != 1 {
            return Err("a gear of several pieces cannot mount yet".into());
        }
        let turn = self.world.bodies[i].structure.orientation[0];
        let axis_local = (turn.conjugate() * axle.world_axis).normalize_or(DVec3::ZERO);
        let measured = self
            .mech
            .gear_cache
            .measure(entity.0, &solid, axis_local)
            .map_err(|e| format!("will not measure as a gear: {}", e.reason()))?;
        let phase = bore_phase(axis_local, turn, axle.world_axis, axle.angle);
        let id = self
            .mech
            .world
            .mount_measured_gear(axle_id, &measured, entity.0, solid.revision, along, phase)
            .map_err(|e| e.reason())?;
        self.mech.mounted_solids.insert(entity, id);
        self.pose_measured_body(entity, id);
        Ok(())
    }

    /// Poses one mounted gear's solid body on its shaft at the part's
    /// current angle, shapes rested (the drivetrain holds it), asleep so
    /// gravity does not argue with the pose between ticks.
    pub(super) fn pose_measured_body(&mut self, entity: EntityId, part_id: u32) {
        let (Some(part), Some(link)) = (
            self.mech.world.part(part_id).cloned(),
            self.mech.world.measured_link(part_id),
        ) else {
            return;
        };
        let Some(i) = self.index(entity) else {
            return;
        };
        let (pos, turn) = link.pose(part.world_pos, part.world_axis, part.angle);
        let body = &mut self.world.bodies[i];
        body.shapes.clear();
        let s = &mut body.structure;
        if !s.position.is_empty() {
            s.position[0] = pos;
            s.orientation[0] = turn;
            s.velocity[0] = DVec3::ZERO;
            s.angular_velocity[0] = DVec3::ZERO;
        }
        body.sleep_now();
    }

    /// Poses every mounted measured gear's body (called after the mech step
    /// and after the physics step, so the snapshot pose is exact).
    pub(super) fn pose_measured_gears(&mut self) {
        for (part_id, link) in self.mech.world.measured_links() {
            self.pose_measured_body(EntityId(link.entity), part_id);
        }
    }

    /// Lays a mounted gear back as ordinary loose matter at its shaft pose:
    /// collision shapes and mass rebuilt from its (possibly recut) cells.
    pub(super) fn restore_loose_solid(&mut self, entity: EntityId) {
        let Some(i) = self.index(entity) else {
            return;
        };
        let Some(solid) = self.solids.bodies.get(&entity).cloned() else {
            return;
        };
        let (pos, turn) = {
            let s = &self.world.bodies[i].structure;
            if s.position.is_empty() || s.orientation.is_empty() {
                return;
            }
            (s.position[0], s.orientation[0])
        };
        if let Some(body) = body_for_solid(&solid, pos, turn, self.items.densities.as_ref()) {
            self.world.bodies[i] = body;
        }
    }

    /// Unmounts one measured gear part, laying its solid back loose.
    fn unmount_measured(&mut self, part_id: u32) {
        let entity = self
            .mech
            .world
            .measured_link(part_id)
            .map(|l| EntityId(l.entity));
        self.mech.world.remove_part(part_id);
        if let Some(entity) = entity {
            self.mech.mounted_solids.remove(&entity);
            self.restore_loose_solid(entity);
        }
    }

    /// Backstop sweep: any mounted solid whose gear part vanished by a path
    /// other than `unmount_measured` (its axle removed, its host gone) is
    /// laid loose. Runs each mech tick beside the refresh.
    pub(super) fn sweep_orphaned_measured(&mut self) {
        let live: std::collections::BTreeMap<EntityId, u32> = self
            .mech
            .world
            .measured_links()
            .into_iter()
            .map(|(part, link)| (EntityId(link.entity), part))
            .collect();
        let gone: Vec<EntityId> = self
            .mech
            .mounted_solids
            .iter()
            .filter(|(entity, part)| live.get(*entity) != Some(*part))
            .map(|(&entity, _)| entity)
            .collect();
        for entity in gone {
            self.mech.mounted_solids.remove(&entity);
            self.restore_loose_solid(entity);
        }
        for (entity, part) in live {
            self.mech.mounted_solids.entry(entity).or_insert(part);
        }
    }

    /// Re-derives mounted measured gears whose solid revision moved (a cut
    /// through a mounted gear, by whatever hand): numbers follow the cells,
    /// and a gear that no longer measures — or no longer fits its shaft —
    /// comes off as loose matter. Unchanged revisions cost one comparison.
    pub(super) fn refresh_measured_gears(&mut self) {
        for (part_id, link) in self.mech.world.measured_links() {
            let entity = EntityId(link.entity);
            let Some(solid) = self.solids.bodies.get(&entity).cloned() else {
                self.unmount_measured(part_id);
                continue;
            };
            if solid.revision == link.revision {
                continue;
            }
            let refreshed = self
                .mech
                .gear_cache
                .measure(entity.0, &solid, link.bore_axis)
                .is_ok_and(|m| {
                    self.mech
                        .world
                        .refresh_measured_gear(part_id, &m, solid.revision)
                });
            if refreshed {
                self.pose_measured_body(entity, part_id);
            } else {
                self.unmount_measured(part_id);
            }
        }
        self.sweep_orphaned_measured();
    }

    /// After a save load: re-discovers each gear part's solid from the
    /// persisted matter (the solid saved at its shaft pose, the part at its
    /// measured numbers) and re-links it — derivation is never stored. A
    /// gear whose solid cannot be re-found simply draws as its saved
    /// numbers say, like a kit gear.
    pub(super) fn relink_measured_gears(&mut self) {
        let solids: Vec<(EntityId, creeer_sim::solid::SolidBody)> = self
            .solids
            .bodies
            .iter()
            .map(|(&id, s)| (id, s.clone()))
            .collect();
        let parts: Vec<creeer_sim::mech_world::MechPart> =
            self.mech.world.parts().cloned().collect();
        for part in &parts {
            let MechKind::Gear { radius, teeth } = part.kind else {
                continue;
            };
            let Some(axle_id) = part.axle else {
                continue;
            };
            let shaft_radius = match self.mech.world.part(axle_id).map(|p| p.kind) {
                Some(MechKind::Axle { radius, .. }) => radius,
                _ => continue,
            };
            for (entity, solid) in &solids {
                if self.mech.world.measured_link_of_entity(entity.0).is_some() {
                    continue;
                }
                let Some(i) = self.index(*entity) else {
                    continue;
                };
                let (pos, turn) = {
                    let s = &self.world.bodies[i].structure;
                    if s.position.is_empty() || s.orientation.is_empty() {
                        continue;
                    }
                    (s.position[0], s.orientation[0])
                };
                let axis_local = (turn.conjugate() * part.world_axis).normalize_or(DVec3::ZERO);
                let Ok(m) = measure_gear(solid, axis_local) else {
                    continue;
                };
                if (m.pitch_radius - radius).abs() > 0.002 || m.teeth != teeth {
                    continue;
                }
                let clearance = m.bore_radius - shaft_radius;
                if clearance < -creeer_sim::mech_world::gear_measure::BORE_FIT_TIGHT_MAX_M
                    || clearance > creeer_sim::mech_world::gear_measure::BORE_FIT_LOOSE_MAX_M
                {
                    continue;
                }
                let bore_world = pos + turn * m.bore_centre;
                if (bore_world - part.world_pos).length() > 0.02 {
                    continue;
                }
                let phase = bore_phase(axis_local, turn, part.world_axis, part.angle);
                let link = MeasuredLink {
                    entity: entity.0,
                    revision: solid.revision,
                    bore_axis: axis_local,
                    bore_centre: m.bore_centre,
                    phase,
                    inertia: m.inertia_bore,
                };
                if self.mech.world.link_measured_gear(part.id, link) {
                    self.mech.mounted_solids.insert(*entity, part.id);
                    self.pose_measured_body(*entity, part.id);
                    break;
                }
            }
        }
    }

    /// Snapshot of all mounted mechanical parts, belts, and ambient wind for clients.
    pub fn mech_view(&self) -> MechNetState {
        let parts: Vec<MechPartView> = self
            .mech
            .world
            .parts()
            .map(|p| MechPartView {
                id: p.id,
                spec: kind_to_spec(p.kind),
                axle: p.axle,
                measured_solid: self
                    .mech
                    .world
                    .measured_link(p.id)
                    .map(|l| EntityId(l.entity)),
                pos: p.world_pos,
                axis: p.world_axis,
                angle: p.angle,
                speed: p.speed,
                torque: p.torque,
                brake: p.brake,
                rope_out: p.rope_out,
                hooked: p.hooked.map(|(e, _node)| EntityId(e)),
                tension: p.tension,
                cam_lift: p.cam_lift,
            })
            .collect();
        let belts: Vec<MechBeltView> = self
            .mech
            .world
            .belts()
            .filter_map(|b| {
                let pa = self.mech.world.part(b.a)?;
                let pb = self.mech.world.part(b.b)?;
                Some(MechBeltView {
                    id: b.id,
                    a: b.a,
                    b: b.b,
                    a_pos: pa.world_pos,
                    b_pos: pb.world_pos,
                    a_radius: pa.kind.radius(),
                    b_radius: pb.kind.radius(),
                    axis: pa.world_axis,
                    slipping: b.slipping,
                })
            })
            .collect();
        let pitmans: Vec<MechPitmanView> = self
            .mech
            .world
            .crank_drives()
            .into_iter()
            .map(|(pin, slider)| MechPitmanView { pin, slider })
            .collect();
        let wind = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        MechNetState {
            parts,
            belts,
            wind,
            pitmans,
        }
    }
}

fn kind_to_spec(kind: MechKind) -> MechSpec {
    match kind {
        MechKind::Axle { radius, length } => MechSpec::Axle { radius, length },
        MechKind::Gear { radius, teeth } => MechSpec::Gear { radius, teeth },
        MechKind::Pulley { radius } => MechSpec::Pulley { radius },
        MechKind::Crank { arm_radius } => MechSpec::Crank { arm_radius },
        // A float/pocket rotor replicates as its vane geometry only: the
        // wire extension that carries the rotor kind is deferred to the
        // face-mesh bump (see `spec_to_kind` in `mech.rs`), and no palette
        // path mounts one yet, so nothing in play loses its geometry here.
        MechKind::Blades {
            count,
            length,
            chord,
            pitch,
            ..
        } => MechSpec::Blades {
            count,
            length,
            chord,
            pitch,
        },
        MechKind::Winch { radius, max_rope } => MechSpec::Winch { radius, max_rope },
        MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
        } => MechSpec::Cam {
            lift,
            hammer_mass,
            arm_len,
        },
        MechKind::Saw { radius, kerf } => MechSpec::Saw { radius, kerf },
        MechKind::CrankPin { offset } => MechSpec::CrankPin { offset },
        MechKind::Slider { mass, pitman_len } => MechSpec::Slider { mass, pitman_len },
    }
}

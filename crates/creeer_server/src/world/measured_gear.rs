//! Mounting a made gear solid on a shaft (research g3-drafting-jig §3.5):
//! the server measures the solid's cells in the shaft's bore frame, fits the
//! measured bore to the shaft, and drives the solid body's pose from the
//! drivetrain angle each tick — the solid stays ordinary matter (saved in
//! SOLI/WRLD, replicated as a solid), its collision shapes rest while
//! mounted (the drivetrain, not body contact, is its constraint), and
//! removing the gear part lays it back as a loose solid at its shaft pose.

use super::ServerWorld;
use super::mech::pose_body_at;
use super::solids::{body_for_solid, compound_pieces};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::MechSpec;
use creeer_sim::mech_world::{FitBand, MechKind, RotorGeom, bore_phase, fit_band_for};

impl ServerWorld {
    /// Mounts solid `entity` (a made gear) on shaft `axle_id` at `along`,
    /// measured: bore axis in the solid's frame is the shaft axis turned by
    /// the solid body's own orientation — geometry, never a part name.
    /// The fit band for a gear of `material` at `bore_radius`, from its pack
    /// law. No law (no packs loaded, or a material with no row) refuses
    /// loudly rather than falling back to a guessed band (LAWS 2).
    pub(super) fn measured_fit_band(
        &self,
        material: &str,
        bore_radius: f64,
    ) -> Result<FitBand, String> {
        let law = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law(material))
            .ok_or_else(|| format!("no material law for {material}"))?;
        Ok(fit_band_for(&law, bore_radius))
    }

    pub(super) fn mount_measured_gear(
        &mut self,
        axle_id: u32,
        entity: EntityId,
        along: f64,
        by: Option<EntityId>,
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
        let body_pos = self.world.bodies[i].structure.position[0];
        let axis_local = (turn.conjugate() * axle.world_axis).normalize_or(DVec3::ZERO);
        let axis_local = self.bored_along(entity, axis_local);
        let measured = self
            .mech
            .gear_cache
            .measure(entity.0, &solid, axis_local)
            .map_err(|e| format!("will not measure as a gear: {}", e.reason()))?;
        // Mounting is placing the bore ON the shaft point, by hand: the
        // bore centre must already be there (within hand placement, 10 mm)
        // — matter is never teleported through bearings to the shaft.
        let half_len = match axle.kind {
            MechKind::Axle { length, .. } => 0.5 * length,
            _ => 0.0,
        };
        let shaft_point = axle.world_pos + axle.world_axis * along.clamp(-half_len, half_len);
        let bore_world = body_pos + turn * measured.bore_centre;
        let off = (bore_world - shaft_point).length();
        if off > 0.010 {
            return Err(format!(
                "bore is {:.0} mm off the shaft point; bring the gear onto the shaft first",
                off * 1000.0
            ));
        }
        // Hands on the work: a player mount needs the player within reach
        // of the shaft point (the crank rule's form, with the gear's pitch
        // as the far edge of the held work).
        if let Some(who) = by {
            let pi = self.index(who).ok_or("only a player mounts a gear")?;
            let player_pos = self.world.bodies[pi].structure.position[0];
            if (player_pos - shaft_point).length()
                > creeer_sim::reach::REACH + measured.pitch_radius + 1.0
            {
                return Err("the shaft is beyond your reach".into());
            }
        }
        let band = self.measured_fit_band(&solid.material, measured.bore_radius)?;
        let phase = bore_phase(axis_local, turn, axle.world_axis, axle.angle);
        let id = self
            .mech
            .world
            .mount_measured_gear(
                axle_id,
                &measured,
                entity.0,
                solid.revision,
                band,
                along,
                phase,
            )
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
        let (pos, turn) = link.pose(part.world_pos, part.world_axis, part.angle);
        let Some(i) = self.index(entity) else {
            // Parked or returning: pose the body in its island so the frozen
            // cells ride the shaft even while the matter is away (it comes
            // back posed, never shapeless-and-forgotten).
            self.pose_parked_measured_body(entity, pos, turn);
            return;
        };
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

    /// Poses a mounted gear's body inside its parked island (take, pose,
    /// re-park — the parked-body replacement pattern of `solids/load.rs`).
    fn pose_parked_measured_body(
        &mut self,
        entity: EntityId,
        pos: DVec3,
        turn: creeer_math::glam::DQuat,
    ) {
        if let Some(body) = self
            .returning
            .iter_mut()
            .find(|(_, t)| t.id == entity)
            .map(|(b, _)| b)
        {
            body.shapes.clear();
            pose_body_at(body, pos, turn);
            return;
        }
        let Some(key) = self.parked.find(|t| t.id == entity) else {
            return;
        };
        let Some(mut island) = self.parked.take(key) else {
            return;
        };
        for (body, tag) in &mut island.bodies {
            if tag.id == entity {
                body.shapes.clear();
                pose_body_at(body, pos, turn);
            }
        }
        self.parked.park(island);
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
    /// A parked gear is rebuilt in its island the same way.
    pub(super) fn restore_loose_solid(&mut self, entity: EntityId) {
        if self.index(entity).is_none() {
            self.restore_loose_parked(entity);
            return;
        }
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

    /// `restore_loose_solid` for a gear whose body is parked or returning.
    fn restore_loose_parked(&mut self, entity: EntityId) {
        let Some(solid) = self.solids.bodies.get(&entity).cloned() else {
            return;
        };
        let pose_of = |body: &creeer_physics::world::Body| {
            let s = &body.structure;
            (!s.position.is_empty() && !s.orientation.is_empty())
                .then(|| (s.position[0], s.orientation[0]))
        };
        if let Some(slot) = self.returning.iter_mut().find(|(_, t)| t.id == entity) {
            if let Some((pos, turn)) = pose_of(&slot.0)
                && let Some(body) = body_for_solid(&solid, pos, turn, self.items.densities.as_ref())
            {
                slot.0 = body;
            }
            return;
        }
        let Some(key) = self.parked.find(|t| t.id == entity) else {
            return;
        };
        let Some(mut island) = self.parked.take(key) else {
            return;
        };
        for slot in &mut island.bodies {
            if slot.1.id == entity
                && let Some((pos, turn)) = pose_of(&slot.0)
                && let Some(body) = body_for_solid(&solid, pos, turn, self.items.densities.as_ref())
            {
                slot.0 = body;
            }
        }
        self.parked.park(island);
    }

    /// Unmounts one measured gear part, laying its solid back loose.
    pub(super) fn unmount_measured(&mut self, part_id: u32) {
        let entity = self
            .mech
            .world
            .measured_link(part_id)
            .map(|l| EntityId(l.entity));
        self.mech.world.remove_part(part_id);
        if let Some(entity) = entity {
            self.mech.mounted_solids.remove(&entity);
            self.mech.gear_cache.forget(entity.0);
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
            self.mech.gear_cache.forget(entity.0);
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
            // Compare first, on a reference: an unchanged revision costs no
            // clone and no derivation (the cache would refuse the work, but
            // cloning the whole solid per gear per tick to learn that is
            // the waste this ordering removes).
            let Some(solid) = self.solids.bodies.get(&entity) else {
                self.unmount_measured(part_id);
                continue;
            };
            if solid.revision == link.revision {
                continue;
            }
            let measured = self
                .mech
                .gear_cache
                .measure(entity.0, solid, link.bore_axis);
            let band = measured
                .as_ref()
                .ok()
                .and_then(|m| self.measured_fit_band(&solid.material, m.bore_radius).ok());
            let refreshed = matches!((&measured, &band), (Ok(m), Some(b)) if self
                .mech
                .world
                .refresh_measured_gear(part_id, m, solid.revision, *b));
            if refreshed {
                self.pose_measured_body(entity, part_id);
            } else {
                self.unmount_measured(part_id);
            }
        }
        self.sweep_orphaned_measured();
    }
}

pub(super) fn spec_to_kind(spec: MechSpec) -> MechKind {
    match spec {
        MechSpec::Axle { radius, length } => MechKind::Axle { radius, length },
        MechSpec::Gear { radius, teeth } => MechKind::Gear { radius, teeth },
        MechSpec::Pulley { radius } => MechKind::Pulley { radius },
        MechSpec::Crank { arm_radius } => MechKind::Crank { arm_radius },
        MechSpec::Blades {
            count,
            length,
            chord,
            pitch,
        } => MechKind::Blades {
            count,
            length,
            chord,
            pitch,
            // The palette mounts sails; float and pocket rotors are built by
            // geometry data the wire does not carry yet (their extension
            // rides the next MechSpec bump, sequenced with face-mesh).
            rotor: RotorGeom::Sail,
        },
        MechSpec::Winch { radius, max_rope } => MechKind::Winch { radius, max_rope },
        MechSpec::Cam {
            lift,
            hammer_mass,
            arm_len,
            head_material,
        } => MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
            head_material,
        },
        MechSpec::Saw {
            radius,
            kerf,
            pitch,
            head_material,
        } => MechKind::Saw {
            radius,
            kerf,
            pitch,
            head_material,
        },
        MechSpec::CrankPin { offset } => MechKind::CrankPin { offset },
        MechSpec::Slider { mass, pitman_len } => MechKind::Slider { mass, pitman_len },
    }
}

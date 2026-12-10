//! `MechWorld`: mounted mechanical parts registry and deterministic 60 Hz stepper (G3.1, ADR-0045).

use super::topology::{BRAKE_CAPACITY, Island, rebuild_islands};
use super::types::{
    BeltLink, HostPose, MechId, MechKind, MechPart, MechReaction, MountHost, StepContext,
    StepOutput,
};
use super::validate::{finite_or_clamp, validated_kind};
use super::work::gather_work;
use creeer_math::glam::DVec3;
use creeer_mech::Grip;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Authoritative container of all mounted mechanical primitives and belts in a world.
#[derive(Clone, Debug, Default)]
pub struct MechWorld {
    pub(super) parts: BTreeMap<MechId, MechPart>,
    pub(super) belts: BTreeMap<u32, BeltLink>,
    pub(super) next_id: MechId,
    pub(super) next_belt: u32,
    pub(super) islands: Vec<Island>,
    pub(super) dirty: bool,
    /// Monotonic counter incremented on topology/brake/hook edits (for delta network sync).
    pub revision: u64,
}

impl MechWorld {
    /// Empty mechanical world.
    pub fn new() -> Self {
        Self {
            next_id: 1,
            next_belt: 1,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn parts(&self) -> impl Iterator<Item = &MechPart> {
        self.parts.values()
    }

    pub fn part(&self, id: MechId) -> Option<&MechPart> {
        self.parts.get(&id)
    }

    pub fn belts(&self) -> impl Iterator<Item = &BeltLink> {
        self.belts.values()
    }

    /// Mounts a new bearing/axle on `host` at `(local_pos, local_axis)`.
    pub fn mount_axle(
        &mut self,
        host: MountHost,
        local_pos: DVec3,
        local_axis: DVec3,
        radius: f64,
        length: f64,
    ) -> MechId {
        let id = self.next_id;
        self.next_id += 1;
        let axis = local_axis.normalize_or(DVec3::X);
        let local_pos = if local_pos.is_finite() {
            local_pos
        } else {
            DVec3::ZERO
        };
        self.parts.insert(
            id,
            MechPart {
                id,
                kind: MechKind::Axle {
                    radius: finite_or_clamp(radius, 0.02, 0.25, 0.04),
                    length: finite_or_clamp(length, 0.2, 4.0, 0.8),
                },
                host,
                axle: None,
                local_pos,
                local_axis: axis,
                along: 0.0,
                world_pos: local_pos,
                world_axis: axis,
                angle: 0.0,
                speed: 0.0,
                torque: 0.0,
                brake: false,
                rope_out: 0.0,
                hooked: None,
                tension: 0.0,
                cam_lift: 0.0,
            },
        );
        self.dirty = true;
        self.revision += 1;
        id
    }

    /// Attaches a gear, pulley, crank, blades, winch, cam, or saw onto an existing `axle_id` at
    /// axial offset `along` (m). Returns `None` if `axle_id` is not an axle or `kind` is an axle.
    pub fn attach_to_axle(
        &mut self,
        axle_id: MechId,
        kind: MechKind,
        along: f64,
    ) -> Option<MechId> {
        if kind.is_axle() || !along.is_finite() {
            return None;
        }
        // Every field finite and sane, or refused (mech #2); a saw kerf keeps its real
        // 2.2–6 mm steel-blade range inside `validated_kind`.
        let kind = validated_kind(kind)?;
        let parent = self.parts.get(&axle_id)?.clone();
        let MechKind::Axle { length, .. } = parent.kind else {
            return None;
        };
        let half = (0.5 * length).max(0.0);
        let along = along.clamp(-half, half);
        let id = self.next_id;
        self.next_id += 1;
        let local_pos = parent.local_pos + parent.local_axis * along;
        let world_pos = parent.world_pos + parent.world_axis * along;
        let rope_out = match kind {
            MechKind::Winch { max_rope, .. } => (max_rope * 0.25).min(2.0),
            _ => 0.0,
        };
        self.parts.insert(
            id,
            MechPart {
                id,
                kind,
                host: parent.host,
                axle: Some(axle_id),
                local_pos,
                local_axis: parent.local_axis,
                along,
                world_pos,
                world_axis: parent.world_axis,
                angle: parent.angle,
                speed: parent.speed,
                torque: 0.0,
                brake: false,
                rope_out,
                hooked: None,
                tension: 0.0,
                cam_lift: 0.0,
            },
        );
        self.dirty = true;
        self.revision += 1;
        Some(id)
    }

    /// Links two pulleys with a friction belt (`pretension` N, friction `mu`).
    pub fn link_belt(&mut self, a: MechId, b: MechId, pretension: f64, mu: f64) -> Option<u32> {
        if a == b || !pretension.is_finite() || !mu.is_finite() {
            return None;
        }
        let (pa, pb) = (self.parts.get(&a)?, self.parts.get(&b)?);
        if !matches!(pa.kind, MechKind::Pulley { .. })
            || !matches!(pb.kind, MechKind::Pulley { .. })
            || pa.axle == pb.axle
        {
            return None;
        }
        // A belt runs in one plane: the pulley axes must be parallel (within ~10°, the
        // same test gears and coaxial couplings use), or there is no belt loop at all.
        if pa.world_axis.dot(pb.world_axis).abs() < 0.985 {
            return None;
        }
        if self
            .belts
            .values()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            return None;
        }
        let id = self.next_belt;
        self.next_belt += 1;
        self.belts.insert(
            id,
            BeltLink {
                id,
                a,
                b,
                pretension: pretension.clamp(20.0, 5_000.0),
                mu: mu.clamp(0.1, 1.2),
                slipping: false,
            },
        );
        self.dirty = true;
        self.revision += 1;
        Some(id)
    }

    /// Hooks or unhooks a winch drum's rope onto `entity`.
    pub fn hook_winch(&mut self, winch_id: MechId, target: Option<(u32, DVec3)>) -> bool {
        let Some(p) = self.parts.get_mut(&winch_id) else {
            return false;
        };
        let MechKind::Winch { max_rope, .. } = p.kind else {
            return false;
        };
        match target {
            Some((entity, body_pos)) => {
                if !body_pos.is_finite() || !p.world_pos.is_finite() {
                    return false;
                }
                let dist = (body_pos - p.world_pos).length();
                if !dist.is_finite() || dist > max_rope {
                    return false;
                }
                p.hooked = Some(entity);
                p.rope_out = dist.clamp(0.15, max_rope);
            }
            None => {
                p.hooked = None;
                p.tension = 0.0;
            }
        }
        self.revision += 1;
        true
    }

    /// Toggles the brake/ratchet/feathering lock on a winch, blades, or axle.
    pub fn toggle_brake(&mut self, id: MechId) -> Option<bool> {
        let p = self.parts.get_mut(&id)?;
        p.brake = !p.brake;
        let state = p.brake;
        self.revision += 1;
        Some(state)
    }

    /// Removes a part (and any attachments on that axle or belts attached to it).
    pub fn remove_part(&mut self, id: MechId) -> bool {
        if self.parts.remove(&id).is_none() {
            return false;
        }
        let children: Vec<MechId> = self
            .parts
            .values()
            .filter(|p| p.axle == Some(id))
            .map(|p| p.id)
            .collect();
        for c in &children {
            self.parts.remove(c);
        }
        let mut gone = BTreeSet::new();
        gone.insert(id);
        gone.extend(children);
        self.belts
            .retain(|_, b| !gone.contains(&b.a) && !gone.contains(&b.b));
        self.dirty = true;
        self.revision += 1;
        true
    }

    /// Removes a single belt by id.
    pub fn remove_belt(&mut self, id: u32) -> bool {
        let removed = self.belts.remove(&id).is_some();
        if removed {
            self.dirty = true;
            self.revision += 1;
        }
        removed
    }

    /// Drops parts whose host entity no longer exists.
    pub fn retain_hosts(&mut self, mut exists: impl FnMut(u32) -> bool) {
        let gone: Vec<MechId> = self
            .parts
            .values()
            .filter_map(|p| match p.host {
                MountHost::Entity(e) if !exists(e) => Some(p.id),
                _ => None,
            })
            .collect();
        for id in gone {
            self.remove_part(id);
        }
    }

    /// Updates world poses, rebuilds dirty drivetrain islands (P4), and steps every island by `dt`.
    pub fn step(
        &mut self,
        ctx: &StepContext,
        host_pose: impl Fn(u32) -> Option<HostPose>,
    ) -> StepOutput {
        self.update_world_poses(&host_pose);
        if self.dirty {
            self.islands = rebuild_islands(&self.parts, &self.belts);
            self.dirty = false;
        }
        let mut out = StepOutput::default();
        if self.islands.is_empty() || ctx.dt <= 0.0 {
            return out;
        }
        let mut axle_torque: BTreeMap<MechId, f64> = BTreeMap::new();
        let mut axle_load: BTreeMap<MechId, f64> = BTreeMap::new();
        let mut axle_brake_cap: BTreeMap<MechId, f64> = BTreeMap::new();
        for p in self.parts.values() {
            if p.brake {
                axle_brake_cap.insert(p.axle.unwrap_or(p.id), BRAKE_CAPACITY);
            }
        }
        gather_work(
            &mut self.parts,
            ctx,
            &host_pose,
            &mut axle_torque,
            &mut axle_load,
            &mut axle_brake_cap,
            &mut out,
        );
        for island in &mut self.islands {
            // An island whose every host is absent (parked with its island) is frozen, not
            // stepped blind: its shafts keep the speeds they parked with (mech #1).
            let active = island.axle_node.keys().any(|id| match self.parts[id].host {
                MountHost::World => true,
                MountHost::Entity(e) => host_pose(e).is_some(),
            });
            if !active {
                continue;
            }
            for (&axle_id, &node) in &island.axle_node {
                island
                    .drivetrain
                    .set_torque(node, axle_torque.get(&axle_id).copied().unwrap_or(0.0));
                island
                    .drivetrain
                    .set_load(node, axle_load.get(&axle_id).copied().unwrap_or(0.0));
                if let Some(&brake_elem) = island.axle_brake.get(&axle_id) {
                    let cap = axle_brake_cap.get(&axle_id).copied().unwrap_or(0.0);
                    island.drivetrain.set_capacity(brake_elem, cap);
                }
            }
            let spin = match island.host {
                MountHost::Entity(e) => host_pose(e).map_or(DVec3::ZERO, |h| h.angular_velocity),
                MountHost::World => DVec3::ZERO,
            };
            island.drivetrain.step(ctx.dt, spin);
            for (&belt_id, &elem_idx) in &island.belt_elem {
                if let Some(belt) = self.belts.get_mut(&belt_id) {
                    belt.slipping = matches!(island.drivetrain.grip(elem_idx), Grip::Slipping(_));
                }
            }
            if let MountHost::Entity(entity) = island.host {
                let reaction = island.drivetrain.reaction();
                if reaction.length_squared() > 1e-10 {
                    let at = host_pose(entity).map_or(DVec3::ZERO, |h| h.position);
                    out.reactions.push(MechReaction {
                        entity,
                        force: DVec3::ZERO,
                        torque: reaction,
                        at,
                    });
                }
            }
        }
        self.write_back_speeds(ctx.dt, &axle_torque, &axle_load);
        out
    }

    fn update_world_poses(&mut self, host_pose: &impl Fn(u32) -> Option<HostPose>) {
        let ids: Vec<MechId> = self.parts.keys().copied().collect();
        for id in ids {
            let (host, local_pos, local_axis) = {
                let p = &self.parts[&id];
                (p.host, p.local_pos, p.local_axis)
            };
            let (wp, wa) = match host {
                MountHost::World => (local_pos, local_axis.normalize_or(DVec3::X)),
                MountHost::Entity(e) => match host_pose(e) {
                    Some(h) => (
                        h.position + h.orientation * local_pos,
                        (h.orientation * local_axis).normalize_or(DVec3::X),
                    ),
                    None => continue,
                },
            };
            if let Some(p) = self.parts.get_mut(&id) {
                p.world_pos = wp;
                p.world_axis = wa;
            }
        }
    }

    fn write_back_speeds(
        &mut self,
        dt: f64,
        axle_torque: &BTreeMap<MechId, f64>,
        axle_load: &BTreeMap<MechId, f64>,
    ) {
        let mut speeds: BTreeMap<MechId, (f64, f64, f64)> = BTreeMap::new();
        for island in &self.islands {
            for (&axle_id, &node) in &island.axle_node {
                let speed = island.drivetrain.speed(node);
                let prev_angle = self.parts.get(&axle_id).map_or(0.0, |p| p.angle);
                let angle = (prev_angle + speed * dt).rem_euclid(TAU);
                let net_tau = axle_torque.get(&axle_id).copied().unwrap_or(0.0)
                    + axle_load.get(&axle_id).copied().unwrap_or(0.0);
                speeds.insert(axle_id, (speed, angle, net_tau));
            }
        }
        for p in self.parts.values_mut() {
            let key = p.axle.unwrap_or(p.id);
            if let Some(&(speed, angle, tau)) = speeds.get(&key) {
                p.speed = speed;
                p.angle = angle;
                p.torque = tau;
            }
        }
    }
}

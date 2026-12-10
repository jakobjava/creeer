//! Composable mechanical power in [`ServerWorld`] (G3.1, ADR-0045): handles player mechanical
//! commands, ticks [`creeer_sim::mech_world::MechWorld`] alongside the physics step, feeds
//! Newton's-third-law forces/torques into `world.bodies`, and builds replicated [`MechNetState`].

use super::{DT, ServerWorld};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::{MechBeltView, MechCommand, MechNetState, MechPartView, MechSpec};
use creeer_sim::mech_world::{BodyProbe, HostPose, MechKind, MechWorld, MountHost, StepContext};
use std::collections::BTreeMap;

/// Server-owned mechanical runtime state.
#[derive(Debug, Default)]
pub(super) struct MechState {
    pub(super) world: MechWorld,
    /// Player avatar -> `(crank_part_id, dir)` while actively turning a hand crank.
    pub(super) cranks: BTreeMap<EntityId, (u32, i8)>,
    /// One-tick mechanical loads applied to `world.bodies`, cleared after `world.step()`.
    applied: Vec<(usize, DVec3, DVec3)>,
}

impl MechState {
    pub(super) fn new() -> Self {
        Self {
            world: MechWorld::new(),
            ..Self::default()
        }
    }
}

fn spec_to_kind(spec: MechSpec) -> MechKind {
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
        },
        MechSpec::Winch { radius, max_rope } => MechKind::Winch { radius, max_rope },
        MechSpec::Cam {
            lift,
            hammer_mass,
            arm_len,
        } => MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
        },
        MechSpec::Saw { radius, kerf } => MechKind::Saw { radius, kerf },
    }
}

fn kind_to_spec(kind: MechKind) -> MechSpec {
    match kind {
        MechKind::Axle { radius, length } => MechSpec::Axle { radius, length },
        MechKind::Gear { radius, teeth } => MechSpec::Gear { radius, teeth },
        MechKind::Pulley { radius } => MechSpec::Pulley { radius },
        MechKind::Crank { arm_radius } => MechSpec::Crank { arm_radius },
        MechKind::Blades {
            count,
            length,
            chord,
            pitch,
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
    }
}

impl ServerWorld {
    /// Applies a player's mechanical command (`Command::Mech`).
    pub(super) fn apply_mech(
        &mut self,
        cmd: &MechCommand,
        by: Option<EntityId>,
    ) -> Result<(), String> {
        match cmd {
            MechCommand::MountAxle {
                host,
                at,
                axis,
                radius,
                length,
            } => {
                if !at.is_finite() || !axis.is_finite() || axis.length_squared() < 1e-8 {
                    return Err("invalid axle position or axis".into());
                }
                let (mount_host, local_pos, local_axis) = match host {
                    Some(id) => {
                        let i = self.index(*id).ok_or("host part is gone")?;
                        let s = &self.world.bodies[i].structure;
                        let inv = s.orientation[0].conjugate();
                        (
                            MountHost::Entity(id.0),
                            inv * (*at - s.position[0]),
                            (inv * *axis).normalize_or(DVec3::X),
                        )
                    }
                    None => (MountHost::World, *at, axis.normalize_or(DVec3::X)),
                };
                self.mech
                    .world
                    .mount_axle(mount_host, local_pos, local_axis, *radius, *length);
            }
            MechCommand::Attach { axle, spec, along } => {
                if !along.is_finite() {
                    return Err("offset not finite".into());
                }
                let kind = spec_to_kind(*spec);
                self.mech
                    .world
                    .attach_to_axle(*axle, kind, *along)
                    .ok_or("could not attach part to that axle")?;
            }
            MechCommand::LinkBelt { a, b, pretension } => {
                if !pretension.is_finite() {
                    return Err("belt pretension not finite".into());
                }
                self.mech
                    .world
                    .link_belt(*a, *b, *pretension, 0.45)
                    .ok_or("select two pulleys on different axles for a belt")?;
            }
            MechCommand::HookWinch { winch, target } => {
                let target_pos = match target {
                    Some(id) => {
                        let i = self.index(*id).ok_or("load is gone")?;
                        Some((id.0, self.world.bodies[i].structure.position[0]))
                    }
                    None => None,
                };
                if !self.mech.world.hook_winch(*winch, target_pos) {
                    return Err("winch rope could not reach that load".into());
                }
            }
            MechCommand::Crank { crank, dir } => {
                let who = by.ok_or("only a player cranks")?;
                if *crank == 0 || *dir == 0 {
                    self.mech.cranks.remove(&who);
                } else {
                    // Hands on a real crank, within reach of it — never a phantom entry
                    // for a part or player that is not there (mech #7).
                    let part = self.mech.world.part(*crank).ok_or("no such crank")?.clone();
                    let MechKind::Crank { arm_radius } = part.kind else {
                        return Err("that is not a crank".into());
                    };
                    let i = self.index(who).ok_or("only a player cranks")?;
                    if self.players[i].is_none() {
                        return Err("only a player cranks".into());
                    }
                    let at = self.world.bodies[i].structure.position[0];
                    if (at - part.world_pos).length() > creeer_sim::reach::REACH + arm_radius + 1.0
                    {
                        return Err("the crank is beyond your reach".into());
                    }
                    self.mech.cranks.insert(who, (*crank, (*dir).signum()));
                }
            }
            MechCommand::ToggleBrake(id) => {
                self.mech
                    .world
                    .toggle_brake(*id)
                    .ok_or("no mechanical part there")?;
            }
            MechCommand::Remove { id, is_belt } => {
                let ok = if *is_belt {
                    self.mech.world.remove_belt(*id)
                } else {
                    self.mech.world.remove_part(*id)
                };
                if !ok {
                    return Err("nothing to remove there".into());
                }
                self.prune_cranks();
            }
            MechCommand::SetWind(wind) => {
                if !wind.is_finite() || wind.length() > 40.0 {
                    return Err("wind out of range".into());
                }
                if let Some(sky) = self.surroundings.sky.as_mut() {
                    sky.wind = *wind;
                }
                self.mech.world.revision += 1;
            }
        }
        Ok(())
    }

    /// Drops crank engagements whose player, crank part, or reach is gone: hands that
    /// left (or a part that was removed) turn nothing (mech #7).
    pub(super) fn prune_cranks(&mut self) {
        let whos: Vec<EntityId> = self.mech.cranks.keys().copied().collect();
        for who in whos {
            let (part_id, _) = self.mech.cranks[&who];
            let keep = match self.mech.world.part(part_id) {
                Some(p) if matches!(p.kind, MechKind::Crank { .. }) => {
                    let arm = match p.kind {
                        MechKind::Crank { arm_radius } => arm_radius,
                        _ => 0.0,
                    };
                    self.index(who).is_some_and(|i| {
                        self.players[i].is_some()
                            && (self.world.bodies[i].structure.position[0] - p.world_pos).length()
                                <= creeer_sim::reach::REACH + arm + 1.0
                    })
                }
                _ => false,
            };
            if !keep {
                self.mech.cranks.remove(&who);
            }
        }
    }

    /// Ends a player's crank engagement (called when their session goes away).
    pub(crate) fn release_crank(&mut self, who: EntityId) {
        self.mech.cranks.remove(&who);
    }

    /// Steps mechanical drivetrains before `world.step()` and applies their reactions onto bodies.
    pub(super) fn mech_before(&mut self) {
        self.prune_cranks();
        if self.mech.world.is_empty() {
            return;
        }
        // A parked (or returning) host is absent for a while, not destroyed: its machine
        // stays mounted and resumes when the island comes back (mech #1).
        let hosts: Vec<u32> = self
            .mech
            .world
            .parts()
            .filter_map(|p| match p.host {
                MountHost::Entity(e) => Some(e),
                MountHost::World => None,
            })
            .collect();
        let present: std::collections::HashMap<u32, bool> = hosts
            .into_iter()
            .map(|e| {
                (
                    e,
                    self.index(EntityId(e)).is_some() || self.is_parked(EntityId(e)),
                )
            })
            .collect();
        self.mech
            .world
            .retain_hosts(|e| present.get(&e).copied().unwrap_or(false));
        if self.mech.world.is_empty() {
            return;
        }
        let active: Vec<DVec3> = (self.mech.world.parts())
            .filter(|p| {
                matches!(
                    p.kind,
                    MechKind::Cam { .. } | MechKind::Saw { .. } | MechKind::Winch { .. }
                )
            })
            .map(|p| p.world_pos)
            .collect();
        let hooked: std::collections::HashSet<u32> =
            self.mech.world.parts().filter_map(|p| p.hooked).collect();
        let bodies: Vec<BodyProbe> = self
            .world
            .bodies
            .iter()
            .enumerate()
            .filter(|&(i, b)| {
                self.players[i].is_none()
                    && (hooked.contains(&self.ids[i].0)
                        || active
                            .iter()
                            .any(|&p| (b.structure.position[0] - p).length_squared() < 9.0))
            })
            .map(|(i, b)| BodyProbe {
                entity: self.ids[i].0,
                position: b.structure.position[0],
                velocity: b.structure.velocity[0],
                mass: b.structure.masses()[0],
                radius: b
                    .shapes
                    .iter()
                    .map(|(_, s)| s.bounding_radius())
                    .fold(0.1, f64::max),
                is_timber: !b.structure.is_anchored() && self.is_sawable_timber(self.ids[i]),
            })
            .collect();
        let sample_at = self
            .mech
            .world
            .parts()
            .next()
            .map_or(self.spawn, |p| p.world_pos);
        let gravity = (self.world.planet.as_ref()).map_or(DVec3::new(0.0, -9.806_65, 0.0), |g| {
            g.acceleration(sample_at)
        });
        let (wind, air_density) = (self.surroundings.sky.as_ref())
            .map_or((DVec3::ZERO, 1.225), |sky| {
                (sky.wind, sky.air(sample_at).density)
            });
        let sea_radius = (self.terrain.planet().ocean)
            .map_or(0.0, |_| self.terrain.planet().datum.radius(sample_at));
        let cranks = self
            .mech
            .cranks
            .values()
            .map(|&(id, dir)| (id, f64::from(dir)))
            .collect();
        let ctx = StepContext {
            dt: DT,
            gravity,
            wind,
            air_density,
            sea_radius,
            cranks,
            bodies,
        };
        let index = &self.index;
        let world_bodies = &self.world.bodies;
        let host_pose = |entity: u32| -> Option<HostPose> {
            let i = *index.get(&EntityId(entity))?;
            let s = &world_bodies[i].structure;
            Some(HostPose {
                position: s.position[0],
                orientation: s.orientation[0],
                velocity: s.velocity[0],
                angular_velocity: s.angular_velocity[0],
            })
        };
        let out = self.mech.world.step(&ctx, host_pose);
        self.mech.applied.clear();
        for r in out.reactions {
            let Some(i) = self.index(EntityId(r.entity)) else {
                continue;
            };
            let body = &mut self.world.bodies[i];
            body.wake();
            let arm = r.at - body.structure.position[0];
            let torque = r.torque + arm.cross(r.force);
            body.structure.load[0] += r.force;
            body.structure.torque[0] += torque;
            self.mech.applied.push((i, r.force, torque));
        }
        // Apply trip-hammer drop strike impulses and break brittle rock/ore on the anvil.
        for strike in out.strikes {
            if let Some(target) = strike.target
                && let Some(i) = self.index(EntityId(target))
            {
                let body = &mut self.world.bodies[i];
                let mass = body.structure.masses()[0];
                if mass > 1e-3 && mass.is_finite() {
                    body.wake();
                    body.structure.velocity[0] += strike.impulse / mass;
                }
                let j = strike.impulse.length();
                let energy = 0.5 * j * j / 15.0;
                self.break_item_with_hardness(None, EntityId(target), energy, 6.0e9);
            }
        }
        self.advance_saw_cuts(&out.saw_hits);
    }

    /// Releases one-tick mechanical loads after `world.step()`.
    pub(super) fn mech_after(&mut self) {
        for (i, force, torque) in self.mech.applied.drain(..) {
            if let Some(body) = self.world.bodies.get_mut(i) {
                body.structure.load[0] -= force;
                body.structure.torque[0] -= torque;
            }
        }
    }

    /// Sets ambient wind velocity (m/s) in the planet's atmosphere.
    pub fn set_wind(&mut self, wind: DVec3) {
        if let Some(sky) = self.surroundings.sky.as_mut() {
            sky.wind = wind;
        }
        self.mech.world.revision += 1;
    }

    /// Monotonic revision of mechanical topology/state.
    pub fn mech_revision(&self) -> u64 {
        self.mech.world.revision
    }

    /// Whether any mechanical parts exist in the world.
    pub fn mech_active(&self) -> bool {
        !self.mech.world.is_empty()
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
                pos: p.world_pos,
                axis: p.world_axis,
                angle: p.angle,
                speed: p.speed,
                torque: p.torque,
                brake: p.brake,
                rope_out: p.rope_out,
                hooked: p.hooked.map(EntityId),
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
        let wind = self
            .surroundings
            .sky
            .as_ref()
            .map_or(DVec3::ZERO, |s| s.wind);
        MechNetState { parts, belts, wind }
    }
}

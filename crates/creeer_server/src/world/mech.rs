//! Composable mechanical power in [`ServerWorld`] (G3.1, ADR-0045): handles player mechanical
//! commands, ticks [`creeer_sim::mech_world::MechWorld`] alongside the physics step, feeds
//! Newton's-third-law forces/torques into `world.bodies`, and builds replicated [`MechNetState`].

use super::ServerWorld;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::{
    MechBeltView, MechCommand, MechNetState, MechPartView, MechPitmanView, MechSpec,
};
use creeer_sim::mech_world::{MechKind, MechWorld, MountHost, RotorFlow, RotorGeom};
use std::collections::BTreeMap;

/// Server-owned mechanical runtime state.
#[derive(Debug, Default)]
pub(super) struct MechState {
    pub(super) world: MechWorld,
    /// Player avatar -> `(crank_part_id, dir)` while actively turning a hand crank.
    pub(super) cranks: BTreeMap<EntityId, (u32, i8)>,
    /// One-tick mechanical loads applied to `world.bodies`, cleared after `world.step()`.
    pub(super) applied: Vec<(usize, usize, DVec3, DVec3)>,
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
        } => MechKind::Cam {
            lift,
            hammer_mass,
            arm_len,
        },
        MechSpec::Saw { radius, kerf } => MechKind::Saw { radius, kerf },
        MechSpec::CrankPin { offset } => MechKind::CrankPin { offset },
        MechSpec::Slider { mass, pitman_len } => MechKind::Slider { mass, pitman_len },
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
        // face-mesh bump (see `spec_to_kind`), and no palette path mounts
        // one yet, so nothing in play loses its geometry here.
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

impl ServerWorld {
    /// Resolves a mount (`host` entity or world ground) at world point `at`
    /// with direction `axis` to the mech world's host-local form: bolted to
    /// the structure joint nearest the point, tracking it as the structure
    /// bends (mech #4), not to joint 0's frame.
    fn resolve_mount(
        &self,
        host: &Option<EntityId>,
        at: DVec3,
        axis: DVec3,
    ) -> Result<(MountHost, DVec3, DVec3), String> {
        Ok(match host {
            Some(id) => {
                let i = self.index(*id).ok_or("host part is gone")?;
                let s = &self.world.bodies[i].structure;
                let node = s
                    .position
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        (**a - at)
                            .length_squared()
                            .total_cmp(&(**b - at).length_squared())
                    })
                    .map_or(0, |(i, _)| i);
                let inv = s.orientation[node].conjugate();
                (
                    MountHost::Entity(id.0, u32::try_from(node).unwrap_or(u32::MAX)),
                    inv * (at - s.position[node]),
                    (inv * axis).normalize_or(DVec3::X),
                )
            }
            None => (MountHost::World, at, axis.normalize_or(DVec3::X)),
        })
    }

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
                let (mount_host, local_pos, local_axis) = self.resolve_mount(host, *at, *axis)?;
                self.mech
                    .world
                    .mount_axle(mount_host, local_pos, local_axis, *radius, *length);
            }
            MechCommand::MountSlider {
                host,
                at,
                axis,
                mass,
                pitman_len,
            } => {
                if !at.is_finite() || !axis.is_finite() || axis.length_squared() < 1e-8 {
                    return Err("invalid slider position or axis".into());
                }
                if !mass.is_finite() || !pitman_len.is_finite() {
                    return Err("invalid slider mass or pitman length".into());
                }
                let (mount_host, local_pos, local_axis) = self.resolve_mount(host, *at, *axis)?;
                self.mech
                    .world
                    .mount_slider(mount_host, local_pos, local_axis, *mass, *pitman_len);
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
                self.refresh_mech_poses();
                self.mech
                    .world
                    .link_belt(*a, *b, *pretension, 0.45)
                    .ok_or("select two pulleys on different axles for a belt")?;
            }
            MechCommand::HookWinch { winch, target } => {
                let target_pos = match target {
                    Some(id) => {
                        let i = self.index(*id).ok_or("load is gone")?;
                        // A rope end ties to matter, not to a person: avatars are never
                        // probe bodies, so hooking one would hang inert forever (mech #12).
                        if self.players[i].is_some() {
                            return Err("a rope cannot hook a person".into());
                        }
                        Some((id.0, self.world.bodies[i].structure.position[0]))
                    }
                    None => None,
                };
                self.refresh_mech_poses();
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
                    self.refresh_mech_poses();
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

    /// Sets ambient wind velocity (m/s) in the planet's atmosphere.
    pub fn set_wind(&mut self, wind: DVec3) {
        if let Some(sky) = self.surroundings.sky.as_mut() {
            sky.wind = wind;
        }
        self.mech.world.revision += 1;
    }

    /// Per-rotor flow samples for this tick (g3-rotor-flow): each rotor's own
    /// surveyed surroundings — the sky's wind and air density at the rotor in
    /// air, or still ocean water below the sea surface (zero velocity, the
    /// ocean's density, and the depth of water over the wheel's lowest
    /// point). The sea is still: no current is invented for it. A carved
    /// stream has no flow field to survey yet, and a flume link samples from
    /// its pipe network (`flume_flow_sample` in `creeer_sim`) once leats are
    /// built matter; until a survey exists a rotor gets still fluid, never a
    /// tuned constant.
    pub(super) fn rotor_flow_samples(&self) -> Vec<RotorFlow> {
        let planet = self.terrain.planet();
        let ocean = planet.ocean;
        self.mech
            .world
            .parts()
            .filter_map(|p| {
                let MechKind::Blades { length: radius, .. } = p.kind else {
                    return None;
                };
                let centre = p.world_pos.length();
                if let Some(sea) = ocean {
                    let sea_radius = planet.datum.radius(p.world_pos);
                    if centre < sea_radius {
                        return Some(RotorFlow {
                            part: p.id,
                            velocity: DVec3::ZERO,
                            density: sea.density,
                            discharge: 0.0,
                            head: 0.0,
                            immersion: (sea_radius - (centre - radius)).clamp(0.0, 2.0 * radius),
                        });
                    }
                }
                let (wind, density) = self
                    .surroundings
                    .sky
                    .as_ref()
                    .map_or((DVec3::ZERO, 1.225), |sky| {
                        (sky.wind, sky.air(p.world_pos).density)
                    });
                Some(RotorFlow {
                    part: p.id,
                    velocity: wind,
                    density,
                    discharge: 0.0,
                    head: 0.0,
                    immersion: 0.0,
                })
            })
            .collect()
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

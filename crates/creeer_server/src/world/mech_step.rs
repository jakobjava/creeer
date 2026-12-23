//! Stepping [`super::ServerWorld`]'s mechanical drivetrains alongside the physics step:
//! gather probes, step the [`creeer_sim::mech_world::MechWorld`], and book its reactions,
//! cam strikes and saw cuts onto bodies for one tick.

use super::{DT, ServerWorld};
use creeer_physics::structure::Structure;

/// Books a hammer impulse `impulse` (N·s) onto a struck body: momentum is conserved
/// into the body's total mass (every joint takes `impulse / M_total`, the rigid
/// share), so the kinetic energy gained is exactly the blow's `½J²/M` — never joint
/// 0's mass share of it, which would invent up to several times the hammer's bands
/// of energy into one joint of a framed anvil (mech #10).
pub(super) fn apply_strike_impulse(s: &mut Structure, impulse: DVec3) {
    let total = s.total_mass();
    if !(total > 1e-3 && total.is_finite()) {
        return;
    }
    let dv = impulse / total;
    for v in &mut s.velocity {
        *v += dv;
    }
}
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::mech_world::{BodyProbe, HostPose, MechKind, MountHost, StepContext};

/// The joint of a structure nearest `point` (by squared distance; 0 if empty).
pub(super) fn nearest_joint(positions: &[DVec3], point: DVec3) -> usize {
    positions
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (**a - point)
                .length_squared()
                .total_cmp(&(**b - point).length_squared())
        })
        .map_or(0, |(n, _)| n)
}

impl ServerWorld {
    /// The `(node, position)` of the joint of body `body` a winch rope ties
    /// to: the joint nearest the drum (audit m4). The wire hook command
    /// carries the load entity only, no aim point, so the rope ties to the
    /// joint it can actually reach and hoist by — never blindly joint 0.
    pub(super) fn mech_hook_target(&self, winch: u32, body: usize) -> (u32, DVec3) {
        let s = &self.world.bodies[body].structure;
        let drum = self
            .mech
            .world
            .part(winch)
            .map(|p| p.world_pos)
            .unwrap_or(s.position[0]);
        let node = nearest_joint(&s.position, drum);
        (
            u32::try_from(node).unwrap_or(u32::MAX),
            s.position[node.min(s.position.len() - 1)],
        )
    }

    /// Refreshes mech part world poses from the bodies as they are now, for
    /// command-time checks (belt parallelism/length, crank reach, winch distance):
    /// poses otherwise only move at the mech step, so a same-tick mount on a turned
    /// or moved host would be judged at its mount-time pose.
    pub(super) fn refresh_mech_poses(&mut self) {
        let index = &self.index;
        let world_bodies = &self.world.bodies;
        let host_pose = |entity: u32, node: u32| -> Option<HostPose> {
            let i = *index.get(&EntityId(entity))?;
            let s = &world_bodies[i].structure;
            let n = (node as usize).min(s.position.len() - 1);
            Some(HostPose {
                position: s.position[n],
                orientation: s.orientation[n],
                velocity: s.velocity[n],
                angular_velocity: s.angular_velocity[n],
            })
        };
        self.mech.world.refresh_poses(&host_pose);
    }

    /// The per-joint body probes of one mech tick (audit m4): one probe
    /// for each joint a winch actually hooked, plus the node-0 probe a
    /// cam/saw target search uses, for every body near an active part
    /// (cam/saw/winch). A body can carry both (hooked far joint near a
    /// cam). Extracted from `mech_before` so tests can read the probes
    /// the sim will be stepped with.
    pub(super) fn mech_body_probes(&self) -> Vec<BodyProbe> {
        let active: Vec<DVec3> = (self.mech.world.parts())
            .filter(|p| {
                matches!(
                    p.kind,
                    MechKind::Cam { .. } | MechKind::Saw { .. } | MechKind::Winch { .. }
                )
            })
            .map(|p| p.world_pos)
            .collect();
        let hooked_nodes: std::collections::HashMap<u32, Vec<u32>> =
            self.mech.world.parts().filter_map(|p| p.hooked).fold(
                std::collections::HashMap::new(),
                |mut m, (e, n)| {
                    m.entry(e).or_default().push(n);
                    m
                },
            );
        let mut bodies: Vec<BodyProbe> = Vec::new();
        for (i, b) in self.world.bodies.iter().enumerate() {
            if self.players[i].is_some() || b.structure.position.is_empty() {
                continue;
            }
            let near_active = active
                .iter()
                .any(|&p| (b.structure.position[0] - p).length_squared() < 9.0);
            let mut nodes: Vec<u32> = Vec::new();
            if near_active {
                nodes.push(0);
            }
            if let Some(hooked) = hooked_nodes.get(&self.ids[i].0) {
                for &n in hooked {
                    if !nodes.contains(&n) {
                        nodes.push(n);
                    }
                }
            }
            for n in nodes {
                let node = (n as usize).min(b.structure.position.len() - 1);
                // The unhooked body probe rides the body's centre
                // (GS-5): node 0 of a built structure is one arbitrary
                // end node, which put a long member's centre a metre
                // from its probe and hid it from a saw blade at its
                // mid-span. A winch-hooked joint keeps its own point --
                // joint 0 included: the rope ties there, so its probe
                // answers for that joint (round-1 fix), never the centre.
                let hooked0 = hooked_nodes
                    .get(&self.ids[i].0)
                    .is_some_and(|hooked| hooked.contains(&0));
                let (position, velocity) = if n == 0 && !hooked0 && b.structure.position.len() > 1 {
                    let count = b.structure.position.len() as f64;
                    (
                        b.structure.position.iter().sum::<DVec3>() / count,
                        b.structure.velocity.iter().sum::<DVec3>() / count,
                    )
                } else {
                    (b.structure.position[node], b.structure.velocity[node])
                };
                bodies.push(BodyProbe {
                    entity: self.ids[i].0,
                    node: n,
                    position,
                    velocity,
                    // The body's whole mass (mech #10): joint 0's share would stiffen a
                    // winch rope against a fraction of the load it must lift.
                    mass: b.structure.total_mass(),
                    radius: b
                        .shapes
                        .iter()
                        .map(|(_, s)| s.bounding_radius())
                        .fold(0.1, f64::max),
                    workable: self.is_workable_solid(self.ids[i]),
                });
            }
        }
        bodies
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
                MountHost::Entity(e, _) => Some(e),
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
        // A hooked load that exists nowhere (not live, not parked) is let go: no ghost
        // rope drawn to it, and the drum stops holding against an absent end (mech #12).
        let hooked_now: Vec<u32> = self
            .mech
            .world
            .parts()
            .filter_map(|p| p.hooked.map(|(e, _)| e))
            .collect();
        let hooked_present: std::collections::HashMap<u32, bool> = hooked_now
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
            .retain_hooks(|e| hooked_present.get(&e).copied().unwrap_or(false));
        // Measured gears whose solids moved since their measure follow their
        // cells (or come off); orphans of removed gears are laid loose.
        self.refresh_measured_gears();
        if self.mech.world.is_empty() {
            return;
        }
        let bodies = self.mech_body_probes();
        let sample_at = self
            .mech
            .world
            .parts()
            .next()
            .map_or(self.spawn, |p| p.world_pos);
        let gravity = (self.world.planet.as_ref()).map_or(DVec3::new(0.0, -9.806_65, 0.0), |g| {
            g.acceleration(sample_at)
        });
        // Gravity is a field, sampled at each part's own pose (audit m5):
        // a distant machine strikes along its local down, not the first
        // part's. The context gravity above stays the fallback sample.
        let part_gravity: Vec<(u32, DVec3)> = self
            .mech
            .world
            .parts()
            .map(|p| {
                let grav = self
                    .world
                    .planet
                    .as_ref()
                    .map_or(gravity, |pl| pl.acceleration(p.world_pos));
                (p.id, grav)
            })
            .collect();
        let rotor_flow = self.rotor_flow_samples();
        let cranks = self
            .mech
            .cranks
            .values()
            .map(|&(id, dir)| (id, f64::from(dir)))
            .collect();
        let saw_drag = self.blade_drags();
        let ctx = StepContext {
            dt: DT,
            gravity,
            part_gravity,
            rotor_flow,
            cranks,
            bodies,
            saw_drag,
        };
        let index = &self.index;
        let world_bodies = &self.world.bodies;
        // Per-node host poses: a mount tracks its own structure joint as the body
        // bends (mech #4); a stale node index clamps to the body's last joint.
        let host_pose = |entity: u32, node: u32| -> Option<HostPose> {
            let i = *index.get(&EntityId(entity))?;
            let s = &world_bodies[i].structure;
            let n = (node as usize).min(s.position.len() - 1);
            Some(HostPose {
                position: s.position[n],
                orientation: s.orientation[n],
                velocity: s.velocity[n],
                angular_velocity: s.angular_velocity[n],
            })
        };
        let out = self.mech.world.step(&ctx, host_pose);
        self.consume_chamber_flows(&out.chamber_flows);
        self.mech.applied.clear();
        for r in out.reactions {
            let Some(i) = self.index(EntityId(r.entity)) else {
                continue;
            };
            let body = &mut self.world.bodies[i];
            body.wake();
            // Load the joint nearest the reaction point, with the arm from it: a
            // winch pull or housing torque lands on the member it acts on (mech #4).
            let node = body
                .structure
                .position
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    (**a - r.at)
                        .length_squared()
                        .total_cmp(&(**b - r.at).length_squared())
                })
                .map_or(0, |(ni, _)| ni);
            let arm = r.at - body.structure.position[node];
            let torque = r.torque + arm.cross(r.force);
            body.structure.load[node] += r.force;
            body.structure.torque[node] += torque;
            self.mech.applied.push((i, node, r.force, torque));
        }
        // Trip-hammer drop: the strike's impulse moves the free body first
        // (booked at the body's total mass, mech #10), then the hammer face
        // meets the matter as a powered blunt contact at the drop's own
        // energy (W3-6; the old 15 kg / 6.0e9 hardness block is gone with
        // the raw plane-cut path it served).
        for strike in &out.strikes {
            if let Some(target) = strike.target
                && let Some(i) = self.index(EntityId(target))
            {
                let body = &mut self.world.bodies[i];
                body.wake();
                apply_strike_impulse(&mut body.structure, strike.impulse);
            }
        }
        self.apply_cam_strikes(&out.strikes);
        self.apply_saw_hits(&out.saw_hits);
        self.hold_against_blades();
        // Mounted measured gears' solids ride their shafts at the angle the
        // drivetrain just solved.
        self.pose_measured_gears();
    }

    /// Releases one-tick mechanical loads after `world.step()`.
    pub(super) fn mech_after(&mut self) {
        self.measure_blades();
        // Re-pose after the physics step so the snapshot pose is the shaft's,
        // whatever the step did to the (sleeping, shapeless) gear bodies.
        self.pose_measured_gears();
        for (i, node, force, torque) in self.mech.applied.drain(..) {
            if let Some(body) = self.world.bodies.get_mut(i) {
                let node = node.min(body.structure.position.len() - 1);
                body.structure.load[node] -= force;
                body.structure.torque[node] -= torque;
            }
        }
    }
}

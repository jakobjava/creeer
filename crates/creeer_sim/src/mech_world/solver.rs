//! `MechWorld`: mounted mechanical parts registry and deterministic 60 Hz stepper (G3.1, ADR-0045).

use super::topology::{BRAKE_CAPACITY, Island, poses_stale, rebuild_islands};
use super::types::{
    BeltLink, ElemState, HostPose, MechId, MechPart, MechReaction, MountHost, StepContext,
    StepOutput,
};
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
    /// Element state restored from a save, applied at the next island rebuild.
    pub(super) pending_elem: Vec<ElemState>,
    /// Shaft chamber assemblies (step 6): runtime registrations,
    /// rebuilt by the provider like the step-5 chamber assemblies;
    /// never persisted (their state derives from the build).
    pub(super) shaft_chambers: Vec<super::work_chamber::ShaftChamber>,
    /// Mounted measured gears' links to their solids (runtime only: a save
    /// keeps the solid as ordinary matter and the link is re-discovered
    /// from it on load — see `gear_mount`).
    pub(super) measured: std::collections::BTreeMap<
        MechId,
        super::gear_measure::MeasuredLink,
    >,
    /// Monotonic counter incremented on topology/brake/hook edits (for delta network sync).
    pub revision: u64,
    /// Test instrumentation: islands built by the last rebuilds (cumulative).
    #[cfg(test)]
    pub(super) island_builds: usize,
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

    /// Updates world poses, rebuilds dirty drivetrain islands (P4), and steps every island by `dt`.
    pub fn step(
        &mut self,
        ctx: &StepContext,
        host_pose: impl Fn(u32, u32) -> Option<HostPose>,
    ) -> StepOutput {
        self.update_world_poses(&host_pose);
        // Hosts that moved since the rebuild (toppled, carried, slid into mesh) change
        // the island's geometry: rediscover it this tick, twist/grip carried over.
        // Rebuilds — motion- or edit-triggered — reuse every island whose
        // axles, elements, poses and inertia are unchanged (REVIEW-2 #4,
        // audit M3); only the affected component(s) build fresh.
        if !self.dirty && self.islands.iter().any(|i| poses_stale(i, &self.parts)) {
            self.dirty = true;
        }
        if self.dirty {
            let old = std::mem::take(&mut self.islands);
            let (islands, _built) = rebuild_islands(
                &self.parts,
                &self.belts,
                &self.measured,
                old,
                &self.pending_elem,
            );
            self.islands = islands;
            #[cfg(test)]
            {
                self.island_builds += _built;
            }
            self.pending_elem.clear();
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
        // An island with any host absent is frozen whole, not stepped blind:
        // time does not pass at an absent frame (audit M2, generalising the
        // all-absent rule of mech #1). Stepping a mixed island would drive
        // the parked axle at its stale pose and emit its housing reaction
        // nowhere; freezing the present shafts too is the honest price —
        // the belt between them cannot turn one side only. The freeze gates
        // external work too (round-1 item 1): gather runs before the island
        // loop, and skipping only own-absent-host parts still wound ropes,
        // cut with saws and struck cams on present hosts at frozen speeds.
        let mut active_islands: Vec<bool> = Vec::with_capacity(self.islands.len());
        let mut frozen: BTreeSet<MechId> = BTreeSet::new();
        for island in &self.islands {
            let active = island
                .axle_node
                .keys()
                .chain(island.slider_node.keys())
                .all(|id| match self.parts[id].host {
                    MountHost::World => true,
                    MountHost::Entity(e, node) => host_pose(e, node).is_some(),
                });
            active_islands.push(active);
            if !active {
                frozen.extend(island.axle_node.keys().copied());
                frozen.extend(island.slider_node.keys().copied());
            }
        }
        gather_work(
            &mut self.parts,
            ctx,
            &host_pose,
            &frozen,
            &mut axle_torque,
            &mut axle_load,
            &mut axle_brake_cap,
            &mut out,
        );
        // Shaft chambers (step 6): taken out while the island loop
        // runs, so trials can read them beside the borrowed islands.
        // Each assembly's load torque enters its axle's load map
        // beside Cam's; because the torque is the trial work over
        // the tick's travel, the island re-solves from its tick-start
        // snapshot until applied torque and solved travel agree
        // (fixed point, tol 1e-9 relative) — the booked shaft work
        // is then the chamber's own boundary book at the real travel.
        let mut chambers = std::mem::take(&mut self.shaft_chambers);
        let (asm_site, mut asm_tau) =
            super::work_chamber::asm_sites(&chambers, &self.islands, ctx.dt);
        for (ii, island) in self.islands.iter_mut().enumerate() {
            if !active_islands[ii] {
                continue;
            }
            let here: Vec<usize> = (0..chambers.len())
                .filter(|&ai| asm_site[ai].is_some_and(|(i, _)| i == ii))
                .collect();
            let snapshot = if here.is_empty() {
                None
            } else {
                Some(island.drivetrain.clone())
            };
            let rounds = if here.is_empty() { 1 } else { 8 };
            for round in 0..rounds {
                if round > 0 {
                    island.drivetrain = snapshot.clone().expect("chamber snapshot");
                }
                for (&axle_id, &node) in &island.axle_node {
                    island
                        .drivetrain
                        .set_torque(node, axle_torque.get(&axle_id).copied().unwrap_or(0.0));
                    let chamber_load: f64 = here
                        .iter()
                        .filter(|&&ai| chambers[ai].axle == axle_id)
                        .map(|&ai| asm_tau[ai])
                        .sum();
                    island.drivetrain.set_load(
                        node,
                        axle_load.get(&axle_id).copied().unwrap_or(0.0) + chamber_load,
                    );
                    if let Some(&brake_elem) = island.node_brake.get(&axle_id) {
                        let cap = axle_brake_cap.get(&axle_id).copied().unwrap_or(0.0);
                        island.drivetrain.set_capacity(brake_elem, cap);
                    }
                }
                // A slider node's only housing inputs are its guide friction
                // (bearing element) and its brake lock.
                for &slider_id in island.slider_node.keys() {
                    island
                        .drivetrain
                        .set_torque(island.slider_node[&slider_id], 0.0);
                    island
                        .drivetrain
                        .set_load(island.slider_node[&slider_id], 0.0);
                    if let Some(&brake_elem) = island.node_brake.get(&slider_id) {
                        let cap = axle_brake_cap.get(&slider_id).copied().unwrap_or(0.0);
                        island.drivetrain.set_capacity(brake_elem, cap);
                    }
                }
                let spin = match island.host {
                    MountHost::Entity(e, node) => {
                        host_pose(e, node).map_or(DVec3::ZERO, |h| h.angular_velocity)
                    }
                    MountHost::World => DVec3::ZERO,
                };
                island.drivetrain.step(ctx.dt, spin);
                if here.is_empty() {
                    break;
                }
                let mut converged = true;
                for &ai in &here {
                    let node = island.axle_node[&chambers[ai].axle];
                    let th0 = asm_site[ai].expect("site").1;
                    let dth = island.drivetrain.coord(node) - th0;
                    let tau_new = chambers[ai].trial_torque(ctx.dt, th0, dth);
                    if (tau_new - asm_tau[ai]).abs() > 1e-9 * (1.0 + tau_new.abs()) + 1e-12 {
                        converged = false;
                    }
                    asm_tau[ai] = tau_new;
                }
                if converged {
                    break;
                }
            }
            for (&belt_id, &elem_idx) in &island.belt_elem {
                if let Some(belt) = self.belts.get_mut(&belt_id) {
                    belt.slipping = matches!(island.drivetrain.grip(elem_idx), Grip::Slipping(_));
                }
            }
            // Per-axle housing reaction into its own host frame: a cross-host island
            // (belt or mesh between two frames) loads both mounts, each by the torques
            // on its own shafts. (The gyroscopic share rides the island's first host's
            // spin, the one housing frame the scalar drivetrain knows — see
            // docs/future-improvements.md.)
            for (&axle_id, &node) in &island.axle_node {
                let MountHost::Entity(entity, _) = self.parts[&axle_id].host else {
                    continue;
                };
                let torque = island.drivetrain.reaction_on(node);
                if torque.length_squared() > 1e-10 {
                    out.reactions.push(MechReaction {
                        entity,
                        force: DVec3::ZERO,
                        torque,
                        at: self.parts[&axle_id].world_pos,
                    });
                }
            }
        }
        // Actual chamber steps at the solved travels (frozen islands
        // step nothing, matching the external-work freeze above).
        for (ai, ch) in chambers.iter_mut().enumerate() {
            let Some((ist, th0)) = asm_site[ai] else {
                continue;
            };
            if !active_islands[ist] {
                continue;
            }
            let node = self.islands[ist].axle_node[&ch.axle];
            let dth = self.islands[ist].drivetrain.coord(node) - th0;
            ch.step_actual(
                ctx.dt,
                th0,
                dth,
                asm_tau[ai],
                u32::try_from(ai).unwrap_or(u32::MAX),
                &mut out,
            );
        }
        self.shaft_chambers = chambers;
        self.write_back_speeds(ctx.dt, &axle_torque, &axle_load, &active_islands);
        out
    }

    /// Refreshes every part's world pose from its host now (poses otherwise only move
    /// at [`MechWorld::step`]). Command-time checks that judge by pose — belt
    /// parallelism and length, crank reach, winch distance — must call this first,
    /// or a same-tick mount on a turned host is judged at its mount-time pose.
    pub fn refresh_poses(&mut self, host_pose: &impl Fn(u32, u32) -> Option<HostPose>) {
        self.update_world_poses(host_pose);
    }

    fn update_world_poses(&mut self, host_pose: &impl Fn(u32, u32) -> Option<HostPose>) {
        let ids: Vec<MechId> = self.parts.keys().copied().collect();
        for id in ids {
            let (host, local_pos, local_axis) = {
                let p = &self.parts[&id];
                (p.host, p.local_pos, p.local_axis)
            };
            let (wp, wa) = match host {
                MountHost::World => (local_pos, local_axis.normalize_or(DVec3::X)),
                MountHost::Entity(e, node) => match host_pose(e, node) {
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
        active_islands: &[bool],
    ) {
        let mut speeds: BTreeMap<MechId, (f64, f64, f64)> = BTreeMap::new();
        // Slider parts written directly by id: (speed m/s, translation m).
        let mut slider_state: BTreeMap<MechId, (f64, f64)> = BTreeMap::new();
        // A parked island's angles and speeds stay where they parked: advancing them by
        // the frozen speeds would wind its rotors and spin its shafts unseen (mech #1).
        for (island, &active) in self.islands.iter_mut().zip(active_islands) {
            if !active {
                continue;
            }
            // A driven crank's place wraps to [0, 2π) in the drivetrain
            // itself, and its slider's place re-derives from the wrapped
            // angle: the saved angle is then the exact place a rebuild
            // seeds, so a restored world steps bit-for-bit (g3-gate-mount).
            for (slider_id, drive) in &island.drives {
                let crank_node = island.axle_node[&drive.axle];
                let wrapped = island.drivetrain.coord(crank_node).rem_euclid(TAU);
                island.drivetrain.set_coord(crank_node, wrapped);
                let x = creeer_mech::crank_slider_x(wrapped, drive.crank_radius, drive.pitman_len);
                island
                    .drivetrain
                    .set_coord(island.slider_node[slider_id], x);
            }
            for (&axle_id, &node) in &island.axle_node {
                let speed = island.drivetrain.speed(node);
                // A crank with sliders takes its angle from its drivetrain
                // place (just wrapped); other axles advance by speed·dt.
                let is_crank = island.drives.values().any(|d| d.axle == axle_id);
                let angle = if is_crank {
                    island.drivetrain.coord(node)
                } else {
                    let prev_angle = self.parts.get(&axle_id).map_or(0.0, |p| p.angle);
                    (prev_angle + speed * dt).rem_euclid(TAU)
                };
                let net_tau = axle_torque.get(&axle_id).copied().unwrap_or(0.0)
                    + axle_load.get(&axle_id).copied().unwrap_or(0.0);
                speeds.insert(axle_id, (speed, angle, net_tau));
            }
            for (&slider_id, &node) in &island.slider_node {
                let pitman_len = match self.parts[&slider_id].kind {
                    super::types::MechKind::Slider { pitman_len, .. } => pitman_len,
                    _ => 0.0,
                };
                slider_state.insert(
                    slider_id,
                    (
                        island.drivetrain.speed(node),
                        island.drivetrain.coord(node) - pitman_len,
                    ),
                );
            }
        }
        for p in self.parts.values_mut() {
            if let Some(&(speed, translation)) = slider_state.get(&p.id) {
                p.speed = speed;
                p.angle = translation;
                p.torque = 0.0;
                continue;
            }
            let key = p.axle.unwrap_or(p.id);
            if let Some(&(speed, angle, tau)) = speeds.get(&key) {
                p.speed = speed;
                p.angle = angle;
                p.torque = tau;
            }
        }
    }

    /// The discovered crank-slider drives as `(crank pin part, slider part)`
    /// pairs, in slider id order: what a pitman may be drawn between, and
    /// what stops existing the tick a datum leaves tolerance.
    pub fn crank_drives(&self) -> Vec<(MechId, MechId)> {
        let mut out: Vec<(MechId, MechId)> = self
            .islands
            .iter()
            .flat_map(|i| {
                i.drives
                    .iter()
                    .map(|(&slider, d)| (d.pin, slider))
                    .collect::<Vec<_>>()
            })
            .collect();
        out.sort_by_key(|&(_, slider)| slider);
        out
    }
}

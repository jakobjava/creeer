//! Chambers in the hands path (G3.2 step 5, research 6.2/6.3): a gripped
//! board is the free board of a chamber built from ordinary matter — a
//! second board hinged at the nozzle end, a skin bag, a bore nozzle.
//! The grip drives the board's pose and caps its force (ADR-0036); the
//! hinge joint carries a solver `Drive` to the mole-equilibrium angle
//! (implicit air spring, stall-capped at the grip's hinge torque), and
//! after the step the measured swept volume drives `step_at_volume`.
//! No new player action: grab, hold and steer are the whole interface.
//!
//! Assemblies register with measured geometry; live formation from
//! matter is `heat_live_form.rs`, registering through this path.
use super::*;
use creeer_math::glam::DQuat;
use creeer_physics::world::joint::Drive;
use creeer_sim::chamber::{Chamber, ChamberGeom, MeasuredDrive};
#[path = "chamber/drive.rs"]
mod drive;
/// One chamber assembly: a free (gripped) board and the board it hinges
/// against, in the boards' shared local frame (`along`/`normal`/`hinge_axis`).
#[derive(Debug)]
pub(super) struct Assembly {
    pub(super) free_board: EntityId,
    pub(super) fixed_board: EntityId,
    /// The hinge point in the fixed board's node-0 frame (m).
    pub(super) hinge_in_fixed: DVec3,
    pub(super) along: DVec3,
    pub(super) normal: DVec3,
    pub(super) hinge_axis: DVec3,
    /// Free board's node centre last tick (hand-work travel book).
    pub(super) prev_centre: DVec3,
    /// Centreline gap minus this is the bag's inner gap (m).
    pub(super) face_offset_m: f64,
    /// Ambient pressure the chamber books against (Pa).
    pub(super) ambient_pressure_pa: f64,
    /// Hinge side-order sign (+1 fixed is side A, -1 reversed).
    pub(super) joint_flip: f64,
    pub(super) chamber: Chamber,
    /// Nozzle piece entity (live-hook formed assemblies; `None` on rig registrations).
    pub(super) nozzle: Option<EntityId>,
    /// Formed from matter by the live scan (vs rig-registered).
    pub(super) formed: bool,
    /// Bag piece entity (formed assemblies; `None` on rig registrations).
    pub(super) bag: Option<EntityId>,
    /// Routing ledgers: routed/vented moles; nozzle book at last consumption.
    pub(super) routed_mol: f64,
    pub(super) vented_mol: f64,
    pub(super) last_routed_out_mol: f64,
    /// Weight load on the free board (kg); `load` is its heaviest entity.
    pub(super) load_mass_kg: f64,
    pub(super) load: Option<EntityId>,
    /// Inlet flap piece gating this pump's transfer, when formed.
    pub(super) flap: Option<EntityId>,
    /// Reservoir assembly this pump transfers into (free board id), if linked.
    pub(super) transfer_target: Option<EntityId>,
    /// Nozzle book at the last tick's transfer (mol).
    pub(super) last_tick_out_mol: f64,
}
/// A board pose read for gap measurement: node-0 position and turn.
struct Frame {
    index: usize,
    at: DVec3,
    turn: DQuat,
}
impl ServerWorld {
    /// Registers a chamber assembly from measured parts (hinge point,
    /// frame convention, geometry); the live scan and rigs call it.
    #[allow(dead_code, clippy::too_many_arguments)]
    pub(super) fn register_chamber(
        &mut self,
        free_board: EntityId,
        fixed_board: EntityId,
        geom: ChamberGeom,
        hinge_world: DVec3,
        along: DVec3,
        normal: DVec3,
        hinge_axis: DVec3,
        face_offset_m: f64,
        ambient_pressure_pa: f64,
    ) {
        let fixed = self.frame(fixed_board).expect("fixed board exists");
        let hinge_in_fixed = fixed.turn.conjugate() * (hinge_world - fixed.at);
        let mut assembly = Assembly {
            free_board,
            fixed_board,
            hinge_in_fixed,
            along,
            normal,
            hinge_axis,
            prev_centre: self.frame(free_board).map_or(DVec3::ZERO, |f| f.at),
            face_offset_m,
            ambient_pressure_pa,
            joint_flip: 1.0,
            chamber: Chamber::new(geom, 0.0, ambient_pressure_pa),
            nozzle: None,
            bag: None,
            formed: false,
            routed_mol: 0.0,
            vented_mol: 0.0,
            last_routed_out_mol: 0.0,
            load_mass_kg: 0.0,
            load: None,
            flap: None,
            transfer_target: None,
            last_tick_out_mol: 0.0,
        };
        let u = self
            .assembly_volume(&assembly)
            .map(|v| {
                let g = &assembly.chamber.geom;
                ((v - g.dead_volume_m3) / g.volume_per_drive_m2()).max(0.0)
            })
            .unwrap_or(0.0);
        assembly.chamber = Chamber::new(assembly.chamber.geom.clone(), u, ambient_pressure_pa);
        // Hinge side order for the drive target sign.
        if let Some(j) = self.hinge_joint(&assembly)
            && self.world.joints()[j].a.0 == self.index(free_board).unwrap_or(usize::MAX)
        {
            assembly.joint_flip = -1.0;
        }
        self.chambers.push(assembly);
    }
    /// Before the step: the air spring rides on the hinge as a solver
    /// `Drive` to the mole-equilibrium angle (implicit, stall-capped
    /// at the grip's hinge torque; ADR-0065 rejects). Reservoir
    /// stages take no drive (weight step books their air).
    pub(super) fn chambers_before(&mut self) {
        self.refresh_formations();
        let reservoirs: Vec<EntityId> = self
            .chambers
            .iter()
            .filter_map(|a| a.transfer_target)
            .collect();
        let mut drives: Vec<(usize, Drive, f64)> = Vec::new();
        let mut clears: Vec<usize> = Vec::new();
        for assembly in &self.chambers {
            if reservoirs.contains(&assembly.free_board) {
                if let Some(j) = self.hinge_joint(assembly) {
                    clears.push(j);
                }
                continue;
            }
            let (Some(free), Some(fixed)) = (
                self.frame(assembly.free_board),
                self.frame(assembly.fixed_board),
            ) else {
                // Board gone: take any drive off its hinge so nothing
                // stale acts on whatever now holds that joint.
                if let Some(j) = self.hinge_joint(assembly) {
                    clears.push(j);
                }
                continue;
            };
            let Some(joint_idx) = self.hinge_joint(assembly) else {
                continue;
            };
            let g = &assembly.chamber.geom;
            let theta_eq = self.equilibrium_theta(assembly);
            // Drive target in joint-relative terms: the joint's own
            // relative angle (from its stored frames, the physics
            // angle convention) plus the offset between the board
            // angle and that relative angle right now (the joint's
            // creation pose), so the target lands the board at the
            // equilibrium angle regardless of when the joint was made.
            let joint = &self.world.joints()[joint_idx];
            let qa = self.world.bodies[joint.a.0].structure.orientation[joint.a.1];
            let qb = joint
                .b
                .map_or(qa, |b| self.world.bodies[b.0].structure.orientation[b.1]);
            let fa = creeer_math::glam::DMat3::from_quat(qa * joint.frame_a);
            let fb = creeer_math::glam::DMat3::from_quat(qb * joint.frame_b);
            let (axis_a, ref_a, ref_b) = (fa.x_axis, fa.y_axis, fb.y_axis);
            let theta_rel_now =
                creeer_math::det::atan2(axis_a.dot(ref_a.cross(ref_b)), ref_a.dot(ref_b));
            let theta_board_now = {
                let dir = free.turn * assembly.along;
                creeer_math::det::atan2(
                    dir.dot(fixed.turn * assembly.normal),
                    dir.dot(fixed.turn * assembly.along),
                )
            };
            let theta_create = theta_board_now - assembly.joint_flip * theta_rel_now;
            // Sign measured: the drive's turned arms (`fa·target`) pull
            // B toward A's turned pose with the opposite sense to
            // `angle_about`'s, so the target rotation is negated
            // (with the sign wrong the spring is negative-stiffness:
            // the board ran away open to 0.25 rad over cycles, moles
            // rising through the closing phase — diagnostic prints in
            // the rig test, ADR-0065 rejects).
            let alpha = -(theta_eq - theta_create) * assembly.joint_flip;
            let theta_now = {
                let dir = free.turn * assembly.along;
                creeer_math::det::atan2(
                    dir.dot(fixed.turn * assembly.normal),
                    dir.dot(fixed.turn * assembly.along),
                )
            };
            let volume_now = assembly.chamber.volume_m3().max(g.dead_volume_m3);
            let moment = g.volume_per_drive_m2() * g.board_length_m;
            let stiffness =
                assembly.ambient_pressure_pa * moment * moment * creeer_math::det::cos(theta_now)
                    / volume_now;
            let strength = self
                .world
                .grips()
                .iter()
                .find(|gr| gr.a.0 == free.index)
                .map_or(1e6, |grip| {
                    let s_grip = grip.at_a.dot(assembly.along) + g.board_length_m / 2.0;
                    grip.most * s_grip.max(0.0)
                });
            let p_booked = assembly.chamber.pressure_pa();
            let rho_air = assembly.ambient_pressure_pa * 0.028_965
                / (creeer_materials::species::R * g.air_temperature_k);
            let dp_abs = p_booked.abs().max(10.0);
            let port = if p_booked < 0.0 { &g.inlet } else { &g.nozzle };
            let dqdp =
                port.discharge_coeff * port.area_m2 * (1.0 / (2.0 * rho_air * dp_abs)).sqrt()
                    + g.leak_conductance_m3_s_pa;
            let damping = moment * moment * creeer_math::det::cos(theta_now) / dqdp.max(1e-12);
            drives.push((
                joint_idx,
                Drive {
                    target: DQuat::from_rotation_x(alpha),
                    stiffness: stiffness.max(0.0),
                    strength,
                },
                damping,
            ));
        }
        for j in clears {
            let joint = self.world.joint_mut(j);
            joint.drive = None;
            joint.damping = 0.0;
        }
        for (j, drive, damping) in drives {
            let joint = self.world.joint_mut(j);
            joint.drive = Some(drive);
            joint.damping = damping;
        }
    }
    /// The hinge joint joining the two boards (either side order), if
    /// the registry/rig built one.
    pub(super) fn hinge_joint(&self, assembly: &Assembly) -> Option<usize> {
        let free = self.index(assembly.free_board)?;
        let fixed = self.index(assembly.fixed_board)?;
        self.world.joints().iter().position(|j| {
            matches!(j.kind, creeer_physics::world::joint::Kind::Hinge { .. })
                && ((j.a.0 == fixed && j.b.map(|b| b.0) == Some(free))
                    || (j.a.0 == free && j.b.map(|b| b.0) == Some(fixed)))
        })
    }
    /// After the step: measure swept volume from board poses and
    /// book the air (grip pull projected, board-weight bias).
    pub(super) fn chambers_after(&mut self) {
        // Reservoir stages skip the measured-volume step (their step
        // is the weight force-balance in `chambers_reservoir_after`).
        let assemblies: Vec<EntityId> = self
            .chambers
            .iter()
            .filter(|a| !self.chambers.iter().any(|o| o.transfer_target == Some(a.free_board)))
            .map(|a| a.free_board)
            .collect();
        for free_board in assemblies {
            let Some(slot) = self
                .chambers
                .iter()
                .position(|a| a.free_board == free_board)
            else {
                continue;
            };
            let (volume, grip_n, hand_work_tick, bias_n, amb, downstream) = {
                let a = &self.chambers[slot];
                let Some(volume) = self.assembly_volume(a) else {
                    continue;
                };
                let grip_n = self.projected_pull(free_board);
                // Hand work from the measured grip-point travel this
                // tick: booked pull (vector) dot centre displacement.
                // (The grip point is the board's node centre under a
                // steered hold; unsteered it is the carried grip point
                // — its travel is the centre's plus the turn's, and
                // the centre term is the rotationally-averaged part
                // the chamber's drive coordinate sees.)
                let (pull_vec, centre_now) = {
                    let pull = self
                        .carrying
                        .values()
                        .find(|c| c.load == free_board)
                        .map_or(DVec3::ZERO, |c| c.pull);
                    let centre = self.frame(free_board).map_or(a.prev_centre, |f| f.at);
                    (pull, centre)
                };
                let hand_work_tick = pull_vec.dot(centre_now - a.prev_centre);
                let bias_n = self.assembly_bias(a);
                // Downstream is the linked reservoir's booked pressure
                // (operator split, one tick lag, as in step 6).
                let downstream = a
                    .transfer_target
                    .and_then(|t| self.chambers.iter().find(|o| o.free_board == t))
                    .map_or(0.0, |o| o.chamber.pressure_pa());
                (
                    volume,
                    grip_n,
                    hand_work_tick,
                    bias_n,
                    a.ambient_pressure_pa,
                    downstream,
                )
            };
            self.chambers[slot].prev_centre = self
                .frame(free_board)
                .map_or(self.chambers[slot].prev_centre, |f| f.at);
            self.chambers[slot].chamber.step_at_volume(
                DT,
                volume,
                &MeasuredDrive {
                    grip_force_n: grip_n,
                    hand_work_j: hand_work_tick,
                    bias_n,
                    downstream_gauge_pa: downstream,
                    ambient_pressure_pa: amb,
                },
            );
        }
    }
    /// Booked pull of whoever grips `board`, on its opening normal.
    fn projected_pull(&self, board: EntityId) -> f64 {
        let Some(a) = self.chambers.iter().find(|a| a.free_board == board) else {
            return 0.0;
        };
        let (Some(c), Some(f)) = (
            self.carrying.values().find(|c| c.load == board),
            self.frame(board),
        ) else {
            return 0.0;
        };
        c.pull.dot(f.turn * a.normal)
    }
    /// Node-0 frame of `id`'s body, if it exists.
    fn frame(&self, id: EntityId) -> Option<Frame> {
        let index = self.index(id)?;
        let s = &self.world.bodies[index].structure;
        Some(Frame {
            index,
            at: s.position[0],
            turn: s.orientation[0],
        })
    }
    /// Hinge point in the world from the fixed board's frame.
    fn hinge_of(&self, a: &Assembly, fixed: &Frame) -> DVec3 {
        fixed.at + fixed.turn * a.hinge_in_fixed
    }
    /// Centreline point at station `s` from the hinge on a board.
    fn station_point(&self, a: &Assembly, f: &Frame, s: f64) -> DVec3 {
        let g = &a.chamber.geom;
        f.at + f.turn * (a.along * (s - g.board_length_m / 2.0))
    }
    /// Bag volume from the two board poses now (m3): inner gaps at the
    /// geometry's stations through the sim's station integral.
    fn assembly_volume(&self, a: &Assembly) -> Option<f64> {
        let (free, fixed) = (self.frame(a.free_board)?, self.frame(a.fixed_board)?);
        let n_fixed = fixed.turn * a.normal;
        let gaps: Vec<f64> = a
            .chamber
            .geom
            .stations
            .iter()
            .map(|st| {
                let pf = self.station_point(a, &free, st.along_m);
                let pg = self.station_point(a, &fixed, st.along_m);
                ((pf - pg).dot(n_fixed) - a.face_offset_m).max(0.0)
            })
            .collect();
        Some(a.chamber.geom.volume_from_gaps_m3(&gaps))
    }

    /// Free-board weight generalized to the drive coordinate (N).
    pub(super) fn assembly_bias(&self, a: &Assembly) -> f64 {
        let (Some(free), Some(fixed)) = (self.frame(a.free_board), self.frame(a.fixed_board))
        else {
            return 0.0;
        };
        let g = &a.chamber.geom;
        let hinge = self.hinge_of(a, &fixed);
        let axis = free.turn * a.hinge_axis;
        let s_com = g.volume_per_drive_m2() * g.board_length_m / g.board_area_m2();
        let com = self.station_point(a, &free, s_com);
        let tip = self.station_point(a, &free, g.board_length_m);
        let n_fixed = fixed.turn * a.normal;
        let du_dtheta = axis.cross(tip - hinge).dot(n_fixed);
        if du_dtheta.abs() < 1e-9 {
            return 0.0;
        }
        let mass = self.mass_of(free.index);
        let up = character::plumb(&self.world, free.at);
        let gravity =
            (self.world.planet.as_ref()).map_or(-up * 9.806_65, |p| p.acceleration(free.at));
        mass * gravity.dot(axis.cross(com - hinge)) / du_dtheta
    }
}

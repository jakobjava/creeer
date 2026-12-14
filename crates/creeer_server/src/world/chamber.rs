//! Chambers in the hands path (G3.2 step 5, research 6.2/6.3): a board a
//! player grips can be the free board of a variable-volume chamber built
//! from ordinary matter — a second board hinged at the nozzle end, a skin
//! bag between them, a bore for a nozzle. The grip already drives the
//! board's pose and caps its force (ADR-0036, `hands.rs`); this module is
//! the one touchpoint where the chamber answers: before the step, the air
//! pressure the chamber booked last tick loads the free board at its
//! pressure centre (resultant `p * board area`, moment about the hinge
//! `p * ∫s·w ds` — the sim's `A_eff` derivation), so a blocked nozzle
//! stalls the grip at its cap; after the step, the swept volume measured
//! from the two board poses and the grip pull the hands booked drive
//! `Chamber::step_at_volume`, whose books are the delivered air. No new
//! player action: grab, hold and steer are the whole interface (LAWS 6).
//!
//! Assemblies are registered with their measured geometry (board outline
//! stations from the actual board solids, seam conductance from the bag
//! skin's material row, bore port) — the same stated-inputs pattern as
//! step 3's `Hearth::new`. Automatic formation from matter adjacency
//! (hinge + membrane body + bore body) belongs to step 4's registry;
//! see `docs/future-improvements.md`.

use super::*;
use creeer_math::glam::DQuat;
use creeer_physics::world::joint::Drive;
use creeer_sim::chamber::{Chamber, ChamberGeom, MeasuredDrive};

/// One chamber assembly: a free (gripped) board and the board it hinges
/// against, in the boards' shared local frame convention (length along
/// `along`, opening normal `normal`, width `hinge_axis`).
#[derive(Debug)]
pub(super) struct Assembly {
    pub(super) free_board: EntityId,
    pub(super) fixed_board: EntityId,
    /// The hinge point in the fixed board's node-0 frame (m).
    hinge_in_fixed: DVec3,
    along: DVec3,
    normal: DVec3,
    hinge_axis: DVec3,
    /// Free board's node centre last tick (world): grip-point travel
    /// for the hand-work book is measured against it.
    prev_centre: DVec3,
    /// Centreline gap minus this is the bag's inner gap (m): the boards'
    /// half-thicknesses summed, from the built solids.
    face_offset_m: f64,
    /// Ambient pressure the chamber books against (Pa).
    ambient_pressure_pa: f64,
    /// Hinge-joint side order sign: +1 when the fixed board is the
    /// joint's side A (the rig/registry convention), -1 reversed.
    joint_flip: f64,
    pub(super) chamber: Chamber,
}

/// A board pose read for gap measurement: node-0 position and turn.
struct Frame {
    index: usize,
    at: DVec3,
    turn: DQuat,
}

impl ServerWorld {
    /// Registers a chamber assembly from measured parts: the hinge point
    /// in the world now, the boards' frame convention, and the geometry
    /// (`geom` built by the caller from the board solids' outline, the
    /// bag skin row and the nozzle bore). Step 4's registry will call
    /// this from contact-made assemblies; rigs call it directly.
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
        if let Some(j) = self.hinge_joint(&assembly) {
            if self.world.joints()[j].a.0 == self.index(free_board).unwrap_or(usize::MAX) {
                assembly.joint_flip = -1.0;
            }
        }
        self.chambers.push(assembly);
    }

    /// Before the step (in the hands path, after the grips are set): the
    /// chamber's air spring rides on the hinge joint itself as a solver
    /// `Drive` — a torsional spring to the equilibrium angle the booked
    /// moles imply at ambient pressure, with the joint's own damping set
    /// from the ports' flow slope. As a solver term the spring is
    /// implicit in the step (stable at the bag's stiff near-dead-volume
    /// stiffness where every explicit load form limit-cycled — measured
    /// rejects in ADR-0065). Strength caps at the grip's torque about
    /// the hinge, so a sealed nozzle stalls the grip at its cap. The
    /// committed book after the step uses only the measured volume.
    /// No load is written and nothing is woken here: a resting
    /// ungripped chamber's drive sits at its equilibrium with the
    /// board asleep in its group.
    pub(super) fn chambers_before(&mut self) {
        let mut drives: Vec<(usize, Drive, f64)> = Vec::new();
        let mut clears: Vec<usize> = Vec::new();
        for assembly in &self.chambers {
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
    fn hinge_joint(&self, assembly: &Assembly) -> Option<usize> {
        let free = self.index(assembly.free_board)?;
        let fixed = self.index(assembly.fixed_board)?;
        self.world.joints().iter().position(|j| {
            matches!(j.kind, creeer_physics::world::joint::Kind::Hinge { .. })
                && ((j.a.0 == fixed && j.b.map(|b| b.0) == Some(free))
                    || (j.a.0 == free && j.b.map(|b| b.0) == Some(fixed)))
        })
    }

    /// Board angle whose wedge volume equals the booked moles'
    /// equilibrium volume at ambient pressure (bisection on the
    /// station-gap volume, monotone in angle).
    fn equilibrium_theta(&self, assembly: &Assembly) -> f64 {
        let g = &assembly.chamber.geom;
        let v_eq = assembly.chamber.moles() * creeer_materials::species::R * g.air_temperature_k
            / assembly.ambient_pressure_pa;
        let volume_at = |theta: f64| {
            let (sin_t, cos_t) = (creeer_math::det::sin(theta), creeer_math::det::cos(theta));
            let gaps: Vec<f64> = g
                .stations
                .iter()
                .map(|s| (s.along_m * sin_t + assembly.face_offset_m * (cos_t - 1.0)).max(0.0))
                .collect();
            g.volume_from_gaps_m3(&gaps)
        };
        let (mut lo, mut hi) = (-0.05f64, 1.2f64);
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            if volume_at(mid) < v_eq {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// After the step (after `carry_after` booked the grip pull): measure
    /// the swept volume from the board poses and book the air. The grip
    /// force is the hands' booked pull projected on the opening normal
    /// at the grip point; the bias is the free board's weight referred
    /// to the drive coordinate through the hinge (virtual work).
    pub(super) fn chambers_after(&mut self) {
        let assemblies: Vec<EntityId> = self.chambers.iter().map(|a| a.free_board).collect();
        for free_board in assemblies {
            let Some(slot) = self
                .chambers
                .iter()
                .position(|a| a.free_board == free_board)
            else {
                continue;
            };
            let (volume, grip_n, hand_work_tick, bias_n, amb) = {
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
                (
                    volume,
                    grip_n,
                    hand_work_tick,
                    bias_n,
                    a.ambient_pressure_pa,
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
                    downstream_gauge_pa: 0.0,
                    ambient_pressure_pa: amb,
                },
            );
        }
    }

    /// The booked pull of whoever grips `board`, projected on its
    /// opening normal (0 when ungripped).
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

    /// Centreline point at station `s` (m from the hinge) on a board.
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

    /// Free-board weight generalized to the drive coordinate (N): the
    /// weight force through the centre of mass's rise per unit drive
    /// travel, both read off the hinge geometry (virtual work).
    fn assembly_bias(&self, a: &Assembly) -> f64 {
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

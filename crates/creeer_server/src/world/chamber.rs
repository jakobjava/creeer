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
    /// Centreline gap minus this is the bag's inner gap (m): the boards'
    /// half-thicknesses summed, from the built solids.
    face_offset_m: f64,
    /// Ambient pressure the chamber books against (Pa).
    ambient_pressure_pa: f64,
    /// Last tick's reaction load/torque actually added to the free
    /// board's node: node loads persist across physics steps (owners
    /// reset their own), so each tick applies only the delta.
    applied_force: DVec3,
    applied_torque: DVec3,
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
            face_offset_m,
            ambient_pressure_pa,
            applied_force: DVec3::ZERO,
            applied_torque: DVec3::ZERO,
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
        self.chambers.push(assembly);
    }

    /// Before the step (in the hands path, after the grips are set): the
    /// chamber's reaction pressure loads the free board at its pressure
    /// centre, as the grip loads the avatar back. The reaction is the
    /// booked spring pressure (clamped at the driver-cap stall bound)
    /// plus implicit-Euler air damping on the centre's normal velocity
    /// — a purely lagged explicit spring oscillates through megapascal
    /// books at near-dead volume, and a force-balance clone reaction
    /// deadlocks against the grip (both measured, ADR-0065 rejects).
    /// A sealed nozzle holds the board open against the hands' pull at
    /// their cap. The committed book still uses only the measured
    /// volume, after the step. Wake rule: a board is woken only when a
    /// nonzero load delta is applied — a resting ungripped chamber
    /// never wakes or loads its board.
    pub(super) fn chambers_before(&mut self) {
        // A chamber whose board (or its hinge partner) is gone: take
        // last tick's applied delta back off the node if it still
        // resolves, and forget it — never leave a stale load behind.
        let missing: Vec<usize> = self
            .chambers
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                self.frame(a.free_board).is_none() || self.frame(a.fixed_board).is_none()
            })
            .map(|(slot, _)| slot)
            .collect();
        for slot in missing {
            let (free_board, applied_force, applied_torque) = {
                let a = &self.chambers[slot];
                (a.free_board, a.applied_force, a.applied_torque)
            };
            if let Some(index) = self.index(free_board) {
                let body = &mut self.world.bodies[index];
                body.structure.load[0] -= applied_force;
                body.structure.torque[0] -= applied_torque;
            }
            self.chambers[slot].applied_force = DVec3::ZERO;
            self.chambers[slot].applied_torque = DVec3::ZERO;
        }
        let mut loads: Vec<(usize, usize, DVec3, DVec3)> = Vec::new();
        for (slot, assembly) in self.chambers.iter().enumerate() {
            let (Some(free), Some(fixed)) = (
                self.frame(assembly.free_board),
                self.frame(assembly.fixed_board),
            ) else {
                continue;
            };
            let p_booked = assembly.chamber.pressure_pa();
            // Reaction pressure: the air spring evaluated at the
            // midpoint volume (half a tick of the board's own motion,
            // `predicted_pressure`). Midpoint/trapezoidal evaluation is
            // the unconditionally stable explicit form for the spring
            // (lagged θ=0 and fully extrapolated θ=1 forms limit-cycle
            // at the bag's stiff near-dead-volume spring — measured,
            // ADR-0065). Clamped at the driver-cap stall bound so the
            // reaction can stall the grip but never overpower it; the
            // committed book after the step is measured-only.
            let p_blend = self
                .predicted_pressure(assembly, &free, &fixed)
                .unwrap_or(p_booked);
            // Air damping on the centre's normal velocity, implicit-
            // Euler scaled (`c = A²·p_amb·DT/V`, factor
            // `1/(1+c·DT/m_eff)` with `m_eff` the board's hinge inertia
            // reflected at the pressure centre): the midpoint spring is
            // neutrally stable and would otherwise buzz at tick rate
            // from the first plan-transition yank (measured 720
            // crossings/cycle); this term dissipates that buzz without
            // fighting slow pumping (at plan velocities it is ~1 N).
            let g0 = &assembly.chamber.geom;
            let s_cp0 = g0.volume_per_drive_m2() * g0.board_length_m / g0.board_area_m2();
            let mass = self.mass_of(free.index);
            let i_hinge = mass * g0.board_length_m * g0.board_length_m / 3.0;
            let m_eff = i_hinge / (s_cp0 * s_cp0).max(1e-9);
            let n_hat = free.turn * assembly.normal;
            let bound = self
                .world
                .grips()
                .iter()
                .find(|gr| gr.a.0 == free.index)
                .map_or(f64::INFINITY, |grip| {
                    (grip.most * assembly.chamber.geom.drive_ratio()
                        + self.assembly_bias(assembly).abs())
                        / assembly.chamber.geom.volume_per_drive_m2()
                });
            let p = if p_blend.is_finite() && bound.is_finite() {
                p_blend.clamp(-bound, bound)
            } else if p_blend.is_finite() {
                p_blend
            } else {
                0.0
            };
            let g = &assembly.chamber.geom;
            let hinge = fixed.at + fixed.turn * assembly.hinge_in_fixed;
            let dir = free.turn * assembly.along;
            let s_cp = g.volume_per_drive_m2() * g.board_length_m / g.board_area_m2();
            let centre = hinge + dir * s_cp;
            // Implicit-Euler air damping on the centre's normal
            // velocity: slope `A²·p_amb·DT/V` scaled by
            // `1/(1+c·DT/m_eff)`, `m_eff` the hinge inertia reflected
            // at the pressure centre. Without it the midpoint spring
            // buzzes at tick rate from the first plan-transition yank
            // (measured 720 crossings/cycle, ADR-0065); at playing
            // velocities this term is ~1 N.
            let volume_now = assembly.chamber.volume_m3().max(g0.dead_volume_m3);
            let c_air = g0.board_area_m2() * g0.board_area_m2() * assembly.ambient_pressure_pa * DT
                / volume_now;
            let alpha = 1.0 / (1.0 + c_air * DT / m_eff.max(1e-9));
            let v_now = self.world.bodies[free.index].structure.velocity[0].dot(n_hat);
            let damp_n = c_air * alpha * v_now;
            let force = n_hat * (p * g.board_area_m2() - damp_n);
            let torque = (centre - free.at).cross(force);
            loads.push((slot, free.index, force, torque));
        }
        for (slot, index, force, torque) in loads {
            let assembly = &mut self.chambers[slot];
            let delta_f = force - assembly.applied_force;
            let delta_t = torque - assembly.applied_torque;
            // Wake/apply rule: only a delta above the load-noise floor
            // (1e-4 N, far below any hand force) wakes the board — a
            // resting chamber books micro-pressure noise from pose
            // jitter and must never wake or load its board for it.
            if delta_f.length_squared() > 1e-8 || delta_t.length_squared() > 1e-8 {
                let body = &mut self.world.bodies[index];
                body.wake();
                body.structure.load[0] += delta_f;
                body.structure.torque[0] += delta_t;
            }
            assembly.applied_force = force;
            assembly.applied_torque = torque;
        }
    }

    /// Mole-frozen pressure at the midpoint volume: the current
    /// measured volume plus half a tick of the grip PLAN's motion
    /// (target velocity projected at the grip station, scaled to the
    /// tip). Using the plan's velocity — not the board's extrapolated
    /// velocity — keeps the predictor independent of the reaction's
    /// own effect on the board (measured: board-velocity extrapolation
    /// limit-cycles at tick rate; ADR-0065 rejects). At rest the
    /// midpoint is the current volume, so no reaction slams a resting
    /// board.
    fn predicted_pressure(&self, assembly: &Assembly, free: &Frame, fixed: &Frame) -> Option<f64> {
        let g = &assembly.chamber.geom;
        let volume_now = self.assembly_volume(assembly)?;
        let hinge = fixed.at + fixed.turn * assembly.hinge_in_fixed;
        let axis = free.turn * assembly.hinge_axis;
        let tip = self.station_point(assembly, free, g.board_length_m);
        let n_fixed = fixed.turn * assembly.normal;
        let du_dtheta = axis.cross(tip - hinge).dot(n_fixed);
        let omega = self.world.bodies[free.index].structure.angular_velocity[0];
        let dv_half = 0.5 * g.volume_per_drive_m2() * du_dtheta * omega.dot(axis) * DT;
        let volume_mid = (volume_now + dv_half).max(g.dead_volume_m3);
        let mut clone = assembly.chamber.clone();
        let out = clone.step_at_volume(
            DT,
            volume_mid,
            &MeasuredDrive {
                grip_force_n: 0.0,
                bias_n: self.assembly_bias(assembly),
                downstream_gauge_pa: 0.0,
                ambient_pressure_pa: assembly.ambient_pressure_pa,
            },
        );
        out.pressure_pa.is_finite().then_some(out.pressure_pa)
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
            let (volume, grip_n, bias_n, amb) = {
                let a = &self.chambers[slot];
                let Some(volume) = self.assembly_volume(a) else {
                    continue;
                };
                let grip_n = self.projected_pull(free_board);
                let bias_n = self.assembly_bias(a);
                (volume, grip_n, bias_n, a.ambient_pressure_pa)
            };
            self.chambers[slot].chamber.step_at_volume(
                DT,
                volume,
                &MeasuredDrive {
                    grip_force_n: grip_n,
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

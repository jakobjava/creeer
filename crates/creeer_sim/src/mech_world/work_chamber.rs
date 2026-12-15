//! Shaft-driven chamber assembly (G3.2 step 6, research 6.2/6.3): a
//! crank pin and connecting rod work a chamber's free board, and the
//! chamber lays its virtual-work load torque `τ = Δp·dV/dθ` on the
//! crank shaft beside Cam's entry in the axle load map. No chamber
//! kind: the assembly is a stated build (a step-5 `ChamberGeom`, a
//! crank radius and rod length, the shaft it rides on) registered on
//! the world; the crank-slider machinery of `creeer_mech` drives a
//! slider on the shaft axis line, which a hinged board's grip point —
//! moving on its hinge arc — is not, so this adapter solves the
//! crank-rocker geometry directly (pin circle against grip circle)
//! and steps the shipped chamber law at the measured volume. Series
//! pairs compose the same law twice: the pump chamber's nozzle book
//! transfers into a weight-driven reservoir chamber downstream.

use super::types::{ChamberFlow, MechId, StepOutput};
use crate::chamber::{Chamber, ChamberDrive, ChamberGeom, MeasuredDrive};
use creeer_math::det;
use std::f64::consts::{PI, TAU};

/// Crank-and-rod geometry in the crank plane (shaft centre at the
/// origin, pin at angle `theta` from +x): crank radius (m), rod length
/// pin-to-grip (m), hinge centre (m), and the board angle at which
/// the tip gap is zero (rad). The grip attaches at the geometry's
/// grip lever along the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrankBoardGeom {
    pub crank_radius_m: f64,
    pub rod_len_m: f64,
    pub hinge_m: [f64; 2],
    pub closed_angle_rad: f64,
}

fn angle_gap(a: f64, b: f64) -> f64 {
    (a - b + PI).rem_euclid(TAU) - PI
}

impl CrankBoardGeom {
    /// Board direction angle (rad) at crank angle `theta`, or `None`
    /// when the rod cannot reach the grip circle at that angle. Two
    /// circle intersections exist; the branch nearer the closed
    /// angle is the build's assembly branch (stated at registration,
    /// continuous over a turn for any layout that assembles).
    pub fn board_angle(&self, theta: f64, grip_lever_m: f64) -> Option<f64> {
        if !self.crank_radius_m.is_finite()
            || !self.rod_len_m.is_finite()
            || grip_lever_m <= 0.0
            || self.crank_radius_m <= 0.0
            || self.rod_len_m <= 0.0
        {
            return None;
        }
        let (s, c) = det::sin_cos(theta);
        let p = [self.crank_radius_m * c, self.crank_radius_m * s];
        let h = self.hinge_m;
        let dvec = [p[0] - h[0], p[1] - h[1]];
        let d = (dvec[0] * dvec[0] + dvec[1] * dvec[1]).sqrt();
        let (sg, rod) = (grip_lever_m, self.rod_len_m);
        if !(d > (sg - rod).abs() && d < sg + rod) {
            return None;
        }
        let a = (sg * sg - rod * rod + d * d) / (2.0 * d);
        let h2 = sg * sg - a * a;
        if h2 < 0.0 {
            return None;
        }
        let hh = h2.sqrt();
        let (ux, uy) = (dvec[0] / d, dvec[1] / d);
        let base = [h[0] + a * ux, h[1] + a * uy];
        let perp = [base[0] - uy * hh, base[1] + ux * hh];
        let perp2 = [base[0] + uy * hh, base[1] - ux * hh];
        let ang = |g: [f64; 2]| det::atan2(g[1] - h[1], g[0] - h[0]);
        let (a1, a2) = (ang(perp), ang(perp2));
        if angle_gap(a1, self.closed_angle_rad).abs() <= angle_gap(a2, self.closed_angle_rad).abs()
        {
            Some(a1)
        } else {
            Some(a2)
        }
    }

    /// Drive travel (m) at crank angle `theta`: the drive scale
    /// (board length for a wedge tip gap, grip lever for a piston
    /// travel) times the sine of the opening from the closed-board
    /// direction.
    pub fn tip_gap(&self, theta: f64, grip_lever_m: f64, drive_scale_m: f64) -> Option<f64> {
        self.board_angle(theta, grip_lever_m)
            .map(|a| drive_scale_m * (a - self.closed_angle_rad).sin())
    }

    /// Whether the rod assembles at every angle of a full turn
    /// (sampled at 360 stations, the mount gate).
    pub fn assembled(&self, grip_lever_m: f64) -> bool {
        (0..360).all(|k| {
            self.board_angle(f64::from(k) * TAU / 360.0, grip_lever_m)
                .is_some()
        })
    }
}

/// The series second stage: a chamber whose board a resting weight
/// drives (bias force in the drive coordinate, N.m per metre of
/// travel referred as in the step-5 rig). No shaft turns it.
#[derive(Clone, Debug)]
pub(super) struct ReservoirStage {
    pub chamber: Chamber,
    pub bias_n: f64,
}

/// One registered shaft chamber assembly.
#[derive(Clone, Debug)]
pub(super) struct ShaftChamber {
    pub axle: MechId,
    pub chamber: Chamber,
    pub crank: CrankBoardGeom,
    /// Bias generalized force in the drive coordinate (N): the free
    /// board's weight referred to the drive coordinate, as the
    /// step-5 hand rig states it.
    pub bias_n: f64,
    pub downstream_gauge_pa: f64,
    pub ambient_pressure_pa: f64,
    pub reservoir: Option<ReservoirStage>,
}

impl ShaftChamber {
    fn gap_at(&self, theta: f64) -> f64 {
        let g = &self.chamber.geom;
        // Wedge builds drive by tip gap (board length); piston
        // builds by the grip point's travel (grip lever) — one
        // rocker solve, two drive coordinates from the geometry.
        let scale = if g.board_length_m > 0.0 {
            g.board_length_m
        } else {
            g.grip_lever_m
        };
        self.crank
            .tip_gap(theta, g.grip_lever_m, scale)
            .unwrap_or(0.0)
            .max(0.0)
    }

    fn volume_at(&self, theta: f64) -> f64 {
        self.chamber.geom.volume_m3(self.gap_at(theta))
    }

    fn downstream_now(&self) -> f64 {
        match &self.reservoir {
            // Operator split, stated: the pump blows against the
            // reservoir pressure the last booked step left.
            Some(r) => r.chamber.pressure_pa(),
            None => self.downstream_gauge_pa,
        }
    }

    fn measured(&self, hand_work_j: f64) -> MeasuredDrive {
        MeasuredDrive {
            grip_force_n: 0.0,
            hand_work_j,
            bias_n: self.bias_n,
            downstream_gauge_pa: self.downstream_now(),
            ambient_pressure_pa: self.ambient_pressure_pa,
        }
    }

    /// Shaft work in (J) for a trial travel, from a cloned chamber
    /// stepped at the anticipated volume: boundary pressure work
    /// less the bias work the board's weight does along the travel
    /// (the rod pays the difference). The clone's books are thrown
    /// away; the actual step re-books them at the solved travel.
    fn trial_work_j(&self, dt: f64, theta0: f64, dtheta: f64) -> f64 {
        let mut trial = self.chamber.clone();
        let v1 = self.volume_at(theta0 + dtheta);
        let out = trial.step_at_volume(dt, v1, &self.measured(0.0));
        let du = (v1 - self.volume_at(theta0)) / self.chamber.geom.volume_per_drive_m2();
        out.boundary_work_j - self.bias_n * du
    }

    /// Load torque on the shaft (N.m, the torque the air and board
    /// weight exert on it) for an anticipated travel `dtheta`:
    /// interval-exact like Cam's, `−W_shaft/Δθ`, so over the solved
    /// travel the drivetrain books exactly the trial's shaft work.
    pub(super) fn trial_torque(&self, dt: f64, theta0: f64, dtheta: f64) -> f64 {
        const EPS: f64 = 1e-12;
        if dtheta.abs() < EPS {
            // At rest the flank holds statically (Cam's rule): the
            // instantaneous virtual-work torque at this angle.
            let h = 1e-6;
            let dv_dtheta = (self.volume_at(theta0 + h) - self.volume_at(theta0 - h)) / (2.0 * h);
            let du_dtheta = dv_dtheta / self.chamber.geom.volume_per_drive_m2();
            self.chamber.pressure_pa() * dv_dtheta + self.bias_n * du_dtheta
        } else {
            -self.trial_work_j(dt, theta0, dtheta) / dtheta
        }
    }

    /// The actual step at the solved travel: books the pump chamber,
    /// then transfers its nozzle book into the reservoir (if any)
    /// and steps that under its weight bias. Records both stages.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_actual(
        &mut self,
        dt: f64,
        theta0: f64,
        dtheta: f64,
        tau_applied: f64,
        assembly: u32,
        out: &mut StepOutput,
    ) {
        let v1 = self.volume_at(theta0 + dtheta);
        let w_shaft = self.trial_work_j(dt, theta0, dtheta);
        let books0 = FlowBooks::of(&self.chamber);
        let o = self.chamber.step_at_volume(dt, v1, &self.measured(w_shaft));
        let books1 = FlowBooks::of(&self.chamber);
        let pump_delta = books1.delta(&books0);
        let nozzle_mol = pump_delta.nozzle_mol;
        out.chamber_flows.push(ChamberFlow {
            assembly,
            axle: Some(self.axle),
            reservoir: false,
            nozzle_mol,
            intake_mol: pump_delta.intake_mol,
            leak_mol: pump_delta.leak_mol,
            transfer_mol: 0.0,
            pressure_pa: o.pressure_pa,
            volume_m3: o.volume_m3,
            drive_m: o.drive_m,
            shaft_work_j: -tau_applied * dtheta,
            bias_work_j: pump_delta.bias_work_j,
            nozzle_work_j: pump_delta.nozzle_work_j,
            leak_work_j: pump_delta.leak_work_j,
            intake_work_j: o.intake_work_j,
            stored_work_j: o.stored_work_j,
            boundary_work_j: o.boundary_work_j,
        });
        if let Some(res) = &mut self.reservoir {
            res.chamber.book_transfer_mol(nozzle_mol);
            let rb0 = FlowBooks::of(&res.chamber);
            let u0 = res.chamber.drive_m();
            let ro = res.chamber.step(
                dt,
                &ChamberDrive {
                    target_drive_m: u0,
                    target_velocity_m_s: 0.0,
                    grip_stiffness_n_per_m: 0.0,
                    grip_damping_n_s_per_m: 0.0,
                    grip_force_cap_n: 1e30,
                    bias_n: res.bias_n,
                    downstream_gauge_pa: 0.0,
                    ambient_pressure_pa: self.ambient_pressure_pa,
                },
            );
            let rb1 = FlowBooks::of(&res.chamber);
            let rd = rb1.delta(&rb0);
            out.chamber_flows.push(ChamberFlow {
                assembly,
                axle: None,
                reservoir: true,
                nozzle_mol: rd.nozzle_mol,
                intake_mol: rd.intake_mol,
                leak_mol: rd.leak_mol,
                transfer_mol: nozzle_mol,
                pressure_pa: ro.pressure_pa,
                volume_m3: ro.volume_m3,
                drive_m: ro.drive_m,
                shaft_work_j: 0.0,
                bias_work_j: rd.bias_work_j,
                nozzle_work_j: rd.nozzle_work_j,
                leak_work_j: rd.leak_work_j,
                intake_work_j: ro.intake_work_j,
                stored_work_j: ro.stored_work_j,
                boundary_work_j: ro.boundary_work_j,
            });
        }
    }
}

/// Cumulative chamber books read at a step boundary (the delta is
/// the step's record; the chamber's own fields are the truth).
#[derive(Clone, Copy, Debug, Default)]
struct FlowBooks {
    nozzle_mol: f64,
    intake_mol: f64,
    leak_mol: f64,
    bias_work_j: f64,
    nozzle_work_j: f64,
    leak_work_j: f64,
}

impl FlowBooks {
    fn of(c: &Chamber) -> Self {
        Self {
            nozzle_mol: c.nozzle_out_mol,
            intake_mol: c.intake_mol,
            leak_mol: c.leak_out_mol,
            bias_work_j: c.bias_work_j,
            nozzle_work_j: c.nozzle_work_j,
            leak_work_j: c.leak_work_j,
        }
    }
    fn delta(&self, before: &Self) -> Self {
        Self {
            nozzle_mol: self.nozzle_mol - before.nozzle_mol,
            intake_mol: self.intake_mol - before.intake_mol,
            leak_mol: self.leak_mol - before.leak_mol,
            bias_work_j: self.bias_work_j - before.bias_work_j,
            nozzle_work_j: self.nozzle_work_j - before.nozzle_work_j,
            leak_work_j: self.leak_work_j - before.leak_work_j,
        }
    }
}

/// Per-assembly tick-start site (island index, drivetrain coord)
/// and initial load torque at rest travel, for the solver's
/// fixed-point rounds.
pub(super) fn asm_sites(
    chambers: &[ShaftChamber],
    islands: &[super::topology::Island],
    dt: f64,
) -> (Vec<Option<(usize, f64)>>, Vec<f64>) {
    let mut sites = Vec::with_capacity(chambers.len());
    let mut taus = Vec::with_capacity(chambers.len());
    for ch in chambers {
        let site = islands.iter().enumerate().find_map(|(ii, isl)| {
            isl.axle_node
                .get(&ch.axle)
                .map(|&node| (ii, isl.drivetrain.coord(node)))
        });
        taus.push(match site {
            Some((_, th)) => ch.trial_torque(dt, th, 0.0),
            None => 0.0,
        });
        sites.push(site);
    }
    (sites, taus)
}

impl super::solver::MechWorld {
    /// Register a shaft chamber assembly on an existing axle: the
    /// stated build (chamber geometry, crank-rocker layout, board
    /// bias, downstream gauge pressure, ambient pressure). Refused
    /// (returns `None`) when the axle is absent or the rod cannot
    /// assemble over a full turn. Runtime assembly: like the
    /// step-5 server registrations it is rebuilt by the provider,
    /// never persisted — the chamber state derives from the build.
    pub fn mount_shaft_chamber(
        &mut self,
        axle: MechId,
        geom: ChamberGeom,
        crank: CrankBoardGeom,
        bias_n: f64,
        downstream_gauge_pa: f64,
        ambient_pressure_pa: f64,
    ) -> Option<u32> {
        let theta0 = self.parts.get(&axle)?.angle;
        if !bias_n.is_finite()
            || !downstream_gauge_pa.is_finite()
            || !(ambient_pressure_pa > 0.0)
            || !crank.assembled(geom.grip_lever_m)
        {
            return None;
        }
        let scale = if geom.board_length_m > 0.0 {
            geom.board_length_m
        } else {
            geom.grip_lever_m
        };
        let gap = crank.tip_gap(theta0, geom.grip_lever_m, scale)?;
        let id = self.shaft_chambers.len() as u32;
        self.shaft_chambers.push(ShaftChamber {
            axle,
            chamber: Chamber::new(geom, gap.max(0.0), ambient_pressure_pa),
            crank,
            bias_n,
            downstream_gauge_pa,
            ambient_pressure_pa,
            reservoir: None,
        });
        Some(id)
    }

    /// Add the series reservoir stage to a registered assembly: a
    /// second chamber under a stated weight bias (its board's load),
    /// fed by the pump chamber's nozzle book each step. One per
    /// assembly; `false` when the assembly is absent or already has
    /// its second stage.
    pub fn add_reservoir(
        &mut self,
        assembly: u32,
        geom: ChamberGeom,
        bias_n: f64,
        initial_drive_m: f64,
    ) -> bool {
        let Some(a) = self.shaft_chambers.get_mut(assembly as usize) else {
            return false;
        };
        if a.reservoir.is_some() || !bias_n.is_finite() || initial_drive_m < 0.0 {
            return false;
        }
        a.reservoir = Some(ReservoirStage {
            chamber: Chamber::new(geom, initial_drive_m, a.ambient_pressure_pa),
            bias_n,
        });
        true
    }
}

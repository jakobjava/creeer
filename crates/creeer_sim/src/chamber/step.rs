//! The chamber step (research 6.2/5.6): the capped grip spring, the board
//! force balance and the mole book solved together for the actual drive
//! coordinate, split out for the 400-line limit (the hearth/step pattern).

use super::{Chamber, ChamberDrive, ChamberOutput, M_AIR, MeasuredDrive};
use crate::hearth::orifice_flow_m3_s;
use creeer_materials::species::R;

impl Chamber {
    /// One analytic step (research 5.6: 60 Hz, trig-free): solve the
    /// drive's capped grip spring, the board force balance and the mole
    /// book together for the actual drive coordinate, so a blocked nozzle
    /// stalls the drive at its cap instead of minting pressure or volume.
    pub fn step(&mut self, dt: f64, drive: &ChamberDrive) -> ChamberOutput {
        assert!(dt > 0.0 && dt.is_finite() && drive.grip_force_cap_n >= 0.0);
        let g = &self.geom;
        let t = g.air_temperature_k;
        let rho = drive.ambient_pressure_pa * M_AIR / (R * t);
        let mol_per_m3 = drive.ambient_pressure_pa / (R * t);
        let r = g.drive_ratio;
        let (u_prev, n_prev) = (self.drive_m, self.moles);
        let p_prev_gauge = self.pressure_pa;
        // Grip force at the grip point (+opening) and the gauge pressure
        // the balance earns, both as functions of the new coordinate `u`.
        let grip = |u: f64| {
            let f = drive.grip_stiffness_n_per_m * (r * drive.target_drive_m - r * u)
                + drive.grip_damping_n_s_per_m
                    * (r * drive.target_velocity_m_s - r * (u - u_prev) / dt);
            f.clamp(-drive.grip_force_cap_n, drive.grip_force_cap_n)
        };
        let pressure = |u: f64| (-(r * grip(u) + drive.bias_n)) / g.volume_per_drive_m2;
        let flows = |p: f64| {
            let out = orifice_flow_m3_s(&g.nozzle, p - drive.downstream_gauge_pa, rho);
            // The inlet flap: contact/gravity fiction at rig level — it
            // admits air under suction and seals under pressure, with no
            // valve code of its own (research 6.1).
            let intake = if p < 0.0 {
                orifice_flow_m3_s(&g.inlet, -p, rho)
            } else {
                0.0
            };
            let leak = g.leak_conductance_m3_s_pa * p;
            (out, intake, leak)
        };
        // Mole residual: held air after minus before, less what the ports
        // booked this step. Monotone in `u` at tick dt; bisection (bounded,
        // deterministic, trig-free) brackets it.
        let residual = |u: f64| {
            let p = pressure(u);
            let n = (drive.ambient_pressure_pa + p) * g.volume_m3(u) / (R * t);
            let (out, intake, leak) = flows(p);
            n - n_prev - (intake - out - leak) * mol_per_m3 * dt
        };
        let mut lo = 0.0;
        let mut hi = (u_prev.max(drive.target_drive_m) * 1.5 + 0.01).max(1e-9);
        for _ in 0..8 {
            if residual(hi) >= 0.0 {
                break;
            }
            hi *= 2.0;
        }
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if residual(mid) >= 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let u = 0.5 * (lo + hi);
        let p = pressure(u);
        let f_grip = grip(u);
        let (out, intake, leak) = flows(p);
        self.drive_m = u;
        self.pressure_pa = p;
        self.grip_force_n = f_grip;
        self.moles = (drive.ambient_pressure_pa + p) * g.volume_m3(u) / (R * t);
        self.nozzle_out_mol += out * mol_per_m3 * dt;
        self.intake_mol += intake * mol_per_m3 * dt;
        self.leak_out_mol += leak * mol_per_m3 * dt;
        // Work books: generalized forces along the actual (booked finite-
        // difference) travel; pressure work through each port at the
        // step's pressure. Over a closed cycle the storage terms return
        // and hand work meets nozzle + leak work to solver tolerance.
        self.hand_work_j += (r * f_grip) * (u - u_prev);
        self.bias_work_j += drive.bias_n * (u - u_prev);
        self.nozzle_work_j += p * out * dt;
        self.leak_work_j += p * leak * dt;
        // Single-rectangle work books (see `ChamberOutput`): the mole
        // residual makes boundary = stored + flow works exact here too.
        let v_end = g.volume_m3(u);
        let v_prev = g.volume_m3(u_prev);
        ChamberOutput {
            drive_m: u,
            pressure_pa: p,
            grip_force_n: f_grip,
            nozzle_flow_m3_s: out,
            intake_flow_m3_s: intake,
            leak_flow_m3_s: leak,
            volume_m3: v_end,
            moles: self.moles,
            boundary_work_j: -p * (v_end - v_prev),
            intake_work_j: p * intake * dt,
            stored_work_j: (p / drive.ambient_pressure_pa) * (p * v_end - p_prev_gauge * v_prev),
        }
    }

    /// One step at a measured volume (the server coupling): the pose came
    /// from the physics (grips, joints, contacts — and last step's
    /// pressure reaction applied to the free board), so pressure solves
    /// the mole book alone at that volume: the air that was swept must
    /// have left through the ports or stayed as pressure. The grip force
    /// is booked, never used to mint: it enters only the work books,
    /// where the stall test reads it against the pressure-work books.
    pub fn step_at_volume(
        &mut self,
        dt: f64,
        volume_m3: f64,
        measured: &MeasuredDrive,
    ) -> ChamberOutput {
        assert!(dt > 0.0 && dt.is_finite() && volume_m3 >= 0.0);
        let g = &self.geom;
        let t = g.air_temperature_k;
        let amb = measured.ambient_pressure_pa;
        let rho = amb * M_AIR / (R * t);
        let mol_per_m3 = amb / (R * t);
        let u_prev = self.drive_m;
        let flows = |p: f64| {
            let out = orifice_flow_m3_s(&g.nozzle, p - measured.downstream_gauge_pa, rho);
            let intake = if p < 0.0 {
                orifice_flow_m3_s(&g.inlet, -p, rho)
            } else {
                0.0
            };
            let leak = g.leak_conductance_m3_s_pa * p;
            (out, intake, leak)
        };
        // Substep by relative volume change: at a near-dead volume the
        // one-tick mole residual is non-monotone in p (the explicit port
        // book outweighs the held-air slope), which minting-solver
        // brackets read as megapascal roots on a slammed board. Equal
        // booked substeps keep every root physical and the totals exact.
        let v_start = g.volume_m3(u_prev);
        let span = (volume_m3 - v_start).abs();
        let scale = v_start.max(volume_m3).max(g.dead_volume_m3);
        #[allow(clippy::cast_possible_truncation)]
        let n_sub = ((span / (0.2 * scale)).ceil() as usize).clamp(1, 64);
        let dt_sub = dt / n_sub as f64;
        let mut p = self.pressure_pa;
        // Booked-average flows (Σ flow·dt_sub / dt), matching the mole
        // books accumulated below — never the last substep's rates.
        let mut avg = (0.0, 0.0, 0.0);
        // Work books over the booked substeps (see `ChamberOutput`).
        let (mut boundary_j, mut intake_j, mut stored_j) = (0.0f64, 0.0f64, 0.0f64);
        let (mut p_prev_sub, mut v_prev_sub) = (self.pressure_pa, v_start);
        for i in 1..=n_sub {
            let v_i = v_start + (volume_m3 - v_start) * (i as f64 / n_sub as f64);
            let n_before = self.moles;
            let residual = |p: f64| {
                let n = (amb + p) * v_i / (R * t);
                let (out, intake, leak) = flows(p);
                n - n_before - (intake - out - leak) * mol_per_m3 * dt_sub
            };
            let (mut lo, mut hi) = (-0.5 * amb, amb);
            for _ in 0..6 {
                if residual(hi) >= 0.0 {
                    break;
                }
                hi *= 2.0;
            }
            for _ in 0..6 {
                if residual(lo) <= 0.0 {
                    break;
                }
                lo = -0.95 * amb + (lo + 0.95 * amb) * 0.5;
            }
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if residual(mid) >= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            p = 0.5 * (lo + hi);
            let f = flows(p);
            self.moles = (amb + p) * v_i / (R * t);
            self.nozzle_out_mol += f.0 * mol_per_m3 * dt_sub;
            self.intake_mol += f.1 * mol_per_m3 * dt_sub;
            self.leak_out_mol += f.2 * mol_per_m3 * dt_sub;
            self.nozzle_work_j += p * f.0 * dt_sub;
            self.leak_work_j += p * f.2 * dt_sub;
            avg.0 += f.0 * dt_sub;
            avg.1 += f.1 * dt_sub;
            avg.2 += f.2 * dt_sub;
            boundary_j += -p * (v_i - v_prev_sub);
            intake_j += p * f.1 * dt_sub;
            stored_j += (p / amb) * (p * v_i - p_prev_sub * v_prev_sub);
            p_prev_sub = p;
            v_prev_sub = v_i;
        }
        let (out, intake, leak) = (avg.0 / dt, avg.1 / dt, avg.2 / dt);
        let u = ((volume_m3 - g.dead_volume_m3) / g.volume_per_drive_m2).max(0.0);
        self.drive_m = u;
        self.pressure_pa = p;
        self.grip_force_n = measured.grip_force_n;
        self.hand_work_j += measured.hand_work_j;
        self.bias_work_j += measured.bias_n * (u - u_prev);
        ChamberOutput {
            drive_m: u,
            pressure_pa: p,
            grip_force_n: measured.grip_force_n,
            nozzle_flow_m3_s: out,
            intake_flow_m3_s: intake,
            leak_flow_m3_s: leak,
            volume_m3,
            moles: self.moles,
            boundary_work_j: boundary_j,
            intake_work_j: intake_j,
            stored_work_j: stored_j,
        }
    }

    /// Book moles transferred in from another chamber (step 6's
    /// series composition: a pump chamber's nozzle book feeding a
    /// reservoir volume). The moles enter before the next step's
    /// mole residual, so the receiving chamber's ports book out
    /// from the new inventory exactly as if they had flowed in.
    pub fn book_transfer_mol(&mut self, mol: f64) {
        assert!(mol.is_finite(), "a transfer book must be finite");
        self.moles += mol;
        self.transfer_in_mol += mol;
    }
}

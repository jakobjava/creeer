//! The chamber step (research 6.2/5.6): the capped grip spring, the board
//! force balance and the mole book solved together for the actual drive
//! coordinate, split out for the 400-line limit (the hearth/step pattern).

use super::{Chamber, ChamberDrive, ChamberOutput, M_AIR};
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
        ChamberOutput {
            drive_m: u,
            pressure_pa: p,
            grip_force_n: f_grip,
            nozzle_flow_m3_s: out,
            intake_flow_m3_s: intake,
            leak_flow_m3_s: leak,
            volume_m3: g.volume_m3(u),
            moles: self.moles,
        }
    }
}

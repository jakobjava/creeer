//! Gyroscopic update, rotating-frame fictitious torque, and dashpot damping for
//! [`TgsBody`] (split from `body.rs` for the file-length gate).

use super::{TgsBody, skew};
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Erin Catto's 1-step implicit gyroscopic update in body-local coordinates (GDC 2015):
/// unconditionally stable even for extreme aspect ratios (e.g. 1000:1 slender sticks).
pub(super) fn implicit_gyro(w_world: DVec3, rot: DQuat, inertia_local: DMat3, h: f64) -> DVec3 {
    let w = rot.conjugate() * w_world;
    let iw = inertia_local * w;
    let f = h * w.cross(iw);
    if f.length_squared() <= 1e-36 {
        return w_world;
    }
    let j = inertia_local + h * (skew(w) * inertia_local - skew(iw));
    if j.determinant().abs() <= 1e-24 {
        return w_world;
    }
    let w_new = w - j.inverse() * f;
    if w_new.is_finite() {
        rot * w_new
    } else {
        w_world
    }
}

/// Fictitious torque on a spinning body in a planet frame rotating at `spin` (`objective.rs`).
pub(super) fn frame_torque(w: DVec3, rot: DQuat, inertia_local: DMat3, spin: DVec3) -> DVec3 {
    if spin == DVec3::ZERO {
        return DVec3::ZERO;
    }
    let r = DMat3::from_quat(rot);
    let iw = r * inertia_local * r.transpose();
    -spin.cross(iw * (w + spin)) - w.cross(iw * spin) + iw * w.cross(spin)
}

impl TgsBody {
    pub(super) fn apply_dashpots(&mut self, h: f64) {
        for d in &self.dashpots {
            let dv = self.vel - d.velocity;
            let dw = self.ang - d.angular;
            let u = [dv.x, dv.y, dv.z, dw.x, dw.y, dw.z];
            let f: [f64; 6] = std::array::from_fn(|r| (0..6).map(|c| d.matrix[r][c] * u[c]).sum());
            if self.translates {
                let df = DVec3::new(f[0], f[1], f[2]);
                let diag = DVec3::new(d.matrix[0][0], d.matrix[1][1], d.matrix[2][2]);
                if self.has_added {
                    let inv_d = self.inv_diag();
                    let scale = DVec3::ONE / (DVec3::ONE + diag * (h * inv_d));
                    self.vel -= df * (h * inv_d) * scale;
                } else {
                    let scale = DVec3::ONE / (DVec3::ONE + diag * (h * self.inv_mass));
                    self.vel -= df * (h * self.inv_mass) * scale * self.free_t;
                }
            }
            if self.rotates {
                let dtq = DVec3::new(f[3], f[4], f[5]);
                let dw_imp = self.inv_inertia_world * (dtq * h);
                let diag = DVec3::new(d.matrix[3][3], d.matrix[4][4], d.matrix[5][5]);
                let inv_i_diag = DVec3::new(
                    self.inv_inertia_world.x_axis.x,
                    self.inv_inertia_world.y_axis.y,
                    self.inv_inertia_world.z_axis.z,
                );
                let scale = DVec3::ONE / (DVec3::ONE + diag * inv_i_diag * h);
                self.ang -= dw_imp * scale;
            }
        }
    }
}

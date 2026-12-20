//! Rigid-body state, inertia helpers, and symplectic integration for [`super`].

use crate::gravity::PlanetGravity;
use crate::structure::Dashpot;
use crate::world::Body;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Rigid body state inside a TGS group step.
pub(super) struct TgsBody {
    pub pos: DVec3,
    pub rot: DQuat,
    pub vel: DVec3,
    pub ang: DVec3,
    pub mass: f64,
    pub inv_mass: f64,
    pub has_added: bool,
    // These matrix predicates are shared by every impulse until the next inertia update.
    translates: bool,
    rotates: bool,
    /// `(m·I + M)⁻¹` masked by `free_t`: the inverse effective mass (dry plus added water).
    pub inv_mass_mat: DMat3,
    /// `(m·I + M)⁻¹` unmasked, for the momentum exchange with the added water.
    pub eff_inv: DMat3,
    pub added_momentum: DVec3,
    pub free_t: DVec3,
    pub free_r: DVec3,
    pub inertia_local: DMat3,
    pub inv_inertia_local: DMat3,
    pub inv_inertia_world: DMat3,
    pub gravity: DVec3,
    pub planet: Option<PlanetGravity>,
    pub load: DVec3,
    pub torque: DVec3,
    pub drag: f64,
    pub roll_lever: f64,
    pub dashpots: Vec<Dashpot>,
}

/// Cross-product skew matrix `[v]_x` such that `[v]_x * u = v.cross(u)`.
pub(super) fn skew(v: DVec3) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(0.0, v.z, -v.y),
        DVec3::new(-v.z, 0.0, v.x),
        DVec3::new(v.y, -v.x, 0.0),
    )
}

/// Exact 3x3 linear inverse-mass matrix at world lever arm `arm`: `inv_m * mask - [r]_x * I⁻¹ * [r]_x`.
pub(super) fn point_inv_mass_mat(b: &TgsBody, arm: DVec3) -> DMat3 {
    let mut k = b.inv_mass_mat;
    if b.inv_inertia_world != DMat3::ZERO {
        let rx = skew(arm);
        k -= rx * b.inv_inertia_world * rx;
    }
    k
}

/// Erin Catto's 1-step implicit gyroscopic update in body-local coordinates (GDC 2015):
/// unconditionally stable even for extreme aspect ratios (e.g. 1000:1 slender sticks).
fn implicit_gyro(w_world: DVec3, rot: DQuat, inertia_local: DMat3, h: f64) -> DVec3 {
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
fn frame_torque(w: DVec3, rot: DQuat, inertia_local: DMat3, spin: DVec3) -> DVec3 {
    if spin == DVec3::ZERO {
        return DVec3::ZERO;
    }
    let r = DMat3::from_quat(rot);
    let iw = r * inertia_local * r.transpose();
    -spin.cross(iw * (w + spin)) - w.cross(iw * spin) + iw * w.cross(spin)
}

impl TgsBody {
    pub fn from_body(body: &Body) -> Self {
        let s = &body.structure;
        let mass = s.mass[0];
        let free_t = s.free_translation[0];
        let free_r = s.free_rotation[0];
        // The water on node 0 (`structure/added.rs`): summed added mass and its momentum.
        let (added, added_momentum) = s
            .added_mass
            .iter()
            .filter(|a| a.node == 0)
            .fold((DMat3::ZERO, DVec3::ZERO), |(m, p), a| {
                (m + a.matrix, p + a.momentum)
            });
        let has_added = added != DMat3::ZERO;
        let inv_mass = if mass > 0.0 && free_t != DVec3::ZERO {
            1.0 / mass
        } else {
            0.0
        };
        // Dry bodies keep the exact diagonal inverse mass they always had; only a body
        // carrying added water takes the matrix `(m·I + M)⁻¹`.
        let eff_inv = if !has_added {
            DMat3::from_diagonal(DVec3::splat(inv_mass))
        } else if mass > 0.0 {
            let eff = DMat3::IDENTITY * mass + added;
            if eff.determinant().abs() > 1e-24 {
                eff.inverse()
            } else {
                DMat3::ZERO
            }
        } else {
            DMat3::ZERO
        };
        let mask = DMat3::from_diagonal(free_t);
        let inv_mass_mat = mask * eff_inv * mask;
        let inertia_local = s.inertia[0];
        let inv_inertia_local =
            if inertia_local.determinant().abs() > 1e-24 && free_r != DVec3::ZERO {
                inertia_local.inverse()
            } else {
                DMat3::ZERO
            };
        let mut b = Self {
            pos: s.position[0],
            rot: s.orientation[0].normalize(),
            vel: s.velocity[0],
            ang: s.angular_velocity[0],
            mass,
            inv_mass,
            has_added,
            translates: inv_mass_mat != DMat3::ZERO,
            rotates: false,
            inv_mass_mat,
            eff_inv,
            added_momentum,
            free_t,
            free_r,
            inertia_local,
            inv_inertia_local,
            inv_inertia_world: DMat3::ZERO,
            gravity: s.gravity,
            planet: s.planet.clone(),
            load: s.load[0],
            torque: s.torque[0],
            drag: s.drag[0],
            roll_lever: body.roll_lever.max(0.0),
            dashpots: s.dashpots.clone(),
        };
        b.update_inertia();
        b
    }

    /// Shares the body's momentum with the water it carries, once per outer step:
    /// `v := (m·v + P)/(m + M)`, the exchange the implicit path takes as its added-mass
    /// impulse (`structure/added.rs`). From here the body and its water move as one mass
    /// `m + M` under forces and contact impulses. A no-op without added mass, and none
    /// when the water already moves with the body (`P = M·v`).
    pub fn exchange_momentum(&mut self) {
        if !self.has_added
            || self.eff_inv == DMat3::ZERO
            || self.added_momentum == DVec3::ZERO && self.vel == DVec3::ZERO
        {
            return;
        }
        let shared = self.eff_inv * (self.vel * self.mass + self.added_momentum);
        // Only a real exchange: water already moving with the body leaves v unchanged
        // by construction, and still water at rest changes nothing either.
        if (shared - self.vel).length_squared() > 0.0 {
            self.vel = shared * self.free_t;
        }
    }

    pub fn update_inertia(&mut self) {
        if self.inv_inertia_local == DMat3::ZERO {
            self.inv_inertia_world = DMat3::ZERO;
            self.rotates = false;
            return;
        }
        let r = DMat3::from_quat(self.rot);
        let iw = r * self.inv_inertia_local * r.transpose();
        let m = self.free_r;
        self.inv_inertia_world = DMat3::from_cols(
            iw.x_axis * m * m.x,
            iw.y_axis * m * m.y,
            iw.z_axis * m * m.z,
        );
        self.rotates = self.inv_inertia_world != DMat3::ZERO;
    }

    #[inline]
    pub fn inertia_world(&self) -> DMat3 {
        let r = DMat3::from_quat(self.rot);
        r * self.inertia_local * r.transpose()
    }

    #[inline]
    pub fn point_vel(&self, arm: DVec3) -> DVec3 {
        self.vel + self.ang.cross(arm)
    }

    #[inline]
    pub fn inv_mass_along(&self, arm: DVec3, dir: DVec3) -> f64 {
        let lin = dir.dot(self.inv_mass_mat * dir);
        let r_x_d = arm.cross(dir);
        let ang = r_x_d.dot(self.inv_inertia_world * r_x_d);
        lin + ang
    }

    #[inline]
    pub fn apply_impulse(&mut self, imp: DVec3, arm: DVec3) {
        if self.translates {
            self.vel += self.inv_mass_mat * imp;
        }
        if self.rotates {
            self.ang += self.inv_inertia_world * arm.cross(imp);
        }
    }

    #[inline]
    pub fn apply_ang_impulse(&mut self, ang_imp: DVec3) {
        if self.rotates {
            self.ang += self.inv_inertia_world * ang_imp;
        }
    }

    #[inline]
    pub fn apply_pos_impulse(&mut self, imp: DVec3, arm: DVec3) {
        if self.translates {
            self.pos += self.inv_mass_mat * imp;
        }
        if self.rotates {
            let dtheta = self.inv_inertia_world * arm.cross(imp);
            if dtheta.length_squared() > 1e-30 {
                self.rot = (DQuat::from_scaled_axis(dtheta) * self.rot).normalize();
            }
        }
    }

    #[inline]
    pub fn apply_ang_pos_impulse(&mut self, ang_imp: DVec3) {
        if self.rotates {
            let dtheta = self.inv_inertia_world * ang_imp;
            if dtheta.length_squared() > 1e-30 {
                self.rot = (DQuat::from_scaled_axis(dtheta) * self.rot).normalize();
            }
        }
    }

    fn planet_spin(&self) -> DVec3 {
        self.planet.as_ref().map_or(DVec3::ZERO, |p| p.spin)
    }

    fn linear_accel(&self, pos: DVec3, vel: DVec3) -> DVec3 {
        let g = match &self.planet {
            Some(p) => p.acceleration(pos) - 2.0 * p.spin.cross(vel),
            None => self.gravity,
        };
        if self.has_added {
            // Gravity is a force on the dry mass; the water it carries is accelerated
            // with it: a = (m·g + F)/(m + M), through the masked effective inverse.
            self.inv_mass_mat * (g * self.mass + self.load)
        } else {
            (g + self.load * self.inv_mass) * self.free_t
        }
    }

    /// Rotates the body by `h` while preserving world angular momentum `L = I_world * w` to
    /// machine precision (and using `implicit_gyro` midpoint so 1000:1 slender sticks stay stable).
    fn rotate_pose(&mut self, h: f64) {
        if self.inv_inertia_world == DMat3::ZERO {
            return;
        }
        if self.free_r == DVec3::ONE {
            let l_world = self.inertia_world() * self.ang;
            let w_mid = implicit_gyro(self.ang, self.rot, self.inertia_local, 0.5 * h);
            let dtheta = w_mid * h;
            if dtheta.length_squared() > 1e-30 {
                self.rot = (DQuat::from_scaled_axis(dtheta) * self.rot).normalize();
            }
            self.update_inertia();
            self.ang = self.inv_inertia_world * l_world;
        } else {
            self.ang = implicit_gyro(self.ang, self.rot, self.inertia_local, h) * self.free_r;
            let dtheta = self.ang * (h * self.free_r);
            if dtheta.length_squared() > 1e-30 {
                self.rot = (DQuat::from_scaled_axis(dtheta) * self.rot).normalize();
            }
            self.update_inertia();
        }
    }

    /// 2nd-order symplectic Velocity Verlet + exact Coriolis & rotating-frame torque for free bodies.
    fn inv_diag(&self) -> DVec3 {
        DVec3::new(
            self.inv_mass_mat.x_axis.x,
            self.inv_mass_mat.y_axis.y,
            self.inv_mass_mat.z_axis.z,
        )
    }

    fn apply_drag(&mut self, h: f64) {
        if self.drag > 0.0 {
            let speed = self.vel.length();
            if self.has_added {
                self.vel /= DVec3::ONE + self.inv_diag() * (h * self.drag * speed);
            } else {
                self.vel /= 1.0 + h * self.drag * speed * self.inv_mass;
            }
        }
    }

    pub fn step_free(&mut self, h: f64) {
        let spin = self.planet_spin();
        if self.translates {
            let a0 = self.linear_accel(self.pos, self.vel);
            let v_half = self.vel + a0 * (0.5 * h);
            self.pos += v_half * (h * self.free_t);
            let v_pred = v_half + self.linear_accel(self.pos, v_half) * (0.5 * h);
            self.vel = v_half + self.linear_accel(self.pos, v_pred) * (0.5 * h);
            self.apply_drag(h);
        }
        if self.rotates {
            let t0 = self.torque + frame_torque(self.ang, self.rot, self.inertia_local, spin);
            self.ang += self.inv_inertia_world * (t0 * (0.5 * h));
            self.rotate_pose(h);
            let t1 = self.torque + frame_torque(self.ang, self.rot, self.inertia_local, spin);
            self.ang += self.inv_inertia_world * (t1 * (0.5 * h));
        }
        self.apply_dashpots(h);
    }

    pub fn integrate_forces(&mut self, h: f64) {
        let spin = self.planet_spin();
        if self.translates {
            self.vel += self.linear_accel(self.pos, self.vel) * h;
            self.apply_drag(h);
        }
        if self.rotates {
            let t = self.torque + frame_torque(self.ang, self.rot, self.inertia_local, spin);
            self.ang += self.inv_inertia_world * (t * h);
        }
        self.apply_dashpots(h);
    }

    fn apply_dashpots(&mut self, h: f64) {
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

    pub fn integrate_pose(&mut self, h: f64) {
        if self.translates {
            self.pos += self.vel * (h * self.free_t);
        }
        self.rotate_pose(h);
    }
}

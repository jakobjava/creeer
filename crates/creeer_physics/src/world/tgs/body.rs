//! Rigid-body state, inertia helpers, and symplectic integration for [`super`].

use crate::gravity::PlanetGravity;
use crate::structure::Dashpot;
use crate::world::Body;
use creeer_math::glam::{DMat3, DQuat, DVec3};

mod forces;
use forces::{frame_torque, implicit_gyro};

/// Rigid body state inside a TGS group step.
pub(super) struct TgsBody {
    // Hot velocity-sweep fields first (~152 bytes, < 3 cache lines).
    pub vel: DVec3,
    pub ang: DVec3,
    /// Diagonal of `inv_mass_mat`: exact for dry bodies (`!has_added`), avoiding a 3x3 mat-vec.
    inv_mass_diag: DVec3,
    // These matrix predicates are shared by every impulse until the next inertia update.
    translates: bool,
    rotates: bool,
    pub has_added: bool,
    pub inv_inertia_world: DMat3,
    pub pos: DVec3,
    pub rot: DQuat,
    /// `(m·I + M)⁻¹` masked by `free_t`: the inverse effective mass (dry plus added water).
    pub inv_mass_mat: DMat3,
    // Cold setup/integration fields below.
    pub mass: f64,
    pub inv_mass: f64,
    /// `(m·I + M)⁻¹` unmasked, for the momentum exchange with the added water.
    pub eff_inv: DMat3,
    pub added_momentum: DVec3,
    pub free_t: DVec3,
    pub free_r: DVec3,
    pub inertia_local: DMat3,
    pub inv_inertia_local: DMat3,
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
        let inv_mass_diag = DVec3::new(
            inv_mass_mat.x_axis.x,
            inv_mass_mat.y_axis.y,
            inv_mass_mat.z_axis.z,
        );
        let mut b = Self {
            vel: s.velocity[0],
            ang: s.angular_velocity[0],
            inv_mass_diag,
            translates: inv_mass_mat != DMat3::ZERO,
            rotates: false,
            has_added,
            inv_inertia_world: DMat3::ZERO,
            pos: s.position[0],
            rot: s.orientation[0].normalize(),
            inv_mass_mat,
            mass,
            inv_mass,
            eff_inv,
            added_momentum,
            free_t,
            free_r,
            inertia_local,
            inv_inertia_local,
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
            self.vel += if self.has_added {
                self.inv_mass_mat * imp
            } else {
                self.inv_mass_diag * imp
            };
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
            self.pos += if self.has_added {
                self.inv_mass_mat * imp
            } else {
                self.inv_mass_diag * imp
            };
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

    /// `inv_mass_mat`'s diagonal (kept for `apply_drag` and `apply_dashpots`).
    #[inline]
    fn inv_diag(&self) -> DVec3 {
        self.inv_mass_diag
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

    pub fn integrate_pose(&mut self, h: f64) {
        if self.translates {
            self.pos += self.vel * (h * self.free_t);
        }
        self.rotate_pose(h);
    }
}

//! 3-DOF rigid-body Winkler elastic-foundation load sharing for compound solids
//! (ADR-0046): distributes rigid contact support forces across all bonded pieces
//! that share the supporting surface under elastic beam deflection, conserving
//! both total force and centre-of-pressure torque using each piece's real
//! `MatterLaw::e_par` and geometry (no tree-only rules).

use super::winkler_math::{
    Spring, modal_kelvin_voigt_step, piece_extreme_vertex, solve_winkler_3dof, tabor_roll_lever,
};
use super::*;
use creeer_math::glam::DMat3;
use std::collections::BTreeMap;

/// As far as a branch bends with its load as a straight beam's (share of its length): its tip's
/// way, 0.302 of the length where the straight beam's is 0.333 (Bisshopp & Drucker 1945).
const BENDS: f64 = 0.3;

/// Active elastically-contacting bonded piece: `(pid, point_world, normal, fn, k, in_tgs)`.
pub(in crate::world) type ElasticContact = (EntityId, DVec3, DVec3, f64, f64, bool);

impl ServerWorld {
    /// How much more bonded piece `bond.branch` bends for being pressed along itself by `push`
    /// (N, root frame): `1 / (1 − N/N_E)`, Euler's load `N_E = π²·E·I/(4·L²)` that of a slender
    /// piece held at its base and free at its tip (Timoshenko & Gere 1961 §1.11, §2.1), `I` the
    /// mean section's as its matter tells it. Without end from Euler's load on: it folds.
    pub(in crate::world) fn bowed(
        &self,
        bond: &NodeBond,
        piece: &(EntityId, u32, f64, DVec3, DVec3, DVec3),
        push: DVec3,
    ) -> f64 {
        let along = (piece.3 - bond.stem_local).normalize_or_zero();
        let pressed = -push.dot(along);
        let Some(solid) = self.solids.bodies.get(&bond.branch) else {
            return 1.0;
        };
        let stiff = (self.workpiece_law_solid(solid)).and_then(|l| l.e_par);
        let Some(e) = stiff.filter(|e| pressed > 0.0 && e.is_finite() && *e > 0.0) else {
            return 1.0;
        };
        let tip = piece_extreme_vertex(&self.solids, bond.branch, piece.4, piece.5, -along);
        let long = (tip - bond.stem_local)
            .dot(along)
            .max(2.0 * bond.base_radius);
        let base = std::f64::consts::PI * bond.base_radius * bond.base_radius;
        let wood = (self.solids.piece_hulls.get(&bond.branch))
            .filter(|h| h.revision == solid.revision)
            .map_or_else(|| solid.mass_properties().0, |h| h.mass);
        let area = (wood / (solid.density * long)).min(base);
        let euler = std::f64::consts::PI * e * area * area / (16.0 * long * long);
        if pressed < euler {
            1.0 / (1.0 - pressed / euler)
        } else {
            f64::INFINITY
        }
    }

    /// Distributes bonded-piece support forces across a compound's bonded pieces
    /// by 3-DOF Winkler elastic-foundation equilibrium: solves for rigid-body
    /// elastic settlement `(Δ₀, g_u, g_v)` about the contacts' centre of
    /// pressure `x_cop` so `Σ k_j (Δ_j − h_j)_+ = F_tot` and
    /// `Σ k_j (Δ_j − h_j)_+ (x_j − x_cop)_⊥ = 0`. Returns per-piece `(force,
    /// moment about piece COM)` in world coordinates, active elastically-
    /// contacting bonded pieces, and `x_cop`.
    pub(in crate::world) fn distribute_elastic_supports(
        &self,
        root: EntityId,
        root_origin: DVec3,
        turn: DQuat,
        cache: &CompoundCache,
        bonded_supports: &[(EntityId, DVec3, DVec3, f64)],
    ) -> (
        BTreeMap<EntityId, (DVec3, DVec3)>,
        Vec<ElasticContact>,
        DVec3,
    ) {
        let mut loads: BTreeMap<EntityId, (DVec3, DVec3)> = BTreeMap::new();
        let mut elastic_contacts: Vec<ElasticContact> = Vec::new();
        let f_sum: DVec3 = bonded_supports.iter().map(|(_, _, n, f)| *n * *f).sum();
        let f_tot = f_sum.length();
        if f_tot <= 1e-9 {
            return (loads, elastic_contacts, DVec3::ZERO);
        }
        let n_world = f_sum / f_tot;
        let n_root = turn.conjugate() * n_world;
        let (t1, t2) = n_world.any_orthonormal_pair();
        let mut w_sum = 0.0;
        let mut cop_sum = DVec3::ZERO;
        for &(_, pt, n, f) in bonded_supports {
            let fn_i = (n * f).dot(n_world).max(0.0);
            w_sum += fn_i;
            cop_sum += pt * fn_i;
        }
        let x_cop = if w_sum > 1e-9 {
            cop_sum / w_sum
        } else {
            bonded_supports[0].1
        };
        let ground_gap = |world_pt: DVec3| -> Option<f64> {
            let g = self.world.ground.as_ref()?;
            let (d, grad) = g.density_gradient(world_pt);
            let gl = grad.length();
            Some(if gl > 1e-9 { (d / gl).min(d) } else { d })
        };
        let on_ground = self.world.ground.is_some()
            && bonded_supports
                .iter()
                .any(|(_, pt, _, _)| ground_gap(*pt).is_some_and(|gap| gap.abs() < 0.25));
        let contact_z = bonded_supports
            .iter()
            .map(|(_, pt, _, _)| (turn.conjugate() * (*pt - root_origin)).dot(n_root))
            .fold(f64::INFINITY, f64::min);
        let mut springs: Vec<Spring> = Vec::new();
        // Include the root solid's own hulls as stiff bearing springs at their
        // real surface clearance so slender appendages cannot deflect past the
        // rigid root solid when it bottoms out on the surface.
        if let Some(root_solid) = self.solids.bodies.get(&root)
            && let Some(root_law) = self.workpiece_law_solid(root_solid)
            && let Some(e_root) = root_law
                .e_perp
                .or(root_law.e_par)
                .filter(|e| e.is_finite() && *e > 0.0)
            && let Some(root_hulls) = self.solids.piece_hulls.get(&root)
        {
            let com_world = root_origin + turn * cache.pieces[0].3;
            for h in &root_hulls.hulls {
                let Some(&v_min) = h
                    .vertices()
                    .iter()
                    .min_by(|a, b| a.dot(n_root).total_cmp(&b.dot(n_root)))
                else {
                    continue;
                };
                let at_world = root_origin + turn * v_min;
                let gap = if on_ground {
                    match ground_gap(at_world) {
                        Some(g) => g.max(0.0),
                        None => continue,
                    }
                } else {
                    let dh = v_min.dot(n_root) - contact_z;
                    if dh < -0.05 {
                        continue;
                    }
                    dh.max(0.0)
                };
                let (lo, hi) = h.vertices().iter().fold(
                    (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                    |(lo, hi), &v| (lo.min(v), hi.max(v)),
                );
                let char_r = (0.5 * (hi - lo).min_element()).max(0.01);
                let rel = at_world - x_cop;
                springs.push(Spring {
                    pid: root,
                    h: gap,
                    delta_y: 0.0,
                    k: e_root * char_r,
                    long: f64::INFINITY,
                    u: rel.dot(t1),
                    v: rel.dot(t2),
                    at_world,
                    com_world,
                });
            }
        }
        for bond in self.solids.bonds.iter().filter(|b| b.stem == root) {
            if bond.base_radius <= 0.0 || !bond.base_radius.is_finite() {
                continue;
            }
            let Some(solid) = self.solids.bodies.get(&bond.branch) else {
                continue;
            };
            let Some(e_par) = self
                .workpiece_law_solid(solid)
                .and_then(|l| l.e_par)
                .filter(|e| e.is_finite() && *e > 0.0)
            else {
                continue;
            };
            let Some(piece) = cache.pieces.iter().find(|p| p.0 == bond.branch) else {
                continue;
            };
            let v_min = piece_extreme_vertex(&self.solids, bond.branch, piece.4, piece.5, n_root);
            let d = v_min - bond.stem_local;
            let com_span = (piece.3 - bond.stem_local).length();
            if d.dot(n_root) >= -2.0 * bond.base_radius || d.length() < 0.5 * com_span {
                continue;
            }
            let at_world = root_origin + turn * v_min;
            let gap = if on_ground {
                match ground_gap(at_world) {
                    Some(g) => g.max(0.0),
                    None => continue,
                }
            } else {
                let dh = v_min.dot(n_root) - contact_z;
                if dh < -0.05 {
                    continue;
                }
                dh.max(0.0)
            };
            let d_len = d.length().max(com_span).max(2.0 * bond.base_radius);
            let a_base = std::f64::consts::PI * bond.base_radius * bond.base_radius;
            let wood_mass = self
                .solids
                .piece_hulls
                .get(&bond.branch)
                .filter(|h| h.revision == solid.revision)
                .map_or_else(|| solid.mass_properties().0, |h| h.mass);
            let a_eff = if solid.density > 0.0 && wood_mass > 0.0 {
                (wood_mass / (solid.density * d_len)).min(a_base)
            } else {
                a_base
            };
            let i_eff = a_eff * a_eff / (4.0 * std::f64::consts::PI);
            let c_bend = d_len * d_len * d_len / (3.0 * e_par * i_eff).max(1e-18);
            let c_ax = d_len / (e_par * a_eff).max(1e-18);
            let k = 1.0 / (c_bend + c_ax).max(1e-12);
            let taper = (a_eff / a_base).clamp(0.1, 1.0);
            let delta_y = if bond.break_stress.is_finite() {
                (bond.break_stress * d_len * d_len / (3.0 * taper * e_par * bond.base_radius))
                    .min(d_len)
            } else {
                0.0
            };
            let rel = at_world - x_cop;
            springs.push(Spring {
                pid: bond.branch,
                h: gap,
                delta_y,
                k,
                long: d_len,
                u: rel.dot(t1),
                v: rel.dot(t2),
                at_world,
                com_world: root_origin + turn * piece.3,
            });
        }
        let a = (!springs.is_empty()).then(|| solve_winkler_3dof(&springs, root, f_tot));
        // (Where those it lies on would have to bend further than they do before the others bear
        // their part, there is no sharing: they carry what lies on them, and break under it.)
        let a = a.filter(|a| {
            (springs.iter()).all(|s| a.x + a.y * s.u + a.z * s.v - s.h <= BENDS * s.long)
        });
        let Some(a) = a else {
            for &(pid, pt, n, f) in bonded_supports {
                let force = n * f;
                let com = cache
                    .pieces
                    .iter()
                    .find(|p| p.0 == pid)
                    .map_or(cache.centre_root, |p| root_origin + turn * p.3);
                let e = loads.entry(pid).or_insert((DVec3::ZERO, DVec3::ZERO));
                e.0 += force;
                e.1 += (pt - com).cross(force);
            }
            return (loads, elastic_contacts, x_cop);
        };
        let mut raw_sum = 0.0;
        let mut active: Vec<(&Spring, f64)> = Vec::new();
        for s in &springs {
            let defl = a.x + a.y * s.u + a.z * s.v - s.h;
            if defl > 0.0 {
                let f = s.k * defl;
                raw_sum += f;
                active.push((s, f));
            }
        }
        if raw_sum <= 1e-12 {
            return (loads, elastic_contacts, x_cop);
        }
        let scale = f_tot / raw_sum;
        for (s, f) in active {
            let fn_i = f * scale;
            if s.pid == root {
                continue;
            }
            let force = n_world * fn_i;
            let e = loads.entry(s.pid).or_insert((DVec3::ZERO, DVec3::ZERO));
            e.0 += force;
            e.1 += (s.at_world - s.com_world).cross(force);
            if on_ground && s.h <= s.delta_y {
                let in_tgs = bonded_supports.iter().any(|(pid, _, _, _)| *pid == s.pid);
                elastic_contacts.push((s.pid, s.at_world, n_world, fn_i, s.k, in_tgs));
            }
        }
        (loads, elastic_contacts, x_cop)
    }

    /// Applies 6-DOF modal Kelvin-Voigt foundation damping (derived from pack
    /// restitution `e` and piece stiffness `k`), Tabor hysteretic rolling
    /// resistance (`roll_lever` fed to TGS + fresh-contact COP brake), and
    /// projected dry Coulomb friction (`μ` from pack data) on elastically-
    /// contacting bonded pieces. Strictly dissipative (`ΔK ≤ 0`), zero at rest.
    pub(in crate::world) fn apply_elastic_bed_friction(
        &mut self,
        idx: usize,
        cache: &CompoundCache,
        elastic_contacts: &[ElasticContact],
        f_tot: f64,
    ) {
        if elastic_contacts.is_empty() {
            self.world.bodies[idx].roll_lever = 0.0;
            return;
        }
        let mu = (self.world.bodies[idx].friction * self.world.static_friction)
            .max(0.0)
            .sqrt();
        let e_rest = self.world.bodies[idx]
            .restitution
            .min(self.world.static_restitution)
            .clamp(0.0, 1.0);
        let (roll_lever, bed_cop) = tabor_roll_lever(elastic_contacts, e_rest);
        self.world.bodies[idx].roll_lever = roll_lever;
        let zeta = if e_rest <= 1e-6 {
            1.0
        } else if e_rest >= 1.0 - 1e-9 {
            0.0
        } else {
            let ln_e = -creeer_math::det::ln(e_rest);
            ln_e / (std::f64::consts::PI * std::f64::consts::PI + ln_e * ln_e).sqrt()
        };
        let s = &mut self.world.bodies[idx].structure;
        let m = cache.total_mass;
        if m <= 0.0 || !m.is_finite() {
            return;
        }
        let inv_m = 1.0 / m;
        let r_mat = DMat3::from_quat(s.orientation[0]);
        let i_world = r_mat * cache.inertia_root * r_mat.transpose();
        if i_world.determinant().abs() < 1e-24 {
            return;
        }
        let inv_i = i_world.inverse();
        let pos = s.position[0];
        let (mut vel, mut spin) = (s.velocity[0], s.angular_velocity[0]);
        // 1. Exact modal implicit Kelvin-Voigt normal foundation damping.
        if zeta > 0.0 {
            (vel, spin) =
                modal_kelvin_voigt_step(m, i_world, pos, vel, spin, zeta, elastic_contacts);
        }
        // 2. Tabor hysteretic rolling brake about the elastic-foundation COP
        //    (catches fresh-contact rolling where TGS warm-seed `jn_seed` is
        //    zero; at rest TGS holds static equilibrium via `body.roll_lever`).
        if roll_lever > 0.0
            && f_tot > 1e-9
            && let Some(cop) = bed_cop
        {
            let n_world = elastic_contacts[0].2;
            let r_arm = pos - cop;
            let i_pivot = i_world
                + (DMat3::IDENTITY * r_arm.length_squared()
                    - DMat3::from_cols(r_arm * r_arm.x, r_arm * r_arm.y, r_arm * r_arm.z))
                    * m;
            if i_pivot.determinant().abs() > 1e-24 {
                let inv_ip = i_pivot.inverse();
                let l_cop = i_world * spin + r_arm.cross(vel * m);
                let w_eff = inv_ip * l_cop;
                let w_perp = w_eff - n_world * w_eff.dot(n_world);
                let w_mag = w_perp.length();
                if w_mag > 1e-9 {
                    let u_hat = w_perp / w_mag;
                    let inv_i_u = u_hat.dot(inv_ip * u_hat);
                    if inv_i_u > 1e-18 {
                        let j_roll = (w_mag / inv_i_u).min(roll_lever * f_tot * DT);
                        let dw = -(inv_ip * (u_hat * j_roll));
                        spin += dw;
                        vel += dw.cross(r_arm);
                    }
                }
            }
        }
        // 3. Projected dry Coulomb tangential friction on non-TGS bed pieces.
        if mu > 0.0 {
            for &(_, at_world, n_world, fn_i, _, in_tgs) in elastic_contacts {
                if in_tgs {
                    continue;
                }
                let arm = at_world - pos;
                let v_pt = vel + spin.cross(arm);
                let v_tan = v_pt - n_world * v_pt.dot(n_world);
                let speed = v_tan.length();
                if speed <= 1e-9 {
                    continue;
                }
                let t_hat = v_tan / speed;
                let rxt = arm.cross(t_hat);
                let inv_eff = inv_m + rxt.dot(inv_i * rxt);
                if inv_eff <= 1e-18 {
                    continue;
                }
                let j_t = (speed / inv_eff).min(mu * fn_i * DT);
                vel -= t_hat * (j_t * inv_m);
                spin -= inv_i * (rxt * j_t);
            }
        }
        s.velocity[0] = vel;
        s.angular_velocity[0] = spin;
    }
}

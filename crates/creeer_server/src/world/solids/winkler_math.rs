//! Pure numerical routines for 3-DOF Winkler elastic foundations and modal
//! Kelvin-Voigt foundation damping (`solids/winkler.rs`).

use super::*;
use creeer_math::glam::DMat3;

/// One candidate spring in a compound solid's elastic foundation.
pub(super) struct Spring {
    pub(super) pid: EntityId,
    pub(super) h: f64,
    pub(super) delta_y: f64,
    pub(super) k: f64,
    /// How long the piece is (m).
    pub(super) long: f64,
    pub(super) u: f64,
    pub(super) v: f64,
    pub(super) at_world: DVec3,
    pub(super) com_world: DVec3,
}

/// Unilateral inelastic elastic-bed rolling lever `0.5 * (1 - e²) * a` and
/// foundation centre of pressure, where `a = 2 √λ_min` is the transverse
/// semi-axis of an elliptical footprint matching the active Winkler
/// foundation's 2D force-weighted covariance.
pub(super) fn tabor_roll_lever(
    elastic_contacts: &[(EntityId, DVec3, DVec3, f64, f64, bool)],
    e_rest: f64,
) -> (f64, Option<DVec3>) {
    let hyst = 0.5 * (1.0 - e_rest * e_rest);
    if hyst <= 0.0 || elastic_contacts.is_empty() {
        return (0.0, None);
    }
    let n_world = elastic_contacts[0].2;
    let (t1, t2) = n_world.any_orthonormal_pair();
    let mut fn_sum = 0.0;
    let mut cop_sum = DVec3::ZERO;
    for &(_, at_world, _, fn_i, _, _) in elastic_contacts {
        fn_sum += fn_i;
        cop_sum += at_world * fn_i;
    }
    if fn_sum <= 1e-9 {
        return (0.0, None);
    }
    let cop = cop_sum / fn_sum;
    let (mut cxx, mut cxy, mut cyy) = (0.0, 0.0, 0.0);
    for &(_, at_world, _, fn_i, _, _) in elastic_contacts {
        let w = fn_i / fn_sum;
        let rel = at_world - cop;
        let (u, v) = (rel.dot(t1), rel.dot(t2));
        cxx += w * u * u;
        cxy += w * u * v;
        cyy += w * v * v;
    }
    let tr = cxx + cyy;
    let disc = ((cxx - cyy) * (cxx - cyy) + 4.0 * cxy * cxy).sqrt();
    let lam_min = (0.5 * (tr - disc)).max(0.0);
    (hyst * 2.0 * lam_min.sqrt(), Some(cop))
}

/// Exact 6-DOF modal implicit Kelvin-Voigt foundation damping over active
/// elastic-bed springs: assembles `K = Σ k_i J_i J_i^T`, mass-normalises
/// `K_tilde = M^{-1/2} K M^{-1/2}`, and damps each eigenmode `k` by
/// `1 / (1 + 2 ζ √λ_k Δt)` with `ζ(e)` from pack restitution. Subdivision-
/// invariant, order-independent, and provably dissipative (`ΔK ≤ 0`).
pub(super) fn modal_kelvin_voigt_step(
    m: f64,
    i_world: DMat3,
    pos: DVec3,
    vel: DVec3,
    spin: DVec3,
    zeta: f64,
    elastic_contacts: &[(EntityId, DVec3, DVec3, f64, f64, bool)],
) -> (DVec3, DVec3) {
    let mut k6 = [[0.0_f64; 6]; 6];
    let mut any_n = false;
    for &(_, at_world, n_world, _, k_i, _) in elastic_contacts {
        if k_i <= 0.0 {
            continue;
        }
        let rxn = (at_world - pos).cross(n_world);
        let j = [n_world.x, n_world.y, n_world.z, rxn.x, rxn.y, rxn.z];
        for r in 0..6 {
            for c in 0..6 {
                k6[r][c] += k_i * j[r] * j[c];
            }
        }
        any_n = true;
    }
    if !any_n {
        return (vel, spin);
    }
    let (m_half, m_inv_half) = mass_sqrt_blocks(m, i_world);
    let mut tmp = [[0.0_f64; 6]; 6];
    for r in 0..6 {
        for c in 0..6 {
            let mut s_val = 0.0;
            for p in 0..6 {
                s_val += k6[r][p] * m_inv_half[p][c];
            }
            tmp[r][c] = s_val;
        }
    }
    let mut k_tilde = [[0.0_f64; 6]; 6];
    for r in 0..6 {
        for c in 0..6 {
            let mut s_val = 0.0;
            for p in 0..6 {
                s_val += m_inv_half[r][p] * tmp[p][c];
            }
            k_tilde[r][c] = s_val;
        }
    }
    let (evals, evecs) = jacobi_sym6(k_tilde);
    let u_in = [vel.x, vel.y, vel.z, spin.x, spin.y, spin.z];
    let mut u_tilde = [0.0_f64; 6];
    for r in 0..6 {
        for c in 0..6 {
            u_tilde[r] += m_half[r][c] * u_in[c];
        }
    }
    let mut u_tilde_out = [0.0_f64; 6];
    for mode in 0..6 {
        let lam = evals[mode].max(0.0);
        let mut proj = 0.0;
        for r in 0..6 {
            proj += evecs[r][mode] * u_tilde[r];
        }
        let damped = proj / (1.0 + 2.0 * zeta * lam.sqrt() * DT);
        for r in 0..6 {
            u_tilde_out[r] += evecs[r][mode] * damped;
        }
    }
    let mut u_out = [0.0_f64; 6];
    for r in 0..6 {
        for c in 0..6 {
            u_out[r] += m_inv_half[r][c] * u_tilde_out[c];
        }
    }
    (
        DVec3::new(u_out[0], u_out[1], u_out[2]),
        DVec3::new(u_out[3], u_out[4], u_out[5]),
    )
}

/// Block-diagonal `M^{1/2}` and `M^{-1/2}` for rigid body mass `m` and inertia `i_world`.
fn mass_sqrt_blocks(m: f64, i_world: DMat3) -> ([[f64; 6]; 6], [[f64; 6]; 6]) {
    let mut half = [[0.0_f64; 6]; 6];
    let mut inv_half = [[0.0_f64; 6]; 6];
    let sm = m.sqrt();
    let ism = 1.0 / sm;
    for k in 0..3 {
        half[k][k] = sm;
        inv_half[k][k] = ism;
    }
    let mut i6 = [[0.0_f64; 6]; 6];
    let cols = [i_world.x_axis, i_world.y_axis, i_world.z_axis];
    for c in 0..3 {
        i6[c][c] = 1.0;
        i6[3][3 + c] = cols[c].x;
        i6[4][3 + c] = cols[c].y;
        i6[5][3 + c] = cols[c].z;
    }
    let (evals, evecs) = jacobi_sym6(i6);
    for mode in 0..6 {
        let lam = evals[mode].max(1e-18);
        let sl = lam.sqrt();
        let isl = 1.0 / sl;
        for r in 3..6 {
            for c in 3..6 {
                half[r][c] += sl * evecs[r][mode] * evecs[c][mode];
                inv_half[r][c] += isl * evecs[r][mode] * evecs[c][mode];
            }
        }
    }
    (half, inv_half)
}

/// Symmetric 6×6 Jacobi eigensolver: returns `(eigenvalues, eigenvectors_as_columns)`.
fn jacobi_sym6(mut a: [[f64; 6]; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
    let mut v = [[0.0_f64; 6]; 6];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..36 {
        let (mut p, mut q, mut best) = (0, 1, 0.0_f64);
        for (i, row) in a.iter().enumerate() {
            for (j, &val) in row.iter().enumerate().skip(i + 1) {
                let mag = val.abs();
                if mag > best {
                    best = mag;
                    p = i;
                    q = j;
                }
            }
        }
        if best <= 1e-15 {
            break;
        }
        let tau = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        let (app, aqq, apq) = (a[p][p], a[q][q], a[p][q]);
        a[p][p] = app - t * apq;
        a[q][q] = aqq + t * apq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        for r in 0..6 {
            if r != p && r != q {
                let (arp, arq) = (a[r][p], a[r][q]);
                a[r][p] = c * arp - s * arq;
                a[p][r] = a[r][p];
                a[r][q] = s * arp + c * arq;
                a[q][r] = a[r][q];
            }
            let (vrp, vrq) = (v[r][p], v[r][q]);
            v[r][p] = c * vrp - s * vrq;
            v[r][q] = s * vrp + c * vrq;
        }
    }
    let evals = [a[0][0], a[1][1], a[2][2], a[3][3], a[4][4], a[5][5]];
    (evals, v)
}

/// Solves the strictly convex 3-DOF Winkler elastic foundation problem
/// `min_{a} [ 0.5 Σ k_j (a·φ_j − h_j)_+² − F_tot a.x + 0.5 reg (a.y² + a.z²) ]`
/// with `φ_j = (1, u_j, v_j)`, seeded from the exact 1D uniform-sink solution.
pub(super) fn solve_winkler_3dof(springs: &[Spring], root: EntityId, f_tot: f64) -> DVec3 {
    let mut order: Vec<usize> = (0..springs.len()).collect();
    order.sort_by(|&i, &j| springs[i].h.total_cmp(&springs[j].h));
    let (mut sum_k, mut sum_kh, mut delta0) = (0.0, 0.0, 0.0);
    for (idx, &si) in order.iter().enumerate() {
        let s = &springs[si];
        sum_k += s.k;
        sum_kh += s.k * s.h;
        let next_h = order
            .get(idx + 1)
            .map_or(f64::INFINITY, |&nj| springs[nj].h);
        let trial = (f_tot + sum_kh) / sum_k;
        if trial <= next_h {
            delta0 = trial;
            break;
        }
    }
    let flex_k: f64 = springs.iter().filter(|s| s.pid != root).map(|s| s.k).sum();
    let reg = 1e-4 * if flex_k > 0.0 { flex_k } else { sum_k.max(1.0) };
    let energy = |a: DVec3| -> f64 {
        let mut e = -f_tot * a.x + 0.5 * reg * (a.y * a.y + a.z * a.z);
        for s in springs {
            let d = a.x + a.y * s.u + a.z * s.v - s.h;
            if d > 0.0 {
                e += 0.5 * s.k * d * d;
            }
        }
        e
    };
    let mut a = DVec3::new(delta0, 0.0, 0.0);
    let mut cur_e = energy(a);
    for _ in 0..12 {
        let mut grad = DVec3::new(-f_tot, reg * a.y, reg * a.z);
        let mut h_mat = DMat3::from_diagonal(DVec3::new(1e-12, reg, reg));
        for s in springs {
            let d = a.x + a.y * s.u + a.z * s.v - s.h;
            if d > 0.0 {
                let phi = DVec3::new(1.0, s.u, s.v);
                grad += phi * (s.k * d);
                h_mat += DMat3::from_cols(
                    phi * (s.k * phi.x),
                    phi * (s.k * phi.y),
                    phi * (s.k * phi.z),
                );
            }
        }
        if grad.length() <= 1e-6 * f_tot {
            break;
        }
        let det = h_mat.determinant();
        if !det.is_finite() || det.abs() < 1e-24 {
            break;
        }
        let step = -(h_mat.inverse() * grad);
        let mut alpha = 1.0;
        let mut moved = false;
        for _ in 0..10 {
            let cand = a + step * alpha;
            let cand_e = energy(cand);
            if cand_e < cur_e {
                a = cand;
                cur_e = cand_e;
                moved = true;
                break;
            }
            alpha *= 0.5;
        }
        if !moved || (step * alpha).length() < 1e-10 {
            break;
        }
    }
    a
}

/// Extreme vertex of piece `pid` in root coordinates minimizing `v · dir`
/// (its lowest point toward a supporting surface with inward normal `dir`),
/// using the cached root-frame hulls when available and the piece AABB otherwise.
pub(super) fn piece_extreme_vertex(
    solids: &Solids,
    pid: EntityId,
    lo: DVec3,
    hi: DVec3,
    dir: DVec3,
) -> DVec3 {
    if let Some(cached) = solids.piece_hulls.get(&pid) {
        let mut best_v = None;
        let mut best_d = f64::INFINITY;
        for h in &cached.hulls {
            for &v in h.vertices() {
                let d = v.dot(dir);
                if d < best_d {
                    best_d = d;
                    best_v = Some(v);
                }
            }
        }
        if let Some(v) = best_v {
            return v;
        }
    }
    DVec3::new(
        if dir.x >= 0.0 { lo.x } else { hi.x },
        if dir.y >= 0.0 { lo.y } else { hi.y },
        if dir.z >= 0.0 { lo.z } else { hi.z },
    )
}

//! Rigid bodies resting on structures, solved jointly with them via a Schur complement
//! `[I + G·D, G·C; Cᵀ, A_r]·[u; z_r] = [Eᵀ·A_s⁻¹·r_s; r_r]` (F5, G2P).
//!
//! When a group has at most [`MOST_RIGID`] rigid bodies and [`MOST`] contacting structure nodes,
//! `A_r` includes the rigid-to-rigid off-diagonal couplings so entire rigid piles on structures
//! converge in Newton steps rather than uncoupled block-Jacobi iterations.

use super::group::{Coupling, Member};
use super::rigid_system::RigidSystem;
use creeer_math::glam::{DMat3, DVec3};

/// Most structure joints in contact with rigid bodies solved this way.
const MOST: usize = 48;
/// Most rigid bodies included jointly with structures (with rigid-to-rigid couplings in `A_r`).
const MOST_RIGID: usize = 32;

/// The rigid bodies of a group resting on its structures, solved jointly with them.
pub(super) struct Coupled {
    rigid: Vec<usize>,
    joints: Vec<(usize, usize)>,
    all_rigid: bool,
    cross: Vec<(usize, usize, [[f64; 6]; 3])>,
    change: Vec<DMat3>,
    columns: Vec<[Vec<DVec3>; 3]>,
    lu: Vec<f64>,
    pivots: Vec<usize>,
}

type DenseParts = (
    Vec<(usize, usize, [[f64; 6]; 3])>,
    Vec<DMat3>,
    Vec<f64>,
    Vec<usize>,
);

fn touching(
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    rigid: &[Option<[[f64; 6]; 6]>],
    system: Option<&RigidSystem>,
) -> (bool, Vec<(usize, usize)>, Vec<usize>) {
    let structure = |m: usize| rigid[m].is_none() && !members[m].0.elements.is_empty();
    let all_rigid = rigid.iter().filter(|r| r.is_some()).count() <= MOST_RIGID;
    let taken =
        |m: usize| rigid[m].is_some() && (all_rigid || !system.is_some_and(|j| j.contains(m)));
    let (mut joints, mut bodies) = (Vec::new(), Vec::new());
    for ((ma, na), (mb, nb), _) in coupling.rigid_coupling() {
        if structure(ma) && taken(mb) && nb == 0 {
            joints.push((ma, na));
            bodies.push(mb);
        } else if structure(mb) && taken(ma) && na == 0 {
            joints.push((mb, nb));
            bodies.push(ma);
        }
    }
    joints.sort_unstable();
    joints.dedup();
    (all_rigid, joints, bodies)
}

impl Coupled {
    /// Structure joints (member, node) coupled to rigid bodies (none past [`MOST`]).
    pub(super) fn joints(
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<[[f64; 6]; 6]>],
        system: Option<&RigidSystem>,
    ) -> Vec<(usize, usize)> {
        let (_, mut joints, _) = touching(members, coupling, rigid, system);
        if joints.len() > MOST {
            joints.clear();
        }
        joints
    }

    /// Joint Schur solve of the group's rigid bodies and structures, or `None` if ineligible.
    pub(super) fn new(
        members: &mut [Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<[[f64; 6]; 6]>],
        system: Option<&RigidSystem>,
    ) -> Option<Self> {
        let (all_rigid, joints, touching_bodies) = touching(members, coupling, rigid, system);
        let mut bodies: Vec<usize> = if all_rigid && !joints.is_empty() {
            (0..members.len()).filter(|&m| rigid[m].is_some()).collect()
        } else {
            touching_bodies
        };
        bodies.sort_unstable();
        bodies.dedup();
        if bodies.is_empty() || joints.is_empty() || joints.len() > MOST {
            return None;
        }
        let columns: Vec<[Vec<DVec3>; 3]> = joints
            .iter()
            .map(|&(s, node)| {
                let (st, v) = &mut members[s];
                v.unit_columns(st, node)
            })
            .collect();
        let (cross, change, lu, pivots) = assemble(
            members, coupling, rigid, &bodies, &joints, &columns, all_rigid,
        )?;
        Some(Self {
            rigid: bodies,
            joints,
            all_rigid,
            cross,
            change,
            columns,
            lu,
            pivots,
        })
    }

    /// Re-assembles and factors the dense Schur system using updated contact stiffnesses while
    /// reusing the structure's fixed `A_s⁻¹·E` columns (`self.columns`).
    pub(super) fn refill(
        &mut self,
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<[[f64; 6]; 6]>],
    ) -> bool {
        let Some((cross, change, lu, pivots)) = assemble(
            members,
            coupling,
            rigid,
            &self.rigid,
            &self.joints,
            &self.columns,
            self.all_rigid,
        ) else {
            return false;
        };
        (self.cross, self.change, self.lu, self.pivots) = (cross, change, lu, pivots);
        true
    }

    /// Whether group member `m` is solved here.
    pub(super) fn contains(&self, m: usize) -> bool {
        self.rigid.binary_search(&m).is_ok()
    }

    /// The coupled bodies' parts of `all` before preconditioning.
    pub(super) fn residuals(&self, all: &[DVec3], offsets: &[usize]) -> Vec<[f64; 6]> {
        self.rigid
            .iter()
            .map(|&m| {
                let (t, r) = (all[offsets[m]], all[offsets[m] + 1]);
                [t.x, t.y, t.z, r.x, r.y, r.z]
            })
            .collect()
    }

    /// Applies the Schur solve to `all` (structures already preconditioned with `A_s⁻¹·r_s`).
    pub(super) fn solve(&self, all: &mut [DVec3], residuals: &[[f64; 6]], offsets: &[usize]) {
        let nj = 3 * self.joints.len();
        let mut rhs: Vec<f64> = self
            .joints
            .iter()
            .flat_map(|&(s, node)| {
                let y = all[offsets[s] + node];
                [y.x, y.y, y.z]
            })
            .collect();
        rhs.extend(residuals.iter().flatten());
        let x = substitute(&self.lu, &self.pivots, rhs);
        let mut w: Vec<DVec3> = self
            .change
            .iter()
            .enumerate()
            .map(|(j, d)| *d * DVec3::new(x[3 * j], x[3 * j + 1], x[3 * j + 2]))
            .collect();
        for &(j, body, c) in &self.cross {
            let z = &x[nj + 6 * body..nj + 6 * body + 6];
            for q in 0..3 {
                w[j][q] += (0..6).map(|col| c[q][col] * z[col]).sum::<f64>();
            }
        }
        for (j, &(s, _)) in self.joints.iter().enumerate() {
            for (k, column) in self.columns[j].iter().enumerate() {
                let weight = w[j][k];
                if weight == 0.0 {
                    continue;
                }
                for (a, c) in all[offsets[s]..offsets[s] + column.len()]
                    .iter_mut()
                    .zip(column)
                {
                    *a -= *c * weight;
                }
            }
        }
        for (b, &m) in self.rigid.iter().enumerate() {
            let k = nj + 6 * b;
            all[offsets[m]] = DVec3::new(x[k], x[k + 1], x[k + 2]);
            all[offsets[m] + 1] = DVec3::new(x[k + 3], x[k + 4], x[k + 5]);
        }
    }
}

fn free(members: &[Member<'_>], m: usize, n: usize, k: usize) -> f64 {
    let s = &members[m].0;
    if k < 3 {
        s.free_translation[n][k]
    } else {
        s.free_rotation[n][k - 3]
    }
}

fn assemble(
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    rigid: &[Option<[[f64; 6]; 6]>],
    bodies: &[usize],
    joints: &[(usize, usize)],
    columns: &[[Vec<DVec3>; 3]],
    all_rigid: bool,
) -> Option<DenseParts> {
    let b2 = members[0].1.work.beta * members[0].1.work.beta;
    let couplings = coupling.rigid_coupling();
    let mut cross: Vec<(usize, usize, [[f64; 6]; 3])> = Vec::new();
    let mut rigid_cross: Vec<(usize, usize, [[f64; 6]; 6])> = Vec::new();
    let add_sr = |cross: &mut Vec<(usize, usize, [[f64; 6]; 3])>,
                  (s, node, r, block): (usize, usize, usize, [[f64; 6]; 6])| {
        let (Ok(j), Ok(b)) = (joints.binary_search(&(s, node)), bodies.binary_search(&r)) else {
            return;
        };
        let scaled: [[f64; 6]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|k| {
                block[i][k] * b2 * free(members, s, node, i) * free(members, r, 0, k)
            })
        });
        match cross.iter_mut().find(|c| c.0 == j && c.1 == b) {
            Some(c) => {
                for (row, add) in c.2.iter_mut().zip(scaled) {
                    for (x, a) in row.iter_mut().zip(add) {
                        *x += a;
                    }
                }
            }
            None => cross.push((j, b, scaled)),
        }
    };
    for &((ma, na), (mb, nb), m6) in &couplings {
        let sa = rigid[ma].is_none() && !members[ma].0.elements.is_empty();
        let sb = rigid[mb].is_none() && !members[mb].0.elements.is_empty();
        if sa && nb == 0 {
            add_sr(&mut cross, (ma, na, mb, m6));
        } else if sb && na == 0 {
            let t = std::array::from_fn(|i| std::array::from_fn(|j| m6[j][i]));
            add_sr(&mut cross, (mb, nb, ma, t));
        } else if all_rigid
            && ma != mb
            && na == 0
            && nb == 0
            && let (Ok(a), Ok(b)) = (bodies.binary_search(&ma), bodies.binary_search(&mb))
        {
            let scaled = std::array::from_fn(|i| {
                std::array::from_fn(|k| {
                    m6[i][k] * b2 * free(members, ma, 0, i) * free(members, mb, 0, k)
                })
            });
            rigid_cross.push((a, b, scaled));
        }
    }
    let change: Vec<DMat3> = joints
        .iter()
        .map(|&(s, node)| {
            let now: DMat3 = coupling
                .node_stiffness(s)
                .iter()
                .filter(|b| b.0 == node)
                .map(|b| b.1)
                .sum();
            let (st, v) = &members[s];
            let then: DMat3 = v
                .contact_blocks
                .iter()
                .filter(|b| b.0 == node)
                .map(|b| b.1)
                .sum();
            let (turn, factored) = (v.turns[node], v.beta() * v.beta());
            let p = DMat3::from_diagonal(st.block_mask(node));
            p * (now * b2 - turn * then * turn.transpose() * factored) * p
        })
        .collect();
    let matrix = dense(
        joints,
        &cross,
        &change,
        columns,
        bodies,
        rigid,
        &rigid_cross,
    );
    let (lu, pivots) = factor(matrix, 3 * joints.len() + 6 * bodies.len())?;
    Some((cross, change, lu, pivots))
}

fn dense(
    joints: &[(usize, usize)],
    cross: &[(usize, usize, [[f64; 6]; 3])],
    change: &[DMat3],
    columns: &[[Vec<DVec3>; 3]],
    bodies: &[usize],
    rigid: &[Option<[[f64; 6]; 6]>],
    rigid_cross: &[(usize, usize, [[f64; 6]; 6])],
) -> Vec<f64> {
    let g = |a: usize, k: usize, b: usize, l: usize| -> f64 {
        if joints[a].0 == joints[b].0 {
            columns[b][l][joints[a].1][k]
        } else {
            0.0
        }
    };
    let nj = 3 * joints.len();
    let size = nj + 6 * bodies.len();
    let mut m = vec![0.0; size * size];
    for a in 0..joints.len() {
        for k in 0..3 {
            let row = 3 * a + k;
            m[row * size + row] += 1.0;
            for (b, d) in change.iter().enumerate() {
                for l in 0..3 {
                    let gd: f64 = (0..3).map(|q| g(a, k, b, q) * d.col(l)[q]).sum();
                    m[row * size + 3 * b + l] += gd;
                }
            }
            for &(j, body, c) in cross {
                for col in 0..6 {
                    let gc: f64 = (0..3).map(|q| g(a, k, j, q) * c[q][col]).sum();
                    m[row * size + nj + 6 * body + col] += gc;
                }
            }
        }
    }
    for &(j, body, c) in cross {
        for col in 0..6 {
            for (q, row) in c.iter().enumerate() {
                m[(nj + 6 * body + col) * size + 3 * j + q] += row[col];
            }
        }
    }
    for (b, &r) in bodies.iter().enumerate() {
        for (i, row) in rigid[r].expect("rigid").iter().enumerate() {
            for (k, &v) in row.iter().enumerate() {
                m[(nj + 6 * b + i) * size + nj + 6 * b + k] += v;
            }
        }
    }
    for &(a, b, block) in rigid_cross {
        for (i, row) in block.iter().enumerate() {
            for (k, &v) in row.iter().enumerate() {
                m[(nj + 6 * a + i) * size + nj + 6 * b + k] += v;
                m[(nj + 6 * b + k) * size + nj + 6 * a + i] += v;
            }
        }
    }
    m
}

fn factor(mut a: Vec<f64>, n: usize) -> Option<(Vec<f64>, Vec<usize>)> {
    let mut pivots: Vec<usize> = (0..n).collect();
    for j in 0..n {
        let p = (j..n).max_by(|&x, &y| a[x * n + j].abs().total_cmp(&a[y * n + j].abs()))?;
        let d = a[p * n + j];
        if !d.is_finite() || d.abs() <= 0.0 {
            return None;
        }
        if p != j {
            (0..n).for_each(|k| a.swap(p * n + k, j * n + k));
            pivots.swap(p, j);
        }
        for i in j + 1..n {
            let f = a[i * n + j] / d;
            a[i * n + j] = f;
            if f != 0.0 {
                (j + 1..n).for_each(|k| a[i * n + k] -= f * a[j * n + k]);
            }
        }
    }
    Some((a, pivots))
}

fn substitute(lu: &[f64], pivots: &[usize], b: Vec<f64>) -> Vec<f64> {
    let n = pivots.len();
    let mut x: Vec<f64> = pivots.iter().map(|&p| b[p]).collect();
    for i in 0..n {
        x[i] -= (0..i).map(|k| lu[i * n + k] * x[k]).sum::<f64>();
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n).map(|k| lu[i * n + k] * x[k]).sum();
        x[i] = (x[i] - sum) / lu[i * n + i];
    }
    x
}

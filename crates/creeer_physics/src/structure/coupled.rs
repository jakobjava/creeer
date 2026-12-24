//! Rigid bodies resting on structures, solved jointly with them via a Schur complement
//! `[I + G·D, G·C; Cᵀ, A_r]·[u; z_r] = [Eᵀ·A_s⁻¹·r_s; r_r]` (F5, G2P).
//!
//! u are the touched nodes' moves *and turns*, D what the coupling adds to them beyond what the
//! structure's own factor holds: all of it, so that each push of a loose body is in the matrix on
//! both sides. (Until ADR-0131 the nodes only moved, and a face pressing on one was in C and A_r
//! but not in D: a board lying on a bench had 97 % of its search steps cut below a fifth.)
//!
//! When a group has at most [`MOST_RIGID`] rigid bodies and [`MOST`] contacting structure nodes,
//! `A_r` includes the rigid-to-rigid off-diagonal couplings so entire rigid piles on structures
//! converge in Newton steps rather than uncoupled block-Jacobi iterations.

use super::dense::{factor, substitute};
use super::group::{Coupling, Member};
use super::rigid_system::RigidSystem;
use creeer_math::glam::{DMat3, DVec3};

/// Most structure joints in contact with rigid bodies solved this way.
const MOST: usize = 48;
/// Most rigid bodies included jointly with structures (with rigid-to-rigid couplings in `A_r`).
const MOST_RIGID: usize = 32;

type Block = [[f64; 6]; 6];

/// The rigid bodies of a group resting on its structures, solved jointly with them. Its unknowns:
/// six for each joint, then six for each body.
pub(super) struct Coupled {
    rigid: Vec<usize>,
    joints: Vec<(usize, usize)>,
    all_rigid: bool,
    /// A_s⁻¹ at each joint's moves and turns, and of that the joints' own part (G, row major).
    columns: Vec<[[Vec<DVec3>; 3]; 2]>,
    g: Vec<f64>,
    now: Assembled,
}

/// What changes with the contacts' stiffness.
struct Assembled {
    /// D and C: each block's joint, and its first unknown.
    blocks: Vec<(usize, usize, Block)>,
    lu: Vec<f64>,
    pivots: Vec<usize>,
}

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

/// Adds `add` to the block at (`row`, `column`), made if it is not there.
fn into(blocks: &mut Vec<(usize, usize, Block)>, row: usize, column: usize, add: &Block) {
    if let Some(b) = blocks.iter_mut().find(|b| (b.0, b.1) == (row, column)) {
        for (x, a) in b.2.iter_mut().flatten().zip(add.iter().flatten()) {
            *x += a;
        }
    } else {
        blocks.push((row, column, *add));
    }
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
        rigid: &[Option<Block>],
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
        let columns: Vec<[[Vec<DVec3>; 3]; 2]> = joints
            .iter()
            .map(|&(s, node)| {
                let (st, v) = &mut members[s];
                let n = st.node_count();
                [v.unit_columns(st, node), v.unit_columns(st, n + node)]
            })
            .collect();
        let size = 6 * joints.len();
        let mut g = vec![0.0; size * size];
        for (a, &(s, node)) in joints.iter().enumerate() {
            let n = members[s].0.node_count();
            for (b, _) in joints.iter().enumerate().filter(|(_, j)| j.0 == s) {
                for (k, l) in (0..6).flat_map(|k| (0..6).map(move |l| (k, l))) {
                    let block = node + (k / 3) * n;
                    g[(6 * a + k) * size + 6 * b + l] = columns[b][l / 3][l % 3][block][k % 3];
                }
            }
        }
        let mut new = Self {
            rigid: bodies,
            joints,
            all_rigid,
            columns,
            g,
            now: Assembled {
                blocks: Vec::new(),
                lu: Vec::new(),
                pivots: Vec::new(),
            },
        };
        new.refill(members, coupling, rigid).then_some(new)
    }

    /// Re-assembles and factors the dense Schur system using updated contact stiffnesses while
    /// reusing the structure's fixed `A_s⁻¹·E` columns (`self.columns`).
    pub(super) fn refill(
        &mut self,
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<Block>],
    ) -> bool {
        let Some(now) = self.assemble(members, coupling, rigid) else {
            return false;
        };
        self.now = now;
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
        let nj = 6 * self.joints.len();
        // (Each member's blocks: its nodes' moves, then their turns.)
        let turns = |j: usize| self.columns[j][0][0].len() / 2;
        let mut rhs: Vec<f64> = Vec::with_capacity(nj + 6 * self.rigid.len());
        for (j, &(s, node)) in self.joints.iter().enumerate() {
            let (y, t) = (all[offsets[s] + node], all[offsets[s] + turns(j) + node]);
            rhs.extend([y.x, y.y, y.z, t.x, t.y, t.z]);
        }
        rhs.extend(residuals.iter().flatten());
        let x = substitute(&self.now.lu, &self.now.pivots, rhs);
        let mut w = vec![[0.0; 6]; self.joints.len()];
        for (j, first, block) in &self.now.blocks {
            for (w, row) in w[*j].iter_mut().zip(block) {
                *w += row
                    .iter()
                    .zip(&x[*first..])
                    .map(|(b, x)| b * x)
                    .sum::<f64>();
            }
        }
        for (j, &(s, _)) in self.joints.iter().enumerate() {
            for (column, weight) in self.columns[j].iter().flatten().zip(w[j]) {
                if weight == 0.0 {
                    continue;
                }
                let part = &mut all[offsets[s]..offsets[s] + column.len()];
                for (a, c) in part.iter_mut().zip(column) {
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

    /// The blocks D and C and the bodies' own, put together and factored.
    fn assemble(
        &self,
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<Block>],
    ) -> Option<Assembled> {
        let b2 = members[0].1.work.beta * members[0].1.work.beta;
        let nj = 6 * self.joints.len();
        let joint = |n: (usize, usize)| self.joints.binary_search(&n).ok();
        let body = |m: usize| self.rigid.binary_search(&m).ok();
        // (Fixed axes neither push nor are pushed.)
        let scaled = |(ma, na): (usize, usize), (mb, nb): (usize, usize), b: &Block| -> Block {
            std::array::from_fn(|i| {
                let row = b2 * free(members, ma, na, i);
                std::array::from_fn(|k| b[i][k] * row * free(members, mb, nb, k))
            })
        };
        let mut blocks: Vec<(usize, usize, Block)> = Vec::new();
        let mut between: Vec<(usize, usize, Block)> = Vec::new();
        for (a, b, m6) in &coupling.structure_stiffness(&self.joints) {
            if let (Some(i), Some(j)) = (joint(*a), joint(*b)) {
                into(&mut blocks, i, 6 * j, &scaled(*a, *b, m6));
            }
        }
        for (i, held) in self.held(members).into_iter().enumerate() {
            into(&mut blocks, i, 6 * i, &held);
        }
        for (a, b, m6) in &coupling.rigid_coupling() {
            let structure = |m: usize| rigid[m].is_none() && !members[m].0.elements.is_empty();
            if structure(a.0) && b.1 == 0 {
                if let (Some(j), Some(r)) = (joint(*a), body(b.0)) {
                    into(&mut blocks, j, nj + 6 * r, &scaled(*a, *b, m6));
                }
            } else if structure(b.0) && a.1 == 0 {
                if let (Some(j), Some(r)) = (joint(*b), body(a.0)) {
                    let t = std::array::from_fn(|i| std::array::from_fn(|j| m6[j][i]));
                    into(&mut blocks, j, nj + 6 * r, &scaled(*b, *a, &t));
                }
            } else if self.all_rigid
                && a.0 != b.0
                && a.1 == 0
                && b.1 == 0
                && let (Some(i), Some(j)) = (body(a.0), body(b.0))
            {
                between.push((i, j, scaled(*a, *b, m6)));
            }
        }
        let matrix = self.dense(&blocks, rigid, &between);
        let (lu, pivots) = factor(matrix, nj + 6 * self.rigid.len())?;
        Some(Assembled { blocks, lu, pivots })
    }

    /// Less what each joint's node holds of contacts in its structure's own factor already, as
    /// that has turned since.
    fn held(&self, members: &[Member<'_>]) -> Vec<Block> {
        let less = |&(s, node): &(usize, usize)| {
            let (st, v) = &members[s];
            let mut m6 = [[0.0; 6]; 6];
            for half in 0..2 {
                let block = node + half * st.node_count();
                let at = |list: &[(usize, DMat3)]| -> DMat3 {
                    list.iter().filter(|b| b.0 == block).map(|b| b.1).sum()
                };
                // (Air and water are in the factor alone: they stay.)
                let then = at(&v.contact_blocks) - at(&v.air_blocks);
                let (turn, p) = (v.turns[node], DMat3::from_diagonal(st.block_mask(block)));
                let then = p * (turn * then * turn.transpose()) * p * (v.beta() * v.beta());
                for (r, c) in (0..3).flat_map(|r| (0..3).map(move |c| (r, c))) {
                    m6[3 * half + r][3 * half + c] = -then.col(c)[r];
                }
            }
            m6
        };
        self.joints.iter().map(less).collect()
    }

    /// `[I + G·D, G·C; Cᵀ, A_r]`, row major.
    fn dense(
        &self,
        blocks: &[(usize, usize, Block)],
        rigid: &[Option<Block>],
        between: &[(usize, usize, Block)],
    ) -> Vec<f64> {
        let nj = 6 * self.joints.len();
        let size = nj + 6 * self.rigid.len();
        let mut m = vec![0.0; size * size];
        for row in 0..nj {
            let (g, m) = (&self.g[row * nj..][..nj], &mut m[row * size..][..size]);
            m[row] += 1.0;
            for (joint, first, block) in blocks {
                for (g, b) in g[6 * joint..].iter().zip(block) {
                    if *g != 0.0 {
                        for (x, b) in m[*first..].iter_mut().zip(b) {
                            *x += g * b;
                        }
                    }
                }
            }
        }
        let mut add = |row: usize, column: usize, block: &Block, turned: bool| {
            for (i, k) in (0..6).flat_map(|i| (0..6).map(move |k| (i, k))) {
                let (r, c) = if turned { (k, i) } else { (i, k) };
                m[(row + r) * size + column + c] += block[i][k];
            }
        };
        for (joint, first, block) in blocks.iter().filter(|b| b.1 >= nj) {
            add(*first, 6 * joint, block, true);
        }
        for (b, &r) in self.rigid.iter().enumerate() {
            let own = rigid[r].as_ref().expect("rigid");
            add(nj + 6 * b, nj + 6 * b, own, false);
        }
        for (a, b, block) in between {
            add(nj + 6 * a, nj + 6 * b, block, false);
            add(nj + 6 * b, nj + 6 * a, block, true);
        }
        m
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

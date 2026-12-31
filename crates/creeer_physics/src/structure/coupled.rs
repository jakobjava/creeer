//! Rigid bodies resting on structures, solved jointly with them via a Schur complement
//! `[A_r, Cᵀ; C, G⁻¹ + D]·[z_r; u] = [r_r; G⁻¹·Eᵀ·A_s⁻¹·r_s]`, G = Eᵀ·A_s⁻¹·E (F5, G2P): symmetric,
//! and mostly empty (as `[I + G·D, G·C; Cᵀ, A_r]` it was neither, until ADR-0135).
//!
//! u are the touched nodes' moves *and turns*, D what the coupling adds to them beyond what the
//! structure's own factor holds: all of it, so that each push of a loose body is in the matrix on
//! both sides. (Until ADR-0131 the nodes only moved, and a face pressing on one was in C and A_r
//! but not in D: a board lying on a bench had 97 % of its search steps cut below a fifth.)
//!
//! When a group has at most [`MOST_RIGID`] rigid bodies and [`MOST`] contacting structure nodes,
//! `A_r` includes the rigid-to-rigid off-diagonal couplings so entire rigid piles on structures
//! converge in Newton steps rather than uncoupled block-Jacobi iterations.

use super::blocks::{Block, Blocks, invert, times, turned};
use super::group::{Coupling, Member, NodeCoupling};
use super::rigid_system::RigidSystem;
use creeer_math::glam::{DMat3, DVec3};

/// Most structure joints in contact with rigid bodies solved this way.
const MOST: usize = 48;
/// Most rigid bodies included jointly with structures (with rigid-to-rigid couplings in `A_r`).
const MOST_RIGID: usize = 32;

/// The rigid bodies of a group resting on its structures, solved jointly with them. Its unknowns:
/// six for each body, then six for each joint.
pub(super) struct Coupled {
    rigid: Vec<usize>,
    joints: Vec<(usize, usize)>,
    all_rigid: bool,
    /// (Eᵀ·A_s⁻¹·E)⁻¹: what the structures alone set against their joints' moves and turns.
    stiff: Vec<(usize, usize, Block)>,
    /// The same in the matrix, less what the structures' own factors hold of the contacts already:
    /// what stays as it is from round to round.
    base: Blocks,
    /// The whole matrix, factored: what changes with the contacts' stiffness.
    now: Blocks,
}

/// Whether all rigid bodies are taken, and the structures' joints and the bodies pressed together
/// in `cross` (`Coupling::rigid_coupling`).
fn touching(
    members: &[Member<'_>],
    cross: &[NodeCoupling],
    rigid: &[Option<[[f64; 6]; 6]>],
    system: Option<&RigidSystem>,
) -> (bool, Vec<(usize, usize)>, Vec<usize>) {
    let structure = |m: usize| rigid[m].is_none() && !members[m].0.elements.is_empty();
    let all_rigid = Coupled::has_all(rigid);
    let taken =
        |m: usize| rigid[m].is_some() && (all_rigid || !system.is_some_and(|j| j.contains(m)));
    let (mut joints, mut bodies) = (Vec::new(), Vec::new());
    for &((ma, na), (mb, nb), m6) in cross {
        // (A lifted contact joins nothing: where it closes in the search, `refill` takes it in.)
        if m6.iter().flatten().all(|v| *v == 0.0) {
            continue;
        }
        if structure(ma) && structure(mb) {
            joints.extend([(ma, na), (mb, nb)]);
        } else if structure(ma) && taken(mb) && nb == 0 {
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

/// What the structures set against moves and turns of these joints, all others free: the inverse of
/// how the joints answer pushes (each structure's own; `ImplicitSolver::response`).
fn against(
    members: &[Member<'_>],
    joints: &[(usize, usize)],
) -> Option<Vec<(usize, usize, Block)>> {
    let mut stiff = Vec::new();
    let mut first = 0;
    for own in joints.chunk_by(|a, b| a.0 == b.0) {
        let (s, v) = &members[own[0].0];
        let n = s.node_count();
        let at = |a: usize, b: usize| a * (a + 1) / 2 + b;
        let mut g: Vec<Block> = vec![[[0.0; 6]; 6]; at(own.len(), 0)];
        // (Each joint's moves, then its turns.)
        let blocks: Vec<usize> = own.iter().flat_map(|j| [j.1, n + j.1]).collect();
        for (b, &pushed) in blocks.iter().enumerate() {
            let from = b / 2;
            for (a, block) in (2 * from..).zip(v.response(&blocks[2 * from..], pushed)) {
                let to = &mut g[at(a / 2, from)];
                for (k, l) in (0..3).flat_map(|k| (0..3).map(move |l| (k, l))) {
                    to[3 * (a % 2) + k][3 * (b % 2) + l] = block.col(l)[k];
                }
            }
        }
        // (A fixed axis answers nothing: alone in its row, it stays where it is.)
        for (a, &(m, node)) in own.iter().enumerate() {
            for k in (0..6).filter(|&k| free(members, m, node, k) == 0.0) {
                g[at(a, a)][k][k] = 1.0;
            }
        }
        if !invert(&mut g, own.len()) {
            return None;
        }
        let places = (0..own.len()).flat_map(|a| (0..=a).map(move |b| (first + a, first + b)));
        stiff.extend(places.zip(g).map(|((a, b), block)| (a, b, block)));
        first += own.len();
    }
    Some(stiff)
}

impl Coupled {
    /// Whether it takes all loose bodies, those that touch no structure too.
    pub(super) fn has_all(rigid: &[Option<Block>]) -> bool {
        rigid.iter().flatten().count() <= MOST_RIGID
    }

    /// Structure joints (member, node) coupled to rigid bodies (none past [`MOST`]).
    pub(super) fn joints(
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<[[f64; 6]; 6]>],
        system: Option<&RigidSystem>,
    ) -> Vec<(usize, usize)> {
        let (_, mut joints, _) = touching(members, &coupling.rigid_coupling(), rigid, system);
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
        let cross = coupling.rigid_coupling();
        let (all_rigid, joints, bodies) = touching(members, &cross, rigid, system);
        Self::of(
            members,
            (coupling, &cross),
            rigid,
            (all_rigid, joints, bodies),
        )
    }

    /// The joint solve of these `joints` and the bodies touching them, or all.
    fn of(
        members: &mut [Member<'_>],
        (coupling, cross): (&dyn Coupling, &[NodeCoupling]),
        rigid: &[Option<Block>],
        (all_rigid, joints, touching_bodies): (bool, Vec<(usize, usize)>, Vec<usize>),
    ) -> Option<Self> {
        let mut bodies: Vec<usize> = if all_rigid && !joints.is_empty() {
            (0..members.len()).filter(|&m| rigid[m].is_some()).collect()
        } else {
            touching_bodies
        };
        bodies.sort_unstable();
        bodies.dedup();
        if joints.is_empty() || joints.len() > MOST {
            return None;
        }
        for (m, (s, v)) in members.iter_mut().enumerate() {
            let own = joints.iter().filter(|j| j.0 == m).map(|j| j.1);
            v.solve_units(own.flat_map(|node| [node, s.node_count() + node]));
        }
        let mut new = Self {
            stiff: against(members, &joints)?,
            rigid: bodies,
            joints,
            all_rigid,
            base: Blocks::default(),
            now: Blocks::default(),
        };
        new.base = new.lasting(members);
        new.now = new.assemble(members, (coupling, cross), rigid, true)?;
        Some(new)
    }

    /// Re-assembles and factors the dense Schur system using updated contact stiffnesses while
    /// reusing the structure's fixed response between the joints (`self.g`), with the joints that
    /// have come into contact since.
    pub(super) fn refill(
        &mut self,
        members: &mut [Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<Block>],
    ) -> bool {
        let cross = coupling.rigid_coupling();
        if self.all_rigid {
            let (_, mut joints, _) = touching(members, &cross, rigid, None);
            if joints.iter().any(|j| self.joints.binary_search(j).is_err()) {
                joints.extend(&self.joints);
                joints.sort_unstable();
                joints.dedup();
                let all = (true, joints, Vec::new());
                let new = Self::of(members, (coupling, &cross), rigid, all);
                return new.map(|new| *self = new).is_some();
            }
        }
        self.made(self.assemble(members, (coupling, &cross), rigid, true))
    }

    /// The same without what the pushes add as the bodies turn (`Coupling::bending`), the one part
    /// that is often not positive.
    pub(super) fn unbent(
        &mut self,
        members: &[Member<'_>],
        coupling: &dyn Coupling,
        rigid: &[Option<Block>],
    ) -> bool {
        let cross = coupling.rigid_coupling();
        self.made(self.assemble(members, (coupling, &cross), rigid, false))
    }

    fn made(&mut self, now: Option<Blocks>) -> bool {
        now.map(|now| self.now = now).is_some()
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
    pub(super) fn solve(
        &self,
        members: &mut [Member<'_>],
        all: &mut [DVec3],
        residuals: &[[f64; 6]],
        offsets: &[usize],
    ) {
        let mut x = residuals.to_vec();
        // The structures' own answers at the joints, as the pushes that make them there.
        let mut moved: Vec<[f64; 6]> = Vec::with_capacity(self.joints.len());
        for &(s, node) in &self.joints {
            let at = offsets[s] + node;
            let (y, t) = (all[at], all[at + members[s].0.node_count()]);
            moved.push([y.x, y.y, y.z, t.x, t.y, t.z]);
        }
        x.extend(self.against(&moved));
        self.now.solve(&mut x);
        // What pushes the joints on from there to where the solve has them.
        for (from, to) in moved.iter_mut().zip(&x[self.rigid.len()..]) {
            from.iter_mut().zip(to).for_each(|(from, to)| *from -= to);
        }
        let w = self.against(&moved);
        // Each structure less its answer to these pushes on its joints.
        for (m, (s, v)) in members.iter_mut().enumerate() {
            if self.joints.iter().all(|j| j.0 != m) {
                continue;
            }
            let n = s.node_count();
            let mut push = vec![DVec3::ZERO; 2 * n];
            for (&(_, node), w) in self.joints.iter().zip(&w).filter(|(j, _)| j.0 == m) {
                push[node] = DVec3::new(w[0], w[1], w[2]);
                push[n + node] = DVec3::new(w[3], w[4], w[5]);
            }
            v.precondition(s, &mut push, None);
            for (a, p) in all[offsets[m]..].iter_mut().zip(&push) {
                *a -= *p;
            }
        }
        for (&m, x) in self.rigid.iter().zip(&x) {
            all[offsets[m]] = DVec3::new(x[0], x[1], x[2]);
            all[offsets[m] + 1] = DVec3::new(x[3], x[4], x[5]);
        }
    }

    /// What the structures set against their joints moved by `moved`.
    fn against(&self, moved: &[[f64; 6]]) -> Vec<[f64; 6]> {
        let mut push = vec![[0.0; 6]; moved.len()];
        let mut add = |to: usize, y: [f64; 6]| {
            push[to].iter_mut().zip(y).for_each(|(x, y)| *x += y);
        };
        for (a, b, block) in &self.stiff {
            add(*a, times(block, &moved[*b]));
            if a != b {
                add(*b, times(&turned(block), &moved[*a]));
            }
        }
        push
    }

    /// The blocks that no contact changes ([`Self::base`]).
    fn lasting(&self, members: &[Member<'_>]) -> Blocks {
        let bodies = self.rigid.len();
        let mut all = Blocks::new(bodies + self.joints.len());
        for (i, j, b) in &self.stiff {
            all.add(bodies + i, bodies + j, b);
        }
        for (i, held) in self.held(members).iter().enumerate() {
            all.add(bodies + i, bodies + i, held);
        }
        all
    }

    /// The blocks D and C and the bodies' own, put together and factored.
    fn assemble(
        &self,
        members: &[Member<'_>],
        (coupling, cross): (&dyn Coupling, &[NodeCoupling]),
        rigid: &[Option<Block>],
        bent: bool,
    ) -> Option<Blocks> {
        let b2 = members[0].1.work.beta * members[0].1.work.beta;
        let bodies = self.rigid.len();
        // The bodies first, then the joints.
        let at = |n: (usize, usize)| match self.joints.binary_search(&n) {
            Ok(j) => Some(bodies + j),
            Err(_) if n.1 == 0 => self.rigid.binary_search(&n.0).ok(),
            Err(_) => None,
        };
        // (Fixed axes neither push nor are pushed.)
        let scaled = |(ma, na): (usize, usize), (mb, nb): (usize, usize), b: &Block| -> Block {
            std::array::from_fn(|i| {
                let row = b2 * free(members, ma, na, i);
                std::array::from_fn(|k| b[i][k] * row * free(members, mb, nb, k))
            })
        };
        let mut all = self.base.clone();
        for (r, &m) in self.rigid.iter().enumerate() {
            all.add(r, r, &rigid[m].expect("rigid"));
        }
        // (Given for both orders of two joints.)
        for (a, b, m6) in &coupling.structure_stiffness(&self.joints) {
            if let (Some(i), Some(j)) = (at(*a), at(*b))
                && j <= i
            {
                all.add(i, j, &scaled(*a, *b, m6));
            }
        }
        // (A lifted contact's are empty: put in, they would be factored like the others.)
        for (a, b, m6) in cross.iter().filter(|c| c.2 != [[0.0; 6]; 6]) {
            if let (Some(i), Some(j)) = (at(*a), at(*b))
                && i != j
                && (self.all_rigid || i.max(j) >= bodies)
            {
                all.add(i, j, &scaled(*a, *b, m6));
            }
        }
        for (a, b, m6) in coupling.bending().iter().filter(|_| bent) {
            if let (Some(i), Some(j)) = (at(*a), at(*b)) {
                all.add(i, j, &scaled(*a, *b, m6));
            }
        }
        all.factor().then_some(all)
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
                let beta = v.beta_for(v.factor_scheme);
                let (turn, p) = (v.turns[node], DMat3::from_diagonal(st.block_mask(block)));
                let then = p * (turn * then * turn.transpose()) * p * (beta * beta);
                for (r, c) in (0..3).flat_map(|r| (0..3).map(move |c| (r, c))) {
                    m6[3 * half + r][3 * half + c] = -then.col(c)[r];
                }
            }
            m6
        };
        self.joints.iter().map(less).collect()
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

//! Many right-hand sides solved at once: each in a lane of its own, by the operations
//! [`Cholesky::solve`] does for it alone, in the same order, so with the same bits. One at a time
//! each block's sums wait for the last block's; side by side the lanes fill that wait (ADR-0135:
//! the 72 unit columns of a bench with things on it, a quarter of its worst step).

use super::Cholesky;
use crate::kept::{Element, Kept, Pool};
use creeer_math::glam::{DMat3, DVec3};
use multiversion::multiversion;
use rayon::prelude::*;
use std::sync::{Arc, Mutex};

/// Right-hand sides solved together: the units of four blocks.
const LANES: usize = 12;

/// Blocks solved for times the matrix's: from here on, batches on several threads win (a bench's 100
/// by 24 took 0.22 ms on one).
const WORTH: usize = 1000;

/// A node's x, y, z in every lane.
type Wide = [[f64; LANES]; 3];

impl Element for Wide {
    fn pool() -> &'static Pool<Self> {
        static KEPT: Pool<Wide> = Mutex::new(Vec::new());
        &KEPT
    }
}

/// target −= m·v (or mᵀ·v) in every lane, as glam does it: (c₀·x + c₁·y) + c₂·z.
#[inline(always)]
fn take(target: &mut Wide, m: &[f64; 9], v: &Wide, transposed: bool) {
    for (r, to) in target.iter_mut().enumerate() {
        let [a, b, c] = if transposed {
            [m[3 * r], m[3 * r + 1], m[3 * r + 2]]
        } else {
            [m[r], m[3 + r], m[6 + r]]
        };
        for l in 0..LANES {
            to[l] -= (a * v[0][l] + b * v[1][l]) + c * v[2][l];
        }
    }
}

/// m·v (or mᵀ·v) in every lane.
#[inline(always)]
fn times(m: &[f64; 9], v: &Wide, transposed: bool) -> Wide {
    let mut out = [[0.0; LANES]; 3];
    for (r, to) in out.iter_mut().enumerate() {
        let [a, b, c] = if transposed {
            [m[3 * r], m[3 * r + 1], m[3 * r + 2]]
        } else {
            [m[r], m[3 + r], m[6 + r]]
        };
        for l in 0..LANES {
            to[l] = (a * v[0][l] + b * v[1][l]) + c * v[2][l];
        }
    }
    out
}

/// The factor as both substitutions read it: L by rows (forward), by columns (backward), and its
/// diagonal's inverses.
#[derive(Clone, Copy)]
struct Parts<'a> {
    rows: (&'a [usize], &'a [u32], &'a [DMat3]),
    columns: (&'a [usize], &'a [usize], &'a [DMat3]),
    diag_inv: &'a [DMat3],
}

/// Both substitutions on `x` (in the factor's order), as `numeric.rs`'s. `from`: the first block that
/// is not nought in any lane (before it there is nothing to do). Backward too each block draws from
/// those after it, from the last to the first: the same operations in the same order as when they
/// push into it, but its sums stay in registers.
#[multiversion(targets("x86_64+avx+avx2"))]
fn substitute<'a>(f: Parts<'a>, from: usize, x: &mut [Wide]) {
    let (row_ptr, row_col, rows) = f.rows;
    for j in from..x.len() {
        let mut b = x[j];
        let range = row_ptr[j]..row_ptr[j + 1];
        for (m, &k) in rows[range.clone()].iter().zip(&row_col[range]) {
            take(&mut b, m.as_ref(), &x[k as usize], false);
        }
        x[j] = times(f.diag_inv[j].as_ref(), &b, false);
    }
    let (col_ptr, col_row, columns) = f.columns;
    for j in (0..x.len()).rev() {
        let mut b = x[j];
        let range = col_ptr[j]..col_ptr[j + 1];
        for (m, &i) in (columns[range.clone()].iter().zip(&col_row[range])).rev() {
            take(&mut b, m.as_ref(), &x[i], true);
        }
        x[j] = times(f.diag_inv[j].as_ref(), &b, true);
    }
}

/// The answers of a factorised matrix to the three units of some of its nodes
/// ([`Cholesky::solve_units`]), as the solve leaves them: a batch's lanes side by side, in the
/// factor's order. (Set out as a vector each, they were a third of the memory a blow on a bench asked
/// for, and asking cost more than writing it: ADR-0164.)
#[derive(Clone, Debug, Default)]
pub struct Units {
    /// Each node solved for: its batch, and which of the batch's.
    solved: Vec<(usize, usize, usize)>,
    /// (Shared with a solver's copies: no one changes them.)
    batches: Vec<Arc<Kept<Wide>>>,
}

impl Units {
    /// Forgets all answers (the matrix is another).
    pub fn clear(&mut self) {
        self.solved.clear();
        self.batches.clear();
    }

    fn find(&self, node: usize) -> Option<(usize, usize)> {
        let of = self.solved.iter().find(|s| s.0 == node)?;
        Some((of.1, of.2))
    }
}

impl Cholesky {
    /// Solves `A·x = b` for the three units of each of `nodes` that `units` does not hold yet, bit
    /// for bit as [`Self::solve`] does each.
    pub fn solve_units(&self, units: &mut Units, nodes: impl Iterator<Item = usize>) {
        let sym = &*self.sym;
        let n = sym.nodes();
        let mut new: Vec<usize> = nodes.filter(|&b| units.find(b).is_none()).collect();
        // (By their places, so that a batch may begin late.)
        new.sort_unstable_by_key(|&b| sym.place[b]);
        new.dedup();
        let parts = Parts {
            rows: (&sym.row_ptr, &sym.row_col, &self.numbers.rows),
            columns: (&sym.col_ptr, &sym.row_idx, &self.numbers.l),
            diag_inv: &self.numbers.diag_inv,
        };
        let first = units.batches.len();
        for (batch, nodes) in new.chunks(LANES / 3).enumerate() {
            let own = nodes.iter().enumerate();
            (units.solved).extend(own.map(|(i, &node)| (node, first + batch, i)));
        }
        let solve = |nodes: &[usize]| {
            let mut x: Kept<Wide> = Kept::filled([[0.0; LANES]; 3], n);
            for (i, &node) in nodes.iter().enumerate() {
                for k in 0..3 {
                    x[sym.place[node]][k][3 * i + k] = 1.0;
                }
            }
            substitute(parts, sym.place[nodes[0]], &mut x);
            Arc::new(x)
        };
        // (Each batch on its own, so with the same bits.)
        if n * new.len() >= WORTH {
            let solved: Vec<_> = new.par_chunks(LANES / 3).map(solve).collect();
            units.batches.extend(solved);
        } else {
            units.batches.extend(new.chunks(LANES / 3).map(solve));
        }
    }

    /// The answers at the nodes `at` to the units of `node`, each a block with the units' as columns;
    /// none where it was not solved for.
    pub fn answers<'a>(
        &'a self,
        units: &'a Units,
        node: usize,
        at: impl Iterator<Item = usize> + 'a,
    ) -> Option<impl Iterator<Item = DMat3> + 'a> {
        let (batch, i) = units.find(node)?;
        let x = &units.batches[batch];
        Some(at.map(move |a| {
            let rows = &x[self.sym.place[a]];
            let column = |k: usize| DVec3::from_array(std::array::from_fn(|r| rows[r][3 * i + k]));
            DMat3::from_cols(column(0), column(1), column(2))
        }))
    }
}

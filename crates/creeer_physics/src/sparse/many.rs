//! Many right-hand sides solved at once: each in a lane of its own, by the operations
//! [`Cholesky::solve`] does for it alone, in the same order, so with the same bits. One at a time
//! each block's sums wait for the last block's; side by side the lanes fill that wait (ADR-0135:
//! the 72 unit columns of a bench with things on it, a quarter of its worst step).

use super::Cholesky;
use creeer_math::glam::{DMat3, DVec3};
use multiversion::multiversion;
use rayon::prelude::*;

/// Right-hand sides solved together: the units of four blocks.
const LANES: usize = 12;

/// Blocks solved for times the matrix's: from here on, batches on several threads win (a bench's 100
/// by 24 took 0.22 ms on one).
const WORTH: usize = 1000;

/// A node's x, y, z in every lane.
type Wide = [[f64; LANES]; 3];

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

/// Both substitutions on `x` (in the factor's order), as `numeric.rs`'s.
#[multiversion(targets("x86_64+avx+avx2"))]
fn substitute(
    (row_ptr, row_col): (&[usize], &[u32]),
    (rows, diag_inv): (&[DMat3], &[DMat3]),
    x: &mut [Wide],
) {
    for j in 0..x.len() {
        let mut b = x[j];
        let range = row_ptr[j]..row_ptr[j + 1];
        for (m, &k) in rows[range.clone()].iter().zip(&row_col[range]) {
            take(&mut b, m.as_ref(), &x[k as usize], false);
        }
        x[j] = times(diag_inv[j].as_ref(), &b, false);
    }
    for j in (0..x.len()).rev() {
        let xj = times(diag_inv[j].as_ref(), &x[j], true);
        x[j] = xj;
        let range = row_ptr[j]..row_ptr[j + 1];
        for (m, &k) in rows[range.clone()].iter().zip(&row_col[range]) {
            take(&mut x[k as usize], m.as_ref(), &xj, true);
        }
    }
}

impl Cholesky {
    /// The solutions of `A·x = b` for the three units of each of `nodes`, bit for bit what
    /// [`Self::solve`] gives for each.
    pub fn solve_units(&self, nodes: &[usize]) -> Vec<[Vec<DVec3>; 3]> {
        let sym = &self.sym;
        let n = sym.nodes();
        let mut place = vec![0; n];
        for (j, &node) in sym.perm.iter().enumerate() {
            place[node] = j;
        }
        let some = |nodes: &[usize]| -> Vec<[Vec<DVec3>; 3]> {
            let mut x: Vec<Wide> = vec![[[0.0; LANES]; 3]; n];
            for (i, &node) in nodes.iter().enumerate() {
                for k in 0..3 {
                    x[place[node]][k][3 * i + k] = 1.0;
                }
            }
            let pattern = (&sym.row_ptr[..], &sym.row_col[..]);
            substitute(pattern, (&self.rows, &self.diag_inv), &mut x);
            (0..nodes.len())
                .map(|i| {
                    std::array::from_fn(|k| {
                        let lane = |node: usize| {
                            let at = &x[place[node]];
                            DVec3::from_array(std::array::from_fn(|r| at[r][3 * i + k]))
                        };
                        (0..n).map(lane).collect()
                    })
                })
                .collect()
        };
        // (Each batch on its own, so with the same bits.)
        if n * nodes.len() >= WORTH {
            nodes.par_chunks(LANES / 3).flat_map_iter(some).collect()
        } else {
            nodes.chunks(LANES / 3).flat_map(some).collect()
        }
    }
}

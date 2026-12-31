//! Small symmetric systems of 6 × 6 blocks, most of them empty: L·D·Lᵀ (`coupled.rs`).
//!
//! Only the lower blocks are held, and an empty one is skipped, so that a body touching three of a
//! bench's nodes costs three blocks' work and not a row of the whole matrix. Compiled for AVX2 too,
//! without fused operations: the same bits on every machine (`sparse/kernels.rs`).

use crate::kept::{Element, Kept, Pool};
use multiversion::multiversion;
use std::sync::Mutex;

pub(super) type Block = [[f64; 6]; 6];

/// A symmetric matrix of `n` × `n` blocks, and once factored its L and D⁻¹.
#[derive(Clone, Default)]
pub(super) struct Blocks {
    n: usize,
    /// Where each block is held, row by row up to the diagonal: [`EMPTY`] if it is not.
    at: Vec<usize>,
    held: Kept<Block>,
}

impl Element for Block {
    fn pool() -> &'static Pool<Self> {
        static KEPT: Pool<Block> = Mutex::new(Vec::new());
        &KEPT
    }
}

const EMPTY: usize = usize::MAX;

fn place(row: usize, column: usize) -> usize {
    row * (row + 1) / 2 + column
}

pub(super) fn turned(b: &Block) -> Block {
    std::array::from_fn(|i| std::array::from_fn(|j| b[j][i]))
}

impl Blocks {
    pub(super) fn new(n: usize) -> Self {
        Self {
            n,
            at: vec![EMPTY; place(n, 0)],
            // (Room for all: grown as blocks fill in, it cost as much as the factoring.)
            held: Kept::with_room(place(n, 0)),
        }
    }

    /// Adds `b` at (`row`, `column`), and turned at (`column`, `row`).
    pub(super) fn add(&mut self, row: usize, column: usize, b: &Block) {
        if row < column {
            return self.add(column, row, &turned(b));
        }
        let to = held(&mut self.at[place(row, column)], &mut self.held);
        for (x, a) in self.held[to].iter_mut().flatten().zip(b.iter().flatten()) {
            *x += a;
        }
    }

    /// Factors it in place; false if a block of D has no inverse.
    pub(super) fn factor(&mut self) -> bool {
        factor(&mut self.at, &mut self.held, self.n)
    }

    fn get(&self, row: usize, column: usize) -> Option<&Block> {
        self.held.get(self.at[place(row, column)])
    }

    /// Solves for `x` with [`Self::factor`]'s result.
    pub(super) fn solve(&self, x: &mut [[f64; 6]]) {
        for i in 0..self.n {
            for j in 0..i {
                if let Some(l) = self.get(i, j) {
                    let y = times(l, &x[j]);
                    x[i].iter_mut().zip(y).for_each(|(x, y)| *x -= y);
                }
            }
        }
        for i in (0..self.n).rev() {
            if let Some(d) = self.get(i, i) {
                x[i] = times(d, &x[i]);
            }
            for j in i + 1..self.n {
                if let Some(l) = self.get(j, i) {
                    let y = times(&turned(l), &x[j]);
                    x[i].iter_mut().zip(y).for_each(|(x, y)| *x -= y);
                }
            }
        }
    }
}

/// Where a block is held, an empty one made if it was not.
fn held(at: &mut usize, held: &mut Vec<Block>) -> usize {
    if *at == EMPTY {
        *at = held.len();
        held.push([[0.0; 6]; 6]);
    }
    *at
}

pub(super) fn times(b: &Block, x: &[f64; 6]) -> [f64; 6] {
    std::array::from_fn(|r| b[r].iter().zip(x).map(|(b, x)| b * x).sum())
}

/// a −= l·m, a row in four lanes and two (left to find them itself, the compiler made code of twice the
/// time in one caller and not in another).
#[inline(always)]
fn less(a: &mut Block, l: &Block, m: &Block) {
    for (a, l) in a.iter_mut().zip(l) {
        let mut four = [a[0], a[1], a[2], a[3]];
        let mut two = [a[4], a[5]];
        for (l, m) in l.iter().zip(m) {
            for c in 0..4 {
                four[c] -= l * m[c];
            }
            for c in 0..2 {
                two[c] -= l * m[4 + c];
            }
        }
        *a = [four[0], four[1], four[2], four[3], two[0], two[1]];
    }
}

#[multiversion(targets("x86_64+avx+avx2"))]
fn factor(at: &mut [usize], blocks: &mut Vec<Block>, n: usize) -> bool {
    // Each column's blocks: its row, L, and D·Lᵀ.
    let mut rows = Vec::with_capacity(n);
    let (mut ls, mut turns) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for j in 0..n {
        let own = at[place(j, j)];
        let Some(inverse) = blocks.get(own).and_then(inverse) else {
            return false;
        };
        blocks[own] = inverse;
        rows.clear();
        ls.clear();
        turns.clear();
        for i in j + 1..n {
            if let Some(b) = blocks.get_mut(at[place(i, j)]) {
                let mut l = [[0.0; 6]; 6];
                less(&mut l, b, &inverse);
                l.iter_mut().flatten().for_each(|x| *x = -*x);
                rows.push(i);
                ls.push(l);
                turns.push(turned(b));
                *b = l;
            }
        }
        for (k, (&row, l)) in rows.iter().zip(ls.iter()).enumerate() {
            for (&other, turned) in rows[..=k].iter().zip(turns.iter()) {
                let to = held(&mut at[place(row, other)], blocks);
                less(&mut blocks[to], l, turned);
            }
        }
    }
    true
}

/// The inverse, by Gauss and Jordan with the largest pivot of each column.
#[inline(always)]
fn inverse(b: &Block) -> Option<Block> {
    let mut a = *b;
    let mut out: Block =
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    for j in 0..6 {
        let p = (j..6).max_by(|&x, &y| a[x][j].abs().total_cmp(&a[y][j].abs()))?;
        let d = a[p][j];
        if !d.is_finite() || d.abs() <= 0.0 {
            return None;
        }
        a.swap(p, j);
        out.swap(p, j);
        let scale = 1.0 / d;
        a[j].iter_mut().chain(&mut out[j]).for_each(|x| *x *= scale);
        let (pivot, own) = (a[j], out[j]);
        for i in (0..6).filter(|&i| i != j) {
            let f = a[i][j];
            a[i].iter_mut().zip(&pivot).for_each(|(x, p)| *x -= f * p);
            out[i].iter_mut().zip(&own).for_each(|(x, p)| *x -= f * p);
        }
    }
    Some(out)
}

/// The inverse of a symmetric positive definite matrix in its place, held by its lower blocks, row
/// by row (the sweep of each block in turn); false if a block has no inverse.
#[multiversion(targets("x86_64+avx+avx2"))]
pub(super) fn invert(a: &mut [Block], n: usize) -> bool {
    let mut column = vec![[[0.0; 6]; 6]; n];
    for j in 0..n {
        let Some(pivot) = inverse(&a[place(j, j)]) else {
            return false;
        };
        for (i, u) in column.iter_mut().enumerate() {
            *u = if i < j {
                turned(&a[place(j, i)])
            } else {
                a[place(i, j)]
            };
        }
        for i in (0..n).filter(|&i| i != j) {
            // A_ij·A_jj⁻¹.
            let mut l = [[0.0; 6]; 6];
            less(&mut l, &column[i], &pivot);
            l.iter_mut().flatten().for_each(|x| *x = -*x);
            for (k, u) in column[..=i].iter().enumerate().filter(|(k, _)| *k != j) {
                less(&mut a[place(i, k)], &l, &turned(u));
            }
            if i < j {
                a[place(j, i)] = turned(&l);
            } else {
                a[place(i, j)] = l;
            }
        }
        a[place(j, j)] = pivot.map(|row| row.map(|x| -x));
    }
    // (Swept through, it is the inverse turned round.)
    (a.iter_mut().flatten().flatten()).for_each(|x| *x = -*x);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A symmetric system with empty blocks, solved: put back in, it gives the right side again.
    #[test]
    fn a_system_with_empty_blocks_is_solved() {
        let n = 5;
        let value = |i: usize, j: usize| ((i * 7 + j * 13) % 11) as f64 / 11.0;
        let mut parts = Vec::new();
        for i in 0..n {
            let mut own = [[0.0; 6]; 6];
            for (r, c) in (0..6).flat_map(|r| (0..6).map(move |c| (r, c))) {
                own[r][c] = value(r + i, c) + value(c + i, r) + if r == c { 20.0 } else { 0.0 };
            }
            parts.push((i, i, own));
        }
        for (i, j) in [(1, 0), (2, 4), (3, 1), (0, 4)] {
            let b = std::array::from_fn(|r| std::array::from_fn(|c| value(i + 2 * r, j + 3 * c)));
            parts.push((i, j, b));
        }
        let mut m = Blocks::new(n);
        parts.iter().for_each(|(i, j, b)| m.add(*i, *j, b));
        assert!(m.factor());
        let b: Vec<[f64; 6]> = (0..n)
            .map(|i| std::array::from_fn(|r| value(3 * i, r) - 0.4))
            .collect();
        let mut x = b.clone();
        m.solve(&mut x);
        let mut back = vec![[0.0; 6]; n];
        for (i, j, m) in &parts {
            let mut add = |to: usize, y: [f64; 6]| {
                back[to].iter_mut().zip(y).for_each(|(b, y)| *b += y);
            };
            add(*i, times(m, &x[*j]));
            if i != j {
                add(*j, times(&turned(m), &x[*i]));
            }
        }
        for (b, back) in b.iter().flatten().zip(back.iter().flatten()) {
            assert!((b - back).abs() < 1e-13, "{b} {back}");
        }
    }

    #[test]
    fn a_positive_matrix_is_inverted_in_place() {
        let n = 3;
        let value = |r: usize, c: usize| 1.0 / (1 + r + c) as f64 + f64::from(u8::from(r == c));
        let block = |i: usize, j: usize| -> Block {
            std::array::from_fn(|r| std::array::from_fn(|c| value(6 * i + r, 6 * j + c)))
        };
        let mut a: Vec<Block> = (0..n)
            .flat_map(|i| (0..=i).map(move |j| block(i, j)))
            .collect();
        assert!(invert(&mut a, n));
        let at = |r: usize, c: usize| {
            let (r, c) = (r.max(c), r.min(c));
            a[place(r / 6, c / 6)][r % 6][c % 6]
        };
        for (r, c) in (0..6 * n).flat_map(|r| (0..6 * n).map(move |c| (r, c))) {
            let sum: f64 = (0..6 * n).map(|k| value(r, k) * at(k, c)).sum();
            assert!(
                (sum - f64::from(u8::from(r == c))).abs() < 1e-13,
                "{r} {c}: {sum}"
            );
        }
        assert!(!invert(&mut [[[0.0; 6]; 6]], 1));
    }
}

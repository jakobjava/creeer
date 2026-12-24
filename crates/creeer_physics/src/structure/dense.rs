//! Small dense systems: LU with partial pivoting (`coupled.rs`).

/// The factors of the `n` × `n` matrix `a` (row major) and its rows' order; `None` if singular.
pub(super) fn factor(mut a: Vec<f64>, n: usize) -> Option<(Vec<f64>, Vec<usize>)> {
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

/// Solves with [`factor`]'s result.
pub(super) fn substitute(lu: &[f64], pivots: &[usize], b: Vec<f64>) -> Vec<f64> {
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

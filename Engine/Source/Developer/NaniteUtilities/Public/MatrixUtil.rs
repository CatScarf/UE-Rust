use std::array::from_fn;

/// A factored square system with the original rows retained for refinement.
pub struct FLupFactorization<const N: usize> {
    original: [[f64; N]; N],
    lu: [[f64; N]; N],
    permutation: [usize; N],
}

impl<const N: usize> FLupFactorization<N> {
    /// Select the earliest maximum pivot and eliminate trailing columns in ascending order.
    pub fn factor(original: [[f64; N]; N], epsilon: f64) -> Option<Self> {
        let mut lu = original;
        let mut permutation = from_fn(|i| i);
        for i in 0..N {
            let mut best = i;
            for row in i + 1..N {
                if lu[row][i].abs() > lu[best][i].abs() {
                    best = row;
                }
            }
            if lu[best][i].abs() < epsilon {
                return None;
            }
            lu.swap(i, best);
            permutation.swap(i, best);
            let pivot = lu[i];
            for row in &mut lu[i + 1..] {
                row[i] /= pivot[i];
                let scale = row[i];
                for (entry, &value) in row[i + 1..].iter_mut().zip(&pivot[i + 1..]) {
                    *entry -= scale * value;
                }
            }
        }
        Some(Self {
            original,
            lu,
            permutation,
        })
    }

    /// Apply the row permutation before forward and backward substitution.
    pub fn solve(&self, rhs: [f64; N]) -> [f64; N] {
        let mut x = [0.; N];
        for (i, row) in self.lu.iter().enumerate() {
            let mut value = rhs[self.permutation[i]];
            for (a, b) in row.iter().zip(&x[..i]) {
                value -= a * b;
            }
            x[i] = value;
        }
        for (i, row) in self.lu.iter().enumerate().rev() {
            let mut value = x[i];
            for (a, b) in row[i + 1..].iter().zip(&x[i + 1..]) {
                value -= a * b;
            }
            x[i] = value / row[i];
        }
        x
    }

    /// Refine the constrained solution until the squared correction falls below tolerance.
    pub fn solve_iterate(&self, rhs: [f64; N]) -> Option<[f64; N]> {
        let mut x = self.solve(rhs);
        for _ in 0..4 {
            let residual = from_fn(|i| {
                self.original[i]
                    .iter()
                    .zip(x)
                    .fold(rhs[i], |r, (a, b)| r - a * b)
            });
            let correction = self.solve(residual);
            let mut error = 0.;
            for (v, d) in x.iter_mut().zip(correction) {
                *v += d;
                error += d * d;
            }
            if error < f64::from(1e-4f32) {
                return Some(x);
            }
        }
        None
    }
}

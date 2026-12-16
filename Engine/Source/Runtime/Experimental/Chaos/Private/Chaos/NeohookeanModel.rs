//! Stable Neo-Hookean constitutive model and tetrahedral FEM solver matching UE 6 `NeohookeanModel`.

use ue_core::transform::FVector;

const SMALL_NUMBER: f64 = 1e-12;

/// 3x3 column-major/row-indexed matrix type for deformation gradients and stress tensors.
pub type FMatrix33 = [[f64; 3]; 3];

/// Compute the determinant of a 3x3 matrix.
pub fn mat3_det(m: FMatrix33) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Compute the transpose of a 3x3 matrix.
pub fn mat3_transpose(m: FMatrix33) -> FMatrix33 {
    [
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    ]
}

/// Multiply two 3x3 matrices `a * b`.
pub fn mat3_mul(a: FMatrix33, b: FMatrix33) -> FMatrix33 {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c])
    })
}

/// Compute the cofactor matrix `J * F^{-T}` matching UE 6 `PNeohookeanMM`.
pub fn mat3_cofactor(fe: FMatrix33) -> FMatrix33 {
    [
        [
            fe[1][1] * fe[2][2] - fe[2][1] * fe[1][2],
            fe[2][0] * fe[1][2] - fe[1][0] * fe[2][2],
            fe[1][0] * fe[2][1] - fe[2][0] * fe[1][1],
        ],
        [
            fe[2][1] * fe[0][2] - fe[0][1] * fe[2][2],
            fe[0][0] * fe[2][2] - fe[2][0] * fe[0][2],
            fe[2][0] * fe[0][1] - fe[0][0] * fe[2][1],
        ],
        [
            fe[0][1] * fe[1][2] - fe[1][1] * fe[0][2],
            fe[1][0] * fe[0][2] - fe[0][0] * fe[1][2],
            fe[0][0] * fe[1][1] - fe[1][0] * fe[0][1],
        ],
    ]
}

/// Invert a non-singular 3x3 matrix using its cofactor transpose.
pub fn mat3_inverse(m: FMatrix33) -> Result<FMatrix33, String> {
    let det = mat3_det(m);
    if !det.is_finite() || det.abs() <= SMALL_NUMBER {
        return Err(format!(
            "Singular 3x3 matrix cannot be inverted (det={det})"
        ));
    }
    let inv_det = 1.0 / det;
    let cof = mat3_cofactor(m);
    let adj = mat3_transpose(cof);
    Ok(std::array::from_fn(|r| {
        std::array::from_fn(|c| adj[r][c] * inv_det)
    }))
}

/// Convert Young's modulus `E` and Poisson's ratio `nu` into Lame parameters `(mu, lambda)`.
pub fn lame_from_youngs_poisson(youngs: f64, poisson: f64) -> Result<(f64, f64), String> {
    if !youngs.is_finite() || youngs < 0.0 {
        return Err(format!("Invalid Young's modulus {youngs}"));
    }
    if !poisson.is_finite() || poisson <= -1.0 || poisson >= 0.5 {
        return Err(format!(
            "Poisson ratio must lie in (-1, 0.5), got {poisson}"
        ));
    }
    let mu = youngs / (2.0 * (1.0 + poisson));
    let lambda = youngs * poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson));
    Ok((mu, lambda))
}

/// Evaluate stable Neo-Hookean strain energy density matching UE 6 `Chaos::Softs::PsiNeohookeanMM`.
pub fn psi_neohookean_mm(f: FMatrix33, mu: f64, lambda: f64) -> f64 {
    let j = mat3_det(f);
    let ftf = mat3_mul(f, mat3_transpose(f));
    let trace_ftf = ftf[0][0] + ftf[1][1] + ftf[2][2];
    let lambda_hat = mu + lambda;
    let gamma = if lambda_hat.abs() > SMALL_NUMBER {
        1.0 + mu / lambda_hat
    } else {
        1.0
    };
    0.5 * mu * (trace_ftf - 3.0) + 0.5 * lambda_hat * (j - gamma) * (j - gamma)
}

/// Evaluate first Piola-Kirchhoff stress tensor `P = dPsi/dF` matching UE 6 `PNeohookeanMM`.
pub fn p_neohookean_mm(fe: FMatrix33, mu: f64, lambda: f64) -> FMatrix33 {
    let j = mat3_det(fe);
    let lambda_hat = mu + lambda;
    let j_f_inv_t = mat3_cofactor(fe);
    let gamma = if lambda_hat.abs() > SMALL_NUMBER {
        1.0 + mu / lambda_hat
    } else {
        1.0
    };
    let vol_coeff = lambda_hat * (j - gamma);
    std::array::from_fn(|r| std::array::from_fn(|c| mu * fe[r][c] + vol_coeff * j_f_inv_t[r][c]))
}

/// Build a 3x3 edge matrix whose columns are `[x1 - x0, x2 - x0, x3 - x0]`.
fn tet_edge_matrix(x: [FVector; 4]) -> FMatrix33 {
    [
        [x[1][0] - x[0][0], x[2][0] - x[0][0], x[3][0] - x[0][0]],
        [x[1][1] - x[0][1], x[2][1] - x[0][1], x[3][1] - x[0][1]],
        [x[1][2] - x[0][2], x[2][2] - x[0][2], x[3][2] - x[0][2]],
    ]
}

/// Precomputed tetrahedral finite element supporting Neo-Hookean forces and XPBD projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNeohookeanTetrahedron {
    pub indices: [usize; 4],
    pub rest_volume: f64,
    pub dm_inv: FMatrix33,
    pub dm_inv_t: FMatrix33,
    pub mu: f64,
    pub lambda: f64,
}

impl FNeohookeanTetrahedron {
    /// Construct a tetrahedral element from rest-pose vertex coordinates and Lame parameters.
    pub fn from_rest_positions(
        indices: [usize; 4],
        rest_x: [FVector; 4],
        mu: f64,
        lambda: f64,
    ) -> Result<Self, String> {
        let dm = tet_edge_matrix(rest_x);
        let det = mat3_det(dm);
        let rest_volume = det.abs() / 6.0;
        if !rest_volume.is_finite() || rest_volume <= SMALL_NUMBER {
            return Err("Degenerate tetrahedron with zero rest volume".into());
        }
        let dm_inv = mat3_inverse(dm)?;
        let dm_inv_t = mat3_transpose(dm_inv);
        Ok(Self {
            indices,
            rest_volume,
            dm_inv,
            dm_inv_t,
            mu,
            lambda,
        })
    }

    /// Compute the deformation gradient `F = D_s * D_m^{-1}` for current vertex positions.
    pub fn deformation_gradient(&self, current_x: [FVector; 4]) -> FMatrix33 {
        let ds = tet_edge_matrix(current_x);
        mat3_mul(ds, self.dm_inv)
    }

    /// Evaluate total elastic potential energy `V_0 * Psi(F)` for the deformed tetrahedron.
    pub fn strain_energy(&self, current_x: [FVector; 4]) -> f64 {
        let f = self.deformation_gradient(current_x);
        self.rest_volume * psi_neohookean_mm(f, self.mu, self.lambda)
    }

    /// Compute nodal elastic restoring forces `[f0, f1, f2, f3]` satisfying `sum(f_i) == 0`.
    pub fn nodal_forces(&self, current_x: [FVector; 4]) -> [FVector; 4] {
        let f = self.deformation_gradient(current_x);
        let p = p_neohookean_mm(f, self.mu, self.lambda);
        let h = mat3_mul(p, self.dm_inv_t);
        let scale = -self.rest_volume;
        let f1 = [h[0][0] * scale, h[1][0] * scale, h[2][0] * scale];
        let f2 = [h[0][1] * scale, h[1][1] * scale, h[2][1] * scale];
        let f3 = [h[0][2] * scale, h[1][2] * scale, h[2][2] * scale];
        let f0 = [
            -(f1[0] + f2[0] + f3[0]),
            -(f1[1] + f2[1] + f3[1]),
            -(f1[2] + f2[2] + f3[2]),
        ];
        [f0, f1, f2, f3]
    }

    /// Project one XPBD Neo-Hookean hydrostatic + deviatoric iteration onto particle positions.
    pub fn project_xpbd(
        &self,
        positions: &mut [FVector],
        inv_masses: &[f64],
        dt: f64,
        lambda_hydro: &mut f64,
        lambda_dev: &mut f64,
    ) -> Result<(), String> {
        if dt <= SMALL_NUMBER {
            return Ok(());
        }
        let mut x = [[0.0; 3]; 4];
        let mut w = [0.0; 4];
        for local in 0..4 {
            let idx = self.indices[local];
            x[local] = *positions.get(idx).ok_or("Tet vertex index out of bounds")?;
            w[local] = *inv_masses
                .get(idx)
                .ok_or("Tet inv_mass index out of bounds")?;
        }

        // Deviatoric constraint (Macklin & Muller 2021): C_D = sqrt(tr(F^T F))
        // Together with C_H = det(F) - (1 + mu/lambda_hat), F = I is the exact zero-force equilibrium.
        let f = self.deformation_gradient(x);
        let frob_sq = f[0][0] * f[0][0]
            + f[0][1] * f[0][1]
            + f[0][2] * f[0][2]
            + f[1][0] * f[1][0]
            + f[1][1] * f[1][1]
            + f[1][2] * f[1][2]
            + f[2][0] * f[2][0]
            + f[2][1] * f[2][1]
            + f[2][2] * f[2][2];
        let r_d = frob_sq.sqrt();
        if self.mu > SMALL_NUMBER && r_d > SMALL_NUMBER {
            let c_d = r_d;
            let grad_f: FMatrix33 = std::array::from_fn(|r| std::array::from_fn(|c| f[r][c] / r_d));
            let grad_x = self.chain_rule_grad(grad_f);
            let alpha_d = 1.0 / (self.mu * self.rest_volume * dt * dt);
            apply_xpbd_constraint(&mut x, w, grad_x, c_d, alpha_d, lambda_dev);
        }

        // Hydrostatic constraint: C_H = det(F) - gamma
        let lambda_hat = self.mu + self.lambda;
        if lambda_hat > SMALL_NUMBER {
            let f2 = self.deformation_gradient(x);
            let gamma = 1.0 + self.mu / lambda_hat;
            let c_h = mat3_det(f2) - gamma;
            let grad_f = mat3_cofactor(f2);
            let grad_x = self.chain_rule_grad(grad_f);
            let alpha_h = 1.0 / (lambda_hat * self.rest_volume * dt * dt);
            apply_xpbd_constraint(&mut x, w, grad_x, c_h, alpha_h, lambda_hydro);
        }

        for local in 0..4 {
            positions[self.indices[local]] = x[local];
        }
        Ok(())
    }

    /// Map a deformation-gradient derivative `dC/dF` to nodal gradients `[g0, g1, g2, g3]`.
    fn chain_rule_grad(&self, dc_df: FMatrix33) -> [FVector; 4] {
        let h = mat3_mul(dc_df, self.dm_inv_t);
        let g1 = [h[0][0], h[1][0], h[2][0]];
        let g2 = [h[0][1], h[1][1], h[2][1]];
        let g3 = [h[0][2], h[1][2], h[2][2]];
        let g0 = [
            -(g1[0] + g2[0] + g3[0]),
            -(g1[1] + g2[1] + g3[1]),
            -(g1[2] + g2[2] + g3[2]),
        ];
        [g0, g1, g2, g3]
    }
}

/// Apply one scalar XPBD constraint projection step to 4 tetrahedral vertices.
fn apply_xpbd_constraint(
    x: &mut [FVector; 4],
    w: [f64; 4],
    grad: [FVector; 4],
    c_val: f64,
    alpha_tilde: f64,
    lambda_acc: &mut f64,
) {
    let mut denom = alpha_tilde;
    for i in 0..4 {
        let g2 = grad[i][0] * grad[i][0] + grad[i][1] * grad[i][1] + grad[i][2] * grad[i][2];
        denom += w[i] * g2;
    }
    if denom <= SMALL_NUMBER {
        return;
    }
    let dl = -(c_val + alpha_tilde * *lambda_acc) / denom;
    *lambda_acc += dl;
    for i in 0..4 {
        if w[i] > 0.0 {
            let s = w[i] * dl;
            x[i][0] += s * grad[i][0];
            x[i][1] += s * grad[i][1];
            x[i][2] += s * grad[i][2];
        }
    }
}

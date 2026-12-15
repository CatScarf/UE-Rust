/// Parameters controlling force-based soft-body linear system solves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FEvolutionLinearSystemSolverParameters {
    pub do_quasistatics: bool,
    pub xpbd_initial_guess: bool,
    pub max_num_cg_iterations: i32,
    pub cg_residual_tolerance: f64,
    pub check_cg_residual: bool,
}

impl Default for FEvolutionLinearSystemSolverParameters {
    /// Construct the upstream CG defaults.
    fn default() -> Self {
        Self {
            do_quasistatics: false,
            xpbd_initial_guess: false,
            max_num_cg_iterations: 50,
            cg_residual_tolerance: 1e-4,
            check_cg_residual: false,
        }
    }
}

/// Sparse-style linear system solved by conjugate gradient.
#[derive(Clone, Debug, Default)]
pub struct FEvolutionLinearSystem {
    pub parameters: FEvolutionLinearSystemSolverParameters,
    matrix: Vec<Vec<f64>>,
    rhs: Vec<f64>,
    solution: Vec<f64>,
    last_residual: f64,
}

impl FEvolutionLinearSystem {
    /// Construct an empty soft-body linear system.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the solver parameters.
    pub fn set_parameters(&mut self, parameters: FEvolutionLinearSystemSolverParameters) {
        self.parameters = parameters;
    }

    /// Load a symmetric matrix and right-hand side vector.
    pub fn set_system(&mut self, matrix: Vec<Vec<f64>>, rhs: Vec<f64>) -> Result<(), String> {
        if matrix.is_empty() || matrix.len() != rhs.len() {
            return Err("Linear system matrix and RHS dimensions do not match".into());
        }
        let dimension = matrix.len();
        for row in &matrix {
            if row.len() != dimension || row.iter().any(|value| !value.is_finite()) {
                return Err("Linear system matrix must be square and finite".into());
            }
        }
        if rhs.iter().any(|value| !value.is_finite()) {
            return Err("Linear system RHS must be finite".into());
        }
        self.matrix = matrix;
        self.rhs = rhs;
        self.solution = vec![0.; dimension];
        Ok(())
    }

    /// Multiply the stored matrix by a vector.
    fn multiply(&self, vector: &[f64]) -> Vec<f64> {
        self.matrix
            .iter()
            .map(|row| row.iter().zip(vector).map(|(a, x)| a * x).sum())
            .collect()
    }

    /// Solve the loaded symmetric positive definite system with conjugate gradient.
    pub fn solve(&mut self) -> Result<Vec<f64>, String> {
        let dimension = self.matrix.len();
        if dimension == 0 || self.solution.len() != dimension {
            return Err("Linear system has not been initialized".into());
        }
        let mut x = self.solution.clone();
        let matrix_x = self.multiply(&x);
        let mut residual: Vec<f64> = (0..dimension)
            .map(|index| self.rhs[index] - matrix_x[index])
            .collect();
        let mut direction = residual.clone();
        let mut residual_squared: f64 = residual.iter().map(|value| value * value).sum();
        self.last_residual = residual_squared.sqrt();
        for _ in 0..self.parameters.max_num_cg_iterations.max(1) {
            if self.last_residual <= self.parameters.cg_residual_tolerance {
                break;
            }
            let matrix_direction = self.multiply(&direction);
            let denominator: f64 = direction
                .iter()
                .zip(&matrix_direction)
                .map(|(a, b)| a * b)
                .sum();
            if denominator.abs() <= 1e-18 {
                break;
            }
            let alpha = residual_squared / denominator;
            for index in 0..dimension {
                x[index] += alpha * direction[index];
                residual[index] -= alpha * matrix_direction[index];
            }
            let new_squared: f64 = residual.iter().map(|value| value * value).sum();
            let beta = if residual_squared > 1e-30 {
                new_squared / residual_squared
            } else {
                0.
            };
            for index in 0..dimension {
                direction[index] = residual[index] + beta * direction[index];
            }
            residual_squared = new_squared;
            self.last_residual = new_squared.sqrt();
        }
        self.solution = x.clone();
        Ok(x)
    }

    /// Borrow the most recent solution vector.
    pub fn get_solution(&self) -> &[f64] {
        &self.solution
    }

    /// Return the residual norm from the most recent solve.
    pub fn get_last_residual(&self) -> f64 {
        self.last_residual
    }
}

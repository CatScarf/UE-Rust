use ue_core::transform::FVector;

/// Multiply two 3x3 matrices.
fn matrix_multiply(left: [[f64; 3]; 3], right: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut result = [[0.; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            result[row][column] = (0..3)
                .map(|index| left[row][index] * right[index][column])
                .sum();
        }
    }
    result
}

/// Transpose a 3x3 matrix.
fn matrix_transpose(matrix: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut result = [[0.; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            result[row][column] = matrix[column][row];
        }
    }
    result
}

/// Determinant of a 3x3 matrix.
fn matrix_determinant(matrix: [[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}

/// Inverse of a non-singular 3x3 matrix.
fn matrix_inverse(matrix: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = matrix_determinant(matrix);
    if !det.is_finite() || det.abs() <= 1e-18 {
        return None;
    }
    let mut result = [[0.; 3]; 3];
    for (row, result_row) in result.iter_mut().enumerate() {
        for (column, cell) in result_row.iter_mut().enumerate() {
            let r0 = (column + 1) % 3;
            let r1 = (column + 2) % 3;
            let c0 = (row + 1) % 3;
            let c1 = (row + 2) % 3;
            let minor = matrix[r0][c0] * matrix[r1][c1] - matrix[r0][c1] * matrix[r1][c0];
            let sign = if (row + column) % 2 == 0 { 1. } else { -1. };
            *cell = sign * minor / det;
        }
    }
    Some(result)
}

/// Build a matrix whose columns are the supplied column vectors minus an origin.
fn columns_from_points(origin: FVector, points: [FVector; 3]) -> [[f64; 3]; 3] {
    let mut matrix = [[0.; 3]; 3];
    for (column, point) in points.iter().enumerate() {
        for row in 0..3 {
            matrix[row][column] = point[row] - origin[row];
        }
    }
    matrix
}

/// Compute the rotation part of a deformation gradient using polar iteration.
fn polar_rotation(deformation: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let mut rotation = deformation;
    for _ in 0..12 {
        let inverse = matrix_inverse(rotation)?;
        let inverse_transpose = matrix_transpose(inverse);
        let mut next = [[0.; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                next[row][column] = 0.5 * (rotation[row][column] + inverse_transpose[row][column]);
            }
        }
        rotation = next;
    }
    if matrix_determinant(rotation) < 0. {
        return None;
    }
    Some(rotation)
}

/// Rotate a vector by a rotation matrix.
fn rotate_vector(rotation: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        rotation[row][0] * vector[0] + rotation[row][1] * vector[1] + rotation[row][2] * vector[2]
    })
}

/// Tetrahedral corotated shape matching constraint with blend control.
#[derive(Clone, Debug)]
pub struct FBlendedXPBDCorotatedTetrahedralConstraints {
    constraints: Vec<[usize; 4]>,
    rest_positions: Vec<[FVector; 4]>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
    blend: f64,
}

impl FBlendedXPBDCorotatedTetrahedralConstraints {
    /// Construct tetrahedral constraints from local indices and rest points.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 4]>,
        rest_positions: Vec<[FVector; 4]>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_positions.len() {
            return Err("Corotated constraints and rest positions differ in length".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("Corotated constraint references a particle outside range".into());
            }
        }
        if rest_positions.iter().any(|points| {
            points
                .iter()
                .any(|point| point.iter().any(|value| !value.is_finite()))
        }) {
            return Err("Corotated rest positions must be finite".into());
        }
        Ok(Self {
            constraints,
            rest_positions,
            particle_offset,
            particle_count,
            stiffness: 1.,
            blend: 1.,
        })
    }

    /// Replace the corotated stiffness and blend factors.
    pub fn set_properties(&mut self, stiffness: f64, blend: f64) -> Result<(), String> {
        if !stiffness.is_finite() || !blend.is_finite() {
            return Err("Corotated properties must be finite".into());
        }
        self.stiffness = stiffness.clamp(0., 1.);
        self.blend = blend.clamp(0., 1.);
        Ok(())
    }

    /// Return the corotated stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the blend factor.
    pub fn get_blend(&self) -> f64 {
        self.blend
    }

    /// Borrow the tetrahedral index constraints.
    pub fn get_constraints(&self) -> &[[usize; 4]] {
        &self.constraints
    }

    /// Reset rest positions from the current particle positions.
    pub fn reset_rest_positions(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("Corotated positions are too small".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            for slot in 0..4 {
                self.rest_positions[index][slot] =
                    positions[constraint[slot] + self.particle_offset];
            }
        }
        Ok(())
    }

    /// Apply corotated shape matching projections to the particle positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid corotated time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Corotated particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for (constraint_index, constraint) in self.constraints.iter().enumerate() {
                let indices: [usize; 4] =
                    std::array::from_fn(|slot| constraint[slot] + self.particle_offset);
                let rest = self.rest_positions[constraint_index];
                let current = [
                    positions[indices[0]],
                    positions[indices[1]],
                    positions[indices[2]],
                    positions[indices[3]],
                ];
                let rest_center: FVector = std::array::from_fn(|axis| {
                    (rest[0][axis] + rest[1][axis] + rest[2][axis] + rest[3][axis]) * 0.25
                });
                let current_center: FVector = std::array::from_fn(|axis| {
                    (current[0][axis] + current[1][axis] + current[2][axis] + current[3][axis])
                        * 0.25
                });
                let rest_matrix = columns_from_points(rest_center, [rest[1], rest[2], rest[3]]);
                let current_matrix =
                    columns_from_points(current_center, [current[1], current[2], current[3]]);
                let Some(rest_inverse) = matrix_inverse(rest_matrix) else {
                    continue;
                };
                let deformation = matrix_multiply(current_matrix, rest_inverse);
                let Some(rotation) = polar_rotation(deformation) else {
                    continue;
                };
                for slot in 0..4 {
                    if inverse_masses[indices[slot]] <= 0. {
                        continue;
                    }
                    let rest_offset: FVector =
                        std::array::from_fn(|axis| rest[slot][axis] - rest_center[axis]);
                    let rotated = rotate_vector(rotation, rest_offset);
                    let goal: FVector =
                        std::array::from_fn(|axis| current_center[axis] + rotated[axis]);
                    let correction = self.stiffness * self.blend;
                    for axis in 0..3 {
                        positions[indices[slot]][axis] +=
                            correction * (goal[axis] - positions[indices[slot]][axis]);
                    }
                }
            }
        }
        Ok(())
    }
}

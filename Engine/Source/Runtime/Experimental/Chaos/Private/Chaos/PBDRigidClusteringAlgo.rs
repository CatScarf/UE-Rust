use ue_core::transform::{FQuat, FVector};

use crate::particle_handle::FPBDRigidParticles;

/// Options controlling which mass offset components are applied to a cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EMassOffsetType {
    None = 0,
    Position = 1,
    Rotation = 2,
}

impl EMassOffsetType {
    /// Return the bit representation of the mass offset type.
    pub fn bits(self) -> u8 {
        self as u8
    }
}

/// Options controlling cluster inertia conditioning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EInertiaOperations {
    None = 0,
    LocalInertiaDropOffDiagonalTerms = 1,
}

impl EInertiaOperations {
    /// Return the bit representation of the inertia operation.
    pub fn bits(self) -> u8 {
        self as u8
    }
}

/// Determinant of a 3x3 matrix.
fn determinant(matrix: [[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}

/// Inverse of a non-singular 3x3 matrix.
fn invert_matrix(matrix: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = determinant(matrix);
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

/// Compute total mass, center of mass and world inertia for a set of children.
pub fn update_cluster_mass_properties(
    particles: &FPBDRigidParticles,
    children: &[usize],
) -> Result<(f64, FVector, [[f64; 3]; 3]), String> {
    if children.is_empty() {
        return Err("Cluster has no children".into());
    }
    let mut total_mass = 0.;
    let mut weighted_center = [0.; 3];
    for &index in children {
        let particle = particles
            .get(index)
            .ok_or_else(|| format!("Cluster child {index} does not exist"))?;
        if particle.inverse_mass <= 0. || !particle.inverse_mass.is_finite() {
            return Err(format!("Cluster child {index} has no finite mass"));
        }
        let mass = 1. / particle.inverse_mass;
        total_mass += mass;
        for axis in 0..3 {
            weighted_center[axis] += particle.position[axis] * mass;
        }
    }
    if !total_mass.is_finite() || total_mass <= 0. {
        return Err("Cluster total mass is invalid".into());
    }
    let center_of_mass = weighted_center.map(|value| value / total_mass);
    let mut inertia = [[0.; 3]; 3];
    for &index in children {
        let particle = particles
            .get(index)
            .ok_or_else(|| format!("Cluster child {index} does not exist"))?;
        let mass = 1. / particle.inverse_mass;
        let local_inertia = invert_matrix(particle.world_inverse_inertia())
            .ok_or_else(|| format!("Cluster child {index} has singular inverse inertia"))?;
        for row in 0..3 {
            for column in 0..3 {
                inertia[row][column] += local_inertia[row][column];
            }
        }
        let arm: FVector =
            std::array::from_fn(|axis| particle.position[axis] - center_of_mass[axis]);
        let arm_squared = arm[0] * arm[0] + arm[1] * arm[1] + arm[2] * arm[2];
        for row in 0..3 {
            for column in 0..3 {
                let identity = if row == column { 1. } else { 0. };
                inertia[row][column] += mass * (identity * arm_squared - arm[row] * arm[column]);
            }
        }
    }
    Ok((total_mass, center_of_mass, inertia))
}

/// Apply conditioning operations to a cluster inertia tensor.
pub fn adjust_cluster_inertia(
    mut inertia: [[f64; 3]; 3],
    operations: EInertiaOperations,
) -> [[f64; 3]; 3] {
    if operations.bits() & EInertiaOperations::LocalInertiaDropOffDiagonalTerms.bits() != 0 {
        for (row, inertia_row) in inertia.iter_mut().enumerate() {
            for (column, cell) in inertia_row.iter_mut().enumerate() {
                if row != column {
                    *cell = 0.;
                }
            }
        }
    }
    inertia
}

/// Move a cluster transform to its mass offset origin.
pub fn move_cluster_to_mass_offset(
    position: FVector,
    rotation: FQuat,
    mass_offset: FVector,
    offset_type: EMassOffsetType,
) -> (FVector, FVector) {
    if offset_type.bits() & EMassOffsetType::Position.bits() != 0 {
        let offset = rotation.rotate(mass_offset);
        let new_position: FVector = std::array::from_fn(|axis| position[axis] + offset[axis]);
        (new_position, [0.; 3])
    } else {
        (position, mass_offset)
    }
}

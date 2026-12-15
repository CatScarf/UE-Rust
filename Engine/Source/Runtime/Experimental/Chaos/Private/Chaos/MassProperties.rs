use ue_core::transform::{FQuat, FVector};

/// Mass, volume, center of mass, rotation of mass and inertia tensor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMassProperties {
    pub mass: f64,
    pub volume: f64,
    pub center_of_mass: FVector,
    pub rotation_of_mass: FQuat,
    pub inertia_tensor: [[f64; 3]; 3],
}

impl Default for FMassProperties {
    /// Construct zero mass properties with identity rotation.
    fn default() -> Self {
        Self {
            mass: 0.,
            volume: 0.,
            center_of_mass: [0.; 3],
            rotation_of_mass: FQuat([0., 0., 0., 1.]),
            inertia_tensor: [[0.; 3]; 3],
        }
    }
}

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Multiply a 3x3 matrix by a vector.
fn matrix_vector(matrix: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        matrix[row][0] * vector[0] + matrix[row][1] * vector[1] + matrix[row][2] * vector[2]
    })
}

/// Calculate signed volume and center of mass of a closed triangle mesh.
pub fn calculate_volume_and_center_of_mass(
    vertices: &[FVector],
    triangles: &[[usize; 3]],
) -> Result<(f64, FVector), String> {
    if vertices.is_empty() || triangles.is_empty() {
        return Err("Mass properties require non-empty vertices and triangles".into());
    }
    let mut total_volume = 0.;
    let mut weighted_center = [0.; 3];
    for triangle in triangles {
        let a = *vertices
            .get(triangle[0])
            .ok_or("Mass properties triangle index is out of range")?;
        let b = *vertices
            .get(triangle[1])
            .ok_or("Mass properties triangle index is out of range")?;
        let c = *vertices
            .get(triangle[2])
            .ok_or("Mass properties triangle index is out of range")?;
        let signed_volume = dot(a, cross(b, c)) / 6.;
        let centroid: FVector = std::array::from_fn(|axis| (a[axis] + b[axis] + c[axis]) / 4.);
        total_volume += signed_volume;
        for axis in 0..3 {
            weighted_center[axis] += centroid[axis] * signed_volume;
        }
    }
    if total_volume.abs() <= 1e-18 {
        return Err("Mass properties triangle mesh has zero volume".into());
    }
    let center: FVector = weighted_center.map(|value| value / total_volume);
    Ok((total_volume.abs(), center))
}

/// Calculate mass properties of a triangle mesh with a specified total mass.
pub fn calculate_mass_properties(
    vertices: &[FVector],
    triangles: &[[usize; 3]],
    mass: f64,
) -> Result<FMassProperties, String> {
    if !mass.is_finite() || mass <= 0. {
        return Err(format!("Invalid mass properties mass {mass}"));
    }
    let (volume, center_of_mass) = calculate_volume_and_center_of_mass(vertices, triangles)?;
    let density = mass / volume;
    let mut covariance = [[0.; 3]; 3];
    for triangle in triangles {
        let a = *vertices
            .get(triangle[0])
            .ok_or("Mass properties triangle index is out of range")?;
        let b = *vertices
            .get(triangle[1])
            .ok_or("Mass properties triangle index is out of range")?;
        let c = *vertices
            .get(triangle[2])
            .ok_or("Mass properties triangle index is out of range")?;
        let signed_volume = dot(a, cross(b, c)) / 6.;
        let sum: FVector = std::array::from_fn(|axis| a[axis] + b[axis] + c[axis]);
        let vertices_points = [a, b, c];
        for row in 0..3 {
            for column in 0..3 {
                let mut outer_sum = sum[row] * sum[column];
                for point in &vertices_points {
                    outer_sum += point[row] * point[column];
                }
                covariance[row][column] += signed_volume * outer_sum / 20. * density;
            }
        }
    }
    let trace = covariance[0][0] + covariance[1][1] + covariance[2][2];
    let mut inertia = [[0.; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            inertia[row][column] = if row == column { trace } else { 0. } - covariance[row][column];
        }
    }
    let center_squared = center_of_mass[0] * center_of_mass[0]
        + center_of_mass[1] * center_of_mass[1]
        + center_of_mass[2] * center_of_mass[2];
    for row in 0..3 {
        for column in 0..3 {
            let identity = if row == column { 1. } else { 0. };
            inertia[row][column] -=
                mass * (identity * center_squared - center_of_mass[row] * center_of_mass[column]);
        }
    }
    Ok(FMassProperties {
        mass,
        volume,
        center_of_mass,
        rotation_of_mass: FQuat([0., 0., 0., 1.]),
        inertia_tensor: inertia,
    })
}

/// Compute mass properties of a box with half extents and a specified mass.
pub fn calculate_box_mass_properties(
    half_extents: FVector,
    mass: f64,
) -> Result<FMassProperties, String> {
    if !mass.is_finite()
        || mass <= 0.
        || !half_extents
            .iter()
            .all(|value| value.is_finite() && *value > 0.)
    {
        return Err("Box mass properties require positive extents and mass".into());
    }
    let inertia = [
        [
            mass / 3. * (half_extents[1] * half_extents[1] + half_extents[2] * half_extents[2]),
            0.,
            0.,
        ],
        [
            0.,
            mass / 3. * (half_extents[0] * half_extents[0] + half_extents[2] * half_extents[2]),
            0.,
        ],
        [
            0.,
            0.,
            mass / 3. * (half_extents[0] * half_extents[0] + half_extents[1] * half_extents[1]),
        ],
    ];
    Ok(FMassProperties {
        mass,
        volume: 8. * half_extents[0] * half_extents[1] * half_extents[2],
        center_of_mass: [0.; 3],
        rotation_of_mass: FQuat([0., 0., 0., 1.]),
        inertia_tensor: inertia,
    })
}

/// Combine mass properties expressed in a shared world frame.
pub fn combine(parts: &[FMassProperties]) -> Result<FMassProperties, String> {
    if parts.is_empty() {
        return Err("Cannot combine an empty mass properties list".into());
    }
    let total_mass: f64 = parts.iter().map(|part| part.mass).sum();
    if !total_mass.is_finite() || total_mass <= 0. {
        return Err("Combined mass properties require positive total mass".into());
    }
    let total_volume: f64 = parts.iter().map(|part| part.volume).sum();
    let mut weighted_center = [0.; 3];
    for part in parts {
        for axis in 0..3 {
            weighted_center[axis] += part.center_of_mass[axis] * part.mass;
        }
    }
    let center: FVector = weighted_center.map(|value| value / total_mass);
    let mut inertia = [[0.; 3]; 3];
    for part in parts {
        for row in 0..3 {
            for column in 0..3 {
                inertia[row][column] += part.inertia_tensor[row][column];
            }
        }
        let arm: FVector = std::array::from_fn(|axis| part.center_of_mass[axis] - center[axis]);
        let arm_squared = arm[0] * arm[0] + arm[1] * arm[1] + arm[2] * arm[2];
        for row in 0..3 {
            for column in 0..3 {
                let identity = if row == column { 1. } else { 0. };
                inertia[row][column] +=
                    part.mass * (identity * arm_squared - arm[row] * arm[column]);
            }
        }
    }
    Ok(FMassProperties {
        mass: total_mass,
        volume: total_volume,
        center_of_mass: center,
        rotation_of_mass: FQuat([0., 0., 0., 1.]),
        inertia_tensor: inertia,
    })
}

/// Rotate a mass properties inertia tensor into local mass space.
pub fn transform_to_local_space(properties: &mut FMassProperties) -> Result<(), String> {
    let rotation = properties.rotation_of_mass;
    let mut local = [[0.; 3]; 3];
    let axes: [FVector; 3] = std::array::from_fn(|axis| {
        let mut basis = [0.; 3];
        basis[axis] = 1.;
        rotation.rotate(basis)
    });
    for row in 0..3 {
        for column in 0..3 {
            local[row][column] = dot(
                axes[row],
                matrix_vector(properties.inertia_tensor, axes[column]),
            );
        }
    }
    properties.inertia_tensor = local;
    Ok(())
}
